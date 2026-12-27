//! Pressão simulada por dedo: a força vem da velocidade, e o fim do traço afina.
//!
//! Telas de toque não medem a força do dedo de um jeito confiável. Aqui a velocidade
//! (distância ÷ tempo, filtrada pelo tempo) vira força, então o resultado é o mesmo em
//! aparelhos que mandam 60 ou 240 pontos por segundo.
//!
//! Como não dá para saber quando o dedo vai soltar, a ponta fina acompanha o dedo o tempo
//! todo: só os últimos [`PONTA_MAX`] dp ainda mudam; o que ficou para trás é definitivo.

use serde::{Deserialize, Serialize};

/// Filtro da velocidade (ms).
const FILTRO: f32 = 40.0;
/// Velocidade em que a força é total (dp por ms).
const VELOCIDADE_CHEIA: f32 = 1.2;
/// Abaixo disto não há ponta: o traço termina arredondado.
const VELOCIDADE_LENTA: f32 = 0.15;
/// Sem mexer por este tempo (ms), o dedo está parado.
const PARADO: f32 = 50.0;
/// Maior ponta possível (dp).
pub const PONTA_MAX: f32 = 200.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoPressao {
    #[default]
    RapidoAfina,
    RapidoEngrossa,
}

/// Ajustes da pressão por dedo (ficam nas configurações do app).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PressaoDedo {
    pub tipo: TipoPressao,
    /// 0 a 90 (%)
    pub intensidade: u8,
    /// 0 a 200
    pub ponta: u8,
}

