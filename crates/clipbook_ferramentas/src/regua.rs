//! Régua: uma reta, círculo, elipse ou retângulo que o traço segue.
//!
//! O dedo vira uma posição ao longo da forma, e o traço passa pelos pontos da borda. Por isso ele
//! nunca sai dela, mesmo com a mão tremendo. Conta testada na prévia (`docs/prototipos/v09.js`).

use std::f64::consts::PI;

type P = [f64; 2];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormaRegua {
    Reta,
    Circulo,
    Elipse,
    Retangulo,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Regua {
    pub forma: FormaRegua,
    /// Meio, no canvas.
    pub c: P,
    /// Metade da largura e da altura. No círculo, as duas são o raio.
    pub a: f64,
    pub b: f64,
    /// Giro em graus, sentido horário.
    pub giro: f64,
}

impl Regua {
    pub fn trazer(&self, p: P) -> P {
        let (s, c) = (-self.giro).to_radians().sin_cos();
        let (x, y) = (p[0] - self.c[0], p[1] - self.c[1]);
        [x * c - y * s, x * s + y * c]
    }

    pub fn levar(&self, q: P) -> P {
        let (s, c) = self.giro.to_radians().sin_cos();
        [self.c[0] + q[0] * c - q[1] * s, self.c[1] + q[0] * s + q[1] * c]
    }

    /// Quanto `t` anda numa volta inteira (a reta não dá volta).
    fn volta(&self) -> f64 {
        match self.forma {
            FormaRegua::Reta => 0.0,
            FormaRegua::Retangulo => 8.0,
            _ => 2.0 * PI,
        }
    }

    /// Posição de `p` ao longo da forma: distância na reta, ângulo no círculo e na elipse, 0 a 8 no
    /// retângulo.
    pub fn posicao(&self, p: P) -> f64 {
        let [x, y] = self.trazer(p);
        match self.forma {
            FormaRegua::Reta => x,
            FormaRegua::Retangulo => {
                let (u, v) = (x / self.a, y / self.b);
                let m = u.abs().max(v.abs()).max(1e-12);
                let (s, t) = (u / m, v / m);
                if s >= 1.0 {
                    1.0 + t
                } else if t >= 1.0 {
                    3.0 - s
                } else if s <= -1.0 {
                    5.0 - t
                } else {
                    7.0 + s
                }
            }
            _ => (y / self.b).atan2(x / self.a),
        }
    }

    pub fn ponto(&self, t: f64) -> P {
        let (a, b) = (self.a, self.b);
        self.levar(match self.forma {
            FormaRegua::Reta => [t, 0.0],
            FormaRegua::Retangulo => {
                let t = t.rem_euclid(8.0);
                let [s, v] = if t <= 2.0 {
                    [1.0, t - 1.0]
                } else if t <= 4.0 {
                    [3.0 - t, 1.0]
                } else if t <= 6.0 {
                    [-1.0, 5.0 - t]
                } else {
                    [t - 7.0, -1.0]
                };
                [s * a, v * b]
            }
            _ => [a * t.cos(), b * t.sin()],
        })
    }

    /// Distância de `p` até a linha (na elipse, quase).
    pub fn distancia(&self, p: P) -> f64 {
        let q = self.ponto(self.posicao(p));
        (q[0] - p[0]).hypot(q[1] - p[1])
    }

    /// O dedo foi de `t0` até `p`: a posição nova e os pontos da borda no caminho, pelo lado mais
    /// curto e sem cortar os cantos do retângulo.
    pub fn seguir(&self, t0: f64, p: P) -> (f64, Vec<P>) {
        let (mut t, volta) = (self.posicao(p), self.volta());
        if volta > 0.0 {
            t += volta * ((t0 - t) / volta).round();
        }
        let d = t - t0;
        let comprimento = if volta > 0.0 { d.abs() * self.a.max(self.b) } else { d.abs() };
        let n = (comprimento / 2.0).ceil().clamp(1.0, 8000.0) as usize;
        let mut ts: Vec<f64> = (1..=n).map(|i| t0 + d * i as f64 / n as f64).collect();
        if self.forma == FormaRegua::Retangulo {
            let mut canto = (t0.min(t) / 2.0).ceil() * 2.0;
            while canto <= t0.max(t) {
                ts.push(canto);
                canto += 2.0;
            }
            ts.sort_by(|a, b| if d < 0.0 { b.total_cmp(a) } else { a.total_cmp(b) });
        }
        (t, ts.into_iter().map(|t| self.ponto(t)).collect())
    }

    /// A linha inteira, para mostrar na tela. A reta vai `longe` para cada lado.
    pub fn linha(&self, longe: f64) -> Vec<P> {
        match self.forma {
            FormaRegua::Reta => vec![self.ponto(-longe), self.ponto(longe)],
            FormaRegua::Retangulo => [0.0, 2.0, 4.0, 6.0, 0.0].map(|t| self.ponto(t)).to_vec(),
            _ => (0..=128).map(|k| self.ponto(k as f64 / 64.0 * PI)).collect(),
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use FormaRegua::*;

    fn dado(s: &mut u64, a: f64, b: f64) -> f64 {
        *s ^= *s << 13;
        *s ^= *s >> 7;
        *s ^= *s << 17;
        a + (*s >> 11) as f64 / (1u64 << 53) as f64 * (b - a)
    }

    #[test]
    fn um_ponto_da_borda_volta_para_ele_mesmo() {
        let mut s = 5;
        for forma in [Reta, Circulo, Elipse, Retangulo] {
            for _ in 0..4000 {
                let a = dado(&mut s, 40.0, 400.0);
                let b = if forma == Circulo { a } else { dado(&mut s, 40.0, 400.0) };
                let r = Regua { forma, c: [dado(&mut s, 0.0, 900.0), 300.0], a, b, giro: dado(&mut s, -180.0, 180.0) };
                let t = match forma {
                    Reta => dado(&mut s, -500.0, 500.0),
                    Retangulo => dado(&mut s, 0.0, 8.0),
                    _ => dado(&mut s, -3.0, 3.0),
                };
                let mut u = r.posicao(r.ponto(t));
                if r.volta() > 0.0 {
                    u += r.volta() * ((t - u) / r.volta()).round();
                }
                assert!((u - t).abs() < 1e-6, "{forma:?}");
                assert!(r.distancia(r.ponto(t)) < 1e-6);
            }
        }
    }

    #[test]
    fn no_retangulo_o_traco_nao_sai_da_borda_e_faz_o_canto() {
        let mut s = 9;
        for _ in 0..2000 {
            let r = Regua { forma: Retangulo, c: [0.0; 2], a: dado(&mut s, 60.0, 300.0), b: dado(&mut s, 60.0, 300.0), giro: 0.0 };
            let (mut t, mut pts) = (r.posicao([r.a, 0.0]), Vec::new());
            for p in [[r.a + 9.0, r.b * 0.5], [r.a + 9.0, r.b + 9.0], [r.a * 0.4, r.b + 9.0]] {
                let (n, v) = r.seguir(t, p);
                t = n;
                pts.extend(v);
            }
            assert!(pts.iter().all(|p| ((p[0].abs() / r.a).max(p[1].abs() / r.b) - 1.0).abs() < 1e-9));
            assert!(pts.iter().any(|p| (p[0] - r.a).hypot(p[1] - r.b) < 1e-6));
        }
    }

    #[test]
    fn no_circulo_uma_volta_inteira_fecha() {
        let r = Regua { forma: Circulo, c: [0.0; 2], a: 100.0, b: 100.0, giro: 0.0 };
        let mut t = 0.0;
        for i in 1..=72 {
            let g = (i as f64 * 5.0).to_radians();
            t = r.seguir(t, [130.0 * g.cos(), 130.0 * g.sin()]).0;
        }
        assert!((t - 2.0 * PI).abs() < 1e-9);
    }
}
