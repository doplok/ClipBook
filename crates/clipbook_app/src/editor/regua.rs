//! Régua na tela: a linha, as bolinhas, a barrinha das formas e os números.
//!
//! É do app, não do projeto: não aparece no vídeo e não fica guardada no arquivo.

use clipbook_ferramentas::{FormaRegua, Regua};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Id, Pos2, Sense, Shape, Stroke, Ui};

use super::menu::cabecalho;
use super::simbolos::{folha, menos_mais, AZUL};
use super::{Editor, Ferramenta};
use crate::icones::{self, Icone};
use crate::tema::*;

type P = [f64; 2];

/// Pontos da tela: o traço que começa mais perto da linha que isto segue a forma.
const PERTO: f64 = 26.0;
const ALCANCE: f64 = 26.0;
const MENOR: f64 = 4.0;
const MAIOR: f64 = 8000.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Bolinha {
    Lugar,
    /// Largura (no círculo, o raio).
    Largura,
    Altura,
    Giro,
}

#[derive(Default)]
pub(super) struct ReguaNaTela {
    pub ligada: bool,
    /// Cadeado: as bolinhas somem e só dá para desenhar.
    travada: bool,
    numeros: bool,
    regua: Option<Regua>,
    pega: Option<(Bolinha, Regua, P)>,
    /// Posição do traço atual ao longo da forma. `None` = traço livre.
    pub t: Option<f64>,
}

impl Editor {
    /// Botão da barra de cima: põe e tira a régua.
    pub(super) fn tocar_na_regua(&mut self) {
        self.regua.ligada = !self.regua.ligada;
        self.regua.numeros = false;
        if !self.regua.ligada {
            return;
        }
        self.confirmar_selecao();
        self.soltar_simbolo();
        self.painel_aberto = false;
        if !matches!(self.ferramenta, Ferramenta::Pincel | Ferramenta::Borracha) {
            self.ferramenta = Ferramenta::Pincel;
        }
        // no meio do que está na tela; se a de antes ainda aparece, fica onde estava
        let vista = self.vista_da_camada(self.camada);
        let na_tela = |p: P| self.area_canvas.contains(vista.tela([p[0] as f32, p[1] as f32]));
        if self.regua.regua.is_none_or(|r| !na_tela(r.c)) {
            let forma = self.regua.regua.map_or(FormaRegua::Reta, |r| r.forma);
            let c = vista.cena(self.area_canvas.center());
            self.regua.regua = Some(self.regua_nova(forma, [c.x as f64, c.y as f64]));
            self.aviso_pendente = Some(t!("Risque perto da linha: o traço segue a forma. Longe dela, sai livre.").into());
        }
    }

    fn regua_nova(&self, forma: FormaRegua, c: P) -> Regua {
        let lado = self.area_canvas.width().min(self.area_canvas.height()) / self.vista_da_camada(self.camada).escala_da_camada().max(1e-6);
        let a = (lado as f64 * 0.28).round().max(MENOR);
        let b = if forma == FormaRegua::Circulo { a } else { (a * 0.65).round().max(MENOR) };
        Regua { forma, c: c.map(f64::round), a, b, giro: 0.0 }
    }

    /// A régua que vale agora: só no Pincel e na Borracha.
    pub(super) fn regua_em_uso(&self) -> Option<Regua> {
        let pinta = matches!(self.ferramenta, Ferramenta::Pincel | Ferramenta::Borracha);
        self.regua.regua.filter(|_| self.regua.ligada && pinta && !self.tocando && !self.agulha_livre() && self.mover.is_none() && !self.inbetween_em_uso())
    }

    /// O traço que começa em `p` segue a régua? Devolve o primeiro ponto, já na linha.
    pub(super) fn comecar_na_regua(&mut self, p: P, px: f64) -> Option<P> {
        self.regua.t = None;
        let r = self.regua_em_uso().filter(|r| r.distancia(p) < PERTO * px)?;
        let t = r.posicao(p);
        self.regua.t = Some(t);
        Some(r.ponto(t))
    }

