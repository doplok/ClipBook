//! O play leve: cada symbol de uma camada Tweening é uma imagem guardada que a tela só muda de
//! lugar, e as outras camadas só são montadas de novo quando o desenho muda
//! (ver [`clipbook_render::palco`]). Com a cena parada vale a montagem exata.

use std::collections::HashMap;

use clipbook_nucleo::{Distancia, Retangulo};
use clipbook_render::palco::{laminas, solto, Grupo, Lamina};
use clipbook_render::{reducao, Cena};
use eframe::egui::{self, pos2, Color32, ColorImage, Painter, Shape, TextureHandle, TextureOptions};

use super::vista::Vista;
use super::Editor;

/// Quanto as imagens dos symbols podem ocupar juntas, em pixels.
const LIMITE: usize = 24_000_000;
/// Maior imagem de um grupo, em pixels.
const MAIOR: usize = 9_000_000;

struct Imagem {
    t: TextureHandle,
    ret: Retangulo,
    n: u8,
    /// Última vez que apareceu.
    vez: u64,
}

/// O que se pinta agora, de baixo para cima.
enum Peca {
    Grupo(usize, Distancia),
    Solta { chave: u64, camada: usize, m: [f64; 6], opacidade: f32 },
}

#[derive(Default)]
pub(super) struct Palco {
    /// Imagem de cada grupo, pela ordem dele, com a chave do que mostra.
    grupos: HashMap<usize, (u64, Imagem)>,
    symbols: HashMap<u64, Imagem>,
    pecas: Vec<Peca>,
    vez: u64,
    pub ligado: bool,
}

impl Palco {
    /// Algum desenho mudou por dentro, ou o play acabou: nada do que está guardado vale.
    pub fn limpar(&mut self) {
        *self = Self::default();
    }
}

impl Editor {
    /// Dá para tocar com as imagens guardadas, e compensa?
    fn cabe_no_palco(&self) -> bool {
        (self.tocando || self.tira.em_movimento() || self.linhas.em_movimento())
            && self.traco.is_none()
            && self.mover.is_none()
            && self.flutuante_visivel().is_none()
            && self.fantasmas().is_none()
            && self.projeto.camadas.iter().any(|c| c.visivel && (c.tweening() || (self.camera_da_cena() && !c.distancia.normal())))
    }

    /// A parte da cena, nos pontos de um grupo, que precisa estar montada.
    fn parte_do_grupo(&self, d: Distancia) -> Retangulo {
        let p = &self.projeto;
        let Some(c) = p.camera_ligada().filter(|_| !d.normal() && self.camera_da_cena()) else { return self.pedaco.cena() };
        let tam = p.tamanho();
        let onde = |k: &clipbook_nucleo::Pose| d.camera(k, tam).caixa(tam);
        // por onde a câmera passa até o próximo desenho
        let r = (0..=8).fold(onde(&self.pose_agora()), |r, k| r.uniao(&onde(&c.no_ritmo(self.frame as f64 + k as f64 / 8.0, p.fps))));
        r.folga(8).cortar(&p.area())
    }

    /// Deixa prontas as imagens deste instante. `false` = monta do jeito de sempre.
    pub(super) fn preparar_palco(&mut self, ctx: &egui::Context) -> bool {
        if !self.cabe_no_palco() {
            // as imagens ocupam memória: só ficam enquanto se toca
            if self.palco.ligado {
                self.palco.limpar();
                self.recompor = true;
            }
            return false;
        }
        self.recompor = false; // o que muda nas camadas já muda a chave de cada imagem
        self.pedaco = self.pedaco_preciso(ctx);
        let mut palco = std::mem::take(&mut self.palco);
        palco.ligado = true;
        palco.vez += 1;
        palco.pecas.clear();
        let coube = self.com_cena(None, |c| self.montar_palco(ctx, c, &mut palco));
        self.palco = palco;
        if !coube {
            self.palco.limpar();
            self.recompor = true;
        }
        coube
    }

