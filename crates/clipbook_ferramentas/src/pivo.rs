//! Pivô e alças de uma seleção (do Laço ou de um symbol): girar e esticar em volta de um ponto.
//!
//! O pivô é guardado **dentro do desenho**, a partir do centro e sem giro nem tamanho. Assim ele
//! anda junto com tudo. A conta foi testada antes na prévia (`docs/prototipos/pivo.js`).

pub type P = [f64; 2];

/// Menor e maior tamanho, em vezes o original.
pub const MENOR: f64 = 0.02;
pub const MAIOR: f64 = 40.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moldura {
    /// Centro do desenho no canvas.
    pub c: P,
    /// Graus, sentido horário na tela.
    pub rot: f64,
    /// Tamanho em X e em Y, sempre positivo.
    pub e: P,
    /// Espelhado em X e em Y.
    pub espelho: [bool; 2],
    /// Largura e altura do desenho original.
    pub lado: P,
    /// Pivô, a partir do centro do desenho.
    pub v: P,
}

/// As 8 alças de tamanho: um canto muda X e Y juntos, um lado muda só um deles.
pub type Alca = [i8; 2];
pub const ALCAS: [Alca; 8] = [[-1, -1], [0, -1], [1, -1], [1, 0], [1, 1], [0, 1], [-1, 1], [-1, 0]];

fn virar(v: P, graus: f64) -> P {
    let (s, c) = graus.to_radians().sin_cos();
    [v[0] * c - v[1] * s, v[0] * s + v[1] * c]
}

