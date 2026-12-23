//! Laço e seleção flutuante.
//!
//! O laço vira uma máscara; os pixels dentro dela são "levantados" do desenho
//! para um [`Flutuante`], que pode ser movido, escalado, girado e espelhado
//! sem perder qualidade (sempre amostra dos pixels originais). Ao confirmar,
//! o flutuante é carimbado de volta no desenho.
//!
//! Além disso o flutuante pode ser **deformado**: em perspectiva (4 cantos livres)
//! ou por uma malha de pontos (deformação livre). Nesses casos a imagem é desenhada
//! como uma malha de triângulos pequenos, cada um copiando o pedaço da imagem original.

use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering};

use clipbook_nucleo::{misturar, Desenho, Retangulo};

use crate::Moldura;

/// Deformação do flutuante. Os pontos são deslocamentos a partir do centro (pixels do canvas),
/// então mover a seleção é só mudar o centro.
#[derive(Clone, Debug, PartialEq)]
pub enum Deformacao {
    /// Cantos: sup-esq, sup-dir, inf-dir, inf-esq.
    Perspectiva([[f32; 2]; 4]),
    /// Grade `colunas`×`linhas` de pontos, linha por linha; a imagem passa por eles numa curva suave.
    Malha { colunas: usize, linhas: usize, pontos: Vec<[f32; 2]> },
}

/// Imagem já deformada, pronta para a prévia.
#[derive(Clone, Debug)]
struct Renderizado {
    chave: (u64, [u32; 2]),
    x0: i32,
    y0: i32,
    largura: u32,
    altura: u32,
    px: Vec<u8>,
}

fn nova_versao() -> u64 {
    static CONTADOR: AtomicU64 = AtomicU64::new(1);
    CONTADOR.fetch_add(1, Ordering::Relaxed)
}

/// Pixels soltos acima do desenho, com uma transformação.
#[derive(Clone, Debug)]
pub struct Flutuante {
    /// RGBA (alfa direto) da imagem original
    pub px: Vec<u8>,
    pub largura: u32,
    pub altura: u32,
    /// Onde fica o centro da imagem, em coordenadas do canvas
    pub centro: [f32; 2],
    /// Tamanho em X e em Y do desenho, sempre positivo.
    pub escala: [f32; 2],
    /// Radianos, sentido horário na tela
    pub rotacao: f32,
    pub espelho_h: bool,
    pub espelho_v: bool,
    /// Ponto em volta do qual gira e estica, a partir do centro, em pixels da imagem.
    pub pivo: [f32; 2],
    /// Perspectiva ou malha. Quando existe, manda no formato (escala/rotação/espelho já estão nela).
    deformacao: Option<Deformacao>,
    /// Muda a cada mudança na deformação (para saber se a prévia guardada ainda vale).
    versao: u64,
    cache: RefCell<Option<Renderizado>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EstadoDaSelecao {
    centro: [f32; 2],
    escala: [f32; 2],
    rotacao: f32,
    espelho: [bool; 2],
    pivo: [f32; 2],
    deformacao: Option<Deformacao>,
}

impl Flutuante {
    /// Imagem `largura`×`altura` com o canto superior esquerdo em `(x, y)` do canvas.
    pub fn novo(px: Vec<u8>, largura: u32, altura: u32, x: f32, y: f32) -> Self {
        Self {
            px,
            largura,
            altura,
            centro: [x + largura as f32 / 2.0, y + altura as f32 / 2.0],
            escala: [1.0; 2],
            rotacao: 0.0,
            espelho_h: false,
            espelho_v: false,
            pivo: [0.0; 2],
            deformacao: None,
            versao: nova_versao(),
            cache: RefCell::new(None),
        }
    }

    // ------------------------------------------------------------ pivô e tamanho

    /// Lugar, giro, tamanho e pivô, para as contas das alças.
    pub fn moldura(&self) -> Moldura {
        let f = |v: [f32; 2]| [v[0] as f64, v[1] as f64];
        Moldura {
            c: f(self.centro),
            rot: (self.rotacao as f64).to_degrees(),
            e: f(self.escala),
            espelho: [self.espelho_h, self.espelho_v],
            lado: [self.largura.max(1) as f64, self.altura.max(1) as f64],
            v: f(self.pivo),
        }
    }

    pub fn por_moldura(&mut self, m: &Moldura) {
        let f = |v: [f64; 2]| [v[0] as f32, v[1] as f32];
        (self.centro, self.escala, self.pivo) = (f(m.c), f(m.e), f(m.v));
        self.rotacao = m.rot.to_radians() as f32;
    }

    /// Tudo o que muda sem mexer na imagem, para o desfazer de dentro da seleção.
    pub fn estado(&self) -> EstadoDaSelecao {
        EstadoDaSelecao { centro: self.centro, escala: self.escala, rotacao: self.rotacao, espelho: [self.espelho_h, self.espelho_v], pivo: self.pivo, deformacao: self.deformacao.clone() }
    }

