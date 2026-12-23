//! Cor e filtros de uma instância: mudam só o que aparece, nunca o symbol.

use serde::{Deserialize, Serialize};

/// A cor do symbol, na ordem do Animate: brilho, tinta, canais e saturação.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cor {
    /// -1 (preto) a 1 (branco).
    pub brilho: f64,
    pub tinta: [u8; 3],
    /// Quanto da tinta, 0 a 1.
    pub forca: f64,
    /// 0 (cinza) a 2; 1 = normal.
    pub saturacao: f64,
    /// Por canal: quanto fica do vermelho, verde e azul (-1 a 1) e quanto soma (-255 a 255).
    pub canais: [f64; 3],
    pub soma: [f64; 3],
}

impl Default for Cor {
    fn default() -> Self {
        Self { brilho: 0.0, tinta: [255, 122, 61], forca: 0.0, saturacao: 1.0, canais: [1.0; 3], soma: [0.0; 3] }
    }
}

fn mix(a: f64, b: f64, e: f64) -> f64 {
    a + (b - a) * e
}
fn mix3(a: [f64; 3], b: [f64; 3], e: f64) -> [f64; 3] {
    [0, 1, 2].map(|i| mix(a[i], b[i], e))
}
/// Mistura duas tintas; a que não aparece (força 0) não suja a outra.
fn mix_tinta(a: [u8; 3], b: [u8; 3], fa: f64, fb: f64, e: f64) -> [u8; 3] {
    match (fa <= 0.0, fb <= 0.0) {
        (true, false) => b,
        (false, true) => a,
        _ => [0, 1, 2].map(|i| mix(a[i] as f64, b[i] as f64, e).round() as u8),
    }
}

impl Cor {
    /// Não muda nada?
    pub fn neutra(&self) -> bool {
        self.brilho == 0.0 && self.forca == 0.0 && self.saturacao == 1.0 && self.canais == [1.0; 3] && self.soma == [0.0; 3]
    }

    /// A conta toda de uma vez: cada linha dá um canal (r, g, b, quanto soma), em 0 a 255.
    pub fn matriz(&self) -> [[f64; 4]; 3] {
        let b = self.brilho.clamp(-1.0, 1.0);
        let (k, s) = if b < 0.0 { (1.0 + b, 0.0) } else { (1.0 - b, 255.0 * b) };
        let f = self.forca.clamp(0.0, 1.0);
        let linha = |i: usize| {
            let (k, s) = (k * (1.0 - f), s * (1.0 - f) + self.tinta[i] as f64 * f);
            (k * self.canais[i], s * self.canais[i] + self.soma[i])
        };
        let c = [linha(0), linha(1), linha(2)];
        let peso = [0.2126, 0.7152, 0.0722];
        let t = self.saturacao;
        std::array::from_fn(|i| {
            let p = |j: usize| peso[j] * (1.0 - t) + if i == j { t } else { 0.0 };
            [p(0) * c[0].0, p(1) * c[1].0, p(2) * c[2].0, p(0) * c[0].1 + p(1) * c[1].1 + p(2) * c[2].1]
        })
    }

    pub fn aplicar(&self, c: [f64; 3]) -> [f64; 3] {
        self.matriz().map(|l| (l[0] * c[0] + l[1] * c[1] + l[2] * c[2] + l[3]).clamp(0.0, 255.0))
    }

    pub fn entre(&self, b: &Cor, e: f64) -> Cor {
        Cor {
            brilho: mix(self.brilho, b.brilho, e),
            tinta: mix_tinta(self.tinta, b.tinta, self.forca, b.forca, e),
            forca: mix(self.forca, b.forca, e),
            saturacao: mix(self.saturacao, b.saturacao, e),
            canais: mix3(self.canais, b.canais, e),
            soma: mix3(self.soma, b.soma, e),
        }
    }

    fn valida(&self) -> bool {
        [self.brilho, self.forca, self.saturacao].iter().chain(&self.canais).chain(&self.soma).all(|v| v.is_finite())
    }
}