fn dist(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

impl Moldura {
    fn sinal(&self, k: usize) -> f64 {
        if self.espelho[k] { -1.0 } else { 1.0 }
    }

    fn braco(&self, q: P) -> P {
        virar([q[0] * self.e[0] * self.sinal(0), q[1] * self.e[1] * self.sinal(1)], self.rot)
    }

    /// Do desenho (a partir do centro) para o canvas.
    pub fn levar(&self, q: P) -> P {
        let d = self.braco(q);
        [self.c[0] + d[0], self.c[1] + d[1]]
    }

    pub fn trazer(&self, p: P) -> P {
        let d = virar([p[0] - self.c[0], p[1] - self.c[1]], -self.rot);
        [d[0] / self.e[0] * self.sinal(0), d[1] / self.e[1] * self.sinal(1)]
    }

    /// O pivô no canvas.
    pub fn pivo(&self) -> P {
        self.levar(self.v)
    }

    /// A mesma, com outro giro ou tamanho, e o ponto `f` do desenho de volta onde estava.
    fn preso_em(&self, f: P, nova: Moldura) -> Moldura {
        let (p, d) = (self.levar(f), nova.braco(f));
        Moldura { c: [p[0] - d[0], p[1] - d[1]], ..nova }
    }

    /// Gira em volta do pivô.
    pub fn com_giro(&self, rot: f64) -> Moldura {
        self.preso_em(self.v, Moldura { rot, ..*self })
    }

    /// Muda o tamanho com o ponto `f` do desenho parado.
    pub fn com_tamanho_em(&self, f: P, e: P) -> Moldura {
        self.preso_em(f, Moldura { e, ..*self })
    }

    /// Muda o tamanho em volta do pivô.
    pub fn com_tamanho(&self, e: P) -> Moldura {
        self.preso_em(self.v, Moldura { e, ..*self })
    }

    /// Os 9 pontos em que o pivô gruda.
    pub fn nove(&self) -> [P; 9] {
        std::array::from_fn(|k| {
            let l = |n: usize| [0.0, -0.5, 0.5][n];
            [l(k % 3) * self.lado[0], l(k / 3) * self.lado[1]]
        })
    }

    /// O pivô vai para o ponto `p` do canvas; a menos de `alcance` de um dos 9 pontos, gruda.
    pub fn com_pivo(&self, p: P, alcance: f64) -> Moldura {
        let perto = self.nove().into_iter().map(|v| (dist(self.levar(v), p), v)).filter(|x| x.0 < alcance).min_by(|a, b| a.0.total_cmp(&b.0));
        Moldura { v: perto.map_or_else(|| self.trazer(p), |x| x.1), ..*self }
    }

    pub fn pivo_no_centro(&self) -> bool {
        self.v[0].abs() < self.lado[0] * 0.01 + 1e-9 && self.v[1].abs() < self.lado[1] * 0.01 + 1e-9
    }

    /// Quanto as alças se afastam do desenho para a caixa ter pelo menos `min` de cada lado.
    fn folga(&self, min: f64) -> P {
        [0, 1].map(|k| ((min - self.lado[k] * self.e[k]) / 2.0).max(0.0))
    }

    pub fn lugar(&self, h: Alca, min: f64) -> P {
        let f = self.folga(min);
        let d = virar([0, 1].map(|k| h[k] as f64 * (self.lado[k] * self.e[k] / 2.0 + f[k])), self.rot);
        [self.c[0] + d[0], self.c[1] + d[1]]
    }

    /// As alças que aparecem: a que ficaria embaixo do pivô some.
    pub fn alcas(&self, min: f64, perto: f64) -> Vec<(Alca, P)> {
        let p = self.pivo();
        ALCAS.into_iter().map(|h| (h, self.lugar(h, min))).filter(|(_, q)| dist(*q, p) >= perto).collect()
    }

    /// Alça de giro, `fora` além da borda: em cima, ou embaixo se o pivô estiver perto dela.
    /// Devolve também o meio da borda de onde ela sai.
    pub fn alca_de_giro(&self, min: f64, fora: f64, perto: f64) -> (P, P) {
        let h = |k: f64| {
            let y = k * (self.lado[1] * self.e[1] / 2.0 + self.folga(min)[1]);
            [y, y + k * fora].map(|y| {
                let d = virar([0.0, y], self.rot);
                [self.c[0] + d[0], self.c[1] + d[1]]
            })
        };
        let [pe, q] = h(-1.0);
        if dist(q, self.pivo()) >= perto {
            return (pe, q);
        }
        let [pe, q] = h(1.0);
        (pe, q)
    }

    /// Puxa a alça `h`. `self` = como estava ao tocar; `de` e `para` = o dedo no começo e agora;
    /// `min` = menor distância útil do ponto parado até a borda. Devolve também o ponto do desenho
    /// que ficou parado: o pivô, ou o lado oposto se o pivô estiver no lado puxado.
    pub fn puxar(&self, h: Alca, de: P, para: P, min: f64) -> (Moldura, P) {
        let t = virar([para[0] - de[0], para[1] - de[1]], -self.rot);
        let h = h.map(|x| x as f64);
        let borda = |k: usize| h[k] * self.sinal(k) * self.lado[k] / 2.0;
        let f: P = [0, 1].map(|k| {
            if h[k] == 0.0 {
                return self.v[k];
            }
            let longe = (borda(k) - self.v[k]) * h[k] * self.sinal(k) * self.e[k];
            if longe < min { -borda(k) } else { self.v[k] }
        });
        // do ponto parado até a borda puxada, no tamanho de agora
        let d = [0, 1].map(|k| (borda(k) - f[k]) * self.sinal(k) * self.e[k]);
        let mut e = self.e;
        if h[0] != 0.0 && h[1] != 0.0 {
            let q = (d[0] * d[0] + d[1] * d[1]).max(1e-9);
            let k = 1.0 + (t[0] * d[0] + t[1] * d[1]) / q;
            let (a, z) = (MENOR / self.e[0].min(self.e[1]), MAIOR / self.e[0].max(self.e[1]));
            let k = k.max(a).min(z.max(a));
            e = [self.e[0] * k, self.e[1] * k];
        } else {
            for k in 0..2 {
                if h[k] != 0.0 {
                    let d = d[k] * h[k];
                    e[k] = (self.e[k] * (d + t[k] * h[k]) / d.max(1e-9)).clamp(MENOR, MAIOR);
                }
            }
        }
        (self.preso_em(f, Moldura { e, ..*self }), f)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Números ao acaso, sempre os mesmos.
    struct Dado(u64);
    impl Dado {
        fn n(&mut self, a: f64, b: f64) -> f64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            a + (self.0 >> 11) as f64 / (1u64 << 53) as f64 * (b - a)
        }
        fn moldura(&mut self) -> Moldura {
            let lado = [self.n(20.0, 800.0), self.n(20.0, 800.0)];
            Moldura {
                c: [self.n(0.0, 1900.0), self.n(0.0, 1000.0)],
                rot: self.n(-720.0, 720.0),
                e: [self.n(0.05, 6.0), self.n(0.05, 6.0)],
                espelho: [self.n(0.0, 1.0) < 0.3, self.n(0.0, 1.0) < 0.3],
                lado,
                v: [self.n(-lado[0], lado[0]), self.n(-lado[1], lado[1])],
            }
        }
        /// De tamanho comum, com o pivô dentro do desenho.
        fn comum(&mut self) -> Moldura {
            let s = self.moldura();
            Moldura { e: [self.n(0.5, 3.0), self.n(0.5, 3.0)], v: [self.n(-0.3, 0.3) * s.lado[0], self.n(-0.3, 0.3) * s.lado[1]], ..s }
        }
        fn alca(&mut self, resto: usize) -> Alca {
            ALCAS[self.n(0.0, 3.999) as usize * 2 + resto]
        }
    }
    const CANTO: usize = 0;
    const LADO: usize = 1;

    fn cantos(s: &Moldura) -> [P; 4] {
        [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]].map(|q| s.levar([q[0] * s.lado[0], q[1] * s.lado[1]]))
    }
    fn borda(s: &Moldura, h: Alca) -> P {
        s.levar([0, 1].map(|k| h[k] as f64 * s.sinal(k) * s.lado[k] / 2.0))
    }
    fn mover(s: &Moldura, h: Alca, d: P) -> Moldura {
        let (a, d) = (s.lugar(h, 0.0), virar(d, s.rot));
        s.puxar(h, a, [a[0] + d[0], a[1] + d[1]], 1.0).0
    }
    fn perto(a: P, b: P) {
        assert!(dist(a, b) < 1e-6, "{a:?} e {b:?}");
    }

    #[test]
    fn mover_o_pivo_nao_mexe_no_desenho_e_girar_nao_mexe_no_pivo() {
        let mut r = Dado(7);
        for _ in 0..5000 {
            let s = r.moldura();
            let n = s.com_pivo([r.n(-500.0, 2400.0), r.n(-500.0, 1500.0)], 0.0);
            assert_eq!(cantos(&s), cantos(&n));
            let g = r.n(-400.0, 400.0);
            let n = s.com_giro(s.rot + g);
            perto(s.pivo(), n.pivo());
            let (p, a) = (s.pivo(), cantos(&s)[0]);
            let d = virar([a[0] - p[0], a[1] - p[1]], g);
            perto(cantos(&n)[0], [p[0] + d[0], p[1] + d[1]]);
            let n = s.com_tamanho([s.e[0] * 2.0, s.e[1] * 2.0]);
            perto(s.pivo(), n.pivo());
            assert!((dist(cantos(&n)[2], p) - 2.0 * dist(cantos(&s)[2], p)).abs() < 1e-6);
            // no centro, é o de sempre: o centro não sai do lugar
            let n = Moldura { v: [0.0; 2], ..s }.com_giro(g).com_tamanho([0.7, 3.0]);
            perto(n.c, s.c);
            // espelhado no lugar, o pivô acompanha
            let n = Moldura { espelho: [!s.espelho[0], s.espelho[1]], ..s };
            perto(n.trazer(n.pivo()), s.v);
        }
        let s = r.moldura();
        let volta = (0..360).fold(s, |s, _| s.com_giro(s.rot + 1.0));
        perto(cantos(&s)[0], cantos(&volta)[0]);
    }

    #[test]
    fn o_pivo_gruda_nos_nove_pontos() {
        let s = Moldura { c: [500.0; 2], rot: 33.0, e: [1.4; 2], espelho: [false; 2], lado: [200.0, 120.0], v: [0.0; 2] };
        for x in [-1.0, 0.0, 1.0] {
            for y in [-1.0, 0.0, 1.0] {
                let p = s.levar([x * 100.0 + 3.0, y * 60.0 - 2.0]);
                assert_eq!(s.com_pivo(p, 9.0).v, [x * 100.0, y * 60.0]);
            }
        }
        let livre = s.com_pivo(s.levar([50.0, 30.0]), 9.0).v;
        perto(livre, [50.0, 30.0]);
        assert!(s.pivo_no_centro() && !Moldura { v: livre, ..s }.pivo_no_centro());
    }

    #[test]
    fn um_lado_muda_so_um_eixo_e_o_canto_mantem_a_proporcao() {
        let mut r = Dado(11);
        for _ in 0..5000 {
            let (s, h) = (r.moldura(), r.alca(LADO));
            let n = mover(&s, h, [r.n(-300.0, 300.0), r.n(-300.0, 300.0)]);
            let outro = (h[0] != 0) as usize;
            assert_eq!((n.e[outro], n.rot), (s.e[outro], s.rot));
            let (s, h) = (r.moldura(), r.alca(CANTO));
            let n = mover(&s, h, [r.n(-300.0, 300.0), r.n(-300.0, 300.0)]);
            assert!((n.e[0] / s.e[0] / (n.e[1] / s.e[1]) - 1.0).abs() < 1e-9);
        }
    }

    #[test]
    fn ao_esticar_o_pivo_fica_e_a_borda_segue_o_dedo() {
        let mut r = Dado(13);
        for _ in 0..5000 {
            let s = r.comum();
            let h = ALCAS[r.n(0.0, 7.999) as usize];
            perto(s.pivo(), mover(&s, h, [r.n(-20.0, 200.0), r.n(-20.0, 200.0)]).pivo());
            let h = r.alca(LADO);
            let d = [h[0] as f64 * r.n(0.0, 200.0), h[1] as f64 * r.n(0.0, 200.0)];
            let n = mover(&s, h, d);
            let (a, b) = (borda(&s, h), borda(&n, h));
            let t = virar([b[0] - a[0], b[1] - a[1]], -s.rot);
            let k = (h[0] == 0) as usize;
            assert!((t[k] - d[k]).abs() < 1e-6);
            // voltar o dedo ao começo volta o desenho
            perto(mover(&s, h, [0.0; 2]).c, s.c);
        }
    }

    #[test]
    fn com_o_pivo_no_lado_puxado_fica_parado_o_lado_oposto() {
        let mut r = Dado(17);
        for _ in 0..5000 {
            let mut s = r.comum();
            let h = r.alca(LADO);
            let k = (h[0] == 0) as usize;
            s.v[k] = h[k] as f64 * s.sinal(k) * s.lado[k] / 2.0;
            let n = mover(&s, h, [h[0] as f64 * 50.0, h[1] as f64 * 50.0]);
            let oposto = [-h[0], -h[1]];
            let (a, b) = (borda(&s, oposto), borda(&n, oposto));
            assert!(virar([b[0] - a[0], b[1] - a[1]], -s.rot)[k].abs() < 1e-6 && n.e[k] > s.e[k]);
        }
        let s = Moldura { c: [300.0; 2], rot: 0.0, e: [1.0; 2], espelho: [false; 2], lado: [100.0; 2], v: [-50.0, 0.0] };
        let n = mover(&s, [1, 0], [100.0, 0.0]);
        assert_eq!(n.e, [2.0, 1.0]);
        perto(borda(&n, [-1, 0]), borda(&s, [-1, 0]));
        let meio = Moldura { v: [0.0; 2], ..s };
        let n = mover(&meio, [1, 0], [50.0, 0.0]);
        assert_eq!((n.e, n.c), ([2.0, 1.0], s.c), "no centro, cresce para os dois lados");
    }

    #[test]
    fn puxar_demais_nao_vira_do_avesso() {
        let mut r = Dado(19);
        for _ in 0..5000 {
            let s = r.moldura();
            let n = mover(&s, ALCAS[r.n(0.0, 7.999) as usize], [r.n(-9000.0, 9000.0), r.n(-9000.0, 9000.0)]);
            assert!(n.e.iter().all(|e| (0.0199..=240.1).contains(e)) && n.c.iter().all(|v| v.is_finite()), "{n:?}");
        }
    }

    #[test]
    fn as_alcas_nao_ficam_embaixo_do_pivo_nem_uma_na_outra() {
        let mut r = Dado(23);
        for _ in 0..5000 {
            let s = Moldura { e: [r.n(0.05, 3.0), r.n(0.05, 3.0)], ..r.moldura() };
            let v = s.alcas(72.0, 24.0);
            for (k, (_, a)) in v.iter().enumerate() {
                assert!(dist(*a, s.pivo()) >= 24.0);
                assert!(v[..k].iter().all(|(_, b)| dist(*a, *b) > 35.9));
            }
        }
        for h in ALCAS {
            let v = [h[0] as f64 * 150.0, h[1] as f64 * 150.0];
            let s = Moldura { c: [500.0; 2], rot: 20.0, e: [1.0; 2], espelho: [false; 2], lado: [300.0; 2], v };
            assert_eq!(s.alcas(72.0, 24.0).len(), 7, "some só a que está embaixo dele");
            let (_, g) = s.alca_de_giro(72.0, 30.0, 44.0);
            assert!(dist(g, s.pivo()) >= 44.0);
        }
    }
}