    /// Os pontos do dedo, levados para a linha se o traço está na régua.
    pub(super) fn pela_regua(&mut self, pontos: Vec<(f32, f32)>) -> Vec<(f32, f32)> {
        let (Some(mut t), Some(r)) = (self.regua.t, self.regua.regua) else { return pontos };
        let mut v = Vec::new();
        for (x, y) in pontos {
            let (n, pts) = r.seguir(t, [x as f64, y as f64]);
            t = n;
            v.extend(pts.into_iter().map(|p| (p[0] as f32, p[1] as f32)));
        }
        self.regua.t = Some(t);
        v
    }

    fn bolinhas(&self, r: &Regua, px: f64) -> Vec<(Bolinha, P)> {
        let sai = 34.0 * px;
        match r.forma {
            FormaRegua::Reta => vec![(Bolinha::Lugar, r.c), (Bolinha::Giro, r.levar([110.0 * px, 0.0]))],
            FormaRegua::Circulo => vec![(Bolinha::Lugar, r.c), (Bolinha::Largura, r.levar([r.a, 0.0]))],
            _ => vec![(Bolinha::Lugar, r.c), (Bolinha::Largura, r.levar([r.a, 0.0])), (Bolinha::Altura, r.levar([0.0, r.b])), (Bolinha::Giro, r.levar([0.0, -r.b - sai]))],
        }
    }

    /// Dedo nas bolinhas. `true` = o toque foi com elas.
    pub(super) fn usar_regua(&mut self, ctx: &egui::Context, resp: &egui::Response, para_canvas: &impl Fn(Pos2) -> Pos2, px: f64) -> bool {
        let Some(r) = self.regua_em_uso().filter(|_| !self.regua.travada) else {
            self.regua.pega = None;
            return false;
        };
        let em = |p: Pos2| {
            let c = para_canvas(p);
            [c.x as f64, c.y as f64]
        };
        let embaixo = resp.is_pointer_button_down_on() || resp.dragged();
        if self.regua.pega.is_none() && embaixo && self.traco.is_none() && ctx.input(|i| i.pointer.any_pressed()) {
            if let Some(m) = ctx.input(|i| i.pointer.press_origin()) {
                let q = em(m);
                let perto = self.bolinhas(&r, px).into_iter().map(|(b, p)| (b, (p[0] - q[0]).hypot(p[1] - q[1]))).min_by(|a, b| a.1.total_cmp(&b.1));
                self.regua.pega = perto.filter(|x| x.1 < ALCANCE * px).map(|x| (x.0, r, q));
                if self.regua.pega.is_some() {
                    super::pegar::toque_sem_limite(ctx, true);
                }
            }
        }
        let Some((b, z, de)) = self.regua.pega else { return false };
        if let Some(m) = resp.interact_pointer_pos() {
            self.regua.regua = Some(puxar_bolinha(b, &z, de, em(m)));
        }
        if !embaixo {
            self.regua.pega = None;
        }
        true
    }

    /// O gesto de dois dedos começou: a bolinha volta para onde estava.
    pub(super) fn largar_regua(&mut self) {
        if let Some((_, z, _)) = self.regua.pega.take() {
            self.regua.regua = Some(z);
        }
    }

    pub(super) fn desenhar_regua(&mut self, p: &egui::Painter, para_tela: &impl Fn([f32; 2]) -> Pos2, px: f64) {
        let Some(r) = self.regua_em_uso() else { return };
        let tela = |q: P| para_tela([q[0] as f32, q[1] as f32]);
        let area = self.area_canvas;
        let longe = (area.size().length() as f64 + (tela(r.c) - area.center()).length() as f64) * px;
        let pts: Vec<Pos2> = r.linha(longe).into_iter().map(tela).collect();
        p.add(Shape::line(pts.clone(), Stroke::new(5.0, Color32::from_white_alpha(170))));
        p.add(Shape::line(pts, Stroke::new(2.2, AZUL)));
        let bolinhas = self.bolinhas(&r, px);
        for (b, nome) in [(Bolinha::Lugar, "régua lugar"), (Bolinha::Largura, "régua largura"), (Bolinha::Altura, "régua altura"), (Bolinha::Giro, "régua giro")] {
            match bolinhas.iter().find(|x| x.0 == b) {
                Some(x) => self.linhas.lugares.botoes.insert(nome, tela(x.1)),
                None => self.linhas.lugares.botoes.remove(nome),
            };
        }
        if self.regua.travada {
            return;
        }
        for (b, q) in bolinhas {
            let c = tela(q);
            if b == Bolinha::Giro && r.forma != FormaRegua::Reta {
                p.line_segment([tela(r.levar([0.0, -r.b])), c], Stroke::new(2.0, AZUL));
            }
            let na_mao = self.regua.pega.is_some_and(|x| x.0 == b);
            let (dentro, fora) = if b == Bolinha::Lugar || na_mao { (AZUL, Color32::WHITE) } else { (Color32::WHITE, AZUL) };
            p.circle(c, 11.0, dentro, Stroke::new(2.5, fora));
            if b == Bolinha::Giro {
                icones::desenhar(p, icones::area(c, 13.0), Icone::Giro, fora);
            } else if b == Bolinha::Lugar {
                for d in [vec2(5.0, 0.0), vec2(0.0, 5.0)] {
                    p.line_segment([c - d, c + d], Stroke::new(1.8, fora));
                }
            }
        }
    }