impl Default for PressaoDedo {
    fn default() -> Self {
        Self { tipo: TipoPressao::RapidoAfina, intensidade: 50, ponta: 100 }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Ponto {
    pub x: f32,
    pub y: f32,
    /// Distância desde o começo do traço (dp).
    pub s: f32,
    /// Largura neste ponto, de 0 a 1 (sem contar a ponta).
    pub l: f32,
}

impl Ponto {
    pub fn meio(a: &Self, b: &Self) -> Self {
        Self { x: (a.x + b.x) / 2.0, y: (a.y + b.y) / 2.0, s: (a.s + b.s) / 2.0, l: (a.l + b.l) / 2.0 }
    }

    /// Curva de Bézier quadrática de `a` a `b`, com `c` como controle.
    pub fn curva(a: &Self, c: &Self, b: &Self, t: f32) -> Self {
        let u = 1.0 - t;
        let q = |a: f32, c: f32, b: f32| u * u * a + 2.0 * u * t * c + t * t * b;
        Self { x: q(a.x, c.x, b.x), y: q(a.y, c.y, b.y), s: q(a.s, c.s, b.s), l: q(a.l, c.l, b.l) }
    }
}

/// Velocidade, largura e ponta de um traço em andamento.
pub(crate) struct Dinamica {
    cfg: PressaoDedo,
    /// dp por pixel do canvas (o zoom não muda o resultado)
    pub dp: f32,
    v: f32,
    t: f32,
    movido: f32,
    pub total: f32,
    pub cauda: f32,
    pub pontos: Vec<Ponto>,
}

impl Dinamica {
    pub fn nova(cfg: PressaoDedo, dp: f32) -> Self {
        Self { cfg, dp: dp.max(1e-4), v: 0.0, t: 0.0, movido: 0.0, total: 0.0, cauda: 0.0, pontos: Vec::new() }
    }

    fn corpo(&self) -> f32 {
        let x = (self.v / VELOCIDADE_CHEIA).clamp(0.0, 1.0);
        let f = x * x * (3.0 - 2.0 * x);
        let forca = if self.cfg.tipo == TipoPressao::RapidoEngrossa { f } else { 1.0 - f };
        1.0 - self.cfg.intensidade.min(90) as f32 / 100.0 * (1.0 - forca)
    }

    /// Todos os pontos que chegaram num quadro do app (canvas), na hora `t` (ms).
    /// `soltou`: o dedo saiu da tela neste quadro (a ponta fica como estava).
    pub fn quadro(&mut self, novos: &[(f32, f32)], t: f32, soltou: bool) {
        let mut novos = novos;
        if self.pontos.is_empty() {
            let Some((&(x, y), resto)) = novos.split_first() else { return };
            self.pontos.push(Ponto { x, y, s: 0.0, l: self.corpo() });
            (self.t, self.movido) = (t, t);
            novos = resto;
        }
        let ultimo = self.pontos[self.pontos.len() - 1];
        let (primeiro, mut u, mut d) = (self.pontos.len(), ultimo, 0.0);
        for &(x, y) in novos {
            let k = (x - u.x).hypot(y - u.y) * self.dp;
            if k < 0.01 {
                continue;
            }
            d += k;
            u = Ponto { x, y, s: self.total + d, l: 0.0 };
            self.pontos.push(u);
        }
        if d > 0.0 {
            let dt = (t - self.movido).clamp(4.0, 100.0);
            self.v += (d / dt - self.v) * (1.0 - (-dt / FILTRO).exp());
            let ate = self.corpo();
            for p in &mut self.pontos[primeiro..] {
                p.l = (ultimo.l + (ate - ultimo.l) * (p.s - self.total) / d).clamp(0.0, 1.0);
            }
            self.total += d;
            self.movido = t;
        } else if !soltou && t - self.movido > PARADO {
            self.v *= (-(t - self.t) / FILTRO).exp();
        }
        self.t = t;
        self.cauda = ((self.v - VELOCIDADE_LENTA).max(0.0) * self.cfg.ponta as f32).min(PONTA_MAX).min(0.6 * self.total);
    }

    /// Largura final (0 a 1), já com a ponta.
    pub fn largura(&self, p: &Ponto) -> f32 {
        let falta = self.total - p.s;
        if self.total <= 0.0 {
            return 1.0; // toque simples: um ponto do tamanho escolhido
        }
        if falta >= self.cauda || self.cauda <= 0.0 {
            return p.l;
        }
        let x = (falta / self.cauda).max(0.0);
        p.l * x * (2.0 - x)
    }

    /// Até que distância do começo a tinta não muda mais.
    pub fn firme_ate(&self) -> f32 {
        self.total - if self.cfg.ponta == 0 { 0.0 } else { PONTA_MAX }
    }

    /// Há uma ponta que ainda pode encher se o dedo ficar parado.
    pub fn viva(&self) -> bool {
        self.cauda > 0.0
    }
}

/// Bolinhas `(x, y, largura 0 a 1)` de um risco rápido de exemplo, com `comprimento` dp.
pub fn risco_exemplo(cfg: PressaoDedo, comprimento: f32) -> Vec<(f32, f32, f32)> {
    let mut d = Dinamica::nova(cfg, 1.0);
    const PASSOS: usize = 26; // 16 ms cada
    for k in 0..=PASSOS {
        let u = k as f32 / PASSOS as f32;
        let x = comprimento * u * u * (1.6 - 0.6 * u);
        d.quadro(&[(x, -(x / comprimento * std::f32::consts::TAU).sin() * 12.0)], k as f32 * 16.0, false);
    }
    let mut r = Vec::new();
    for p in d.pontos.windows(2) {
        let n = (p[1].s - p[0].s).ceil().max(1.0) as usize;
        for k in 0..n {
            let q = Ponto::curva(&p[0], &Ponto::meio(&p[0], &p[1]), &p[1], k as f32 / n as f32);
            r.push((q.x, q.y, d.largura(&q)));
        }
    }
    r
}

#[cfg(test)]
mod testes {
    use super::*;

    const ENG: PressaoDedo = PressaoDedo { tipo: TipoPressao::RapidoEngrossa, intensidade: 50, ponta: 100 };
    const AFI: PressaoDedo = PressaoDedo { tipo: TipoPressao::RapidoAfina, intensidade: 50, ponta: 100 };

    struct Acaso(u64);
    impl Acaso {
        fn n(&mut self) -> f32 {
            self.0 = self.0 * 16807 % 2147483647;
            self.0 as f32 / 2147483647.0
        }
    }

    /// Dedo a `vel(t)` dp/ms por `dur` ms; `hz` pontos e `fps` quadros por segundo.
    fn roda(cfg: PressaoDedo, vel: impl Fn(f32) -> f32, dur: f32, hz: f32, fps: f32, varia: f32, mut cada: impl FnMut(&Dinamica, f32)) -> Dinamica {
        let mut d = Dinamica::nova(cfg, 1.0);
        d.quadro(&[(0.0, 0.0)], 0.0, false);
        let mut r = Acaso(1);
        let (dt, mut x, mut prox, mut fila) = (1000.0 / hz, 0.0, 1000.0 / fps, Vec::new());
        for k in 1..=(dur / dt + 0.001) as usize {
            let t = k as f32 * dt;
            x += vel(t) * dt;
            fila.push((x, 0.0));
            if t >= prox - 0.01 {
                d.quadro(&fila, t + (r.n() - 0.5) * varia, false);
                fila.clear();
                prox += 1000.0 / fps;
                cada(&d, t);
            }
        }
        if !fila.is_empty() {
            d.quadro(&fila, dur, false);
        }
        d
    }

    fn ponta(d: &Dinamica) -> f32 {
        d.largura(d.pontos.last().unwrap())
    }

    #[test]
    fn solto_em_movimento_termina_em_ponta() {
        let d = roda(ENG, |_| 2.0, 300.0, 120.0, 60.0, 0.0, |_, _| ());
        assert!(d.pontos.iter().map(|p| d.largura(p)).fold(0.0, f32::max) > 0.97);
        assert!(ponta(&d) < 0.01 && d.cauda > 100.0, "{}", d.cauda);
        let d = roda(AFI, |_| 2.0, 300.0, 120.0, 60.0, 0.0, |_, _| ());
        assert!((d.pontos.last().unwrap().l - 0.5).abs() < 0.02, "rápido afina até a metade");
        assert!(ponta(&d) < 0.01);
    }

    #[test]
    fn parado_antes_de_soltar_termina_redondo() {
        let d = roda(AFI, |t| if t < 300.0 { 2.0 } else { 0.0 }, 600.0, 120.0, 60.0, 0.0, |_, _| ());
        assert!(d.cauda < 1.0 && ponta(&d) == d.pontos.last().unwrap().l);
        let d = roda(AFI, |_| 0.1, 900.0, 120.0, 60.0, 0.0, |_, _| ());
        assert_eq!(d.cauda, 0.0, "devagar não tem ponta");
        assert!(ponta(&d) > 0.95);
    }

    #[test]
    fn soltar_nao_da_pulo() {
        let mut d = roda(AFI, |_| 2.0, 300.0, 120.0, 60.0, 0.0, |_, _| ());
        let antes: Vec<f32> = d.pontos.iter().map(|p| d.largura(p)).collect();
        // mesmo num aparelho lento, em que o quadro de soltar demora
        let t = d.t + 90.0;
        d.quadro(&[], t, true);
        let depois: Vec<f32> = d.pontos.iter().map(|p| d.largura(p)).collect();
        assert_eq!(antes, depois);
    }

    #[test]
    fn atras_da_ponta_nada_muda() {
        let mut vistas: Vec<Option<f32>> = Vec::new();
        roda(ENG, |t| 1.5 + (t / 60.0).sin() * 1.4, 1500.0, 120.0, 60.0, 0.0, |d, _| {
            vistas.resize(d.pontos.len(), None);
            for (i, p) in d.pontos.iter().enumerate().filter(|(_, p)| p.s <= d.firme_ate()) {
                let w = d.largura(p);
                assert!(vistas[i].is_none_or(|v| v == w), "ponto {i}");
                vistas[i] = Some(w);
            }
        });
    }

    #[test]
    fn mesma_largura_em_qualquer_aparelho() {
        let fim = |hz, fps| roda(AFI, |_| 0.7, 600.0, hz, fps, 0.0, |_, _| ()).pontos.last().unwrap().l;
        let l = [fim(60.0, 60.0), fim(120.0, 60.0), fim(240.0, 60.0), fim(240.0, 120.0), fim(60.0, 30.0)];
        let (min, max) = l.iter().fold((1.0f32, 0.0f32), |(a, b), &x| (a.min(x), b.max(x)));
        assert!(max - min < 0.01, "{l:?}");
        let (mut min, mut max) = (1.0f32, 0.0f32);
        roda(AFI, |_| 0.7, 1500.0, 120.0, 60.0, 6.0, |d, t| {
            if t > 300.0 {
                let l = d.pontos.last().unwrap().l;
                (min, max) = (min.min(l), max.max(l));
            }
        });
        assert!(max - min < 0.1, "quadros irregulares: {min}..{max}");
    }

    #[test]
    fn riscos_ao_acaso_ficam_na_faixa() {
        let mut r = Acaso(7);
        for _ in 0..3000 {
            let tipo = if r.n() < 0.5 { TipoPressao::RapidoAfina } else { TipoPressao::RapidoEngrossa };
            let cfg = PressaoDedo { tipo, intensidade: (r.n() * 90.0) as u8, ponta: (r.n() * 200.0) as u8 };
            let mut d = Dinamica::nova(cfg, 0.2 + r.n() * 3.0);
            let (mut t, mut x, mut y) = (0.0, 0.0, 0.0);
            for _ in 0..40 {
                t += r.n() * 40.0;
                let mut f = Vec::new();
                for _ in 0..(r.n() * 4.0) as usize {
                    x += r.n() * 40.0 - 20.0;
                    y += r.n() * 40.0 - 20.0;
                    f.push((x, y));
                }
                d.quadro(&f, t, false);
            }
            assert!(d.pontos.iter().all(|p| (0.0..=1.0).contains(&d.largura(p))));
        }
    }
}