/// Maior desfoque, em pixels do canvas.
pub const MAX_DESFOQUE: f64 = 60.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sombra {
    pub ligada: bool,
    pub distancia: f64,
    /// Graus, sentido horário na tela; 0 = direita.
    pub angulo: f64,
    pub suavidade: f64,
    /// 0 a 1.
    pub forca: f64,
    pub cor: [u8; 3],
    /// Esconde o desenho e deixa só a sombra.
    #[serde(skip_serializing_if = "nao")]
    pub so_ela: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Desfoque {
    pub ligado: bool,
    pub tamanho: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BrilhoEmVolta {
    pub ligado: bool,
    pub tamanho: f64,
    /// 0 a 4.
    pub forca: f64,
    pub cor: [u8; 3],
}

fn nao(v: &bool) -> bool {
    !*v
}

impl Default for Sombra {
    fn default() -> Self {
        Self { ligada: false, distancia: 26.0, angulo: 45.0, suavidade: 10.0, forca: 0.5, cor: [16, 16, 24], so_ela: false }
    }
}
impl Default for Desfoque {
    fn default() -> Self {
        Self { ligado: false, tamanho: 6.0 }
    }
}
impl Default for BrilhoEmVolta {
    fn default() -> Self {
        Self { ligado: false, tamanho: 14.0, forca: 1.6, cor: [255, 209, 102] }
    }
}

/// Os filtros de uma instância. A ordem é sempre a mesma: cor, desfoque, e depois sombra e brilho
/// em volta, atrás do desenho. Os tamanhos são em pixels do canvas.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Filtros {
    pub sombra: Sombra,
    pub desfoque: Desfoque,
    pub brilho: BrilhoEmVolta,
}

impl Filtros {
    pub fn padrao(&self) -> bool {
        *self == Self::default()
    }

    /// Algum ligado?
    pub fn algum(&self) -> bool {
        self.sombra.ligada || self.desfoque.ligado || self.brilho.ligado
    }

    /// Quantos pixels o resultado pode passar do desenho, para qualquer lado.
    pub fn folga(&self) -> f64 {
        if !self.algum() {
            return 0.0;
        }
        let d = if self.desfoque.ligado { self.desfoque.tamanho } else { 0.0 };
        let s = if self.sombra.ligada { self.sombra.suavidade * 3.5 + self.sombra.distancia } else { 0.0 };
        let b = if self.brilho.ligado { self.brilho.tamanho * 3.5 } else { 0.0 };
        d * 3.5 + s.max(b) + 3.0
    }

    /// Um filtro desligado de um lado aparece aos poucos: conta como força (ou tamanho) zero.
    pub fn entre(&self, o: &Filtros, e: f64) -> Filtros {
        let (mut a, mut b) = (*self, *o);
        let sombra = match (a.sombra.ligada, b.sombra.ligada) {
            (false, false) => a.sombra,
            (x, y) => {
                if !x {
                    a.sombra = Sombra { forca: 0.0, ..b.sombra };
                }
                if !y {
                    b.sombra = Sombra { forca: 0.0, ..a.sombra };
                }
                let (p, q) = (a.sombra, b.sombra);
                Sombra {
                    ligada: true,
                    distancia: mix(p.distancia, q.distancia, e),
                    angulo: mix(p.angulo, q.angulo, e),
                    suavidade: mix(p.suavidade, q.suavidade, e),
                    forca: mix(p.forca, q.forca, e),
                    cor: mix_tinta(p.cor, q.cor, p.forca, q.forca, e),
                    so_ela: x && p.so_ela || !x && q.so_ela,
                }
            }
        };
        let desfoque = match (a.desfoque.ligado, b.desfoque.ligado) {
            (false, false) => a.desfoque,
            (x, y) => Desfoque { ligado: true, tamanho: mix(if x { a.desfoque.tamanho } else { 0.0 }, if y { b.desfoque.tamanho } else { 0.0 }, e) },
        };
        let brilho = match (a.brilho.ligado, b.brilho.ligado) {
            (false, false) => a.brilho,
            (x, y) => {
                if !x {
                    a.brilho = BrilhoEmVolta { forca: 0.0, ..b.brilho };
                }
                if !y {
                    b.brilho = BrilhoEmVolta { forca: 0.0, ..a.brilho };
                }
                let (p, q) = (a.brilho, b.brilho);
                BrilhoEmVolta { ligado: true, tamanho: mix(p.tamanho, q.tamanho, e), forca: mix(p.forca, q.forca, e), cor: mix_tinta(p.cor, q.cor, p.forca, q.forca, e) }
            }
        };
        Filtros { sombra, desfoque, brilho }
    }

    fn arrumar(&mut self) {
        let lim = |v: &mut f64, max: f64| *v = if v.is_finite() { v.clamp(0.0, max) } else { 0.0 };
        lim(&mut self.sombra.distancia, 1000.0);
        lim(&mut self.sombra.suavidade, MAX_DESFOQUE);
        lim(&mut self.sombra.forca, 1.0);
        lim(&mut self.desfoque.tamanho, MAX_DESFOQUE);
        lim(&mut self.brilho.tamanho, MAX_DESFOQUE);
        lim(&mut self.brilho.forca, 4.0);
        if !self.sombra.angulo.is_finite() {
            self.sombra.angulo = 45.0;
        }
    }
}

/// Veio do disco: sem números impossíveis.
pub(crate) fn arrumar(cor: &mut Cor, f: &mut Filtros) {
    if !cor.valida() {
        *cor = Cor::default();
    }
    f.arrumar();
}

#[cfg(test)]
mod testes {
    use super::*;

    struct Acaso(u64);
    impl Acaso {
        fn n(&mut self, a: f64, b: f64) -> f64 {
            self.0 = (self.0 * 1103515245 + 12345) % 2147483648;
            a + (b - a) * self.0 as f64 / 2147483648.0
        }
    }

    #[test]
    fn cor_como_no_animate() {
        let c = Cor::default();
        assert!(c.neutra() && c.aplicar([12.0, 34.0, 250.0]) == [12.0, 34.0, 250.0]);
        assert_eq!(Cor { brilho: -1.0, ..c }.aplicar([9.0, 90.0, 200.0]), [0.0; 3]);
        assert_eq!(Cor { brilho: 1.0, ..c }.aplicar([9.0, 90.0, 200.0]), [255.0; 3]);
        assert_eq!(Cor { tinta: [10, 20, 30], forca: 1.0, ..c }.aplicar([200.0, 1.0, 7.0]), [10.0, 20.0, 30.0]);
        // o exemplo do manual: canal em 50% mais 100, a partir de 100, dá 150
        assert_eq!(Cor { canais: [0.5, 1.0, 1.0], soma: [100.0, 0.0, 0.0], ..c }.aplicar([100.0, 0.0, 0.0])[0], 150.0);
        let cinza = Cor { saturacao: 0.0, ..c }.aplicar([200.0, 40.0, 90.0]);
        assert!((cinza[0] - cinza[1]).abs() < 1e-9 && (cinza[1] - cinza[2]).abs() < 1e-9);
    }

    /// A matriz dá o mesmo que a conta da prévia, passo a passo.
    #[test]
    fn matriz_igual_aos_passos() {
        let mut r = Acaso(5);
        for _ in 0..5000 {
            let c = Cor {
                brilho: r.n(-1.0, 1.0),
                tinta: [r.n(0.0, 255.0) as u8, r.n(0.0, 255.0) as u8, r.n(0.0, 255.0) as u8],
                forca: r.n(0.0, 1.0),
                saturacao: r.n(0.0, 2.0),
                canais: [0; 3].map(|_| r.n(-1.0, 1.0)),
                soma: [0; 3].map(|_| r.n(-255.0, 255.0)),
            };
            let x = [0; 3].map(|_| r.n(0.0, 255.0));
            let b = c.brilho;
            let v: [f64; 3] = std::array::from_fn(|i| {
                let y = if b < 0.0 { x[i] * (1.0 + b) } else { x[i] + (255.0 - x[i]) * b };
                (y + (c.tinta[i] as f64 - y) * c.forca) * c.canais[i] + c.soma[i]
            });
            let l = 0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2];
            let certo = v.map(|y| (l + (y - l) * c.saturacao).clamp(0.0, 255.0));
            assert!(c.aplicar(x).iter().zip(certo).all(|(a, b)| (a - b).abs() < 1e-6));
        }
    }

    #[test]
    fn mudam_aos_poucos() {
        let a = Cor::default();
        let b = Cor { tinta: [0, 0, 255], forca: 0.8, ..a };
        assert_eq!((a.entre(&b, 0.0).forca, a.entre(&b, 1.0)), (0.0, b));
        assert_eq!(a.entre(&b, 0.5).tinta, [0, 0, 255], "a tinta do lado sem força não suja");
        let f = Filtros::default();
        let mut g = f;
        g.sombra.ligada = true;
        g.desfoque = Desfoque { ligado: true, tamanho: 20.0 };
        let m = f.entre(&g, 0.5);
        assert!(m.sombra.ligada && (m.sombra.forca - 0.25).abs() < 1e-9 && (m.desfoque.tamanho - 10.0).abs() < 1e-9 && !m.brilho.ligado);
        assert!(f.folga() == 0.0 && g.folga() > 70.0);
    }
}