    pub fn voltar_ao_estado(&mut self, e: EstadoDaSelecao) {
        (self.centro, self.escala, self.rotacao, self.pivo) = (e.centro, e.escala, e.rotacao, e.pivo);
        [self.espelho_h, self.espelho_v] = e.espelho;
        self.deformacao = e.deformacao;
        self.versao = nova_versao();
    }

    // ------------------------------------------------------------ deformação

    pub fn deformacao(&self) -> Option<&Deformacao> {
        self.deformacao.as_ref()
    }

    /// Ponto da imagem → canvas, já com a deformação (se houver).
    pub fn ponto(&self, u: f32, v: f32) -> [f32; 2] {
        let (w, h) = (self.largura.max(1) as f32, self.altura.max(1) as f32);
        let o = match &self.deformacao {
            None => return self.para_canvas(u, v),
            Some(Deformacao::Perspectiva(q)) => homografia(q, u / w, v / h),
            Some(Deformacao::Malha { colunas, linhas, pontos }) => malha(pontos, *colunas, *linhas, u / w, v / h),
        };
        [self.centro[0] + o[0], self.centro[1] + o[1]]
    }

    /// Passa a usar perspectiva, começando do formato atual.
    pub fn iniciar_perspectiva(&mut self) {
        if matches!(self.deformacao, Some(Deformacao::Perspectiva(_))) {
            return;
        }
        let (w, h) = (self.largura as f32, self.altura as f32);
        let c = self.centro;
        let rel = |p: [f32; 2]| [p[0] - c[0], p[1] - c[1]];
        let q = [rel(self.ponto(0.0, 0.0)), rel(self.ponto(w, 0.0)), rel(self.ponto(w, h)), rel(self.ponto(0.0, h))];
        self.definir_deformacao(Some(Deformacao::Perspectiva(q)));
    }

    /// Passa a usar uma malha `n`×`n`, começando do formato atual.
    pub fn iniciar_malha(&mut self, n: usize) {
        if matches!(self.deformacao, Some(Deformacao::Malha { .. })) {
            return;
        }
        let n = n.max(2);
        let (w, h) = (self.largura as f32, self.altura as f32);
        let c = self.centro;
        let mut pontos = Vec::with_capacity(n * n);
        for j in 0..n {
            for i in 0..n {
                let p = self.ponto(w * i as f32 / (n - 1) as f32, h * j as f32 / (n - 1) as f32);
                pontos.push([p[0] - c[0], p[1] - c[1]]);
            }
        }
        self.definir_deformacao(Some(Deformacao::Malha { colunas: n, linhas: n, pontos }));
    }

    fn definir_deformacao(&mut self, d: Option<Deformacao>) {
        if d.is_some() {
            // a transformação simples já está embutida nos pontos
            self.escala = [1.0; 2];
            self.rotacao = 0.0;
            self.pivo = [0.0; 2];
            self.espelho_h = false;
            self.espelho_v = false;
        }
        self.deformacao = d;
        self.versao = nova_versao();
    }

    /// Copia a deformação de outro flutuante (ex.: o texto refeito com outras letras).
    pub fn copiar_deformacao(&mut self, de: &Flutuante) {
        self.definir_deformacao(de.deformacao.clone());
    }

    /// Aumenta ou diminui a deformação inteira, a partir do centro.
    pub fn escalar_deformacao(&mut self, k: f32) {
        let pontos: &mut [[f32; 2]] = match &mut self.deformacao {
            Some(Deformacao::Perspectiva(q)) => q,
            Some(Deformacao::Malha { pontos, .. }) => pontos,
            None => return,
        };
        pontos.iter_mut().flatten().for_each(|v| *v *= k);
        self.versao = nova_versao();
    }

    /// Pontos de controle da deformação, no canvas.
    pub fn pontos_controle(&self) -> Vec<[f32; 2]> {
        let c = self.centro;
        let abs = |p: &[f32; 2]| [c[0] + p[0], c[1] + p[1]];
        match &self.deformacao {
            None => Vec::new(),
            Some(Deformacao::Perspectiva(q)) => q.iter().map(abs).collect(),
            Some(Deformacao::Malha { pontos, .. }) => pontos.iter().map(abs).collect(),
        }
    }

    /// Move o ponto de controle `i` para `p` (canvas).
    pub fn mover_ponto(&mut self, i: usize, p: [f32; 2]) {
        let rel = [p[0] - self.centro[0], p[1] - self.centro[1]];
        match &mut self.deformacao {
            Some(Deformacao::Perspectiva(q)) if i < 4 => q[i] = rel,
            Some(Deformacao::Malha { pontos, .. }) if i < pontos.len() => pontos[i] = rel,
            _ => return,
        }
        self.versao = nova_versao();
    }

