//! Os tipos de pincel da 1.1. O pincel de sempre continua no `lib.rs`; aqui ficam o lápis, o
//! airbrush e o texturizado. A borracha usa os mesmos, só que apagando.

use clipbook_nucleo::{Desenho, Retangulo};
use serde::{Deserialize, Serialize};

use super::{
    mascara::Mascara,
    textura::{em, liso, texturas},
    Modo, OpcoesPincel, PressaoDedo, Traco,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoPincel {
    #[default]
    Pincel,
    /// Pega o grão do papel; a pressão escurece.
    Lapis,
    /// Névoa que soma; a pressão solta mais tinta.
    Airbrush,
    /// Pincel seco: cerdas que seguem o traço e vão falhando.
    Texturizado,
}

pub const TIPOS: [TipoPincel; 4] = [TipoPincel::Pincel, TipoPincel::Lapis, TipoPincel::Airbrush, TipoPincel::Texturizado];

/// Quanto cada bolinha do airbrush pinta com o fluxo no máximo.
pub(crate) const POR_BOLINHA: f32 = 0.26;
/// Tinta do airbrush por ms, com fluxo e pressão no máximo.
const POR_MS: f32 = 0.0125;

impl TipoPincel {
    /// Com que ajustes o tipo começa.
    pub fn comeco(self, modo: Modo) -> OpcoesPincel {
        let b = modo == Modo::Apagar;
        let o = OpcoesPincel { tipo: self, pressao_no_tamanho: !b, ..Default::default() };
        let t = |pincel, borracha| if b { borracha } else { pincel };
        match self {
            Self::Pincel => OpcoesPincel { tamanho: t(6.0, 24.0), ..o },
            Self::Lapis => OpcoesPincel { tamanho: t(12.0, 30.0), pressao_dedo: !b, forca_dedo: Some(45), especial: t(0.7, 0.8), ..o },
            Self::Airbrush => OpcoesPincel { tamanho: t(120.0, 160.0), opacidade: t(0.9, 1.0), pressao_dedo: true, forca_dedo: Some(80), especial: 0.45, ..o },
            Self::Texturizado => OpcoesPincel { tamanho: t(60.0, 80.0), forca_dedo: Some(50), especial: t(0.75, 0.7), ..o },
        }
    }

    /// O maior tamanho (px do canvas).
    pub fn maior(self, modo: Modo) -> f32 {
        match self {
            Self::Airbrush => 300.0,
            Self::Texturizado => 200.0,
            _ if modo == Modo::Apagar => 150.0,
            _ => 100.0,
        }
    }

    /// Distância entre as bolinhas.
    pub(crate) fn passo(self, raio: f32) -> f32 {
        let k = match self {
            Self::Airbrush => 0.16,
            Self::Texturizado => 0.09,
            _ => 0.14,
        };
        (raio * k).max(if self == Self::Lapis { 0.5 } else { 1.0 })
    }

    /// A pressão de quem não tem pressão.
    pub fn sem_pressao(self) -> f32 {
        if self == Self::Lapis { 0.62 } else { 1.0 }
    }
}

/// Onde o pincel encosta.
pub(crate) struct Ponta {
    pub x: f32,
    pub y: f32,
    /// Força, de 0 a 1.
    pub p: f32,
    /// Para onde o traço vai (qualquer comprimento).
    pub dir: (f32, f32),
    /// Quanto o traço já andou (px).
    pub s: f32,
}

#[inline]
fn suave(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn em_volta(x: f32, y: f32, r: f32, area: &Retangulo) -> Retangulo {
    Retangulo::novo((x - r - 1.0).floor() as i32, (y - r - 1.0).floor() as i32, (x + r + 1.0).ceil() as i32, (y + r + 1.0).ceil() as i32).cortar(area)
}

/// Lápis e texturizado, na máscara do traço. Devolve a região tocada.
pub(crate) fn carimbar(m: &mut Mascara, area: &Retangulo, o: &OpcoesPincel, q: &Ponta) -> Retangulo {
    let base = o.tamanho.max(1.0) / 2.0;
    if o.tipo == TipoPincel::Texturizado { seco(m, area, o, q, base) } else { lapis(m, area, q, base) }
}

/// A máscara guarda a força do lápis; o grão entra depois, em [`no_papel`].
fn lapis(m: &mut Mascara, area: &Retangulo, q: &Ponta, base: f32) -> Retangulo {
    let r = (base * (0.7 + 0.3 * q.p)).max(0.55);
    let forca = 255.0 * (0.3 + 0.7 * q.p);
    let ret = em_volta(q.x, q.y, r, area);
    m.editar(&ret, |x0, y, linha| {
        let dy = y as f32 + 0.5 - q.y;
        for (x, m) in (x0..).zip(linha) {
            let dx = x as f32 + 0.5 - q.x;
            let d2 = dx * dx + dy * dy;
            let borda = (r + 0.5 - d2.sqrt()).clamp(0.0, 1.0);
            if borda > 0.0 {
                *m = (*m).max((forca * borda * (1.0 - 0.3 * d2 / (r * r)).max(0.0)) as u8);
            }
        }
    });
    ret
}

/// Uma fatia do pincel seco, atravessada no caminho: cada cerda tem a sua tinta.
fn seco(m: &mut Mascara, area: &Retangulo, o: &OpcoesPincel, q: &Ponta, base: f32) -> Retangulo {
    let tam = (q.dir.0).hypot(q.dir.1);
    let (dx, dy) = if tam > 1e-6 { (q.dir.0 / tam, q.dir.1 / tam) } else { (1.0, 0.0) };
    let meia = (base * (0.35 + 0.65 * q.p)).max(0.6);
    let grossa = (meia * 0.2).max(1.5);
    let textura = o.especial.clamp(0.0, 1.0);
    // vai secando no caminho, e seca mais com pouca força
    let falta = textura * (0.42 + 0.42 * suave(3.0, 34.0, q.s / (2.0 * base)) + 0.3 * (1.0 - q.p));
    let t = texturas();
    let ret = em_volta(q.x, q.y, meia + grossa, area);
    m.editar(&ret, |x0, y, linha| {
        // só o pedaço da linha que cruza a fatia (uma elipse fina e inclinada)
        let py = y as f32 + 0.5 - q.y;
        let (im, ig) = (1.0 / (meia * meia), 1.0 / (grossa * grossa));
        let a = dy * dy * im + dx * dx * ig;
        let b = py * dx * dy * (ig - im);
        let delta = b * b - a * (py * py * (dx * dx * im + dy * dy * ig) - 1.0);
        if delta <= 0.0 {
            return;
        }
        let (de, ate) = ((-b - delta.sqrt()) / a + q.x - 0.5, (-b + delta.sqrt()) / a + q.x - 0.5);
        let i0 = (de.ceil() as i32 - x0).max(0) as usize;
        let i1 = ((ate.floor() as i32 - x0 + 1).max(0) as usize).min(linha.len());
        if i0 >= i1 {
            return;
        }
        for (x, m) in (x0 + i0 as i32..).zip(&mut linha[i0..i1]) {
            if *m == 255 {
                continue;
            }
            let px = x as f32 + 0.5 - q.x;
            let (v, u) = ((py * dx - px * dy) / meia, px * dx + py * dy);
            let w = v * base * 0.22 + 128.0;
            let (c, f) = (w.floor(), w.fract());
            let cerda = t.cerdas[c as usize & 255] * (1.0 - f) + t.cerdas[(c as usize + 1) & 255] * f;
            let tinta = 0.6 * cerda + 0.4 * liso(&t.manchas, (q.s + u) * 0.16, w * 2.1);
            let beirada = (v.abs() - 0.7).max(0.0) * textura * 0.9;
            *m = (*m).max((255.0 * suave(-0.07, 0.09, tinta - falta - beirada) * ((1.0 - v.abs()) * meia * 0.7).min(1.0)) as u8);
        }
    });
    ret
}

/// Um sopro do airbrush: soma no que falta para encher.
pub(crate) fn soprar(m: &mut Mascara<u16>, area: &Retangulo, x: f32, y: f32, r: f32, quanto: f32) -> Retangulo {
    if quanto <= 0.0 {
        return Retangulo::default();
    }
    let r = r.max(1.0);
    let ret = em_volta(x, y, r, area);
    m.editar(&ret, |x0, py, linha| {
        let dy = py as f32 + 0.5 - y;
        for (px, m) in (x0..).zip(linha) {
            let dx = px as f32 + 0.5 - x;
            let u = 1.0 - (dx * dx + dy * dy) / (r * r);
            if u > 0.0 {
                *m = (*m as f32 + (65535.0 - *m as f32) * (u * u * u * quanto).min(1.0) + 0.5) as u16;
            }
        }
    });
    ret
}

/// Da força guardada na máscara ao que aparece, com o grão preso no papel.
#[inline]
pub(crate) fn no_papel(o: &OpcoesPincel, m: u8, x: i32, y: i32) -> u8 {
    if o.tipo != TipoPincel::Lapis || m == 0 {
        return m;
    }
    let grao = o.especial.clamp(0.0, 1.0);
    let (m, g) = (m as f32 / 255.0, em(&texturas().papel, x, y) * grao);
    (255.0 * suave(g - 0.12, g + 0.2, m) * (1.0 - grao * 0.6 * (1.0 - m))) as u8
}

/// A névoa em 0–255. O arredondamento muda de pixel em pixel: sem isso, o degradê tem degraus.
#[inline]
pub(crate) fn nevoa(m: u16, x: i32, y: i32) -> u8 {
    if m == 0 {
        return 0;
    }
    (m as f32 / 257.0 + em(&texturas().papel, x * 3, y * 5)).min(255.0) as u8
}

/// Airbrush com pressão por dedo: a tinta sai por tempo. Devagar pinta mais, e parado vai enchendo.
pub(crate) struct Spray {
    /// Quanto da tinta sai por tempo, 0 a 1; o resto, por distância.
    forca: f32,
    t: f32,
    /// O ponto de agora e o de antes.
    aqui: Option<(f32, f32)>,
    antes: Option<(f32, f32)>,
}

impl Spray {
    pub fn novo(intensidade: u8) -> Self {
        Self { forca: intensidade.min(90) as f32 / 90.0, t: 0.0, aqui: None, antes: None }
    }
}

impl Traco {
    pub(crate) fn borrifar(&mut self, pontos: &[(f32, f32)], t: f32, soltou: bool) {
        let Some(mut s) = self.spray.take() else { return };
        let novos: Vec<_> = pontos.iter().map(|&(x, y)| self.suavizar(x, y)).collect();
        let mut caminho: Vec<(f32, f32)> = Vec::with_capacity(novos.len());
        for p in novos {
            if caminho.last().or(s.aqui.as_ref()).is_none_or(|u| (p.0 - u.0).hypot(p.1 - u.1) > 0.01) {
                caminho.push(p);
            }
        }
        let r = self.opcoes.tamanho.max(1.0) / 2.0;
        let fluxo = self.opcoes.especial.clamp(0.0, 1.0);
        // num engasgo do aparelho, não despeja tudo de uma vez
        let ms = if s.aqui.is_none() { 12.0 } else if soltou && caminho.is_empty() { 0.0 } else { (t - s.t).clamp(0.0, 60.0) };
        s.t = t;
        if s.aqui.is_none() {
            let Some(&p) = caminho.first() else {
                self.spray = Some(s);
                return;
            };
            s.aqui = Some(p);
            if caminho.len() == 1 {
                self.sopro(p, r, fluxo * (POR_BOLINHA * (1.0 - s.forca) + POR_MS * s.forca * ms));
            }
            caminho.remove(0);
        } else if caminho.is_empty() {
            self.sopro(s.aqui.unwrap(), r, 1.0 - (-fluxo * s.forca * POR_MS * ms).exp());
        }
        let passo = TipoPincel::Airbrush.passo(r);
        let mut inicio = s.aqui.unwrap();
        let total: f32 = caminho.iter().map(|p| { let d = (p.0 - inicio.0).hypot(p.1 - inicio.1); inicio = *p; d }).sum();
        for b in caminho {
            let a = s.aqui.unwrap();
            let d = (b.0 - a.0).hypot(b.1 - a.1);
            // continua a curva de antes: num risco rápido os pontos vêm longe uns dos outros
            let v = s.antes.map_or((0.0, 0.0), |q| (a.0 - q.0, a.1 - q.1));
            let l = v.0.hypot(v.1);
            let segue = l > 0.01 && v.0 * (b.0 - a.0) + v.1 * (b.1 - a.1) > 0.3 * l * d;
            let c = if segue { (a.0 + v.0 / l * d * 0.5, a.1 + v.1 / l * d * 0.5) } else { ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0) };
            let n = (d / passo).ceil().max(1.0);
            let por_tempo = 1.0 - (-fluxo * s.forca * POR_MS * ms * d / total / n).exp();
            let por_espaco = (fluxo * POR_BOLINHA * (1.0 - s.forca) * d / passo / n).min(1.0);
            let quanto = 1.0 - (1.0 - por_tempo) * (1.0 - por_espaco);
            for k in 1..=n as usize {
                let (t, u) = (k as f32 / n, 1.0 - k as f32 / n);
                let q = |a: f32, c: f32, b: f32| u * u * a + 2.0 * u * t * c + t * t * b;
                self.sopro((q(a.0, c.0, b.0), q(a.1, c.1, b.1)), r, quanto);
            }
            (s.antes, s.aqui) = (Some(c), Some(b));
        }
        self.spray = Some(s);
    }

    fn sopro(&mut self, p: (f32, f32), r: f32, quanto: f32) {
        let q = soprar(&mut self.nevoa, &self.area, p.0, p.1, r, quanto);
        self.ret = self.ret.uniao(&q);
        self.sujo = self.sujo.uniao(&q);
    }
}

/// Um risco de exemplo feito pelo próprio motor (RGBA, `w`×`h`), para mostrar o pincel nos botões.
/// A borracha apaga um fundo da cor de `fundo`.
pub fn amostra(o: &OpcoesPincel, modo: Modo, cfg: PressaoDedo, w: u32, h: u32, fundo: [u8; 4]) -> Vec<u8> {
    let (fw, fh) = (w as f32, h as f32);
    let maior = fh * if o.tipo == TipoPincel::Airbrush { 0.75 } else { 0.5 };
    let o = OpcoesPincel { tamanho: o.tamanho.min(maior), estabilizador: 0, ..*o };
    let area = Retangulo::novo(0, 0, w as i32, h as i32);
    let mut d = Desenho::vazio(w, h);
    if modo == Modo::Apagar {
        d.editar(&area, |_, _, px| px.chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&fundo)));
    }
    let dp = 3.0; // como se fosse um risco grande na tela
    let mut t = Traco::novo(area, modo, o);
    if o.pressao_dedo {
        t = t.com_dedo(cfg, dp * 100.0 / fh.max(1.0));
    }
    let margem = o.tamanho / 2.0 + fh * 0.08;
    for k in 0..=36 {
        let u = k as f32 / 36.0;
        // começa e termina ligeiro, devagar no meio
        let v = u + 0.13 * (u * std::f32::consts::TAU).sin();
        let p = (margem + (fw - 2.0 * margem) * v, fh * (0.5 - 0.17 * (v * std::f32::consts::TAU).sin()));
        if t.usa_dedo() {
            t.quadro_dedo(&[p], k as f32 * 16.0, k == 36);
        } else {
            t.ponto(p.0, p.1, o.tipo.sem_pressao());
        }
    }
    t.finalizar(&mut d);
    d.px()
}

