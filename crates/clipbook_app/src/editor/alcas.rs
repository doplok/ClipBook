//! Pivô e alças de tamanho e giro na tela: os mesmos para o Laço e para os symbols.

use clipbook_ferramentas::{Alca, Moldura};
use eframe::egui::{self, vec2, Align2, Color32, FontId, Pos2, Rect, Shape, Stroke, Vec2};

use crate::icones::{self, Icone};
use crate::tema::*;

type P = [f64; 2];

/// Tudo em pontos da tela.
const ALCANCE: f64 = 28.0;
const ALCANCE_PIVO: f64 = 22.0;
/// Lado mínimo da caixa das alças: num desenho pequeno, elas se afastam.
const CAIXA: f64 = 72.0;
/// Mais perto do pivô que isto, a alça some.
const DO_PIVO: f64 = 24.0;
const GRUDA: f64 = 9.0;
/// Desenho menor que isto na tela: o meio só serve para arrastar.
const PEQUENO: f64 = 110.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum PegaAlca {
    Giro,
    Tamanho(Alca),
    Pivo,
}

fn dist(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// O pivô pode ser pego? Num desenho pequeno, só se estiver fora dele.
fn pivo_livre(m: &Moldura, px: f64) -> bool {
    let grande = (m.lado[0] * m.e[0]).hypot(m.lado[1] * m.e[1]) > PEQUENO * px;
    grande || m.v[0].abs() > m.lado[0] / 2.0 || m.v[1].abs() > m.lado[1] / 2.0
}

pub(super) fn no_pivo(m: &Moldura, q: P, px: f64) -> bool {
    pivo_livre(m, px) && dist(m.pivo(), q) < ALCANCE_PIVO * px
}

/// O que está embaixo do dedo. `px` = pixels do canvas num ponto da tela.
pub(super) fn pegar(m: &Moldura, q: P, px: f64) -> Option<PegaAlca> {
    if no_pivo(m, q, px) {
        return Some(PegaAlca::Pivo);
    }
    let (_, giro) = m.alca_de_giro(CAIXA * px, 30.0 * px, 44.0 * px);
    let alcas = m.alcas(CAIXA * px, DO_PIVO * px).into_iter().map(|(h, p)| (PegaAlca::Tamanho(h), p));
    alcas
        .chain([(PegaAlca::Giro, giro)])
        .map(|(a, p)| (a, dist(p, q)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        // mais perto do meio que da alça: é para arrastar
        .filter(|&(_, d)| d < ALCANCE * px && d < dist(m.c, q))
        .map(|(a, _)| a)
}

/// O dedo foi de `de` até `q`. Devolve como fica e o ponto do desenho que não se mexeu.
pub(super) fn arrastar(pega: PegaAlca, m: &Moldura, de: P, q: P, px: f64) -> (Moldura, P) {
    match pega {
        PegaAlca::Giro => {
            let o = m.pivo();
            let angulo = |p: P| (p[1] - o[1]).atan2(p[0] - o[0]).to_degrees();
            let rot = m.rot + angulo(q) - angulo(de);
            // "ímã" a cada 45°
            let reto = (rot / 45.0).round() * 45.0;
            (m.com_giro(if (rot - reto).abs() < 3.0 { reto } else { rot }), m.v)
        }
        PegaAlca::Tamanho(h) => m.puxar(h, de, q, 14.0 * px),
        PegaAlca::Pivo => {
            let p = m.pivo();
            let n = m.com_pivo([p[0] + q[0] - de[0], p[1] + q[1] - de[1]], GRUDA * px);
            (n, n.v)
        }
    }
}

/// Desenha as alças e o pivô. `pega` = a que está na mão. Devolve onde cada coisa ficou na tela.
pub(super) fn desenhar(p: &egui::Painter, m: &Moldura, px: f64, para_tela: &impl Fn([f32; 2]) -> Pos2, cor: Color32, pega: Option<PegaAlca>) -> LugarDasAlcas {
    let tela = |q: P| para_tela([q[0] as f32, q[1] as f32]);
    let (pe, giro) = m.alca_de_giro(CAIXA * px, 30.0 * px, 44.0 * px);
    let (pe, giro) = (tela(pe), tela(giro));
    p.line_segment([pe, giro], Stroke::new(2.0, cor));
    p.circle(giro, 11.0, Color32::WHITE, Stroke::new(2.5, cor));
    icones::desenhar(p, icones::area(giro, 13.0), Icone::Giro, cor);
    // para que lado é o X do desenho, na tela
    let x = {
        let (s, c) = m.rot.to_radians().sin_cos();
        let d = tela([m.c[0] + c * 100.0 * px, m.c[1] + s * 100.0 * px]) - tela(m.c);
        if d.length() > 0.0 { d.normalized() } else { vec2(1.0, 0.0) }
    };
    let y = vec2(-x.y, x.x);
    let bloco = |c: Pos2, l: Vec2, cor: Color32, borda: Color32| {
        let (a, b) = (x * l.x / 2.0, y * l.y / 2.0);
        p.add(Shape::convex_polygon(vec![c - a - b, c + a - b, c + a + b, c - a + b], cor, Stroke::new(2.0, borda)));
    };
    let alcas: Vec<(Alca, Pos2)> = m.alcas(CAIXA * px, DO_PIVO * px).into_iter().map(|(h, q)| (h, tela(q))).collect();
    for &(h, c) in &alcas {
        let na_mao = pega == Some(PegaAlca::Tamanho(h));
        let (dentro, borda) = if na_mao { (cor, Color32::WHITE) } else { (Color32::WHITE, cor) };
        let l = match h {
            [0, _] => vec2(22.0, 8.0),
            [_, 0] => vec2(8.0, 22.0),
            _ => vec2(13.0, 13.0),
        };
        bloco(c, l, dentro, borda);
    }
    let o = tela(m.pivo());
    if pega == Some(PegaAlca::Pivo) {
        for v in m.nove() {
            let c = tela(m.levar(v));
            p.circle(c, 4.0, cor, Stroke::new(1.5, Color32::WHITE));
        }
    }
    // num desenho pequeno o meio fica livre para arrastar: o pivô aparece mais apagado
    let t = if pivo_livre(m, px) { 1.0 } else { 0.5 };
    p.circle(o, 7.0, Color32::WHITE.gamma_multiply(t), Stroke::new(2.0, Color32::BLACK.gamma_multiply(t)));
    p.circle_filled(o, 2.0, Color32::BLACK.gamma_multiply(t));
    LugarDasAlcas { giro, alcas, pivo: o }
}

pub(super) struct LugarDasAlcas {
    pub giro: Pos2,
    pub alcas: Vec<(Alca, Pos2)>,
    pub pivo: Pos2,
}

/// "L 149%  A 65%" acima do dedo, enquanto a alça de tamanho está na mão.
pub(super) fn medida(p: &egui::Painter, dedo: Pos2, e: P) {
    let texto = format!("L {:.0}%   A {:.0}%", e[0] * 100.0, e[1] * 100.0);
    let g = p.layout_no_wrap(texto, FontId::proportional(14.5), TEXTO);
    let tela = p.clip_rect();
    let tam = g.size() + vec2(20.0, 12.0);
    let c = egui::pos2(dedo.x.clamp(tela.min.x + tam.x / 2.0 + 4.0, (tela.max.x - tam.x / 2.0 - 4.0).max(tela.min.x + tam.x / 2.0 + 4.0)), (dedo.y - 58.0).max(tela.min.y + tam.y / 2.0 + 4.0));
    let r = Rect::from_center_size(c, tam);
    p.rect_filled(r, 9, PAINEL.gamma_multiply(0.94));
    p.galley(Align2::CENTER_CENTER.anchor_size(c, g.size()).min, g, TEXTO);
}