    /// Espelha (horizontal ou vertical), com ou sem deformação.
    pub fn espelhar(&mut self, horizontal: bool) {
        let k = if horizontal { 0 } else { 1 };
        match &mut self.deformacao {
            None => {
                if horizontal {
                    self.espelho_h = !self.espelho_h;
                } else {
                    self.espelho_v = !self.espelho_v;
                }
            }
            Some(Deformacao::Perspectiva(q)) => q.iter_mut().for_each(|p| p[k] = -p[k]),
            Some(Deformacao::Malha { pontos, .. }) => pontos.iter_mut().for_each(|p| p[k] = -p[k]),
        }
        self.versao = nova_versao();
    }

    /// Volta ao tamanho e formato originais (sem giro nem deformação).
    pub fn restaurar(&mut self) {
        self.definir_deformacao(None);
        self.escala = [1.0; 2];
        self.rotacao = 0.0;
    }

    /// Grade de vértices (canvas) e coordenadas na imagem para desenhar a malha de triângulos.
    fn vertices(&self) -> (usize, Vec<[f32; 2]>, Vec<[f32; 2]>) {
        let n = match &self.deformacao {
            Some(Deformacao::Malha { colunas, linhas, .. }) => (colunas.max(linhas) - 1) * 10,
            _ => 24,
        }
        .clamp(4, 64);
        let (w, h) = (self.largura as f32, self.altura as f32);
        let mut tela = Vec::with_capacity((n + 1) * (n + 1));
        let mut img = Vec::with_capacity((n + 1) * (n + 1));
        for j in 0..=n {
            for i in 0..=n {
                let (u, v) = (w * i as f32 / n as f32, h * j as f32 / n as f32);
                tela.push(self.ponto(u, v));
                img.push([u, v]);
            }
        }
        (n, tela, img)
    }

    /// Contorno da seleção no canvas (para o tracejado e para saber se um toque caiu dentro).
    pub fn contorno(&self) -> Vec<[f32; 2]> {
        if self.deformacao.is_none() {
            return self.cantos().to_vec();
        }
        let (w, h) = (self.largura as f32, self.altura as f32);
        let n = 24;
        let mut v = Vec::with_capacity(n * 4);
        for k in 0..n {
            v.push(self.ponto(w * k as f32 / n as f32, 0.0));
        }
        for k in 0..n {
            v.push(self.ponto(w, h * k as f32 / n as f32));
        }
        for k in 0..n {
            v.push(self.ponto(w - w * k as f32 / n as f32, h));
        }
        for k in 0..n {
            v.push(self.ponto(0.0, h - h * k as f32 / n as f32));
        }
        v
    }

    /// Desenha a imagem deformada (triângulo por triângulo) num retângulo do canvas.
    fn renderizar(&self) -> Renderizado {
        let (n, tela, img) = self.vertices();
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in &tela {
            x0 = x0.min(p[0]);
            y0 = y0.min(p[1]);
            x1 = x1.max(p[0]);
            y1 = y1.max(p[1]);
        }
        // evita imagens gigantes com um ponto puxado longe
        let perto = |v: f32, c: usize| (v as i32).clamp(self.centro[c] as i32 - 4096, self.centro[c] as i32 + 4096);
        let (x0, y0) = (perto(x0.floor() - 1.0, 0), perto(y0.floor() - 1.0, 1));
        let (x1, y1) = (perto(x1.ceil() + 1.0, 0), perto(y1.ceil() + 1.0, 1));
        let (lw, lh) = ((x1 - x0).max(0) as u32, (y1 - y0).max(0) as u32);
        let mut px = vec![0u8; (lw * lh * 4) as usize];
        let idx = |i: usize, j: usize| j * (n + 1) + i;
        for j in 0..n {
            for i in 0..n {
                let (a, b, c, d) = (idx(i, j), idx(i + 1, j), idx(i, j + 1), idx(i + 1, j + 1));
                for tri in [[a, b, c], [b, d, c]] {
                    self.triangulo(&tela, &img, tri, x0, y0, lw, lh, &mut px);
                }
            }
        }
        Renderizado { chave: (self.versao, [self.centro[0].to_bits(), self.centro[1].to_bits()]), x0, y0, largura: lw, altura: lh, px }
    }