#[cfg(test)]
mod testes {
    use super::*;

    const W: u32 = 900;
    const H: u32 = 400;

    fn novo(tipo: TipoPincel, dedo: bool) -> OpcoesPincel {
        OpcoesPincel { pressao_dedo: dedo, estabilizador: 0, ..tipo.comeco(Modo::Pintar) }
    }

    /// Um risco de 100 a 800, com `vel` px por ms, em quadros de `dt` ms.
    fn risco(o: OpcoesPincel, modo: Modo, vel: f32, dt: f32) -> Traco {
        let mut t = Traco::novo(Retangulo::novo(0, 0, W as i32, H as i32), modo, o);
        if o.pressao_dedo {
            t = t.com_dedo(PressaoDedo::default(), 0.4);
        }
        let n = (700.0 / vel / dt).ceil();
        for k in 0..=n as usize {
            let p = (100.0 + 700.0 * k as f32 / n, 200.0);
            if t.usa_dedo() { t.quadro_dedo(&[p], k as f32 * dt, false) } else { t.ponto(p.0, p.1, o.tipo.sem_pressao()) }
        }
        t
    }

    fn tinta(t: Traco) -> f64 {
        let mut d = Desenho::vazio(W, H);
        t.finalizar(&mut d);
        d.px().chunks_exact(4).map(|p| p[3] as f64).sum()
    }