    fn montar_palco(&self, ctx: &egui::Context, c: &Cena, palco: &mut Palco) -> bool {
        let lado = ctx.input(|i| i.max_texture_side) as u32;
        let pontos = ctx.pixels_per_point();
        for (k, l) in laminas(c).into_iter().enumerate() {
            match l {
                Lamina::Grupo(g) => {
                    if !self.guardar_grupo(ctx, c, &g, k, lado, palco) {
                        return false;
                    }
                }
                Lamina::Solta(ci) => {
                    let Some(s) = solto(c, ci).filter(|s| s.opacidade > 0.0) else { continue };
                    let k = (s.m[0] * s.m[3] - s.m[1] * s.m[2]).abs().sqrt();
                    let n = reducao(1.19 / (k * (self.vista_da_camada(ci).escala_da_camada() * pontos) as f64).max(1e-6));
                    let chave = s.chave(n);
                    let vez = palco.vez;
                    if let Some(i) = palco.symbols.get_mut(&chave) {
                        i.vez = vez;
                    } else {
                        let f = s.folha(c, &self.simbolos.cache, n);
                        if f.px.is_empty() {
                            continue;
                        }
                        if f.w as u32 > lado || f.h as u32 > lado {
                            return false;
                        }
                        let img = ColorImage::from_rgba_premultiplied([f.w as usize, f.h as usize], &f.px);
                        let t = ctx.load_texture("symbol", img, TextureOptions::LINEAR);
                        palco.symbols.insert(chave, Imagem { t, ret: Retangulo::novo(f.x, f.y, f.x + f.w, f.y + f.h), n, vez });
                    }
                    palco.pecas.push(Peca::Solta { chave, camada: ci, m: s.m, opacidade: s.opacidade });
                }
            }
        }
        // sobra memória para os frames de dentro; as imagens mais antigas saem primeiro
        let mut soma: usize = palco.symbols.values().map(|i| i.ret.pixels()).sum();
        while soma > LIMITE {
            let Some((&k, i)) = palco.symbols.iter().filter(|(_, i)| i.vez < palco.vez).min_by_key(|(_, i)| i.vez) else { break };
            soma -= i.ret.pixels();
            palco.symbols.remove(&k);
        }
        true
    }

    fn guardar_grupo(&self, ctx: &egui::Context, c: &Cena, g: &Grupo, k: usize, lado: u32, palco: &mut Palco) -> bool {
        let d = g.distancia.unwrap_or_default();
        let mut parte = self.parte_do_grupo(d);
        if let Some(a) = g.alcance(c) {
            parte = parte.cortar(&a);
        }
        if parte.vazio() && !g.fundo {
            return true;
        }
        let n = match g.camadas.first() {
            Some(&ci) if !d.normal() => reducao(1.19 / (self.vista_da_camada(ci).escala_da_camada() * ctx.pixels_per_point()).max(1e-6) as f64),
            _ => self.pedaco.n,
        };
        let chave = g.chave(c);
        palco.pecas.push(Peca::Grupo(k, d));
        if palco.grupos.get(&k).is_some_and(|(q, i)| *q == chave && i.n == n && i.ret.ampliado(n).cobre(&parte)) {
            return true;
        }
        let ret = match parte.reduzido(n) {
            r if r.vazio() => Retangulo::novo(r.x0, r.y0, r.x0 + 1, r.y0 + 1),
            r => r,
        };
        if ret.largura() > lado || ret.altura() > lado || ret.pixels() > MAIOR {
            return false;
        }
        let img = ColorImage::from_rgba_unmultiplied([ret.largura() as usize, ret.altura() as usize], &g.compor(c, &ret, n));
        match palco.grupos.get_mut(&k) {
            Some((q, i)) => {
                i.t.set(img, self.pedaco.opcoes());
                (*q, i.ret, i.n) = (chave, ret, n);
            }
            None => {
                let t = ctx.load_texture("grupo", img, self.pedaco.opcoes());
                palco.grupos.insert(k, (chave, Imagem { t, ret, n, vez: 0 }));
            }
        }
        true
    }

    /// Pinta as imagens guardadas, cada uma no lugar de agora.
    pub(super) fn pintar_palco(&self, p: &Painter, v: &Vista) {
        // fora do canvas (ou da cena) nada aparece, nem com a tela girada
        let borda = self.pedaco.cena();
        // pedaço do Background desligado: o quadriculado mostra o que fica transparente
        if self.projeto.fundo_em(self.frame).0.is_none() {
            quadriculado(p, v, &self.projeto.canvas());
        }
        for peca in &self.palco.pecas {
            match peca {
                Peca::Grupo(k, d) => {
                    let Some((_, i)) = self.palco.grupos.get(k) else { continue };
                    let da_camada = if d.normal() { None } else { d.na_cena(&self.pose_agora(), self.projeto.tamanho()) };
                    self.pintar_peca(p, v, i, da_camada.unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]), 1.0, &borda);
                }
                Peca::Solta { chave, camada, m, opacidade } => {
                    let Some(i) = self.palco.symbols.get(chave) else { continue };
                    let m = self.na_cena(*camada).map_or(*m, |c| clipbook_nucleo::mul(&c, m));
                    self.pintar_peca(p, v, i, m, *opacidade, &borda);
                }
            }
        }
    }

    /// Uma imagem levada por `m` até a cena, cortada em `borda`.
    fn pintar_peca(&self, p: &Painter, v: &Vista, i: &Imagem, m: [f64; 6], opacidade: f32, borda: &Retangulo) {
        let k = (1u32 << i.n) as f64;
        let r = [i.ret.x0, i.ret.y0, i.ret.x1, i.ret.y1].map(|q| q as f64 * k);
        let pontos = [[r[0], r[1], 0.0, 0.0], [r[2], r[1], 1.0, 0.0], [r[2], r[3], 1.0, 1.0], [r[0], r[3], 0.0, 1.0]].map(|q| {
            let c = clipbook_nucleo::aplicar(&m, [q[0], q[1]]);
            [c[0], c[1], q[2], q[3]]
        });
        let pontos = cortar(pontos.to_vec(), borda);
        if pontos.len() < 3 {
            return;
        }
        let mut malha = egui::Mesh::with_texture(i.t.id());
        let color = Color32::from_white_alpha((opacidade * 255.0).round() as u8);
        for q in &pontos {
            malha.vertices.push(egui::epaint::Vertex { pos: v.tela([q[0] as f32, q[1] as f32]), uv: pos2(q[2] as f32, q[3] as f32), color });
        }
        for k in 1..pontos.len() as u32 - 1 {
            malha.indices.extend_from_slice(&[0, k, k + 1]);
        }
        p.add(Shape::mesh(malha));
    }
}