    #[allow(clippy::too_many_arguments)]
    fn triangulo(&self, tela: &[[f32; 2]], img: &[[f32; 2]], t: [usize; 3], ox: i32, oy: i32, lw: u32, lh: u32, px: &mut [u8]) {
        let [p0, p1, p2] = [tela[t[0]], tela[t[1]], tela[t[2]]];
        let den = (p1[1] - p2[1]) * (p0[0] - p2[0]) + (p2[0] - p1[0]) * (p0[1] - p2[1]);
        if den.abs() < 1e-6 {
            return;
        }
        let xa = (p0[0].min(p1[0]).min(p2[0]).floor() as i32).max(ox);
        let xb = (p0[0].max(p1[0]).max(p2[0]).ceil() as i32).min(ox + lw as i32 - 1);
        let ya = (p0[1].min(p1[1]).min(p2[1]).floor() as i32).max(oy);
        let yb = (p0[1].max(p1[1]).max(p2[1]).ceil() as i32).min(oy + lh as i32 - 1);
        let eps = -1e-4;
        for y in ya..=yb {
            let cy = y as f32 + 0.5;
            for x in xa..=xb {
                let cx = x as f32 + 0.5;
                let l0 = ((p1[1] - p2[1]) * (cx - p2[0]) + (p2[0] - p1[0]) * (cy - p2[1])) / den;
                let l1 = ((p2[1] - p0[1]) * (cx - p2[0]) + (p0[0] - p2[0]) * (cy - p2[1])) / den;
                let l2 = 1.0 - l0 - l1;
                if l0 < eps || l1 < eps || l2 < eps {
                    continue;
                }
                let u = l0 * img[t[0]][0] + l1 * img[t[1]][0] + l2 * img[t[2]][0];
                let v = l0 * img[t[0]][1] + l1 * img[t[1]][1] + l2 * img[t[2]][1];
                let cor = self.amostrar_uv(u, v, false);
                if cor[3] > 0 {
                    let o = (((y - oy) as u32 * lw + (x - ox) as u32) * 4) as usize;
                    px[o..o + 4].copy_from_slice(&cor);
                }
            }
        }
    }

    fn amostrar_deformado(&self, x: i32, y: i32, r: &Renderizado) -> [u8; 4] {
        let (lx, ly) = (x - r.x0, y - r.y0);
        if lx < 0 || ly < 0 || lx >= r.largura as i32 || ly >= r.altura as i32 {
            return [0; 4];
        }
        let o = ((ly as u32 * r.largura + lx as u32) * 4) as usize;
        [r.px[o], r.px[o + 1], r.px[o + 2], r.px[o + 3]]
    }

    fn eixos(&self) -> ([f32; 2], [f32; 2]) {
        let (s, c) = self.rotacao.sin_cos();
        let [ex, ey] = self.escala;
        let sx = if self.espelho_h { -ex } else { ex };
        let sy = if self.espelho_v { -ey } else { ey };
        // Vetores de 1 px da imagem (eixo u e eixo v) no canvas.
        ([c * sx, s * sx], [-s * sy, c * sy])
    }

    /// Ponto do canvas → coordenada na imagem (pode cair fora dela).
    pub fn para_imagem(&self, x: f32, y: f32) -> [f32; 2] {
        let (s, c) = self.rotacao.sin_cos();
        let (dx, dy) = (x - self.centro[0], y - self.centro[1]);
        // desfaz a rotação
        let mut u = (c * dx + s * dy) / self.escala[0];
        let mut v = (-s * dx + c * dy) / self.escala[1];
        if self.espelho_h {
            u = -u;
        }
        if self.espelho_v {
            v = -v;
        }
        [u + self.largura as f32 / 2.0, v + self.altura as f32 / 2.0]
    }

    /// Ponto da imagem → canvas.
    pub fn para_canvas(&self, u: f32, v: f32) -> [f32; 2] {
        let (eu, ev) = self.eixos();
        let (du, dv) = (u - self.largura as f32 / 2.0, v - self.altura as f32 / 2.0);
        [self.centro[0] + eu[0] * du + ev[0] * dv, self.centro[1] + eu[1] * du + ev[1] * dv]
    }

    /// Os 4 cantos no canvas: sup-esq, sup-dir, inf-dir, inf-esq.
    pub fn cantos(&self) -> [[f32; 2]; 4] {
        let (w, h) = (self.largura as f32, self.altura as f32);
        [self.ponto(0.0, 0.0), self.ponto(w, 0.0), self.ponto(w, h), self.ponto(0.0, h)]
    }

    pub fn contem(&self, x: f32, y: f32) -> bool {
        if self.deformacao.is_some() {
            return dentro_do_poligono(&self.contorno(), x, y);
        }
        let [u, v] = self.para_imagem(x, y);
        u >= 0.0 && v >= 0.0 && u <= self.largura as f32 && v <= self.altura as f32
    }