    #[test]
    fn com_pressao_devagar_pinta_mais() {
        for tipo in TIPOS {
            let o = novo(tipo, true);
            let (r, l) = (tinta(risco(o, Modo::Pintar, 5.0, 16.0)), tinta(risco(o, Modo::Pintar, 0.4, 16.0)));
            assert!(l > r * 1.1 && r > 0.0, "{tipo:?}: rápido {r}, devagar {l}");
        }
    }

    #[test]
    fn airbrush_parado_enche_e_nao_passa_da_opacidade() {
        let o = OpcoesPincel { opacidade: 0.5, ..novo(TipoPincel::Airbrush, true) };
        let alfa = |quadros: usize| {
            let mut t = Traco::novo(Retangulo::novo(0, 0, W as i32, H as i32), Modo::Pintar, o).com_dedo(PressaoDedo::default(), 0.4);
            for k in 0..quadros {
                t.quadro_dedo(if k == 0 { &[(300.0, 200.0)] } else { &[] }, k as f32 * 16.0, false);
            }
            assert!(t.ponta_viva(), "a tela continua desenhando");
            let mut d = Desenho::vazio(W, H);
            t.finalizar(&mut d);
            d.pixel(300, 200)[3]
        };
        let (a, b, c) = (alfa(2), alfa(20), alfa(2000));
        assert!(a > 0 && b > a * 3 && c > b, "{a} {b} {c}");
        assert!((126..=128).contains(&c), "{c}");
    }