/// Quadriculado cinza sob o canvas (casas de 16 px do desenho), numa textura que se repete.
fn quadriculado(p: &Painter, v: &Vista, canvas: &Retangulo) {
    let id = egui::Id::unique("quadriculado_do_fundo");
    let t = p.ctx().data_mut(|d| d.get_temp::<egui::TextureHandle>(id)).unwrap_or_else(|| {
        let (a, b) = ([236u8, 236, 236, 255], [204u8, 204, 204, 255]);
        let px = [a, b, b, a].concat();
        let opcoes = egui::TextureOptions { wrap_mode: egui::TextureWrapMode::Repeat, ..egui::TextureOptions::NEAREST };
        let t = p.ctx().load_texture("quadriculado", ColorImage::from_rgba_unmultiplied([2, 2], &px), opcoes);
        p.ctx().data_mut(|d| d.insert_temp(id, t.clone()));
        t
    });
    let mut malha = egui::Mesh::with_texture(t.id());
    let casa = 32.0; // a textura tem 2 casas
    for [x, y] in [[canvas.x0, canvas.y0], [canvas.x1, canvas.y0], [canvas.x1, canvas.y1], [canvas.x0, canvas.y1]] {
        let (x, y) = (x as f32, y as f32);
        malha.vertices.push(egui::epaint::Vertex { pos: v.tela([x, y]), uv: pos2(x / casa, y / casa), color: Color32::WHITE });
    }
    malha.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    p.add(Shape::mesh(malha));
}

/// Corta um polígono (x, y e o lugar na imagem) pelos quatro lados do retângulo.
fn cortar(mut v: Vec<[f64; 4]>, r: &Retangulo) -> Vec<[f64; 4]> {
    for (eixo, limite, sinal) in [(0, r.x0, 1.0), (0, r.x1, -1.0), (1, r.y0, 1.0), (1, r.y1, -1.0)] {
        let dentro = |q: &[f64; 4]| (q[eixo] - limite as f64) * sinal;
        let mut novo = Vec::with_capacity(v.len() + 1);
        for k in 0..v.len() {
            let (a, b) = (v[k], v[(k + 1) % v.len()]);
            let (da, db) = (dentro(&a), dentro(&b));
            if da >= 0.0 {
                novo.push(a);
            }
            if (da >= 0.0) != (db >= 0.0) {
                let t = da / (da - db);
                novo.push(std::array::from_fn(|c| a[c] + (b[c] - a[c]) * t));
            }
        }
        v = novo;
    }
    v
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn corta_na_borda_e_leva_o_lugar_da_imagem_junto() {
        let r = Retangulo::novo(0, 0, 10, 10);
        let q = |x0: f64, y0: f64, x1: f64, y1: f64| vec![[x0, y0, 0.0, 0.0], [x1, y0, 1.0, 0.0], [x1, y1, 1.0, 1.0], [x0, y1, 0.0, 1.0]];
        assert_eq!(cortar(q(2.0, 2.0, 5.0, 5.0), &r), q(2.0, 2.0, 5.0, 5.0));
        let v = cortar(q(-5.0, 0.0, 5.0, 10.0), &r);
        assert_eq!(v.len(), 4);
        assert!(v.iter().all(|p| p[0] >= 0.0 && (p[2] - (p[0] + 5.0) / 10.0).abs() < 1e-9));
        assert!(cortar(q(20.0, 0.0, 30.0, 10.0), &r).is_empty());
    }
}