    /// Retângulo que o flutuante cobre, dentro de `area`.
    pub fn ret_destino(&self, area: &Retangulo) -> Retangulo {
        let cs = if self.deformacao.is_some() { self.vertices().1 } else { self.cantos().to_vec() };
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for [x, y] in cs {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
        let r = Retangulo {
            x0: x0.floor() as i32 - 1,
            y0: y0.floor() as i32 - 1,
            x1: x1.ceil() as i32 + 1,
            y1: y1.ceil() as i32 + 1,
        };
        r.cortar(area)
    }

    fn pre(&self, x: i32, y: i32) -> [f32; 4] {
        if x < 0 || y < 0 || x >= self.largura as i32 || y >= self.altura as i32 {
            return [0.0; 4];
        }
        let i = ((y as u32 * self.largura + x as u32) * 4) as usize;
        let a = self.px[i + 3] as f32 / 255.0;
        [self.px[i] as f32 * a, self.px[i + 1] as f32 * a, self.px[i + 2] as f32 * a, self.px[i + 3] as f32]
    }

    /// Cor do flutuante no pixel `(x, y)` do canvas (bilinear, sem franja escura).
    pub fn amostrar(&self, x: i32, y: i32) -> [u8; 4] {
        if self.deformacao.is_some() {
            let chave = (self.versao, [self.centro[0].to_bits(), self.centro[1].to_bits()]);
            let mut c = self.cache.borrow_mut();
            if c.as_ref().is_none_or(|r| r.chave != chave) {
                *c = Some(self.renderizar());
            }
            return self.amostrar_deformado(x, y, c.as_ref().unwrap());
        }
        let [u, v] = self.para_imagem(x as f32 + 0.5, y as f32 + 0.5);
        let exato = self.escala.iter().all(|e| (e - 1.0).abs() < 1e-4) && self.rotacao.abs() < 1e-4;
        self.amostrar_uv(u, v, exato)
    }

    /// Cor da imagem na coordenada `(u, v)` (bilinear; `exato` = vizinho mais próximo).
    fn amostrar_uv(&self, u: f32, v: f32, exato: bool) -> [u8; 4] {
        if u < -1.0 || v < -1.0 || u > self.largura as f32 + 1.0 || v > self.altura as f32 + 1.0 {
            return [0; 4];
        }
        let (u, v) = (u - 0.5, v - 0.5);
        if exato {
            // Sem transformação (só movido): cópia exata, sem borrar.
            let (xi, yi) = (u.round() as i32, v.round() as i32);
            let p = self.pre(xi, yi);
            return despre(p);
        }
        let (x0, y0) = (u.floor() as i32, v.floor() as i32);
        let (fx, fy) = (u - x0 as f32, v - y0 as f32);
        let (a, b, c, d) = (self.pre(x0, y0), self.pre(x0 + 1, y0), self.pre(x0, y0 + 1), self.pre(x0 + 1, y0 + 1));
        let mut p = [0f32; 4];
        for k in 0..4 {
            let cima = a[k] + (b[k] - a[k]) * fx;
            let baixo = c[k] + (d[k] - c[k]) * fx;
            p[k] = cima + (baixo - cima) * fy;
        }
        despre(p)
    }

    /// Carimba no desenho, sem sair de `area`. Devolve o retângulo alterado.
    pub fn carimbar(&self, d: &mut Desenho, area: &Retangulo) -> Retangulo {
        let r = self.ret_destino(area);
        // deformado: desenha de novo (os pixels podem ter mudado, ex.: Apagar)
        let novo = self.deformacao.is_some().then(|| self.renderizar());
        d.editar(&r, |x0, y, linha| {
            for (p, x) in linha.chunks_exact_mut(4).zip(x0..) {
                let px = match &novo {
                    Some(rr) => self.amostrar_deformado(x, y, rr),
                    None => self.amostrar(x, y),
                };
                if px[3] > 0 {
                    misturar(p, px, 1.0);
                }
            }
        });
        d.arrumar();
        r
    }

    /// Retângulo (na imagem) que contém todos os pixels visíveis; `None` se vazia.
    fn ret_conteudo(&self) -> Option<Retangulo> {
        let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, 0, 0);
        for y in 0..self.altura as i32 {
            for x in 0..self.largura as i32 {
                if self.px[(y as usize * self.largura as usize + x as usize) * 4 + 3] > 0 {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x + 1);
                    y1 = y1.max(y + 1);
                }
            }
        }
        (x1 > x0).then_some(Retangulo { x0, y0, x1, y1 })
    }

    /// Corta as bordas transparentes (mantém a posição na tela).
    pub fn aparar(mut self) -> Option<Self> {
        let r = self.ret_conteudo()?;
        if r.x0 == 0 && r.y0 == 0 && r.largura() == self.largura && r.altura() == self.altura {
            return Some(self);
        }
        let novo_centro = self.para_canvas((r.x0 + r.x1) as f32 / 2.0, (r.y0 + r.y1) as f32 / 2.0);
        let mut px = Vec::with_capacity((r.largura() * r.altura() * 4) as usize);
        for y in r.y0 as u32..r.y1 as u32 {
            let i = ((y * self.largura + r.x0 as u32) * 4) as usize;
            px.extend_from_slice(&self.px[i..i + (r.largura() * 4) as usize]);
        }
        self.px = px;
        self.largura = r.largura();
        self.altura = r.altura();
        self.centro = novo_centro;
        Some(self)
    }
}