    /// Barrinha embaixo do canvas: as formas, os números, o cadeado e guardar.
    pub(super) fn barrinha_da_regua(&mut self, ctx: &egui::Context) {
        let Some(r) = self.regua_em_uso() else { return };
        let area = self.area_canvas;
        let formas = [
            (FormaRegua::Reta, Icone::Reta, "régua reta"),
            (FormaRegua::Circulo, Icone::Circulo, "régua círculo"),
            (FormaRegua::Elipse, Icone::Elipse, "régua elipse"),
            (FormaRegua::Retangulo, Icone::Retangulo, "régua retângulo"),
        ];
        let cadeado = if self.regua.travada { Icone::Cadeado } else { Icone::CadeadoAberto };
        let mut tocou = None;
        egui::Area::new(Id::unique("barrinha_regua")).pivot(Align2::CENTER_BOTTOM).fixed_pos(pos2(area.center().x, area.max.y - 8.0)).order(egui::Order::Middle).fade_in(false).show(ctx, |ui| {
            egui::Frame::NONE.fill(PAINEL.gamma_multiply(0.96)).corner_radius(16).inner_margin(5).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    let outros = [(Icone::Numeros, "régua números", false), (cadeado, "régua cadeado", self.regua.travada)];
                    let botoes = formas.map(|(f, i, n)| (i, n, f == r.forma)).into_iter().chain(outros);
                    for (icone, nome, ligado) in botoes.chain([(Icone::Certo, "régua guardar", false)]) {
                        let (q, resp) = ui.allocate_exact_size(vec2(42.0, 40.0), Sense::click());
                        ui.painter().rect_filled(q, 11, if ligado { DESTAQUE } else { PAINEL_CLARO });
                        icones::desenhar(ui.painter(), icones::area(q.center(), 22.0), icone, if ligado { Color32::BLACK } else { TEXTO });
                        self.linhas.lugares.botoes.insert(nome, q.center());
                        if resp.clicked() {
                            tocou = Some(nome);
                        }
                    }
                });
            });
        });
        match tocou {
            Some("régua números") => self.regua.numeros = true,
            Some("régua cadeado") => {
                self.regua.travada = !self.regua.travada;
                self.aviso_pendente = Some(if self.regua.travada { t!("Régua travada: só dá para desenhar") } else { t!("Régua solta: puxe as bolinhas") }.into());
            }
            Some("régua guardar") => self.regua.ligada = false,
            Some(n) => {
                if let Some(&(f, ..)) = formas.iter().find(|x| x.2 == n && x.0 != r.forma) {
                    self.regua.regua = Some(Regua { giro: r.giro, ..self.regua_nova(f, r.c) });
                }
            }
            None => {}
        }
        if self.regua.numeros {
            self.numeros_da_regua(ctx);
        }
    }

    fn numeros_da_regua(&mut self, ctx: &egui::Context) {
        let Some(r) = self.regua.regua else { return };
        let mut n = r;
        let fechar = folha(ctx, "regua_numeros", false, |ui, largura| {
            let (_, x) = cabecalho(ui, largura, t!("Régua"), false);
            if r.forma == FormaRegua::Circulo {
                numero(ui, largura, t!("Raio"), &mut n.a, MENOR..=MAIOR, "");
                n.b = n.a;
            } else if r.forma != FormaRegua::Reta {
                // na tela e aqui, a largura inteira; a conta usa a metade
                let (mut l, mut a) = (n.a * 2.0, n.b * 2.0);
                numero(ui, largura, t!("Largura"), &mut l, MENOR * 2.0..=MAIOR * 2.0, "");
                numero(ui, largura, t!("Altura"), &mut a, MENOR * 2.0..=MAIOR * 2.0, "");
                (n.a, n.b) = (l / 2.0, a / 2.0);
            }
            if r.forma != FormaRegua::Circulo {
                numero(ui, largura, t!("Ângulo"), &mut n.giro, -180.0..=180.0, "°");
            }
            x
        });
        self.regua.regua = Some(n);
        self.regua.numeros = !fechar;
    }

    pub fn regua_teste(&self) -> String {
        format!("{:?} travada {} traço {:?}", self.regua_em_uso(), self.regua.travada, self.regua.t)
    }
}