    #[test]
    fn airbrush_igual_em_qualquer_aparelho() {
        let o = novo(TipoPincel::Airbrush, true);
        let v: Vec<f64> = [8.0, 16.0, 33.0].map(|dt| tinta(risco(o, Modo::Pintar, 1.0, dt))).to_vec();
        assert!(v.iter().all(|x| (x / v[1] - 1.0).abs() < 0.05), "60, 120 ou 30 quadros por segundo: {v:?}");
        // sem pressão, a velocidade não muda nada
        let o = novo(TipoPincel::Airbrush, false);
        let (r, l) = (tinta(risco(o, Modo::Pintar, 5.0, 16.0)), tinta(risco(o, Modo::Pintar, 0.4, 16.0)));
        assert!((r / l - 1.0).abs() < 0.03, "{r} {l}");
    }

    #[test]
    fn o_grao_fica_preso_no_papel() {
        // dois riscos iguais dão o mesmo desenho; se mudasse, a animação tremeria sozinha
        for tipo in TIPOS {
            let um = |_| { let mut d = Desenho::vazio(W, H); risco(novo(tipo, false), Modo::Pintar, 1.0, 16.0).finalizar(&mut d); d.px() };
            assert_eq!(um(0), um(1), "{tipo:?}");
        }
        // sem grão, o lápis é liso no meio
        let mut d = Desenho::vazio(W, H);
        risco(OpcoesPincel { especial: 0.0, ..novo(TipoPincel::Lapis, false) }, Modo::Pintar, 1.0, 16.0).finalizar(&mut d);
        assert!((150..750).all(|x| d.pixel(x, 200)[3] > 250));
        // com grão, tem furinhos
        let mut d = Desenho::vazio(W, H);
        risco(OpcoesPincel { especial: 0.9, ..novo(TipoPincel::Lapis, false) }, Modo::Pintar, 1.0, 16.0).finalizar(&mut d);
        assert!((150..750).filter(|&x| d.pixel(x, 200)[3] < 60).count() > 30);
    }