/// Quadrado unitário → quadrilátero `q` (homografia; cantos sup-esq, sup-dir, inf-dir, inf-esq).
fn homografia(q: &[[f32; 2]; 4], s: f32, t: f32) -> [f32; 2] {
    let [[x0, y0], [x1, y1], [x2, y2], [x3, y3]] = *q;
    let (dx1, dx2, dx3) = (x1 - x2, x3 - x2, x0 - x1 + x2 - x3);
    let (dy1, dy2, dy3) = (y1 - y2, y3 - y2, y0 - y1 + y2 - y3);
    let den = dx1 * dy2 - dx2 * dy1;
    let (g, h) = if den.abs() < 1e-9 || (dx3.abs() < 1e-6 && dy3.abs() < 1e-6) {
        (0.0, 0.0)
    } else {
        ((dx3 * dy2 - dx2 * dy3) / den, (dx1 * dy3 - dx3 * dy1) / den)
    };
    let (a, b, c) = (x1 - x0 + g * x1, x3 - x0 + h * x3, x0);
    let (d, e, f) = (y1 - y0 + g * y1, y3 - y0 + h * y3, y0);
    let w = (g * s + h * t + 1.0).max(1e-4);
    [(a * s + b * t + c) / w, (d * s + e * t + f) / w]
}

/// Curva Catmull-Rom por 4 pontos, em `t` entre p1 e p2.
fn catmull(p0: [f32; 2], p1: [f32; 2], p2: [f32; 2], p3: [f32; 2], t: f32) -> [f32; 2] {
    let (t2, t3) = (t * t, t * t * t);
    let f = |a: f32, b: f32, c: f32, d: f32| 0.5 * (2.0 * b + (-a + c) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2 + (-a + 3.0 * b - 3.0 * c + d) * t3);
    [f(p0[0], p1[0], p2[0], p3[0]), f(p0[1], p1[1], p2[1], p3[1])]
}

/// Ponto de uma linha de pontos em `s` (0–1), passando por todos; nas pontas, estende em linha reta.
fn curva(linha: &[[f32; 2]], s: f32) -> [f32; 2] {
    let n = linha.len();
    if n == 1 {
        return linha[0];
    }
    let g = (s.clamp(0.0, 1.0) * (n - 1) as f32).min((n - 1) as f32 - 1e-6);
    let i = g.floor() as usize;
    let t = g - i as f32;
    let p = |k: isize| -> [f32; 2] {
        if k < 0 {
            [2.0 * linha[0][0] - linha[1][0], 2.0 * linha[0][1] - linha[1][1]]
        } else if k as usize >= n {
            [2.0 * linha[n - 1][0] - linha[n - 2][0], 2.0 * linha[n - 1][1] - linha[n - 2][1]]
        } else {
            linha[k as usize]
        }
    };
    let i = i as isize;
    catmull(p(i - 1), p(i), p(i + 1), p(i + 2), t)
}

/// Superfície suave pela malha de pontos.
fn malha(pontos: &[[f32; 2]], colunas: usize, linhas: usize, s: f32, t: f32) -> [f32; 2] {
    let col: Vec<[f32; 2]> = (0..linhas).map(|j| curva(&pontos[j * colunas..(j + 1) * colunas], s)).collect();
    curva(&col, t)
}

fn dentro_do_poligono(pol: &[[f32; 2]], x: f32, y: f32) -> bool {
    let mut dentro = false;
    for i in 0..pol.len() {
        let [ax, ay] = pol[i];
        let [bx, by] = pol[(i + 1) % pol.len()];
        if (ay > y) != (by > y) && x < ax + (y - ay) / (by - ay) * (bx - ax) {
            dentro = !dentro;
        }
    }
    dentro
}

fn despre(p: [f32; 4]) -> [u8; 4] {
    if p[3] <= 0.5 {
        return [0; 4];
    }
    let a = p[3] / 255.0;
    [
        (p[0] / a).round().clamp(0.0, 255.0) as u8,
        (p[1] / a).round().clamp(0.0, 255.0) as u8,
        (p[2] / a).round().clamp(0.0, 255.0) as u8,
        p[3].round().clamp(0.0, 255.0) as u8,
    ]
}