/// Um número com − e + de um em um, e uma barrinha para mudar depressa.
fn numero(ui: &mut Ui, largura: f32, nome: &str, v: &mut f64, faixa: std::ops::RangeInclusive<f64>, unidade: &str) {
    let (a, z) = (*faixa.start(), *faixa.end());
    if let Some(d) = menos_mais(ui, largura, nome, &format!("{:.0}{unidade}", *v).replace('-', "−"), *v > a, *v < z) {
        *v = (v.round() + d as f64).clamp(a, z);
    }
    ui.scope(|ui| {
        ui.spacing_mut().slider_width = largura - 8.0;
        let s = egui::Slider::new(v, if a > 0.0 { a..=2000.0 } else { faixa.clone() }).show_value(false).clamping(egui::SliderClamping::Never);
        let r = ui.add(if a > 0.0 { s.logarithmic(true) } else { s });
        if r.changed() {
            *v = v.round().clamp(a, z);
        }
    });
}

fn puxar_bolinha(b: Bolinha, z: &Regua, de: P, q: P) -> Regua {
    let (d, e) = (z.trazer(de), z.trazer(q));
    let lado = |v: f64| v.clamp(MENOR, MAIOR);
    match b {
        Bolinha::Lugar => Regua { c: [z.c[0] + q[0] - de[0], z.c[1] + q[1] - de[1]], ..*z },
        Bolinha::Largura if z.forma == FormaRegua::Circulo => {
            let a = lado(z.a + e[0].hypot(e[1]) - d[0].hypot(d[1]));
            Regua { a, b: a, ..*z }
        }
        Bolinha::Largura => Regua { a: lado(z.a + e[0] - d[0]), ..*z },
        Bolinha::Altura => Regua { b: lado(z.b + e[1] - d[1]), ..*z },
        Bolinha::Giro => {
            let g = |p: P| (p[1] - z.c[1]).atan2(p[0] - z.c[0]).to_degrees();
            let giro = (z.giro + g(q) - g(de) + 180.0).rem_euclid(360.0) - 180.0;
            // gruda de leve a cada 45°
            let reto = (giro / 45.0).round() * 45.0;
            Regua { giro: if (giro - reto).abs() < 2.0 { reto } else { giro }, ..*z }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn as_bolinhas_mudam_so_o_que_devem() {
        let r = Regua { forma: FormaRegua::Retangulo, c: [100.0, 80.0], a: 40.0, b: 20.0, giro: 30.0 };
        let em = |x, y| r.levar([x, y]);
        assert_eq!(puxar_bolinha(Bolinha::Lugar, &r, [0.0; 2], [5.0, -3.0]), Regua { c: [105.0, 77.0], ..r });
        let l = puxar_bolinha(Bolinha::Largura, &r, em(42.0, 1.0), em(52.0, 9.0));
        assert!((l.a - 50.0).abs() < 1e-9 && l.b == r.b && l.c == r.c, "parte de onde o dedo encostou");
        let a = puxar_bolinha(Bolinha::Altura, &r, em(0.0, 20.0), em(9.0, -900.0));
        assert!(a.b == MENOR && a.a == r.a, "não vira do avesso");
        let g = puxar_bolinha(Bolinha::Giro, &r, [200.0, 80.0], [100.0, 180.0]);
        assert!((g.giro - 120.0).abs() < 1e-9);
    }
}