    #[test]
    fn a_borracha_apaga_com_os_quatro() {
        for tipo in TIPOS {
            for dedo in [false, true] {
                let mut d = Desenho::vazio(W, H);
                d.editar(&Retangulo::novo(0, 0, W as i32, H as i32), |_, _, px| px.fill(255));
                let o = OpcoesPincel { pressao_dedo: dedo, ..tipo.comeco(Modo::Apagar) };
                risco(o, Modo::Apagar, 1.0, 16.0).finalizar(&mut d);
                let resta: f64 = d.px().chunks_exact(4).map(|p| p[3] as f64 / 255.0).sum();
                assert!(resta < (W * H) as f64 - 2000.0, "{tipo:?} {dedo}: {resta}");
                assert_eq!(d.pixel(300, 5)[3], 255, "longe do risco nada muda");
            }
        }
    }

    #[test]
    fn o_que_aparece_e_o_que_fica() {
        for tipo in TIPOS {
            let mut t = risco(novo(tipo, true), Modo::Pintar, 1.5, 16.0);
            t.quadro_dedo(&[], 1e6, true);
            t.terminar();
            let visto: Vec<u8> = (120..280).flat_map(|y| (0..W as i32).map(move |x| (x, y))).map(|(x, y)| t.aplicado([0; 4], x, y)[3]).collect();
            let r = t.alcance();
            let mut d = Desenho::vazio(W, H);
            t.finalizar(&mut d);
            let ficou: Vec<u8> = (120..280).flat_map(|y| (0..W as i32).map(move |x| (x, y))).map(|(x, y)| d.pixel(x, y)[3]).collect();
            assert_eq!(visto, ficou, "{tipo:?}");
            assert!(d.caixa().is_some_and(|c| r.cobre(&c)));
        }
    }