/// Máscara (0/255) do polígono do laço, só no retângulo que ele cobre.
/// Regra par-ímpar, testando o centro de cada pixel.
pub fn mascara_laco(pontos: &[[f32; 2]], area: &Retangulo) -> Option<(Retangulo, Vec<u8>)> {
    if pontos.len() < 3 {
        return None;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for &[x, y] in pontos {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    let r = Retangulo { x0: x0.floor() as i32, y0: y0.floor() as i32, x1: x1.ceil() as i32, y1: y1.ceil() as i32 }.cortar(area);
    if r.vazio() {
        return None;
    }
    let (rw, rh) = (r.largura(), r.altura());
    let mut m = vec![0u8; r.pixels()];
    let mut cruzamentos = Vec::new();
    for yy in 0..rh {
        let cy = (r.y0 + yy as i32) as f32 + 0.5;
        cruzamentos.clear();
        for i in 0..pontos.len() {
            let [ax, ay] = pontos[i];
            let [bx, by] = pontos[(i + 1) % pontos.len()];
            if (ay <= cy) != (by <= cy) {
                cruzamentos.push(ax + (cy - ay) / (by - ay) * (bx - ax));
            }
        }
        cruzamentos.sort_by(f32::total_cmp);
        for par in cruzamentos.chunks_exact(2) {
            // pixels cujo centro está entre os dois cruzamentos
            let a = ((par[0] - 0.5).ceil() as i64 - r.x0 as i64).max(0);
            let b = ((par[1] - 0.5).floor() as i64 - r.x0 as i64).min(rw as i64 - 1);
            for x in a..=b {
                m[yy as usize * rw as usize + x as usize] = 255;
            }
        }
    }
    Some((r, m))
}

/// Retira do desenho os pixels da máscara (`None` = todos os de `r`) e devolve-os como flutuante.
/// `None` (e o desenho fica intacto) se não havia nada desenhado ali.
pub fn levantar(d: &mut Desenho, r: &Retangulo, mascara: Option<&[u8]>) -> Option<Flutuante> {
    // só a parte que tem desenho
    let q = r.cortar(&d.caixa()?);
    let dentro = |x: i32, y: i32| mascara.is_none_or(|m| m[(y - r.y0) as usize * r.largura() as usize + (x - r.x0) as usize] != 0);
    let mut px = d.copiar_regiao(&q);
    let mut algum = false;
    for (linha, y) in px.chunks_exact_mut((q.largura() as usize * 4).max(4)).zip(q.y0..q.y1) {
        for (p, x) in linha.chunks_exact_mut(4).zip(q.x0..) {
            if p[3] > 0 && dentro(x, y) {
                algum = true;
            } else {
                p.fill(0);
            }
        }
    }
    if !algum {
        return None;
    }
    d.editar(&q, |x0, y, px| {
        for (p, x) in px.chunks_exact_mut(4).zip(x0..) {
            if dentro(x, y) {
                p.fill(0);
            }
        }
    });
    d.arrumar();
    Flutuante::novo(px, q.largura(), q.altura(), q.x0 as f32, q.y0 as f32).aparar()
}

#[cfg(test)]
mod testes {
    use super::*;

    const AREA: Retangulo = Retangulo { x0: -1000, y0: -1000, x1: 1000, y1: 1000 };

    fn quadrado(d: &mut Desenho, x0: i32, y0: i32, lado: i32, cor: [u8; 4]) {
        for y in y0..y0 + lado {
            for x in x0..x0 + lado {
                d.por(x, y, cor);
            }
        }
    }

    #[test]
    fn mascara_do_retangulo() {
        let (r, m) = mascara_laco(&[[2.0, 2.0], [6.0, 2.0], [6.0, 5.0], [2.0, 5.0]], &Retangulo::novo(0, 0, 10, 10)).unwrap();
        assert_eq!((r.x0, r.y0, r.x1, r.y1), (2, 2, 6, 5));
        assert!(m.iter().all(|&v| v == 255), "{m:?}");
    }

    #[test]
    fn levantar_mover_e_carimbar() {
        let mut d = Desenho::vazio(20, 20);
        quadrado(&mut d, 2, 2, 4, [255, 0, 0, 255]);
        let pol = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        let (r, m) = mascara_laco(&pol, &d.ret_total()).unwrap();
        let mut f = levantar(&mut d, &r, Some(&m)).unwrap();
        assert!(d.esta_vazio(), "os pixels saíram do desenho");
        assert_eq!((f.largura, f.altura), (4, 4), "bordas vazias aparadas");
        f.centro[0] += 10.0;
        let alterado = f.carimbar(&mut d, &AREA);
        assert!(!alterado.vazio());
        assert_eq!(d.pixel(12, 2), [255, 0, 0, 255]);
        assert_eq!(d.pixel(15, 5), [255, 0, 0, 255]);
        assert_eq!(d.pixel(16, 5)[3], 0);
        assert_eq!(d.pixel(2, 2)[3], 0);
    }

    #[test]
    fn espelhar_e_girar() {
        let mut d = Desenho::vazio(10, 10);
        quadrado(&mut d, 0, 0, 1, [0, 0, 255, 255]); // pixel azul no canto
        quadrado(&mut d, 1, 0, 3, [0, 0, 0, 0]);
        let mut f = Flutuante::novo(d.copiar_regiao(&Retangulo { x0: 0, y0: 0, x1: 4, y1: 4 }), 4, 4, 0.0, 0.0);
        f.espelho_h = true;
        let mut alvo = Desenho::vazio(10, 10);
        f.carimbar(&mut alvo, &AREA);
        assert_eq!(alvo.pixel(3, 0), [0, 0, 255, 255], "espelhado vai para a direita");
        let mut f = Flutuante::novo(d.copiar_regiao(&Retangulo { x0: 0, y0: 0, x1: 4, y1: 4 }), 4, 4, 0.0, 0.0);
        f.rotacao = std::f32::consts::FRAC_PI_2; // 90° horário
        let mut alvo = Desenho::vazio(10, 10);
        f.carimbar(&mut alvo, &AREA);
        assert!(alvo.pixel(3, 0)[3] > 200, "canto sup-esq vai para sup-dir");
        // ida e volta
        let [u, v] = f.para_imagem(f.para_canvas(1.0, 2.0)[0], f.para_canvas(1.0, 2.0)[1]);
        assert!((u - 1.0).abs() < 1e-4 && (v - 2.0).abs() < 1e-4);
    }

    #[test]
    fn esticar_so_em_x_em_volta_do_pivo() {
        let mut f = xadrez(20); // ocupa 10..30
        f.pivo = [-10.0, 0.0];
        let m = f.moldura();
        f.por_moldura(&m.com_tamanho([2.0, 1.0]));
        let mut d = Desenho::vazio(80, 50);
        f.carimbar(&mut d, &AREA);
        let c = d.caixa().unwrap();
        assert!((c.x0 - 10).abs() <= 1 && (c.x1 - 50).abs() <= 1, "a esquerda fica e a direita cresce: {c:?}");
        assert!((c.y0 - 10).abs() <= 1 && (c.y1 - 30).abs() <= 1, "a altura não muda: {c:?}");
        let era = f.estado();
        f.iniciar_malha(4);
        f.voltar_ao_estado(era.clone());
        assert_eq!(f.estado(), era);
    }

    #[test]
    fn laco_em_area_vazia_nao_mexe() {
        let mut d = Desenho::vazio(10, 10);
        let (r, m) = mascara_laco(&[[1.0, 1.0], [5.0, 1.0], [3.0, 5.0]], &d.ret_total()).unwrap();
        assert!(levantar(&mut d, &r, Some(&m)).is_none());
    }

    fn xadrez(lado: u32) -> Flutuante {
        let mut px = vec![0u8; (lado * lado * 4) as usize];
        for y in 0..lado {
            for x in 0..lado {
                let i = ((y * lado + x) * 4) as usize;
                px[i..i + 4].copy_from_slice(&[200, 30, 30, 255]);
            }
        }
        Flutuante::novo(px, lado, lado, 10.0, 10.0)
    }

    #[test]
    fn perspectiva_sem_mexer_e_igual_ao_original() {
        let f = xadrez(20);
        let mut g = f.clone();
        g.iniciar_perspectiva();
        for (a, b) in f.cantos().iter().zip(g.cantos().iter()) {
            assert!((a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3);
        }
        let (mut d1, mut d2) = (Desenho::vazio(50, 50), Desenho::vazio(50, 50));
        f.carimbar(&mut d1, &AREA);
        g.carimbar(&mut d2, &AREA);
        let diferentes = d1.px().chunks_exact(4).zip(d2.px().chunks_exact(4)).filter(|(a, b)| a[3] != b[3]).count();
        assert!(diferentes <= 4, "{diferentes} pixels diferentes");
    }

    #[test]
    fn perspectiva_aperta_um_lado() {
        let mut f = xadrez(20); // ocupa 10..30
        f.iniciar_perspectiva();
        // junta os cantos de cima no meio: vira um triângulo
        f.mover_ponto(0, [19.0, 10.0]);
        f.mover_ponto(1, [21.0, 10.0]);
        let mut d = Desenho::vazio(50, 50);
        f.carimbar(&mut d, &AREA);
        assert_eq!(d.pixel(12, 11)[3], 0, "canto de cima à esquerda ficou vazio");
        assert!(d.pixel(20, 12)[3] > 0, "meio de cima continua");
        assert!(d.pixel(11, 28)[3] > 0, "base continua larga");
        assert!(f.contem(20.0, 25.0) && !f.contem(11.0, 11.0));
    }

    #[test]
    fn malha_curva_o_meio() {
        let mut f = xadrez(30); // ocupa 10..40
        f.iniciar_malha(4);
        let pts = f.pontos_controle();
        assert_eq!(pts.len(), 16);
        assert!((pts[0][0] - 10.0).abs() < 1e-3 && (pts[15][0] - 40.0).abs() < 1e-3);
        // puxa os dois pontos do meio de cima para cima: a borda de cima vira uma lombada
        for i in [1, 2] {
            let p = pts[i];
            f.mover_ponto(i, [p[0], p[1] - 8.0]);
        }
        let mut d = Desenho::vazio(60, 60);
        f.carimbar(&mut d, &AREA);
        assert!(d.pixel(25, 4)[3] > 0, "o meio subiu");
        assert_eq!(d.pixel(11, 4)[3], 0, "a ponta não subiu");
        // prévia (com cache) igual ao carimbo
        assert_eq!(f.amostrar(25, 4)[3], d.pixel(25, 4)[3]);
        // mover a seleção leva a deformação junto
        f.centro[0] += 5.0;
        assert!(f.amostrar(30, 4)[3] > 0);
    }

    #[test]
    fn espelhar_com_perspectiva() {
        let mut f = xadrez(20);
        f.iniciar_perspectiva();
        f.mover_ponto(0, [5.0, 5.0]);
        let antes = f.pontos_controle()[0];
        f.espelhar(true);
        let depois = f.pontos_controle()[0];
        assert!((depois[0] - (2.0 * f.centro[0] - antes[0])).abs() < 1e-3);
        f.restaurar();
        assert!(f.deformacao().is_none());
    }
}