    #[test]
    fn um_toque_deixa_marca() {
        for tipo in TIPOS {
            for dedo in [false, true] {
                let mut t = Traco::novo(Retangulo::novo(0, 0, W as i32, H as i32), Modo::Pintar, novo(tipo, dedo));
                if dedo {
                    t = t.com_dedo(PressaoDedo::default(), 0.4);
                    t.quadro_dedo(&[(300.0, 200.0)], 0.0, false);
                } else {
                    t.ponto(300.0, 200.0, 1.0);
                }
                assert!(t.terminar() && tinta(t) > 200.0, "{tipo:?} {dedo}");
            }
        }
    }

    #[test]
    fn ajustes_antigos_continuam_valendo() {
        // o arquivo da 1.0.1 não tem os campos novos
        let o: OpcoesPincel = serde_json::from_str(r#"{"tamanho":17.0,"dureza":0.4,"pressao_dedo":true}"#).unwrap();
        assert_eq!((o.tipo, o.tamanho, o.dureza, o.forca_dedo), (TipoPincel::Pincel, 17.0, 0.4, None));
    }

    /// Um quadrado fechado com cada pincel: o balde enche dentro e não vaza.
    #[test]
    fn balde_nao_vaza_do_risco_de_nenhum_tipo() {
        for tipo in [TipoPincel::Pincel, TipoPincel::Lapis, TipoPincel::Airbrush, TipoPincel::Texturizado] {
            let o = OpcoesPincel { tamanho: 24.0, cor: [0, 0, 0, 255], ..tipo.comeco(Modo::Pintar) };
            let mut d = Desenho::vazio(400, 400);
            let mut t = Traco::novo(Retangulo::novo(0, 0, 400, 400), Modo::Pintar, o);
            for (a, b) in [((80, 80), (320, 80)), ((320, 80), (320, 320)), ((320, 320), (80, 320)), ((80, 320), (80, 80))] {
                for k in 0..=24 {
                    let e = |a: i32, b: i32| a as f32 + (b - a) as f32 * k as f32 / 24.0;
                    t.ponto(e(a.0, b.0), e(a.1, b.1), o.tipo.sem_pressao());
                }
            }
            t.finalizar(&mut d);
            let r = d.clone();
            // o Texturizado falha de propósito: pede "Fechar lacunas" um pouco maior que o normal
            let lacuna = if tipo == TipoPincel::Texturizado { 4 } else { 2 };
            crate::balde::preencher(&mut d, &r, &Retangulo::novo(0, 0, 400, 400), 200, 200, &crate::OpcoesBalde { cor: [255, 0, 0, 255], fechar_lacunas: lacuna, ..Default::default() });
            assert_eq!(d.pixel(200, 200), [255, 0, 0, 255], "{tipo:?} não encheu");
            assert_eq!(d.pixel(10, 10)[3], 0, "{tipo:?} vazou");
        }
    }

    /// Folha de riscos para olhar: `cargo test -p clipbook_ferramentas --release folha -- --ignored`.
    #[test]
    #[ignore = "gera uma imagem e mede o tempo"]
    fn folha() {
        let (w, h) = (1080u32, 200u32);
        let mut v = Vec::new();
        for (tipo, dedo, tam) in [(0, true, 24.0), (1, true, 14.0), (1, false, 14.0), (1, true, 60.0), (2, true, 120.0), (2, false, 120.0), (3, false, 60.0), (3, true, 90.0)] {
            let o = OpcoesPincel { pressao_dedo: dedo, tamanho: tam, ..TIPOS[tipo].comeco(Modo::Pintar) };
            v.extend(amostra(&o, Modo::Pintar, PressaoDedo::default(), w, h, [0; 4]));
        }
        let rgb: Vec<u8> = v.chunks_exact(4).flat_map(|p| [0, 1, 2].map(|k| (250.0 + (p[k] as f32 - 250.0) * p[3] as f32 / 255.0) as u8)).collect();
        let mut f = format!("P6 {w} {} 255\n", h * 8).into_bytes();
        f.extend(rgb);
        std::fs::write("../../target/pinceis.ppm", f).unwrap();
        for tipo in TIPOS {
            let o = OpcoesPincel { tamanho: tipo.maior(Modo::Pintar), ..novo(tipo, true) };
            let a = std::time::Instant::now();
            let t = risco(o, Modo::Pintar, 2.0, 16.0);
            let quadros = 700.0 / 2.0 / 16.0;
            let b = a.elapsed().as_secs_f32() * 1000.0;
            println!("{tipo:?} no maior tamanho: {:.2} ms por quadro; soltar: {:.1} ms", b / quadros, { let a = std::time::Instant::now(); tinta(t); a.elapsed().as_secs_f32() * 1000.0 });
        }
    }
}
