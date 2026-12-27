//! Camada Tweening: um symbol que anda sozinho entre keyframes, como o Classic Tween do Animate.
//!
//! Cada [`ChaveTween`] guarda o symbol inteiro (lugar, giro, tamanho, cor...) em relação a quem o
//! leva. Entre duas, cada parte anda pela sua [`Curva`]. Nenhum frame é criado: o que aparece num
//! instante, inteiro ou não, sai da conta. Provas em `docs/prototipos/testestween.js` e aqui.

use serde::{Deserialize, Serialize};

use crate::prender::{aplicar, inv, matriz_do_sujeito, mul, reta, Pai, CORRENTE, M, NADA};
use crate::simbolo::entre;
use crate::{Camada, Cor, Giro, Instancia, Projeto};

type P = [f64; 2];

/// Dois instantes mais perto que isto são o mesmo.
const MESMO: f64 = 1e-4;
/// Camadas Tweening na cena, além das normais.
pub const MAX_TWEENINGS: usize = 20;

fn mix(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
fn mix2(a: P, b: P, t: f64) -> P {
    [mix(a[0], b[0], t), mix(a[1], b[1], t)]
}
fn menos(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}
fn mais(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1]]
}

// ------------------------------------------------------------------ velocidade

/// Quanto do caminho já andou em cada instante do trecho: pontos depois de (0, 0), de três em três
/// (duas alças e um ponto). `y` pode passar de 1 ou ficar abaixo de 0.
///
/// Sem `d`, termina em (1, 1) e diz a fração andada. Com `d`, vai de 0 a 0 e é somada, vezes `d`,
/// ao caminho reto: é o que sobra quando um keyframe corta uma ida e volta em cima do fim dela.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Curva {
    pub v: Vec<P>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub d: Vec<f64>,
}

/// As velocidades prontas, na ordem em que aparecem.
pub const PRONTAS: [&str; 6] = ["Constante", "Acelera", "Freia", "Suave", "Passa", "Quica"];

/// Um pedaço de curva cortada não passa disto, para cima ou para baixo.
const LIMITE: f64 = 3.0;

fn cubica(a: f64, b: f64, c: f64, d: f64, t: f64) -> f64 {
    let n = 1.0 - t;
    n * n * n * a + 3.0 * n * n * t * b + 3.0 * n * t * t * c + t * t * t * d
}

fn no_t(q: &[P; 4], t: f64) -> P {
    [0, 1].map(|k| cubica(q[0][k], q[1][k], q[2][k], q[3][k], t))
}

fn casteljau(q: &[P; 4], t: f64) -> [[P; 4]; 2] {
    let (a, b, c) = (mix2(q[0], q[1], t), mix2(q[1], q[2], t), mix2(q[2], q[3], t));
    let (d, e) = (mix2(a, b, t), mix2(b, c, t));
    let m = mix2(d, e, t);
    [[q[0], a, d, m], [m, e, c, q[3]]]
}

impl Default for Curva {
    fn default() -> Self {
        Self::simples([1.0 / 3.0, 1.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0])
    }
}

impl Curva {
    pub fn simples(a: [f64; 4]) -> Self {
        Self { v: vec![[a[0], a[1]], [a[2], a[3]], [1.0, 1.0]], d: Vec::new() }
    }

    /// Uma de [`PRONTAS`].
    pub fn pronta(i: usize) -> Self {
        match i {
            1 => Self::simples([0.42, 0.0, 1.0, 1.0]),
            2 => Self::simples([0.0, 0.0, 0.58, 1.0]),
            3 => Self::simples([0.42, 0.0, 0.58, 1.0]),
            4 => Self::simples([0.34, 1.56, 0.64, 1.0]),
            5 => {
                let u = 1.0 / 2.75;
                // parábola que passa por (x0, y0) e (x2, y2), com o topo da alça em (x1, y1)
                let par = |x0: f64, y0: f64, x1: f64, y1: f64, x2: f64, y2: f64| {
                    [[mix(x0, x1, 2.0 / 3.0), mix(y0, y1, 2.0 / 3.0)], [mix(x2, x1, 2.0 / 3.0), mix(y2, y1, 2.0 / 3.0)], [x2, y2]]
                };
                let mut v = par(0.0, 0.0, u / 2.0, 0.0, u, 1.0).to_vec();
                for (a, b, m) in [(1.0, 2.0, 0.75), (2.0, 2.5, 0.9375), (2.5, 2.75, 0.984375)] {
                    v.extend(par(a * u, 1.0, (a + b) / 2.0 * u, 2.0 * m - 1.0, b * u, 1.0));
                }
                *v.last_mut().unwrap() = [1.0, 1.0];
                Self { v, d: Vec::new() }
            }
            _ => Self::default(),
        }
    }

    /// Qual das prontas é esta.
    pub fn qual(&self) -> Option<usize> {
        (0..PRONTAS.len()).find(|&i| {
            let o = Self::pronta(i);
            self.d.is_empty() && o.v.len() == self.v.len() && o.v.iter().zip(&self.v).all(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6)
        })
    }

    /// As duas alças, se a curva tiver só elas (dá para puxar as bolinhas).
    pub fn alcas(&self) -> Option<[P; 2]> {
        (self.v.len() == 3 && self.d.is_empty()).then(|| [self.v[0], self.v[1]])
    }

    /// O pedaço que passa em `x`, onde ele começa na lista e o `t` dele.
    fn pedaco(&self, x: f64) -> (usize, [P; 4], f64) {
        let v = &self.v;
        let (mut i, mut a) = (0, [0.0, 0.0]);
        while i + 3 < v.len() && v[i + 2][0] <= x {
            a = v[i + 2];
            i += 3;
        }
        let q = [a, v[i], v[i + 1], v[i + 2]];
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..60 {
            let m = (lo + hi) / 2.0;
            if cubica(q[0][0], q[1][0], q[2][0], q[3][0], m) < x { lo = m } else { hi = m }
        }
        (i, q, (lo + hi) / 2.0)
    }

    /// Altura da curva no tempo `x`.
    pub fn em(&self, x: f64) -> f64 {
        let fim = if self.d.is_empty() { 1.0 } else { 0.0 };
        if x <= 0.0 {
            return 0.0;
        }
        if x >= 1.0 {
            return fim;
        }
        let (_, q, t) = self.pedaco(x);
        cubica(q[0][1], q[1][1], q[2][1], q[3][1], t)
    }

    /// Só anda para a frente, sem passar do fim?
    fn so_avanca(&self) -> bool {
        self.d.is_empty() && self.v.iter().try_fold(0.0, |a, p| (p[1] >= a - 1e-12 && p[1] <= 1.0 + 1e-12).then_some(p[1])).is_some()
    }

    /// Corta em `x` do tempo: as duas partes, juntas, dão o mesmo movimento. `d` é quanto o trecho
    /// inteiro andava.
    fn cortar(&self, x: f64, d: &[f64]) -> [Curva; 2] {
        let (i, q, t) = self.pedaco(x);
        let [l, r] = casteljau(&q, t);
        let [cx, y] = l[3];
        let antes: Vec<P> = self.v[..i].iter().copied().chain([l[1], l[2], l[3]]).collect();
        let depois: Vec<P> = [r[1], r[2], r[3]].into_iter().chain(self.v[i + 3..].iter().copied()).collect();
        let u = |p: &P| (p[0] - cx) / (1.0 - cx);
        let termina = |mut v: Vec<P>, y: f64| {
            *v.last_mut().unwrap() = [1.0, y];
            v
        };
        if !self.d.is_empty() {
            let a = antes.iter().map(|p| [p[0] / cx, p[1] - y * p[0] / cx]).collect();
            let b = depois.iter().map(|p| [u(p), p[1] - y * (1.0 - u(p))]).collect();
            return [a, b].map(|v| Curva { v: termina(v, 0.0), d: self.d.clone() });
        }
        let boa = |v: &[P]| v.iter().all(|p| p[1].is_finite() && p[1].abs() <= LIMITE);
        let a: Vec<P> = antes.iter().map(|p| [p[0] / cx, p[1] / y]).collect();
        let b: Vec<P> = depois.iter().map(|p| [u(p), (p[1] - y) / (1.0 - y)]).collect();
        let a = if boa(&a) {
            Curva { v: termina(a, 1.0), d: Vec::new() }
        } else {
            Curva { v: termina(antes.iter().map(|p| [p[0] / cx, p[1] - y * p[0] / cx]).collect(), 0.0), d: d.to_vec() }
        };
        let b = if boa(&b) {
            Curva { v: termina(b, 1.0), d: Vec::new() }
        } else {
            Curva { v: termina(depois.iter().map(|p| [u(p), p[1] - y - (1.0 - y) * u(p)]).collect(), 0.0), d: d.to_vec() }
        };
        [a, b]
    }

    /// As alças de um pedaço cortado podem passar um pouco de 0 e de 1 no tempo.
    fn valida(&self) -> bool {
        let x = self.v.iter().map(|p| p[0]);
        !self.v.is_empty() && self.v.len() % 3 == 0 && self.v.len() <= 300 && self.v.iter().flatten().chain(&self.d).all(|v| v.is_finite()) && x.clone().all(|x| (-1.0..=2.0).contains(&x))
    }
}

// ------------------------------------------------------------------ caminho

const PASSOS: usize = 256;

fn curva_de(a: P, b: P, al: &[P; 2]) -> [P; 4] {
    [a, mais(a, al[0]), mais(b, al[1]), b]
}

/// Comprimento andado até cada passo.
fn tabela(q: &[P; 4]) -> [f64; PASSOS + 1] {
    let mut l = [0.0; PASSOS + 1];
    let mut a = q[0];
    for i in 1..=PASSOS {
        let p = no_t(q, i as f64 / PASSOS as f64);
        l[i] = l[i - 1] + (p[0] - a[0]).hypot(p[1] - a[1]);
        a = p;
    }
    l
}

fn t_de(e: f64, l: &[f64; PASSOS + 1]) -> f64 {
    let d = e * l[PASSOS];
    if d <= 0.0 {
        return 0.0;
    }
    if d >= l[PASSOS] {
        return 1.0;
    }
    let i = l.partition_point(|&v| v < d);
    (i as f64 - 1.0 + (d - l[i - 1]) / (l[i] - l[i - 1])) / PASSOS as f64
}

/// Lugar na fração `e` do caminho, em distância. Passando da ponta, segue reto.
pub fn no_caminho(a: P, b: P, al: &Option<[P; 2]>, e: f64) -> P {
    let Some(al) = al else { return mix2(a, b, e) };
    let q = curva_de(a, b, al);
    let l = tabela(&q);
    if (0.0..=1.0).contains(&e) {
        return no_t(&q, t_de(e, &l));
    }
    let (f, perto) = if e > 1.0 { (1.0, 0.999) } else { (0.0, 0.001) };
    let (p, o) = (no_t(&q, f), no_t(&q, perto));
    let v = menos(p, o);
    let s = v[0].hypot(v[1]);
    let s = if s > 0.0 { s } else { 1.0 };
    let d = (if e > 1.0 { e - 1.0 } else { -e }) * l[PASSOS];
    [p[0] + v[0] / s * d, p[1] + v[1] / s * d]
}

/// As alças que fazem o meio do caminho passar por `m`. Perto da reta, `None`.
pub fn puxar_caminho(a: P, b: P, m: P, reta: f64) -> Option<[P; 2]> {
    let c = mix2(a, b, 0.5);
    if (m[0] - c[0]).hypot(m[1] - c[1]) < reta {
        return None;
    }
    // curva de um ponto só (quadrática) escrita com duas alças
    let k = [2.0 * m[0] - c[0], 2.0 * m[1] - c[1]];
    let g = |u: P| [(k[0] - u[0]) * 2.0 / 3.0, (k[1] - u[1]) * 2.0 / 3.0];
    Some([g(a), g(b)])
}

// ------------------------------------------------------------------ keyframes

/// O movimento de um keyframe até o próximo.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tween {
    pub pos: Curva,
    pub rot: Curva,
    /// Tamanho, inclinação e formato.
    pub tam: Curva,
    /// Cor, transparência e filtros.
    pub cor: Curva,
    /// Caminho curvo: alças a partir de cada ponta. `None` = reto.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub al: Option<[P; 2]>,
    /// Pedaço cortado de um caminho curvo que passava do ponto e voltava.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corte: Option<Corte>,
}

/// De onde veio um pedaço cortado que não dá para escrever com duas alças: o caminho inteiro, e a
/// parte do tempo dele que é esta. Vale enquanto ninguém mexe na velocidade nem no caminho.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Corte {
    /// Do começo ao fim do caminho inteiro, e as alças dele.
    pub d: P,
    pub al: [P; 2],
    pub pos: Curva,
    pub x: [f64; 2],
    /// A velocidade que este pedaço ficou mostrando.
    pub mostra: Curva,
}

impl Corte {
    fn em(&self, a: P, b: P, x: f64) -> P {
        let g = |x: f64| no_caminho([0.0, 0.0], self.d, &Some(self.al), self.pos.em(mix(self.x[0], self.x[1], x)));
        let (g0, g1, gx) = (g(0.0), g(1.0), g(x));
        // se alguém levou uma das pontas, o caminho se ajeita aos poucos até ela
        let falta = menos(menos(b, a), menos(g1, g0));
        [a[0] + gx[0] - g0[0] + falta[0] * x, a[1] + gx[1] - g0[1] + falta[1] * x]
    }

    fn virar(&mut self, f: impl Fn(P) -> P) {
        (self.d, self.al) = (f(self.d), self.al.map(&f));
    }

    fn valido(&self) -> bool {
        self.pos.valida() && self.mostra.valida() && self.d.iter().chain(self.al.iter().flatten()).chain(&self.x).all(|v| v.is_finite()) && self.x.iter().all(|x| (0.0..=1.0).contains(x))
    }
}

/// As partes que podem ter velocidades separadas.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Parte {
    Posicao,
    Giro,
    Tamanho,
    Cor,
}

impl Parte {
    pub const TODAS: [Parte; 4] = [Parte::Posicao, Parte::Giro, Parte::Tamanho, Parte::Cor];
}

impl Tween {
    pub fn com(c: Curva) -> Self {
        Self { pos: c.clone(), rot: c.clone(), tam: c.clone(), cor: c, al: None, corte: None }
    }
    fn cortado(&self) -> Option<&Corte> {
        self.corte.as_ref().filter(|c| self.al.is_none() && c.mostra == self.pos)
    }
    pub fn parte(&self, p: Parte) -> &Curva {
        match p {
            Parte::Posicao => &self.pos,
            Parte::Giro => &self.rot,
            Parte::Tamanho => &self.tam,
            Parte::Cor => &self.cor,
        }
    }
    pub fn parte_mut(&mut self, p: Parte) -> &mut Curva {
        match p {
            Parte::Posicao => &mut self.pos,
            Parte::Giro => &mut self.rot,
            Parte::Tamanho => &mut self.tam,
            Parte::Cor => &mut self.cor,
        }
    }
    /// As quatro velocidades são a mesma?
    pub fn junto(&self) -> bool {
        self.rot == self.pos && self.tam == self.pos && self.cor == self.pos
    }
    /// As mesmas velocidades, para outro trecho: o que só vale neste vira o mais parecido.
    pub fn velocidades(&self) -> Self {
        let mut t = Self { al: None, corte: None, ..self.clone() };
        for p in Parte::TODAS {
            if !t.parte(p).d.is_empty() {
                *t.parte_mut(p) = Curva::default();
            }
        }
        t
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChaveTween {
    /// Instante, em frames. Pode cair entre dois.
    pub frame: f64,
    /// O symbol como está aqui, em relação a quem o leva ([`Instancia::pai`]).
    #[serde(flatten)]
    pub i: Instancia,
    /// Keyframe vazio: some daqui em diante.
    #[serde(default, skip_serializing_if = "nao")]
    pub vazio: bool,
    /// A animação de dentro é contada a partir daqui (a pessoa escolheu os frames neste keyframe).
    #[serde(default, skip_serializing_if = "nao")]
    pub conta: bool,
    /// O pedaço termina aqui, neste instante: depois o symbol some. Só no último keyframe de cada
    /// pedaço (que pode estar bem em cima do fim). `None` = segue até o próximo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fim: Option<f64>,
    /// Até o próximo. `None` = fica parado e pula.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tween: Option<Tween>,
}

impl ChaveTween {
    /// Está bem em cima do fim do pedaço dele?
    pub fn no_fim(&self) -> bool {
        self.fim.is_some_and(|f| f - self.frame < MESMO)
    }

    fn no_fim_em(&self, f: f64) -> bool {
        (self.frame - f).abs() < MESMO
    }

    /// O pedaço que acaba neste keyframe já acabou em `f`?
    pub(crate) fn acabou(&self, f: f64) -> bool {
        self.fim.is_some_and(|x| f >= x - 1e-9)
    }
}

fn nao(v: &bool) -> bool {
    !*v
}

/// A parte de uma [`Camada`] que faz dela uma camada Tweening. Um symbol só por camada.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tweening {
    /// Em ordem, sempre com pelo menos um.
    pub chaves: Vec<ChaveTween>,
    /// Quantas vezes por segundo ele anda: 30 ou 60 (ver [`ritmo`]).
    pub suavidade: u8,
}

/// Um tweening da faixa: do primeiro keyframe até o fim dele.
#[derive(Clone, Debug, PartialEq)]
pub struct Pedaco {
    pub ini: f64,
    pub fim: f64,
    /// Os keyframes dele, na lista.
    pub r: std::ops::Range<usize>,
}

/// O fim de um frame, visto de dentro dele: a agulha no "End" para aqui, e tudo o que aparece no
/// último frame continua aparecendo.
pub const QUASE: f64 = 1e-6;

/// Quadros por segundo do vídeo, e a cada quantos deles uma camada de 30 ou 60 anda.
pub fn ritmo(fps: u16, suavidade: u8) -> (u32, u32) {
    let f = fps.max(1) as u32;
    let video = f * (60 / f).max(1);
    (video, if suavidade >= 60 || video < f * 2 { 1 } else { 2 })
}

/// O instante que a camada mostra no tempo `f` (frames): ela anda de degrau em degrau.
pub fn degrau(f: f64, fps: u16, suavidade: u8) -> f64 {
    if (1e-9..=QUASE * 1.5).contains(&(f.ceil() - f)) {
        return f; // a agulha no fim ([`QUASE`]): um degrau antes mostraria outro lugar
    }
    let (video, cada) = ritmo(fps, suavidade);
    let por_frame = video as f64 / fps.max(1) as f64 / cada as f64;
    (f * por_frame + 1e-6).floor() / por_frame
}

impl Tweening {
    /// O symbol do primeiro trecho que tem um (desde a 1.0, cada trecho pode ter o seu).
    pub fn simbolo(&self) -> u64 {
        self.chaves.iter().find(|k| !k.vazio).unwrap_or(&self.chaves[0]).i.simbolo
    }

    /// Ainda não tem nada: só keyframes vazios (a camada acabou de nascer).
    pub fn vazia(&self) -> bool {
        self.chaves.iter().all(|k| k.vazio)
    }

    /// Os symbols que aparecem em algum trecho.
    pub fn simbolos(&self) -> Vec<u64> {
        let mut v: Vec<u64> = self.chaves.iter().filter(|k| !k.vazio).map(|k| k.i.simbolo).collect();
        v.dedup();
        v
    }

    /// Último keyframe em `f` ou antes dele.
    pub fn antes_de(&self, f: f64) -> Option<usize> {
        // o keyframe em cima do fim do pedaço já vale na beirinha dele
        self.chaves.iter().rposition(|k| k.frame <= f + if k.no_fim() { MESMO } else { 1e-9 })
    }

    /// O keyframe em `f`. Onde um pedaço acaba e outro começa, o do que começa, a não ser que `f`
    /// ainda esteja antes ([`QUASE`]).
    pub fn chave_em(&self, f: f64) -> Option<usize> {
        let perto = |k: &ChaveTween| (k.frame - f).abs() < MESMO;
        self.chaves.iter().position(|k| perto(k) && k.no_fim() && f < k.frame).or_else(|| self.chaves.iter().rposition(perto))
    }

    /// Frames que a camada ocupa.
    pub fn duracao(&self) -> u32 {
        let ate = |k: &ChaveTween| k.fim.filter(|_| !k.vazio).map_or(k.frame as u32 + 1, |f| (f - MESMO).ceil() as u32);
        self.chaves.iter().map(ate).max().unwrap_or(0)
    }

    /// O keyframe para onde `i` anda: o próximo, no mesmo pedaço.
    pub fn segue(&self, i: usize) -> Option<&ChaveTween> {
        let (a, b) = (self.chaves.get(i)?, self.chaves.get(i + 1)?);
        (a.fim.is_none() && !a.vazio && !b.vazio && a.i.simbolo == b.i.simbolo).then_some(b)
    }

    /// Os tweenings da camada, em ordem. Os keyframes vazios ficam de fora.
    pub fn pedacos(&self) -> Vec<Pedaco> {
        let mut v = Vec::new();
        let mut i = 0;
        while i < self.chaves.len() {
            let de = i;
            while self.segue(i).is_some() {
                i += 1;
            }
            let u = &self.chaves[i];
            i += 1;
            if !u.vazio {
                let fim = u.fim.or(self.chaves.get(i).map(|n| n.frame)).unwrap_or(u.frame.floor() + 1.0);
                v.push(Pedaco { ini: self.chaves[de].frame, fim, r: de..i });
            }
        }
        v
    }

    /// O pedaço do keyframe `k`, na lista de [`Self::pedacos`].
    pub fn pedaco_da(&self, k: usize) -> Option<usize> {
        self.pedacos().iter().position(|p| p.r.contains(&k))
    }

    /// O pedaço que aparece no instante `f`.
    pub fn pedaco_em(&self, f: f64) -> Option<usize> {
        self.pedacos().iter().position(|p| f >= p.ini - 1e-9 && f < p.fim - 1e-9)
    }

    /// Deixa a lista certa depois de mexer nela: em ordem, um keyframe por instante (dois, só onde um
    /// pedaço acaba e outro começa), e todo pedaço com um fim. O último sem fim vai até `total`.
    pub fn por_em_ordem(&mut self, total: f64) {
        let fim = |k: &ChaveTween| k.fim.unwrap_or(f64::MAX);
        self.chaves.sort_by(|a, b| a.frame.total_cmp(&b.frame).then(fim(a).total_cmp(&fim(b))));
        let mut v: Vec<ChaveTween> = Vec::with_capacity(self.chaves.len());
        for mut k in self.chaves.drain(..) {
            if k.vazio {
                k.fim = None;
            }
            match v.last_mut() {
                Some(a) if (a.frame - k.frame).abs() < MESMO && !a.no_fim() => {
                    // o vazio não vale nada em cima de outro
                    if a.vazio && !k.vazio {
                        *a = k;
                    }
                }
                _ => v.push(k),
            }
        }
        for i in 0..v.len() {
            if v[i].vazio {
                continue;
            }
            let (f, outro) = (v[i].frame, v.get(i + 1).map(|n| (n.frame, n.vazio || n.i.simbolo != v[i].i.simbolo)));
            let sozinho = i == 0 || v[i - 1].fim.is_some() || v[i - 1].vazio;
            let k = &mut v[i];
            k.fim = match (k.fim, outro) {
                (None, Some((_, false))) => None,
                (None, Some((n, true))) => Some(n),
                (None, None) => Some(total.max(f.floor() + 1.0)),
                // um pedaço de um keyframe só precisa de algum tamanho
                (Some(x), o) => Some(x.max(if sozinho { f + MESMO * 2.0 } else { f }).min(o.map_or(f64::MAX, |n| n.0))),
            };
        }
        self.chaves = v;
    }

    /// Cada pedaço passa a contar a animação de dentro por si: levar um não mexe nos outros.
    fn contar_por_pedaco(&mut self) {
        for p in self.pedacos() {
            let i = p.r.start;
            if !self.chaves[i].conta {
                let k = self.de_onde_conta(i);
                let (toca, desde) = (k.i.clone(), k.frame as u32);
                let n = &mut self.chaves[i];
                n.i.tocar_como(&toca);
                n.i.avancar((n.frame as u32).saturating_sub(desde));
                n.conta = true;
            }
        }
    }

    /// O começo livre mais perto de `ini` para o pedaço `p`: dois nunca ficam um em cima do outro.
    pub fn cabe(&self, p: usize, ini: f64) -> f64 {
        let v = self.pedacos();
        let l = v[p].fim - v[p].ini;
        let (mut melhor, mut de) = (None::<f64>, 0.0);
        for (a, b) in v.iter().enumerate().filter(|(i, _)| *i != p).map(|(_, x)| (x.ini, x.fim)).chain([(f64::MAX, f64::MAX)]) {
            if a - de >= l - MESMO {
                let x = ini.min(a - l).max(de);
                if melhor.is_none_or(|m| (x - ini).abs() < (m - ini).abs()) {
                    melhor = Some(x);
                }
            }
            de = b;
        }
        melhor.unwrap_or(ini)
    }

    /// Os keyframes vazios cobertos por um pedaço não dizem mais nada.
    fn sem_vazios_cobertos(&mut self) {
        let v = self.pedacos();
        self.chaves.retain(|k| !k.vazio || !v.iter().any(|p| k.frame > p.ini - MESMO && k.frame < p.fim - MESMO));
    }

    /// Leva o pedaço `p` inteiro para começar em `ini`, ou no lugar livre mais perto. Devolve onde
    /// ficou.
    pub fn levar_pedaco(&mut self, p: usize, ini: f64) -> f64 {
        self.contar_por_pedaco();
        let v = self.pedacos();
        let onde = self.cabe(p, ini.max(0.0));
        let (d, r, fim) = (onde - v[p].ini, v[p].r.clone(), v[p].fim);
        // os fins ficam escritos antes de mudar a ordem
        for q in &v {
            self.chaves[q.r.end - 1].fim = Some(q.fim);
        }
        for k in &mut self.chaves[r.clone()] {
            k.frame += d;
        }
        self.chaves[r.start].frame = onde;
        // encostado no vizinho é encostado mesmo, sem sobrar nem faltar um nadinha
        let ate = v.iter().map(|q| q.ini).find(|a| (a - fim - d).abs() < 2.0 * MESMO).filter(|_| d != 0.0).unwrap_or(fim + d);
        let u = &mut self.chaves[r.end - 1];
        (u.frame, u.fim) = (if u.no_fim_em(fim + d) { ate } else { u.frame.min(ate) }, Some(ate));
        let meus: Vec<ChaveTween> = self.chaves.drain(r).collect();
        self.chaves.retain(|k| !k.vazio || k.frame < onde - MESMO || k.frame > fim + d - MESMO);
        let i = self.chaves.partition_point(|k| k.frame < onde - MESMO || (k.no_fim() && k.frame < onde + MESMO));
        self.chaves.splice(i..i, meus);
        onde
    }

    /// Puxa o fim do pedaço `p` até `f`. Só o fim anda; se há um keyframe bem em cima dele, vai
    /// junto. Para no último keyframe e no pedaço vizinho. Devolve onde ficou.
    pub fn puxar_fim(&mut self, p: usize, f: f64, folga: f64) -> f64 {
        let v = self.pedacos();
        let q = &v[p];
        let u = q.r.end - 1;
        let junto = q.r.len() > 1 && (self.chaves[u].frame - q.fim).abs() < MESMO;
        let min = if junto { self.chaves[u - 1].frame + folga } else { self.chaves[u].frame.max(q.ini + folga) };
        let max = v.get(p + 1).map_or(1e6, |n| n.ini);
        let f = f.min(max).max(min);
        self.chaves[u].fim = Some(f);
        if junto {
            self.chaves[u].frame = f;
        }
        self.sem_vazios_cobertos();
        f
    }

    /// Puxa o começo do pedaço `p`, com o primeiro keyframe. Devolve onde ficou.
    pub fn puxar_comeco(&mut self, p: usize, f: f64, folga: f64) -> f64 {
        self.contar_por_pedaco();
        let v = self.pedacos();
        let q = &v[p];
        let max = if q.r.len() > 1 { self.chaves[q.r.start + 1].frame } else { q.fim } - folga;
        let min = p.checked_sub(1).map_or(0.0, |a| v[a].fim);
        let f = f.max(min).min(max);
        self.chaves[q.r.end - 1].fim = Some(q.fim);
        self.chaves[q.r.start].frame = f;
        self.sem_vazios_cobertos();
        f
    }

    /// Entre `de` e `ate`, algo muda sem ser no começo de um frame?
    pub fn anda_entre(&self, de: f64, ate: f64) -> bool {
        self.chaves.iter().enumerate().any(|(i, a)| {
            let anda = a.tween.is_some() && self.segue(i).is_some_and(|b| a.frame < ate && b.frame > de);
            let quebrado = |f: f64| f > de && f < ate && f.fract() != 0.0;
            anda || quebrado(a.frame) || a.fim.is_some_and(quebrado)
        })
    }

    /// O keyframe de onde a animação de dentro é contada.
    fn de_onde_conta(&self, i: usize) -> &ChaveTween {
        &self.chaves[self.conta_de(i)]
    }

    pub(crate) fn conta_de(&self, i: usize) -> usize {
        self.chaves[..=i].iter().rposition(|k| k.conta).unwrap_or(0)
    }

    /// Leva o keyframe para outro instante, sem passar dos vizinhos. O primeiro leva o começo do
    /// pedaço; o último pode ir até depois do fim, que vai junto. Devolve onde ficou.
    pub fn mover_chave(&mut self, i: usize, frame: f64, folga: f64) -> f64 {
        let com_ele = i > 0 && self.segue(i - 1).is_some();
        let min = match i.checked_sub(1).map(|a| &self.chaves[a]) {
            None => 0.0,
            Some(a) if com_ele || a.vazio => a.frame + folga,
            Some(a) => a.fim.unwrap_or(a.frame + folga),
        };
        let k = &self.chaves[i];
        let sozinho = !com_ele && self.segue(i).is_none();
        let max = match self.chaves.get(i + 1) {
            Some(n) if k.fim.is_none() || n.vazio => n.frame - folga,
            Some(n) => n.frame,
            None => f64::MAX,
        };
        // um pedaço de um keyframe só: o fim fica, e ele não passa do fim
        let max = if sozinho { k.fim.map_or(max, |f| max.min(f - folga)) } else { max };
        let k = &mut self.chaves[i];
        k.frame = frame.min(max).max(min);
        k.fim = k.fim.map(|f| f.max(k.frame));
        k.frame
    }

    /// Tira o keyframe. O último que sobra não sai.
    pub fn tirar_chave(&mut self, i: usize) -> bool {
        if self.chaves.len() < 2 || i >= self.chaves.len() {
            return false;
        }
        let (com_antes, com_depois) = (i > 0 && self.segue(i - 1).is_some(), self.segue(i).is_some());
        let k = self.chaves.remove(i);
        if k.conta && self.chaves.get(i).is_some_and(|n| !n.conta) {
            // a animação de dentro continua contando do mesmo jeito
            let n = &mut self.chaves[i];
            n.i.tocar_como(&k.i);
            n.conta = true;
            n.i.avancar((n.frame as u32).saturating_sub(k.frame as u32));
        }
        if com_depois && !com_antes && self.segue(i).is_none() && self.chaves[i].no_fim() {
            // só sobrou o do fim: ele passa a ser o pedaço inteiro
            self.chaves[i].frame = k.frame;
        }
        let Some(a) = i.checked_sub(1) else { return true };
        if com_antes {
            // as alças e os pedaços cortados valiam para o trecho que acabou
            if let Some(t) = self.chaves[a].tween.as_mut() {
                *t = t.velocidades();
            }
            if !com_depois {
                self.chaves[a].fim = k.fim;
            }
        } else if k.vazio && self.chaves[a].fim.is_some_and(|f| (f - k.frame).abs() < MESMO) {
            // era o vazio que cortava o pedaço em dois
            if self.chaves.get(i).is_some_and(|n| !n.vazio && n.i.simbolo == self.chaves[a].i.simbolo) {
                self.chaves[a].fim = None;
            }
        }
        true
    }

    /// Entraram `n` frames em `frame`. O pedaço que já tinha acabado ali não cresce.
    pub(crate) fn abrir(&mut self, frame: u32, n: u32) {
        let (frame, n) = (frame as f64, n as f64);
        for k in &mut self.chaves {
            if k.frame >= frame && k.frame > 0.0 && !(k.no_fim() && k.frame <= frame) {
                k.frame += n;
            }
            k.fim = k.fim.map(|f| if f > frame { f + n } else { f });
        }
    }

    /// Saíram os frames `ini..fim`.
    pub(crate) fn fechar(&mut self, ini: u32, fim: u32) {
        let n = fim.saturating_sub(ini) as f64;
        let (ini, fim) = (ini as f64, fim as f64);
        let resto = ChaveTween { frame: ini, fim: None, ..self.chaves[self.antes_de(fim - 1.0).unwrap_or(0)].clone() };
        let onde = |f: f64| if f >= fim { f - n } else { f.min(ini) };
        let mut novas = Vec::new();
        for p in self.pedacos() {
            let (a, b) = (onde(p.ini), onde(p.fim));
            if b - a < MESMO {
                continue; // saiu inteiro
            }
            let fica = |k: &ChaveTween| k.frame < ini || k.frame >= fim || (k.no_fim() && k.frame <= ini);
            let mut v: Vec<ChaveTween> = self.chaves[p.r.clone()].iter().filter(|k| fica(k)).cloned().collect();
            if v.is_empty() {
                let u = self.chaves[p.r].iter().rfind(|k| k.frame < fim).cloned();
                v.extend(u.map(|k| ChaveTween { frame: a, ..k }));
            }
            v.iter_mut().for_each(|k| (k.frame, k.fim) = (onde(k.frame), None));
            if let Some(u) = v.last_mut() {
                u.fim = Some(b);
            }
            novas.extend(v);
        }
        novas.extend(self.chaves.iter().filter(|k| k.vazio && (k.frame < ini || k.frame >= fim)).map(|k| ChaveTween { frame: onde(k.frame), ..k.clone() }));
        if novas.is_empty() {
            novas.push(resto);
        }
        self.chaves = novas;
        self.por_em_ordem(0.0);
        self.chaves[0].conta = true;
    }

    /// Os keyframes seguidos com o mesmo symbol do keyframe `k` (o trecho dele).
    pub fn trecho(&self, k: usize) -> std::ops::Range<usize> {
        let s = self.chaves[k].i.simbolo;
        let ini = (0..=k).rev().take_while(|&j| self.chaves[j].i.simbolo == s).last().unwrap_or(k);
        let fim = (k..self.chaves.len()).take_while(|&j| self.chaves[j].i.simbolo == s).last().unwrap_or(k);
        ini..fim + 1
    }

    /// O pivô vai para o ponto `c` de dentro do symbol, nos keyframes do primeiro symbol. Nada
    /// sai do lugar.
    pub fn mudar_pivo(&mut self, c: P) {
        let r = self.trecho(self.chaves.iter().position(|k| !k.vazio).unwrap_or(0));
        self.mudar_pivo_em(r, c);
    }

    /// Como [`Self::mudar_pivo`], só nos keyframes `r`.
    pub fn mudar_pivo_em(&mut self, r: std::ops::Range<usize>, c: P) {
        for k in &mut self.chaves[r] {
            let d = menos(c, k.i.c);
            let m = k.i.matriz();
            let d = reta(&m, d);
            k.i.p = mais(k.i.p, d);
            k.i.c = c;
        }
    }

    /// Veio do disco: em ordem e sem números impossíveis. `false` = não sobrou nada.
    pub(crate) fn arrumar(&mut self) -> bool {
        let bom = |i: &Instancia| [i.p[0], i.p[1], i.c[0], i.c[1], i.rot, i.sx, i.sy, i.inc, i.opacidade].iter().all(|v| v.is_finite());
        self.chaves.retain(|k| k.frame.is_finite() && k.frame >= 0.0 && bom(&k.i));
        self.chaves.iter_mut().for_each(|k| k.fim = k.fim.filter(|f| f.is_finite()));
        let ate = |k: &ChaveTween| k.fim.unwrap_or(f64::MAX);
        self.chaves.sort_by(|a, b| a.frame.total_cmp(&b.frame).then(ate(a).total_cmp(&ate(b))));
        let Some(primeira) = self.chaves.first_mut() else { return false };
        primeira.conta = true;
        for k in &mut self.chaves {
            k.i.base = None;
            if let Some(t) = &mut k.tween {
                for p in Parte::TODAS {
                    let quantos = match p {
                        Parte::Posicao => 2,
                        Parte::Giro => 1,
                        Parte::Tamanho => 3,
                        Parte::Cor => NUMEROS_DA_COR,
                    };
                    let v = t.parte_mut(p);
                    if !v.valida() || !(v.d.is_empty() || v.d.len() == quantos) {
                        *v = Curva::default();
                    }
                }
                t.corte = t.corte.take().filter(Corte::valido);
                t.al = t.al.filter(|a| a.iter().flatten().all(|v| v.is_finite()));
            }
        }
        // um pivô só em cada trecho
        let mut k = 0;
        while k < self.chaves.len() {
            let r = self.trecho(k);
            let c = self.chaves[k].i.c;
            k = r.end;
            self.mudar_pivo_em(r, c);
        }
        self.suavidade = if self.suavidade >= 60 { 60 } else { 30 };
        true
    }
}

// ------------------------------------------------------------------ a conta

const NUMEROS_DA_COR: usize = 10;

/// Opacidade e cor em números, para somar. A tinta e os filtros só andam reto.
fn numeros_da_cor(i: &Instancia) -> [f64; NUMEROS_DA_COR] {
    let c = &i.cor;
    [i.opacidade, c.brilho, c.forca, c.saturacao, c.canais[0], c.canais[1], c.canais[2], c.soma[0], c.soma[1], c.soma[2]]
}

fn com_numeros(i: &mut Instancia, v: [f64; NUMEROS_DA_COR]) {
    i.opacidade = v[0].clamp(0.0, 1.0);
    i.cor = Cor { brilho: v[1], forca: v[2].clamp(0.0, 1.0), saturacao: v[3], canais: [v[4], v[5], v[6]], soma: [v[7], v[8], v[9]], ..i.cor };
}

/// Quanto cada parte anda de `a` até `b`.
fn andaria(p: Parte, a: &Instancia, b: &Instancia) -> Vec<f64> {
    match p {
        Parte::Posicao => menos(b.p, a.p).to_vec(),
        Parte::Giro => vec![b.rot - a.rot],
        Parte::Tamanho => vec![b.sx - a.sx, b.sy - a.sy, b.inc - a.inc],
        Parte::Cor => numeros_da_cor(a).iter().zip(numeros_da_cor(b)).map(|(a, b)| b - a).collect(),
    }
}

/// O symbol no tempo `x` (0 a 1) do trecho de `a` a `b`, os dois em relação ao mesmo pai.
fn meio(a: &Instancia, b: &Instancia, tw: &Tween, x: f64) -> Instancia {
    // com `d`, a fração é a do caminho reto e o resto é somado depois
    let quanto = |c: &Curva| if c.d.is_empty() { (c.em(x), 0.0) } else { (x, c.em(x)) };
    let ((ep, sp), (er, sr), (et, st), (ec, sc)) = (quanto(&tw.pos), quanto(&tw.rot), quanto(&tw.tam), quanto(&tw.cor));
    let soma = |c: &Curva, k: usize, s: f64| c.d.get(k).map_or(0.0, |d| d * s);
    let p = match tw.cortado() {
        Some(c) => c.em(a.p, b.p, x),
        None if tw.pos.d.is_empty() => no_caminho(a.p, b.p, &tw.al, ep),
        None => mais(mix2(a.p, b.p, ep), [soma(&tw.pos, 0, sp), soma(&tw.pos, 1, sp)]),
    };
    let formato = if a.formato == b.formato { a.formato.clone() } else { entre(a, b, &[a.p], &[et], &Giro::default()).remove(0).formato };
    let (na, nb) = (numeros_da_cor(a), numeros_da_cor(b));
    let mut i = Instancia {
        p,
        rot: mix(a.rot, b.rot, er) + soma(&tw.rot, 0, sr),
        sx: mix(a.sx, b.sx, et) + soma(&tw.tam, 0, st),
        sy: mix(a.sy, b.sy, et) + soma(&tw.tam, 1, st),
        inc: mix(a.inc, b.inc, et) + soma(&tw.tam, 2, st),
        cor: a.cor.entre(&b.cor, ec.clamp(0.0, 1.0)),
        filtros: a.filtros.entre(&b.filtros, ec.clamp(0.0, 1.0)),
        formato,
        ..a.clone()
    };
    com_numeros(&mut i, std::array::from_fn(|k| mix(na[k], nb[k], ec) + soma(&tw.cor, k, sc)));
    i
}

/// `i`, que é levado por `de`, escrito em relação a `para`, no instante `f`. Não sai do lugar nem
/// perde as voltas do giro.
pub(crate) fn trocar_pai(camadas: &[Camada], i: &Instancia, para: Option<u64>, f: f64, resta: usize) -> Instancia {
    if i.pai == para {
        return i.clone();
    }
    let (d, p) = (Pai::em(camadas, i.pai, f, resta), Pai::em(camadas, para, f, resta));
    let n = d.para_fora(i);
    Instancia { pai: para, ..p.para_dentro(&n) }
}

/// `b` visto de dentro do pai de `a`, no instante de `b`: nada pula quando o pai muda.
fn no_pai_de(camadas: &[Camada], a: &ChaveTween, b: &ChaveTween, resta: usize) -> Instancia {
    trocar_pai(camadas, &b.i, a.i.pai, b.frame, resta)
}

/// O symbol no instante `f`, em relação a quem o leva ali.
fn no_lugar_dele(camadas: &[Camada], t: &Tweening, f: f64, resta: usize) -> Instancia {
    let i = t.antes_de(f).unwrap_or(0);
    let a = &t.chaves[i];
    match (&a.tween, t.segue(i)) {
        (Some(tw), Some(b)) if f > a.frame => meio(&a.i, &no_pai_de(camadas, a, b, resta), tw, (f - a.frame) / (b.frame - a.frame)),
        _ => a.i.clone(),
    }
}

/// O symbol da camada Tweening na cena. Antes do primeiro keyframe, depois de um vazio e depois do
/// fim de um pedaço ele não aparece; `sempre` = dizer mesmo assim onde estaria, para levar quem está preso nele.
pub(crate) fn na_cena(camadas: &[Camada], t: &Tweening, f: f64, sempre: bool, resta: usize) -> Option<Instancia> {
    let i = t.antes_de(f);
    if !sempre && i.is_none_or(|i| t.chaves[i].vazio || t.chaves[i].acabou(f)) {
        return None;
    }
    let i = i.unwrap_or(0);
    let l = no_lugar_dele(camadas, t, f, resta);
    let pai = Pai::em(camadas, l.pai, f, resta);
    let mut n = pai.para_fora(&l);
    // a animação de dentro
    let k = t.de_onde_conta(i);
    n.tocar_como(&k.i);
    (n.pai, n.base) = (None, None);
    Some(n)
}

/// Há quantos frames a animação de dentro está contando.
pub(crate) fn ha_quanto(t: &Tweening, f: f64) -> u32 {
    let k = t.de_onde_conta(t.antes_de(f).unwrap_or(0));
    (f as u32).saturating_sub(k.frame as u32)
}

impl Camada {
    pub fn tweening(&self) -> bool {
        self.tween.is_some()
    }
}

impl Projeto {
    /// O symbol da camada Tweening no instante `f`, como aparece na cena.
    pub fn tween_em(&self, camada: usize, f: f64) -> Option<Instancia> {
        na_cena(&self.camadas, self.camadas.get(camada)?.tween.as_ref()?, f, false, CORRENTE)
    }

    /// Como [`Self::tween_em`], mesmo onde ele está escondido.
    pub fn tween_sempre(&self, camada: usize, f: f64) -> Option<Instancia> {
        na_cena(&self.camadas, self.camadas.get(camada)?.tween.as_ref()?, f, true, CORRENTE)
    }

    /// Camada Tweening que nasce vazia (1.0): um keyframe vazio em `frame`, a bolinha vazia.
    pub fn nova_tweening_vazia(&mut self, abaixo: usize, frame: f64) -> usize {
        let n = self.camadas.iter().filter(|c| c.tweening()).count() + 1;
        let nome = (n..).map(|k| format!("Tweening {k}")).find(|x| self.camadas.iter().all(|c| c.nome != *x)).unwrap();
        let mut c = Camada::nova(self.novo_id(), nome);
        let centro = [self.largura as f64 / 2.0, self.altura as f64 / 2.0];
        c.tween = Some(Tweening { chaves: vec![ChaveTween { frame, i: Instancia::nova(0, centro), vazio: true, conta: true, fim: None, tween: None }], suavidade: 60 });
        let alvo = (abaixo + 1).min(self.camadas.len()).max(self.primeira_normal());
        self.camadas.insert(alvo, c);
        alvo
    }

    /// Keyframe vazio em `f`: o symbol some dali até o próximo keyframe. Os de depois ficam.
    pub fn chave_vazia(&mut self, camada: usize, f: f64) -> Option<usize> {
        if let Some(k) = self.vazia_fora_dos_pedacos(camada, f) {
            return Some(k);
        }
        let k = self.chave_nova(camada, f)?;
        let t = self.camadas[camada].tween.as_mut()?;
        let c = &mut t.chaves[k];
        let f = c.frame;
        (c.vazio, c.tween, c.fim) = (true, None, None);
        if k > 0 && !t.chaves[k - 1].vazio && t.chaves[k - 1].fim.is_none() {
            t.chaves[k - 1].fim = Some(f);
        }
        // o trecho de antes não anda até o nada
        if let Some(a) = k.checked_sub(1) {
            if let Some(tw) = t.chaves[a].tween.as_mut() {
                *tw = tw.velocidades();
            }
        }
        Some(k)
    }

    /// Onde não há tweening nenhum, um keyframe vazio novo (ou o que já está ali).
    fn vazia_fora_dos_pedacos(&mut self, camada: usize, f: f64) -> Option<usize> {
        let t = self.camadas.get_mut(camada)?.tween.as_mut()?;
        if let Some(k) = t.chave_em(f) {
            return t.chaves[k].vazio.then_some(k);
        }
        let a = t.antes_de(f)?;
        if !t.chaves[a].vazio && !t.chaves[a].acabou(f) {
            return None;
        }
        let nova = ChaveTween { frame: f, vazio: true, conta: false, fim: None, tween: None, ..t.chaves[a].clone() };
        t.chaves.insert(a + 1, nova);
        Some(a + 1)
    }

    /// O keyframe vazio em `f` volta a mostrar o symbol: até o próximo pedaço, ou até o fim.
    pub fn encher_de_novo(&mut self, camada: usize, f: f64) -> Option<usize> {
        let total = self.duracao() as f64;
        let k = self.vazia_fora_dos_pedacos(camada, f).or_else(|| self.chave_nova(camada, f))?;
        let t = self.camadas[camada].tween.as_mut()?;
        (t.chaves[k].vazio, t.chaves[k].tween) = (false, Some(Tween::default()));
        t.por_em_ordem(total);
        Some(k)
    }

    /// Corta em dois o tweening que está em `f`. O movimento continua exatamente o mesmo. Devolve o
    /// primeiro keyframe do segundo.
    pub fn cortar_tween(&mut self, camada: usize, f: f64, folga: f64) -> Option<usize> {
        let t = self.camadas.get(camada)?.tween.as_ref()?;
        let p = t.pedacos().into_iter().find(|p| f > p.ini + folga - 1e-9 && f < p.fim - folga + 1e-9)?;
        let fim = p.fim;
        let k = self.chave_nova(camada, f)?;
        let t = self.camadas[camada].tween.as_mut()?;
        // o primeiro termina num keyframe igual, em cima do fim dele
        let mut ultima = t.chaves[k].clone();
        (ultima.fim, ultima.conta) = (Some(ultima.frame), false);
        ultima.tween = ultima.tween.map(|w| w.velocidades());
        if t.segue(k).is_none() {
            t.chaves[k].fim = Some(fim);
        }
        t.chaves.insert(k, ultima);
        t.contar_por_pedaco();
        Some(k + 1)
    }

    /// Põe o symbol `simbolo` no keyframe em `f` (criado se preciso), no lugar em que ele foi
    /// desenhado: o centro de dentro vai para o mesmo ponto da cena. Um trecho novo, com tween.
    pub fn encher_chave(&mut self, camada: usize, f: f64, simbolo: u64) -> Option<usize> {
        let centro = self.centro_do_simbolo(simbolo);
        let total = self.duracao() as f64;
        let k = match self.vazia_fora_dos_pedacos(camada, f) {
            Some(k) => k,
            None => self.chave_nova(camada, f)?,
        };
        let t = self.camadas[camada].tween.as_mut()?;
        let conta = t.chaves[k].conta;
        let (fim, era_vazia) = (t.chaves[k].fim, t.chaves[k].vazio);
        t.chaves[k] = ChaveTween { frame: t.chaves[k].frame, i: Instancia::nova(simbolo, centro), vazio: false, conta: conta || k == 0, fim, tween: Some(Tween::default()) };
        // os keyframes seguintes, até o próximo vazio ou outro symbol, eram do trecho vazio
        // (só keyframes de nada): passam a mostrar este symbol, no mesmo lugar
        let mut j = k + 1;
        while j < t.chaves.len() && t.chaves[j].vazio && t.chaves[j].i.simbolo == 0 {
            let fr = t.chaves[j].frame;
            t.chaves[j] = ChaveTween { frame: fr, i: Instancia::nova(simbolo, centro), vazio: false, conta: false, fim: None, tween: Some(Tween::default()) };
            j += 1;
        }
        // o que já existe depois é outro tweening
        if let Some(n) = t.chaves.get(j).filter(|n| !n.vazio).map(|n| n.frame) {
            if j > k + 1 || (fim.is_none() && era_vazia) {
                t.chaves[j - 1].fim = Some(n);
            }
        }
        t.por_em_ordem(total);
        Some(k)
    }

    /// Uma camada normal inteira vira Tweening (1.0): os frames dela viram um symbol, que continua
    /// tocando por dentro, no mesmo lugar. Devolve o symbol.
    pub fn transformar_em_tweening(&mut self, camada: usize) -> Option<u64> {
        let c = self.camadas.get(camada)?;
        if c.background || c.tweening() || c.mascara.is_some() {
            return None;
        }
        let ate = self.duracao() as f64;
        let nome = c.nome.clone();
        let mut dentro = c.clone();
        dentro.id = self.novo_id();
        dentro.nome = crate::nomes::camada(1);
        dentro.distancia = Default::default();
        let s = self.adicionar_simbolo(&self.nome_livre_de(&nome), vec![dentro]);
        let centro = [self.largura as f64 / 2.0, self.altura as f64 / 2.0];
        let c = &mut self.camadas[camada];
        c.celulas.clear();
        c.lacos.clear();
        c.movimentos.clear();
        c.tween = Some(Tweening { chaves: vec![ChaveTween { frame: 0.0, i: Instancia::nova(s, centro), vazio: false, conta: true, fim: Some(ate), tween: Some(Tween::default()) }], suavidade: 60 });
        Some(s)
    }

    /// Camada Tweening nova acima de `abaixo`, com um keyframe em `frame`.
    pub fn nova_tweening(&mut self, abaixo: usize, i: Instancia, frame: f64) -> usize {
        let nome = self.simbolo(i.simbolo).map_or("Tweening".into(), |s| s.nome.clone());
        let ate = (self.duracao() as f64).max(frame.floor() + 1.0);
        let mut c = Camada::nova(self.novo_id(), nome);
        c.tween = Some(Tweening { chaves: vec![ChaveTween { frame, i: Instancia { pai: None, base: None, quem: 0, ..i }, vazio: false, conta: true, fim: Some(ate), tween: Some(Tween::default()) }], suavidade: 60 });
        let alvo = (abaixo + 1).min(self.camadas.len());
        self.camadas.insert(alvo, c);
        alvo
    }

    /// Garante um keyframe no instante `f`, sem mudar o movimento. Devolve o índice.
    pub fn chave_nova(&mut self, camada: usize, f: f64) -> Option<usize> {
        let f = f.clamp(0.0, 1e6);
        let t = self.camadas.get(camada)?.tween.as_ref()?;
        if let Some(i) = t.chave_em(f) {
            return Some(i);
        }
        // a agulha no fim ([`QUASE`]) é o fim mesmo
        let f = if (f - f.round()).abs() < QUASE * 2.0 { f.round() } else { f };
        let resta = CORRENTE;
        let Some(i) = t.antes_de(f) else {
            let segue = !t.chaves[0].vazio;
            let mut n = ChaveTween { frame: f, fim: None, ..t.chaves[0].clone() };
            n.tween = segue.then(Tween::default);
            let t = self.camadas[camada].tween.as_mut()?;
            t.chaves[0].conta = false;
            t.chaves.insert(0, n);
            return Some(0);
        };
        let a = &t.chaves[i];
        let pose = no_lugar_dele(&self.camadas, t, f, resta);
        // depois do fim, o pedaço cresce até ali; bem em cima do fim, não precisa
        let fim = a.fim.map(|x| if f > x + MESMO { (f.floor() + 1.0).min(t.chaves.get(i + 1).map_or(f64::MAX, |n| n.frame)) } else { x });
        let mut nova = ChaveTween { frame: f, i: pose, vazio: a.vazio, conta: false, fim, tween: a.tween.clone() };
        let mut daqui = a.tween.clone();
        match (&a.tween, t.segue(i)) {
            (Some(tw), Some(b)) => {
                let x = (f - a.frame) / (b.frame - a.frame);
                let fim = no_pai_de(&self.camadas, a, b, resta);
                let (mut u, mut v) = (tw.clone(), tw.clone());
                for p in Parte::TODAS {
                    let [c, d] = tw.parte(p).cortar(x, &andaria(p, &a.i, &fim));
                    (*u.parte_mut(p), *v.parte_mut(p)) = (c, d);
                }
                let inteiro = match (tw.cortado(), &tw.al) {
                    (Some(c), _) => Some(c.clone()),
                    (None, Some(al)) if tw.pos.d.is_empty() && !tw.pos.so_avanca() => Some(Corte { d: menos(fim.p, a.i.p), al: *al, pos: tw.pos.clone(), x: [0.0, 1.0], mostra: Curva::default() }),
                    _ => None,
                };
                (u.corte, v.corte) = (None, None);
                if let Some(c) = inteiro {
                    let m = mix(c.x[0], c.x[1], x);
                    u.corte = Some(Corte { x: [c.x[0], m], mostra: u.pos.clone(), ..c.clone() });
                    v.corte = Some(Corte { x: [m, c.x[1]], mostra: v.pos.clone(), ..c });
                    (u.al, v.al) = (None, None);
                } else if let Some(al) = &tw.al {
                    if !tw.pos.d.is_empty() {
                        (u.al, v.al) = (None, None);
                    } else {
                        let q = curva_de(a.i.p, fim.p, al);
                        let e = tw.pos.em(x);
                        if e > 1e-6 && e < 1.0 - 1e-6 {
                            let [l, r] = casteljau(&q, t_de(e, &tabela(&q)));
                            u.al = Some([menos(l[1], l[0]), menos(l[2], l[3])]);
                            v.al = Some([menos(r[1], r[0]), menos(r[2], r[3])]);
                        } else if e <= 0.5 {
                            u.al = None;
                        } else {
                            v.al = None;
                        }
                    }
                }
                (daqui, nova.tween) = (Some(u), Some(v));
            }
            (Some(tw), _) => {
                // depois do último: a mesma pose, sem o caminho curvo, que faria o symbol passear
                let tw = tw.velocidades();
                (daqui, nova.tween) = (Some(tw.clone()), Some(tw));
            }
            _ => {}
        }
        let t = self.camadas[camada].tween.as_mut()?;
        t.chaves[i].tween = daqui;
        t.chaves[i].fim = None;
        t.chaves.insert(i + 1, nova);
        Some(i + 1)
    }

    /// Põe o symbol em `i`, um lugar da cena, no instante `f`, criando o keyframe se preciso.
    pub fn por_no_tween(&mut self, camada: usize, f: f64, i: &Instancia) -> Option<usize> {
        let k = self.chave_nova(camada, f)?;
        let ch = &self.camadas[camada].tween.as_ref()?.chaves[k];
        let pai = ch.i.pai;
        let l = trocar_pai(&self.camadas, &Instancia { pai: None, base: None, ..i.clone() }, pai, ch.frame, CORRENTE);
        let t = self.camadas[camada].tween.as_mut()?;
        let c = &mut t.chaves[k];
        // os frames de dentro só mudam por quem os escolhe
        c.i = Instancia { modo: c.i.modo, ini: c.i.ini, volta: c.i.volta, vel: c.i.vel, parar: c.i.parar, ja: 0, quem: 0, ..l };
        let pivo = c.i.c;
        let r = t.trecho(k);
        if t.chaves[r.clone()].iter().any(|k| k.i.c != pivo) {
            t.mudar_pivo_em(r, pivo);
        }
        Some(k)
    }

    /// O trecho do keyframe `k` até o próximo, na cena: `n` lugares do pivô, com os das pontas.
    pub fn caminho_do_trecho(&self, camada: usize, k: usize, n: usize) -> Vec<P> {
        let Some(t) = self.camadas.get(camada).and_then(|c| c.tween.as_ref()) else { return Vec::new() };
        let (Some(a), Some(b)) = (t.chaves.get(k), t.segue(k)) else { return Vec::new() };
        // um nada antes do fim: em cima dele já vale o keyframe seguinte
        (0..n).filter_map(|i| self.tween_sempre(camada, mix(a.frame, b.frame - 1e-7, i as f64 / (n - 1).max(1) as f64)).map(|i| i.p)).collect()
    }

    /// Onde fica a bolinha que puxa o caminho do trecho: o meio da curva, na cena.
    pub fn meio_do_trecho(&self, camada: usize, k: usize) -> Option<P> {
        let t = self.camadas.get(camada)?.tween.as_ref()?;
        let (a, b) = (t.chaves.get(k)?, t.segue(k)?);
        let tw = a.tween.as_ref().filter(|_| !a.vazio)?;
        let fim = no_pai_de(&self.camadas, a, b, CORRENTE).p;
        let p = match tw.cortado() {
            Some(c) => c.em(a.i.p, fim, 0.5),
            None => tw.al.as_ref().map_or(mix2(a.i.p, fim, 0.5), |al| no_t(&curva_de(a.i.p, fim, al), 0.5)),
        };
        Some(aplicar(&matriz_do_sujeito(&self.camadas, a.i.pai, (a.frame + b.frame) / 2.0, CORRENTE), p))
    }

    /// Faz o meio do caminho do trecho passar pelo ponto `m` da cena (`None` = volta a ser reto).
    pub fn puxar_trecho(&mut self, camada: usize, k: usize, m: Option<P>, folga: f64) {
        let resta = CORRENTE;
        let Some(t) = self.camadas.get(camada).and_then(|c| c.tween.as_ref()) else { return };
        let (Some(a), Some(b)) = (t.chaves.get(k), t.segue(k)) else { return };
        let Some(tw) = &a.tween else { return };
        let al = m.and_then(|m| {
            // o pai no meio do trecho, que é quando a bolinha está ali
            let pai = matriz_do_sujeito(&self.camadas, a.i.pai, (a.frame + b.frame) / 2.0, resta);
            let m = aplicar(&inv(&pai)?, m);
            puxar_caminho(a.i.p, no_pai_de(&self.camadas, a, b, resta).p, m, folga)
        });
        // um pedaço de ida e volta cortado não tem caminho curvo
        let pos = if tw.pos.d.is_empty() || al.is_none() { tw.pos.clone() } else { Curva::default() };
        let tw = Tween { al, pos, corte: None, ..tw.clone() };
        self.camadas[camada].tween.as_mut().unwrap().chaves[k].tween = Some(tw);
    }

    /// Fim do trecho que começa no keyframe `k`, no lugar em que fica em relação a quem leva `k`.
    pub fn fim_do_trecho(&self, camada: usize, k: usize) -> Option<Instancia> {
        let t = self.camadas.get(camada)?.tween.as_ref()?;
        Some(no_pai_de(&self.camadas, t.chaves.get(k)?, t.segue(k)?, CORRENTE))
    }

    /// Que partes mudam no trecho do keyframe `k` até o próximo.
    pub fn o_que_muda(&self, camada: usize, k: usize) -> [bool; 4] {
        let (Some(a), Some(b)) = (self.camadas.get(camada).and_then(|c| c.tween.as_ref()).and_then(|t| t.chaves.get(k)), self.fim_do_trecho(camada, k)) else { return [false; 4] };
        let a = &a.i;
        let longe = |v: &[f64]| v.iter().any(|v| v.abs() > 1e-6);
        [
            longe(&andaria(Parte::Posicao, a, &b)) || a.p != b.p,
            longe(&andaria(Parte::Giro, a, &b)),
            longe(&andaria(Parte::Tamanho, a, &b)) || a.formato != b.formato,
            longe(&andaria(Parte::Cor, a, &b)) || a.cor != b.cor || a.filtros != b.filtros,
        ]
    }

    /// Leva para a camada `para` as velocidades e o movimento de outra, a partir do instante `f`.
    /// O symbol começa de onde está; os lugares, giros e tamanhos são os mesmos passos.
    pub fn colar_movimento(&mut self, para: usize, f: f64, de: &[ChaveTween]) -> bool {
        let (Some(primeiro), Some(aqui)) = (de.first(), self.tween_sempre(para, f)) else { return false };
        let Some(t) = self.camadas[para].tween.as_ref() else { return false };
        let pai = t.chaves[t.antes_de(f).unwrap_or(0)].i.pai;
        let aqui = trocar_pai(&self.camadas, &aqui, pai, f, CORRENTE);
        let (o, fim) = (&primeiro.i, f + de.last().unwrap().frame - primeiro.frame);
        let prop = |a: f64, b: f64, c: f64| if c.abs() < 1e-9 { a } else { a * b / c };
        let novas: Vec<ChaveTween> = de
            .iter()
            .map(|k| ChaveTween {
                frame: f + k.frame - primeiro.frame,
                vazio: k.vazio,
                conta: false,
                fim: k.fim.map(|x| f + x - primeiro.frame),
                tween: k.tween.clone(),
                i: Instancia {
                    p: mais(aqui.p, menos(k.i.p, o.p)),
                    rot: aqui.rot + k.i.rot - o.rot,
                    sx: prop(aqui.sx, k.i.sx, o.sx),
                    sy: prop(aqui.sy, k.i.sy, o.sy),
                    inc: aqui.inc + k.i.inc - o.inc,
                    opacidade: prop(aqui.opacidade, k.i.opacidade, o.opacidade).clamp(0.0, 1.0),
                    pai,
                    ..aqui.clone()
                },
            })
            .collect();
        let total = self.duracao() as f64;
        self.chave_nova(para, f);
        let t = self.camadas[para].tween.as_mut().unwrap();
        // o pedaço que recebe continua depois, com o que já tinha
        let meu = t.chave_em(f).and_then(|k| t.pedaco_da(k)).map(|p| t.pedacos().swap_remove(p));
        let segue = meu.as_ref().is_some_and(|p| t.chaves[p.r.clone()].iter().any(|k| k.frame > fim + MESMO));
        let mut novas = novas;
        if let (Some(u), Some(p)) = (novas.last_mut().filter(|u| !u.vazio), &meu) {
            u.fim = if segue { None } else { Some(p.fim.max(u.fim.unwrap_or(u.frame))) };
        }
        let conta = t.chave_em(f).filter(|&i| t.chaves[i].conta).map(|i| t.chaves[i].i.clone());
        t.chaves.retain(|k| k.frame < f - MESMO || k.frame > fim + MESMO);
        let i = t.chaves.partition_point(|k| k.frame < f);
        t.chaves.splice(i..i, novas);
        if let Some(q) = conta {
            let n = &mut t.chaves[i];
            n.i.tocar_como(&q);
            n.conta = true;
        }
        t.chaves[0].conta = true;
        t.por_em_ordem(total);
        true
    }
}

// ------------------------------------------------------------------ mexer em vários frames

/// Andar, girar e mudar o tamanho em volta de um ponto.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mexida {
    pub d: P,
    /// Graus.
    pub rot: f64,
    pub k: f64,
    /// Em volta de onde.
    pub o: P,
}

impl Mexida {
    pub fn nada(o: P) -> Self {
        Self { d: [0.0, 0.0], rot: 0.0, k: 1.0, o }
    }
    pub fn matriz(&self) -> M {
        let (s, c) = self.rot.to_radians().sin_cos();
        let (c, s) = (c * self.k, s * self.k);
        let o = self.o;
        [c, s, -s, c, o[0] + self.d[0] - (c * o[0] - s * o[1]), o[1] + self.d[1] - (s * o[0] + c * o[1])]
    }
    /// Só anda?
    pub fn so_anda(&self) -> bool {
        self.rot.rem_euclid(360.0) == 0.0 && self.k == 1.0
    }
    pub fn parada(&self) -> bool {
        self.d == [0.0, 0.0] && self.rot == 0.0 && self.k == 1.0
    }
    /// O symbol, num lugar da cena, depois da mexida.
    pub fn no(&self, i: &Instancia) -> Instancia {
        if self.parada() {
            return i.clone();
        }
        let formato = i.formato.clone();
        Instancia { p: aplicar(&self.matriz(), i.p), rot: i.rot + self.rot, sx: i.sx * self.k, sy: i.sy * self.k, formato, ..i.clone() }
    }
}

/// O keyframe `j` de `velhas` no lugar em que fica depois da mexida. `velhas` e `novas` são a cena
/// antes e depois, já com quem leva este symbol no lugar novo; `vai` diz que keyframes foram.
pub(crate) fn mexer_chaves(velhas: &[Camada], novas: &[Camada], t: &Tweening, vai: &dyn Fn(&ChaveTween) -> bool, s: &Mexida) -> Vec<ChaveTween> {
    let resta = CORRENTE;
    let m = s.matriz();
    let alca = |pai: Option<u64>, v: P, k: &ChaveTween| {
        let u = reta(&matriz_do_sujeito(velhas, pai, k.frame, resta), v);
        let u = if vai(k) { reta(&m, u) } else { u };
        inv(&matriz_do_sujeito(novas, pai, k.frame, resta)).map_or(u, |i| reta(&i, u))
    };
    t.chaves
        .iter()
        .enumerate()
        .map(|(j, k)| {
            let l = Pai::em(velhas, k.i.pai, k.frame, resta).para_fora(&k.i);
            let w = if vai(k) { s.no(&l) } else { l };
            let i = trocar_pai(novas, &Instancia { pai: None, ..w }, k.i.pai, k.frame, resta);
            let mut tween = k.tween.clone();
            if let Some(tw) = &mut tween {
                if tw.cortado().is_none() {
                    tw.corte = None;
                }
                if let (Some(al), Some(n)) = (&mut tw.al, t.chaves.get(j + 1)) {
                    *al = [alca(k.i.pai, al[0], k), alca(k.i.pai, al[1], n)];
                }
                if let [x, y] = tw.pos.d[..] {
                    tw.pos.d = alca(k.i.pai, [x, y], k).to_vec();
                }
                if let Some(c) = &mut tw.corte {
                    c.virar(|v| alca(k.i.pai, v, k));
                    c.mostra = tw.pos.clone();
                }
                if tw.tam.d.len() == 3 {
                    let z = |a: f64, b: f64| if b.abs() > 1e-12 { a / b } else { 1.0 };
                    tw.tam.d[0] *= z(i.sx, k.i.sx);
                    tw.tam.d[1] *= z(i.sy, k.i.sy);
                }
            }
            ChaveTween { i, tween, ..k.clone() }
        })
        .collect()
}

/// O mesmo movimento visto por outro pai: as alças e os pedaços somados mudam de lado.
pub(crate) fn alcas_noutro_pai(camadas: &[Camada], t: &Tweening, j: usize, para: Option<u64>) -> Option<Tween> {
    let resta = CORRENTE;
    let k = &t.chaves[j];
    let mut tw = k.tween.clone()?;
    let vale = tw.cortado().is_some();
    let troca = |f: f64, v: P| {
        let m = mul(&inv(&matriz_do_sujeito(camadas, para, f, resta)).unwrap_or(NADA), &matriz_do_sujeito(camadas, k.i.pai, f, resta));
        reta(&m, v)
    };
    tw.al = tw.al.zip(t.chaves.get(j + 1)).map(|(al, n)| [troca(k.frame, al[0]), troca(n.frame, al[1])]);
    if let [x, y] = tw.pos.d[..] {
        tw.pos.d = troca(k.frame, [x, y]).to_vec();
    }
    if let Some(c) = tw.corte.as_mut().filter(|_| vale) {
        c.virar(|v| troca(k.frame, v));
        c.mostra = tw.pos.clone();
    }
    Some(tw)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::{Celula, Historico};

    fn um_symbol(p: &mut Projeto, nome: &str, x: i32) -> u64 {
        let mut d = p.desenho_vazio();
        d.por(x, 10, [9, 9, 9, 255]);
        let id = p.adicionar_desenho(d);
        let c = p.camada_de_um_frame(Celula::com(id, 1));
        p.adicionar_simbolo(nome, c)
    }

    /// 1.0: a camada nasce vazia, cada trecho tem o seu symbol, e um keyframe vazio no meio faz
    /// ele sumir só até o próximo keyframe.
    #[test]
    fn tweening_vazia_com_um_symbol_por_trecho() {
        let mut p = Projeto::novo("t", 100, 60, 12);
        p.camadas[0].celulas.push(Celula::vazia(12));
        let c = p.nova_tweening_vazia(0, 0.0);
        let t = p.camadas[c].tween.as_ref().unwrap();
        assert!(t.vazia() && p.tween_em(c, 3.0).is_none() && p.camadas[c].nome == "Tweening 1");
        let (a, b) = (um_symbol(&mut p, "A", 5), um_symbol(&mut p, "B", 50));
        p.encher_chave(c, 0.0, a).unwrap();
        assert_eq!(p.tween_em(c, 3.0).map(|i| i.simbolo), Some(a));
        // o symbol fica no lugar em que foi desenhado
        assert_eq!(p.tween_em(c, 0.0).unwrap().p, p.centro_do_simbolo(a));
        // vazio no 4, outro symbol no 8
        p.chave_vazia(c, 4.0).unwrap();
        p.encher_chave(c, 8.0, b).unwrap();
        let qual = |p: &Projeto, f: f64| p.tween_em(c, f).map(|i| i.simbolo);
        assert_eq!([qual(&p, 2.0), qual(&p, 5.0), qual(&p, 9.0)], [Some(a), None, Some(b)]);
        let t = p.camadas[c].tween.as_ref().unwrap();
        assert_eq!((t.simbolos(), t.trecho(0), t.trecho(2)), (vec![a, b], 0..2, 2..3));
        // o symbol não anda de A até B
        p.chave_nova(c, 6.0);
        assert_eq!(qual(&p, 6.5), None);
        // apagar o symbol A deixa o trecho dele vazio; a camada continua
        p.apagar_simbolo(a);
        assert_eq!([qual(&p, 2.0), qual(&p, 9.0)], [None, Some(b)]);
        // e o arquivo aberto de novo não perde nada
        let mut q = p.clone();
        q.arrumar_simbolos();
        assert_eq!(q.camadas, p.camadas);
    }

    fn mesmo_lugar(a: &Option<Instancia>, b: &Option<Instancia>) -> bool {
        match (a, b) {
            (Some(a), Some(b)) => {
                let n = |i: &Instancia| [i.p[0], i.p[1], i.rot, i.sx * 100.0, i.sy * 100.0, i.inc, i.opacidade * 100.0, i.cor.brilho * 100.0];
                n(a).iter().zip(n(b)).all(|(x, y)| (x - y).abs() < 1e-3) && a.simbolo == b.simbolo && a.modo == b.modo
            }
            (None, None) => true,
            _ => false,
        }
    }

    /// O que aparece no instante: o lugar, e o quadro de dentro.
    fn ve(p: &Projeto, c: usize, f: f64) -> (Option<Instancia>, Option<u32>) {
        let i = p.tween_em(c, f);
        let q = i.as_ref().map(|i| i.quadro(5, ha_quanto(p.camadas[c].tween.as_ref().unwrap(), f)));
        (i, q)
    }

    fn iguais(p: &Projeto, q: &Projeto, c: usize, total: f64) {
        for n in 0..(total * 7.0) as usize {
            let f = n as f64 / 7.0;
            let (a, b) = (ve(p, c, f), ve(q, c, f));
            assert!(mesmo_lugar(&a.0, &b.0) && a.1 == b.1, "no {f}: {a:?} {b:?}");
        }
    }

    fn certo(t: &Tweening) {
        let v = t.pedacos();
        assert!(v.iter().all(|p| p.ini >= 0.0 && p.fim > p.ini && t.chaves[p.r.end - 1].fim.is_some()), "{v:?}");
        assert!(v.windows(2).all(|w| w[0].fim <= w[1].ini + 1e-6), "um em cima do outro: {v:?}");
        assert!(t.chaves.windows(2).all(|w| w[0].frame <= w[1].frame), "fora de ordem");
        let mut u = t.clone();
        u.por_em_ordem(0.0);
        let v = |t: &Tweening| t.chaves.iter().map(|k| (k.frame, k.fim, k.vazio)).collect::<Vec<_>>();
        assert_eq!(v(&u), v(t), "a lista já estava certa");
    }

    #[test]
    fn projeto_antigo_ganha_um_fim_e_aparece_igual() {
        let mut r = Acaso(77);
        for _ in 0..60 {
            let mut p = r.familia();
            if r.sim(0.5) {
                // um keyframe vazio no meio, como na 1.0
                p.camadas[0].tween.as_mut().unwrap().chaves[2].vazio = true;
            }
            let total = p.duracao();
            let mut q = p.clone();
            q.arrumar_simbolos();
            assert_eq!(q.duracao(), total);
            for c in 0..3 {

                iguais(&p, &q, c, total as f64);
                let t = q.camadas[c].tween.as_ref().unwrap();
                certo(t);
                assert_eq!(t.pedacos().last().unwrap().fim, total as f64);
            }
            // e já não cresce com o projeto
            let fim = |p: &Projeto| p.camadas[1].tween.as_ref().unwrap().pedacos().last().unwrap().fim;
            let outra = q.novo_id();
            q.camadas.push(Camada { celulas: vec![Celula::vazia(total as u16 + 9)], ..Camada::nova(outra, "longa") });
            assert_eq!((fim(&q), q.tween_em(1, total as f64 + 1.0)), (total as f64, None));
            let mut z = q.clone();
            z.arrumar_simbolos();
            assert_eq!(z.camadas, q.camadas, "abrir de novo não muda nada");
        }
    }

    #[test]
    fn cortar_nao_muda_o_movimento() {
        let mut r = Acaso(4242);
        for _ in 0..60 {
            let mut p = r.familia();
            p.arrumar_simbolos();
            let total = p.duracao() as f64;
            let (mut q, mut so_chaves) = (p.clone(), p.clone());
            for _ in 0..3 {
                let (c, f) = (r.n(0.0, 2.99) as usize, r.n(0.5, total - 0.5));
                let antes = q.camadas[c].tween.as_ref().unwrap().pedacos().len();
                let Some(k) = q.cortar_tween(c, f, 0.05) else { continue };
                so_chaves.chave_nova(c, f);
                let t = q.camadas[c].tween.as_ref().unwrap();
                certo(t);
                assert_eq!(t.pedacos().len(), antes + 1);
                assert!(t.chaves[k - 1].no_fim() && t.chaves[k].conta && t.chave_em(f) == Some(k));
            }
            for c in 0..3 {
                perto("igual a pôr um keyframe", pior(&so_chaves, &q, c, 120, total - 1e-3), 1e-6);
                perto("o mesmo movimento", pior(&p, &q, c, 120, total - 1e-3), 0.5);
            }
        }
    }

    #[test]
    fn cortar_e_exato_em_todas_as_velocidades() {
        let mut r = Acaso(31);
        for c in 0..6 {
            for curvo in [false, true] {
                let mut v: Vec<f64> = (0..400)
                    .map(|_| {
                        let mut tw = r.tween(curvo);
                        tw.pos = Curva::pronta(c);
                        let mut p = cena(vec![vec![chave(0.0, r.pose(), Some(tw)), chave(10.0, r.pose(), None)]]);
                        p.arrumar_simbolos();
                        let mut q = p.clone();
                        q.cortar_tween(0, r.n(0.3, 9.7), 0.05).unwrap();
                        pior(&p, &q, 0, 100, 10.0)
                    })
                    .collect();
                v.sort_by(f64::total_cmp);
                perto(PRONTAS[c], v[399], 0.1);
            }
        }
    }

    #[test]
    fn levar_esticar_e_mover_nunca_sobrepoem() {
        let mut r = Acaso(991);
        for _ in 0..60 {
            let mut p = cena(vec![r.chaves(true, 6, 0.2)]);
            p.arrumar_simbolos();
            for _ in 0..25 {
                let total = p.duracao() as f64;
                let t = p.camadas[0].tween.as_mut().unwrap();
                let v = t.pedacos();
                let k = r.n(0.0, v.len() as f64 - 0.01) as usize;
                match r.n(0.0, 7.99) as usize {
                    0 | 1 => {
                        p.cortar_tween(0, r.n(0.0, total), 0.05);
                    }
                    2 | 3 => {
                        let onde = r.n(-3.0, total + 5.0);
                        let meio = r.n(0.0, v[k].fim - v[k].ini - 1e-3);
                        let antes = ve(&p, 0, v[k].ini + meio).0;
                        let t = p.camadas[0].tween.as_mut().unwrap();
                        let ficou = t.levar_pedaco(k, onde);
                        let q = t.pedaco_em(ficou).unwrap();
                        assert!((t.pedacos()[q].fim - ficou - (v[k].fim - v[k].ini)).abs() < 1e-6, "o tamanho é o mesmo");
                        assert!(mesmo_lugar(&antes, &ve(&p, 0, ficou + meio).0), "o movimento vai junto");
                    }
                    4 => {
                        t.puxar_fim(k, r.n(0.0, total + 4.0), 0.05);
                    }
                    5 => {
                        t.puxar_comeco(k, r.n(-2.0, total), 0.05);
                    }
                    6 => {
                        let i = r.n(0.0, t.chaves.len() as f64 - 0.01) as usize;
                        t.mover_chave(i, r.n(-1.0, total + 2.0), 0.05);
                    }
                    _ => {
                        let i = r.n(0.0, t.chaves.len() as f64 - 0.01) as usize;
                        if v.len() > 1 || v[0].r.len() > 2 { t.tirar_chave(i); }
                    }
                }
                certo(p.camadas[0].tween.as_ref().unwrap());
            }
        }
    }

    #[test]
    fn puxar_o_fim_para_no_ultimo_keyframe_e_o_projeto_cresce() {
        let mut r = Acaso(5);
        let mut p = cena(vec![vec![chave(0.0, r.pose(), Some(Tween::default())), chave(3.0, r.pose(), None)]]);
        p.camadas[0].tween.as_mut().unwrap().por_em_ordem(8.0);
        let t = p.camadas[0].tween.as_mut().unwrap();
        assert_eq!(t.puxar_fim(0, 1.0, 0.05), 3.0, "para no último keyframe");
        assert_eq!((t.puxar_fim(0, 6.0, 0.05), t.chaves[1].frame), (6.0, 6.0), "em cima do fim, ele vai junto");
        t.mover_chave(1, 4.0, 0.05);
        assert_eq!((t.puxar_fim(0, 12.0, 0.05), t.chaves[1].frame, t.duracao()), (12.0, 4.0, 12));
        assert_eq!(p.duracao(), 12);
        // o End: um keyframe bem no fim, sem um frame a mais
        let k = p.chave_nova(0, 12.0 - QUASE).unwrap();
        let t = p.camadas[0].tween.as_mut().unwrap();
        assert_eq!((t.chaves[k].frame, t.chaves[k].no_fim(), t.duracao(), t.antes_de(12.0 - QUASE)), (12.0, true, 12, Some(k)));
        t.chaves[k].i.p = [7.0, 7.0];
        assert_eq!(p.tween_em(0, 12.0 - QUASE).unwrap().p, [7.0, 7.0]);
        assert_eq!((p.tween_em(0, 12.0), degrau(12.0 - QUASE, 12, 60)), (None, 12.0 - QUASE));
        // frames no fim do projeto não esticam; no meio, sim; e apagar encolhe
        let t = p.camadas[0].tween.as_mut().unwrap();
        t.abrir(12, 1);
        assert_eq!(t.duracao(), 12);
        t.abrir(5, 2);
        assert_eq!((t.duracao(), t.chaves[k].frame), (14, 14.0));
        t.fechar(5, 7);
        assert_eq!((t.duracao(), t.chaves[k].frame), (12, 12.0));
        t.fechar(11, 12);
        assert_eq!((t.duracao(), t.chaves.len(), t.chaves[k].frame), (11, 3, 11.0));
        certo(t);
        // keyframe depois do fim: o tweening cresce até ali
        p.chave_nova(0, 13.5);
        assert_eq!(p.duracao(), 14);
        certo(p.camadas[0].tween.as_ref().unwrap());
    }

    /// "Transformar em Tweening": a camada vira um symbol que toca igual, no mesmo lugar.
    #[test]
    fn transformar_camada_em_tweening() {
        let mut p = Projeto::novo("t", 100, 60, 12);
        let mut d = p.desenho_vazio();
        d.por(30, 20, [200, 0, 0, 255]);
        let id = p.adicionar_desenho(d);
        p.camadas[0].celulas = vec![Celula::com(id, 3), Celula::vazia(2)];
        let antes = p.camadas[0].clone();
        let s = p.transformar_em_tweening(0).unwrap();
        assert!(p.camadas[0].tweening() && p.camadas[0].celulas.is_empty());
        assert_eq!(p.simbolo(s).unwrap().camadas[0].celulas, antes.celulas);
        assert_eq!(p.tween_em(0, 2.0).unwrap().p, [50.0, 30.0]);
        assert!(p.transformar_em_tweening(0).is_none(), "já é Tweening");
    }

    struct Acaso(u64);
    impl Acaso {
        fn n(&mut self, a: f64, b: f64) -> f64 {
            self.0 = self.0 * 16807 % 2147483647;
            a + (b - a) * self.0 as f64 / 2147483647.0
        }
        fn sim(&mut self, p: f64) -> bool {
            self.n(0.0, 1.0) < p
        }
        fn pose(&mut self) -> Instancia {
            let mut i = Instancia::nova(1, [50.0, 25.0]);
            i.p = [self.n(-500.0, 2500.0), self.n(-500.0, 1500.0)];
            (i.rot, i.sx, i.sy, i.inc) = (self.n(-700.0, 700.0), self.n(0.2, 2.0), self.n(0.2, 2.0), self.n(-30.0, 30.0));
            (i.opacidade, i.cor.brilho) = (self.n(0.3, 0.7), self.n(-0.4, 0.4));
            i
        }
        fn curva(&mut self) -> Curva {
            if self.sim(0.6) {
                return Curva::pronta(self.n(0.0, 3.99) as usize);
            }
            Curva::simples(std::array::from_fn(|_| self.n(0.0, 1.0)))
        }
        fn tween(&mut self, curvo: bool) -> Tween {
            let al = curvo.then(|| std::array::from_fn(|_| std::array::from_fn(|_| self.n(-600.0, 600.0))));
            Tween { pos: self.curva(), rot: self.curva(), tam: self.curva(), cor: self.curva(), al, corte: None }
        }
        fn chaves(&mut self, curvo: bool, n: usize, para: f64) -> Vec<ChaveTween> {
            let mut f = 0.0;
            (0..n)
                .map(|k| {
                    if k > 0 {
                        f += self.n(1.0, 9.0);
                    }
                    let i = self.pose();
                    let tween = if self.sim(para) { None } else { let c = curvo && self.sim(0.6); Some(self.tween(c)) };
                    chave(f, i, tween)
                })
                .collect()
        }
        fn mexida(&mut self) -> Mexida {
            Mexida { d: [self.n(-900.0, 900.0), self.n(-700.0, 700.0)], rot: self.n(-400.0, 400.0), k: self.n(0.3, 2.5), o: [self.n(0.0, 1920.0), self.n(0.0, 1080.0)] }
        }
        /// Corpo, braço preso no corpo e mão presa no braço, às vezes solta no fim.
        fn familia(&mut self) -> Projeto {
            let mut v = [self.chaves(true, 5, 0.2), self.chaves(false, 5, 0.2), self.chaves(true, 5, 0.2)];
            for k in v.iter_mut().flatten() {
                let (troca, c) = (self.sim(0.3), if self.sim(0.5) { 4 } else { 5 });
                if let Some(t) = k.tween.as_mut().filter(|_| troca) {
                    (t.pos, t.rot, t.tam) = (Curva::pronta(c), Curva::pronta(c), Curva::pronta(c));
                }
            }
            let fim = v[0][4].frame;
            let mut p = cena(v.to_vec());
            p.chave_nova(0, self.n(0.5, fim - 0.5));
            assert!(prender(&mut p, 1, Some(0), self.n(0.0, 8.0)));
            assert!(prender(&mut p, 2, Some(1), self.n(1.0, 12.0)));
            if self.sim(0.5) {
                prender(&mut p, 2, None, self.n(13.0, 20.0));
            }
            p
        }
    }

    fn chave(frame: f64, i: Instancia, tween: Option<Tween>) -> ChaveTween {
        ChaveTween { frame, i, vazio: false, conta: frame == 0.0, fim: None, tween }
    }

    /// Uma camada Tweening para cada lista, de um symbol de 5 frames.
    fn cena(camadas: Vec<Vec<ChaveTween>>) -> Projeto {
        let mut p = Projeto::novo("t", 1920, 1080, 12);
        let dentro = p.camada_de_um_frame(Celula::vazia(5));
        let s = p.adicionar_simbolo("x", dentro);
        p.camadas.clear();
        for mut chaves in camadas {
            chaves.iter_mut().for_each(|k| k.i.simbolo = s);
            let id = p.novo_id();
            p.camadas.push(Camada { tween: Some(Tweening { chaves, suavidade: 60 }), ..Camada::nova(id, "T") });
        }
        p
    }

    fn prender(p: &mut Projeto, c: usize, pai: Option<usize>, f: f64) -> bool {
        let pai = pai.map(|k| p.camadas[k].id);
        p.prender(c, 0, pai, f)
    }
    fn ks(p: &Projeto, c: usize) -> &Vec<ChaveTween> {
        &p.camadas[c].tween.as_ref().unwrap().chaves
    }

    const K4: [P; 4] = [[-200.0, -200.0], [300.0, -200.0], [300.0, 250.0], [-200.0, 250.0]];

    fn longe(a: &Option<Instancia>, b: &Option<Instancia>) -> f64 {
        match (a, b) {
            (None, None) => 0.0,
            (Some(a), Some(b)) => K4.iter().map(|&q| { let d = menos(a.levar(q), b.levar(q)); d[0].hypot(d[1]) }).fold(0.0, f64::max),
            _ => 1e9,
        }
    }
    fn cores(a: &Option<Instancia>, b: &Option<Instancia>) -> f64 {
        let (Some(a), Some(b)) = (a, b) else { return 0.0 };
        numeros_da_cor(a).iter().zip(numeros_da_cor(b)).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max)
    }
    fn pior(a: &Projeto, b: &Projeto, c: usize, n: usize, fim: f64) -> f64 {
        (0..=n).map(|i| fim * i as f64 / n as f64).map(|f| longe(&a.tween_em(c, f), &b.tween_em(c, f))).fold(0.0, f64::max)
    }
    fn perto(nome: &str, v: f64, lim: f64) {
        assert!(v < lim, "{nome}: {v:e}");
    }

    #[test]
    fn passa_exato_por_todos_os_keyframes() {
        let mut r = Acaso(7);
        for _ in 0..300 {
            let p = cena(vec![r.chaves(true, 5, 0.2)]);
            for (i, k) in ks(&p, 0).iter().enumerate() {
                perto("no keyframe", longe(&p.tween_em(0, k.frame), &Some(k.i.clone())), 1e-6);
                if i > 0 && ks(&p, 0)[i - 1].tween.is_some() {
                    perto("chegando", longe(&p.tween_em(0, k.frame - 1e-9), &Some(k.i.clone())), 1e-3);
                }
            }
        }
        // sem tween, fica parado até o próximo; um vazio some, e não há tween para o nada
        let (a, b) = (r.pose(), r.pose());
        let mut p = cena(vec![vec![chave(0.0, a.clone(), None), chave(10.0, b.clone(), None)]]);
        assert!(longe(&p.tween_em(0, 9.99), &Some(a.clone())) == 0.0 && longe(&p.tween_em(0, 10.0), &Some(b)) == 0.0);
        let t = p.camadas[0].tween.as_mut().unwrap();
        t.chaves[0].tween = Some(Tween::default());
        t.chaves.insert(1, ChaveTween { vazio: true, ..chave(5.0, a.clone(), None) });
        assert!(longe(&p.tween_em(0, 4.9), &Some(a)) == 0.0 && p.tween_em(0, 6.0).is_none() && p.tween_em(0, 10.0).is_some());
        assert!(p.celula_viva(0, 6).is_none() && p.celula_viva(0, 2).unwrap().0.simbolos.len() == 1);
    }

    #[test]
    fn keyframe_novo_no_meio_nao_muda_o_movimento() {
        let mut r = Acaso(7);
        for t in 0..1500 {
            let curvo = t % 2 == 1;
            let mut v = r.chaves(curvo, 5, 0.2);
            if curvo {
                v.iter_mut().filter_map(|k| k.tween.as_mut()).for_each(|k| k.pos = Curva::pronta(t % 4));
            }
            let (a, fim) = (cena(vec![v.clone()]), v[4].frame);
            let mut b = a.clone();
            b.chave_nova(0, r.n(0.05, fim - 0.05));
            perto("reto ou curvo", pior(&a, &b, 0, 100, fim), if curvo { 0.5 } else { 0.01 });
        }
        // Passa e Quica, cortados três vezes
        for _ in 0..1500 {
            let mut v = || Curva::pronta(if r.sim(0.5) { 4 } else { 5 });
            let tw = Tween { pos: v(), rot: v(), tam: v(), cor: v(), al: None, corte: None };
            let a = cena(vec![vec![chave(0.0, r.pose(), Some(tw)), chave(10.0, r.pose(), None)]]);
            let mut b = a.clone();
            for _ in 0..3 {
                b.chave_nova(0, r.n(0.1, 9.9));
            }
            perto("ida e volta", pior(&a, &b, 0, 150, 10.0), 0.01);
            let cor = (0..=100).map(|i| i as f64 / 10.0).map(|f| cores(&a.tween_em(0, f), &b.tween_em(0, f))).fold(0.0, f64::max);
            perto("cor", cor, 1e-6);
        }
    }

    #[test]
    fn velocidades_prontas() {
        for i in 0..=1000 {
            let u = i as f64 / 1000.0;
            let q = |a: f64, b: f64| 7.5625 * (u - a / 2.75).powi(2) + b;
            let b = if u < 1.0 / 2.75 { q(0.0, 0.0) } else if u < 2.0 / 2.75 { q(1.5, 0.75) } else if u < 2.5 / 2.75 { q(2.25, 0.9375) } else { q(2.625, 0.984375) };
            perto("Quica", (Curva::pronta(5).em(u) - b).abs(), 1e-6);
        }
        let alto = (0..=1000).map(|i| Curva::pronta(4).em(i as f64 / 1000.0)).fold(0.0, f64::max);
        assert!(alto > 1.05 && Curva::pronta(4).em(1.0) == 1.0);
        assert!((0..6).all(|i| Curva::pronta(i).qual() == Some(i)));
    }

    #[test]
    fn o_giro_segue_o_dedo_e_virar_so_achata() {
        let mut r = Acaso(7);
        for _ in 0..200 {
            let (a, b) = (Instancia { rot: 0.0, ..r.pose() }, Instancia { rot: r.n(-2000.0, 2000.0), ..r.pose() });
            let certo = b.rot;
            let p = cena(vec![vec![chave(0.0, a, Some(Tween::default())), chave(10.0, b, None)]]);
            let (mut u, mut g) = (0.0, 0.0);
            for i in 1..=400 {
                let q = p.tween_em(0, i as f64 / 40.0).unwrap().rot;
                assert!((q - u).abs() < 10.0);
                g += q - u;
                u = q;
            }
            perto("voltas", (g - certo).abs(), 1e-6);
        }
        let reto = Instancia::nova(1, [0.0, 0.0]);
        let p = cena(vec![vec![chave(0.0, reto.clone(), Some(Tween::default())), chave(10.0, Instancia { sy: -1.0, ..reto }, None)]]);
        assert!((0..=100).all(|i| { let q = p.tween_em(0, i as f64 / 10.0).unwrap(); q.rot == 0.0 && q.inc == 0.0 && q.sx == 1.0 }));
    }

    #[test]
    fn no_caminho_curvo_constante_e_constante() {
        let mut r = Acaso(7);
        for _ in 0..300 {
            let mut q = |a: f64, b: f64| [r.n(a, b), r.n(a, b)];
            let (a, b, al) = (q(0.0, 2000.0), q(0.0, 1000.0), Some([q(-900.0, 900.0), q(-900.0, 900.0)]));
            let l = tabela(&curva_de(a, b, al.as_ref().unwrap()))[PASSOS];
            let mut p = a;
            for i in 1..=50 {
                let n = no_caminho(a, b, &al, i as f64 / 50.0);
                assert!((n[0] - p[0]).hypot(n[1] - p[1]) < l / 50.0 * 1.01);
                p = n;
            }
        }
        // puxar o meio passa pelo dedo
        let al = puxar_caminho([0.0, 0.0], [100.0, 0.0], [50.0, 80.0], 1.0);
        let m = no_t(&curva_de([0.0, 0.0], [100.0, 0.0], &al.unwrap()), 0.5);
        assert!((m[0] - 50.0).hypot(m[1] - 80.0) < 1e-9 && puxar_caminho([0.0, 0.0], [100.0, 0.0], [50.2, 0.3], 1.0).is_none());
    }

    #[test]
    fn prender_e_soltar_sem_pulos() {
        let mut r = Acaso(7);
        for _ in 0..400 {
            let mut c = cena(vec![r.chaves(true, 5, 0.2), r.chaves(false, 5, 0.2), r.chaves(true, 5, 0.2)]);
            assert!(prender(&mut c, 1, Some(0), r.n(0.0, 8.0)));
            let f = r.n(1.0, 20.0);
            let mut d = c.clone();
            assert!(prender(&mut d, 2, Some(1), f));
            for i in 0..40 {
                let g = f * i as f64 / 40.0;
                perto("antes nada muda", longe(&c.tween_em(2, g), &d.tween_em(2, g)), 0.5);
            }
            for k in ks(&d, 2) {
                perto("nos keyframes", longe(&c.tween_em(2, k.frame), &d.tween_em(2, k.frame)), 1e-5);
            }
        }
        for t in 0..600 {
            let mut c = cena(vec![r.chaves(false, 6, 0.0), r.chaves(false, 6, 0.0)]);
            for k in c.camadas.iter_mut().flat_map(|c| &mut c.tween.as_mut().unwrap().chaves) {
                k.tween = Some(Tween::com(Curva::pronta(t % 4)));
            }
            let f1 = r.n(3.0, 8.0);
            let f2 = f1 + r.n(2.0, 8.0);
            assert!(prender(&mut c, 1, Some(0), f1) && prender(&mut c, 1, None, f2));
            for f in [f1, f2].into_iter().chain(ks(&c, 1).iter().map(|k| k.frame)).filter(|f| *f > 1e-3) {
                perto("pegar e largar", longe(&c.tween_em(1, f - 1e-10), &c.tween_em(1, f)), 1e-3);
            }
            assert!(ks(&c, 1).iter().all(|k| k.frame < f2 - 1e-9 || k.i.pai.is_none()));
        }
    }

    #[test]
    fn preso_nao_escorrega_nem_perde_voltas_nem_faz_roda() {
        let mut r = Acaso(7);
        for _ in 0..200 {
            let mut p = cena(vec![r.chaves(false, 6, 0.0), vec![chave(0.0, r.pose(), None)]]);
            assert!(prender(&mut p, 1, Some(0), 3.0));
            let rel = |f: f64| mul(&inv(&p.tween_em(0, f).unwrap().matriz()).unwrap(), &p.tween_em(1, f).unwrap().matriz());
            let base = rel(3.0);
            for i in 0..31 {
                let m = rel(3.0 + 0.7 * i as f64);
                for q in K4 {
                    let d = menos(aplicar(&base, q), aplicar(&m, q));
                    perto("na mão", d[0].hypot(d[1]), 1e-4);
                }
            }
        }
        for _ in 0..600 {
            let mut pai = r.pose();
            (pai.sx, pai.sy) = (if r.sim(0.4) { -pai.sx } else { pai.sx }, if r.sim(0.4) { -pai.sy } else { pai.sy });
            let a = cena(vec![vec![chave(0.0, pai, None)], r.chaves(false, 5, 0.0)]);
            let mut b = a.clone();
            assert!(prender(&mut b, 1, Some(0), 3.0));
            perto("pai espelhado", pior(&a, &b, 1, 100, 3.0), 1e-3);
            for k in ks(&b, 1) {
                perto("giro", (b.tween_em(1, k.frame).unwrap().rot - a.tween_em(1, k.frame).unwrap().rot).abs() % 180.0, 1e-6);
            }
        }
        let mut p = cena(vec![r.chaves(true, 5, 0.2), r.chaves(false, 5, 0.2), r.chaves(true, 5, 0.2)]);
        assert!(prender(&mut p, 2, Some(1), 2.0) && prender(&mut p, 1, Some(0), 4.0));
        assert!(!prender(&mut p, 0, Some(2), 1.0) && !prender(&mut p, 2, Some(2), 1.0) && prender(&mut p, 2, Some(0), 9.0));
    }

    #[test]
    fn apagar_quem_leva_deixa_tudo_no_lugar() {
        let mut r = Acaso(5);
        for _ in 0..200 {
            let mut p = r.familia();
            let (a, antes) = (p.clone(), p.camadas.clone());
            let mut h = Historico::default();
            h.estrutura(&mut p, |p| drop(p.camadas.remove(1)));
            assert!(ks(&p, 1).iter().all(|k| k.i.pai.is_none_or(|id| id == p.camadas[0].id)));
            for k in ks(&p, 1) {
                perto("no lugar", longe(&p.tween_em(1, k.frame), &a.tween_em(2, k.frame)), 1e-5);
            }
            h.desfazer(&mut p);
            assert_eq!(p.camadas, antes);
        }
    }

    #[test]
    fn mudar_o_pivo_nao_tira_nada_do_lugar() {
        let mut r = Acaso(7);
        for _ in 0..300 {
            let mut p = r.familia();
            let a = p.clone();
            p.camadas[0].tween.as_mut().unwrap().mudar_pivo([r.n(-200.0, 200.0), r.n(-200.0, 200.0)]);
            // quem está preso continua igual visto da mão, que entre dois keyframes faz outra curva
            for k in ks(&a, 0) {
                perto("pivô", longe(&a.tween_em(0, k.frame), &p.tween_em(0, k.frame)), 1e-5);
            }
        }
    }

    #[test]
    fn por_no_lugar_poe_no_lugar() {
        let mut r = Acaso(9);
        for _ in 0..300 {
            let mut p = r.familia();
            let (f, c) = (r.n(0.0, 25.0), r.n(0.0, 2.99) as usize);
            let a = p.clone();
            let i = Instancia { simbolo: p.simbolos[0].id, ..r.pose() };
            p.mexer_no_frame(c, f, |v| v[0] = i.clone());
            perto("foi para onde pedi", longe(&p.tween_em(c, f), &Some(i)), 1e-5);
            assert!(p.camadas[c].tween.as_ref().unwrap().chave_em(f).is_some());
            for k in ks(&a, 0).iter().filter(|k| c != 0 && (k.frame - f).abs() > 0.1) {
                perto("o corpo não muda", longe(&p.tween_em(0, k.frame), &a.tween_em(0, k.frame)), 1e-9);
            }
        }
    }

    #[test]
    fn a_animacao_de_dentro_nao_pula_nos_keyframes() {
        let mut r = Acaso(3);
        let mut p = cena(vec![vec![chave(0.0, r.pose(), Some(Tween::default())), chave(9.0, r.pose(), None)]]);
        let dentro = |p: &Projeto, f: f64| { let (c, t) = p.celula_viva_em(0, f).unwrap(); c.simbolos[0].quadro(5, t) };
        let certo = |p: &Projeto| (0..20).all(|f| dentro(p, f as f64 + 0.4) == f % 5);
        assert!(certo(&p));
        p.chave_nova(0, 3.5);
        p.camadas[0].tween.as_mut().unwrap().mover_chave(1, 6.0, 0.05);
        assert!(certo(&p));
        // escolher o frame num keyframe vale dali em diante
        p.mexer_no_frame(0, 6.0, |v| v[0].ini = 0);
        assert!((0..6).all(|f| dentro(&p, f as f64) == f % 5) && (6..20).all(|f| dentro(&p, f as f64) == (f - 6) % 5));
        p.camadas[0].tween.as_mut().unwrap().tirar_chave(0);
        assert!((6..20).all(|f| dentro(&p, f as f64) == (f - 6) % 5));
    }

    fn desvio(a: &Projeto, b: &Projeto, c: usize, s: &Mexida, f: f64) -> f64 {
        let (Some(x), Some(y)) = (a.tween_em(c, f), b.tween_em(c, f)) else { return if a.tween_em(c, f).is_none() == b.tween_em(c, f).is_none() { 0.0 } else { 1e9 } };
        K4.iter().map(|&q| { let d = menos(aplicar(&s.matriz(), x.levar(q)), y.levar(q)); d[0].hypot(d[1]) }).fold(0.0, f64::max)
    }

    #[test]
    fn mover_a_cena_toda_e_so_um_pedaco() {
        let mut r = Acaso(7);
        for _ in 0..400 {
            let a = r.familia();
            let s = r.mexida();
            let mut b = a.clone();
            assert!(b.mexer_varios(&[0, 1, 2], None, &s, &mut |_, _| None));
            for c in 0..3 {
                for i in 0..70 {
                    perto("cena toda", desvio(&a, &b, c, &s, 0.37 * i as f64), 1e-3);
                }
                for k in ks(&a, c) {
                    perto("voltas", (b.tween_em(c, k.frame).unwrap().rot - a.tween_em(c, k.frame).unwrap().rot - s.rot).abs(), 1e-5);
                }
            }
            // só algumas camadas, só alguns frames
            let quais: Vec<usize> = (0..3).filter(|_| r.sim(0.5)).collect();
            let (x, y) = (r.n(0.0, 10.0) as u32, r.n(10.0, 25.0) as u32);
            let mut b = a.clone();
            b.mexer_varios(&quais, Some((x, y)), &s, &mut |_, _| None);
            for c in 0..3 {
                for k in ks(&a, c) {
                    if quais.contains(&c) && k.frame >= x as f64 && k.frame < y as f64 + 1.0 {
                        perto("os escolhidos", desvio(&a, &b, c, &s, k.frame), 1e-3);
                    } else {
                        perto("os outros", longe(&a.tween_em(c, k.frame), &b.tween_em(c, k.frame)), 1e-3);
                    }
                }
            }
            let mut b = a.clone();
            b.mexer_varios(&[0, 1, 2], None, &Mexida::nada([9.0, 9.0]), &mut |_, _| None);
            assert!((0..3).all(|c| pior(&a, &b, c, 60, 25.0) < 1e-6));
        }
    }

    #[test]
    fn copiar_movimento_repete_os_passos() {
        let mut r = Acaso(21);
        for _ in 0..100 {
            let mut p = cena(vec![r.chaves(true, 4, 0.2), vec![chave(0.0, r.pose(), Some(Tween::default()))]]);
            let de = ks(&p, 0).clone();
            let (inicio, f) = (p.tween_em(1, 0.0).unwrap(), r.n(0.0, 12.0));
            assert!(p.colar_movimento(1, f, &de));
            for i in 0..40 {
                let t = de[3].frame * i as f64 / 40.0;
                let (x, y) = (p.tween_em(0, t).unwrap(), p.tween_em(1, f + t).unwrap());
                let d = menos(menos(x.p, de[0].i.p), menos(y.p, inicio.p));
                perto("mesmos passos", d[0].hypot(d[1]) + (x.rot - de[0].i.rot - y.rot + inicio.rot).abs(), 1e-6);
            }
            assert!(ks(&p, 1).windows(2).all(|w| w[0].frame < w[1].frame));
        }
    }

    #[test]
    fn ritmo_do_video() {
        for fps in 1..=60u16 {
            for o in [30, 60] {
                let (video, cada) = ritmo(fps, o);
                assert!(video % fps as u32 == 0 && video / cada >= 20 && video / cada >= fps as u32);
            }
        }
        let l: Vec<(u32, u32)> = [8, 12, 15, 24, 25, 30].map(|f| (ritmo(f, 60).0, ritmo(f, 30).0 / ritmo(f, 30).1)).into();
        assert_eq!(l, [(56, 28), (60, 30), (60, 30), (48, 24), (50, 25), (60, 30)]);
        for q in 0..600u32 {
            for o in [30, 60] {
                let f = degrau(q as f64 / 5.0, 12, o);
                let atraso = q as f64 / 5.0 - f;
                assert!((-1e-5..0.2 + 1e-5).contains(&atraso) && (o == 30 || atraso.abs() < 1e-5));
            }
        }
    }

    #[test]
    fn vai_e_volta_do_json() {
        let mut r = Acaso(2);
        let p = r.familia();
        let j = serde_json::to_string(&p.camadas).unwrap();
        let mut q = p.clone();
        q.camadas = serde_json::from_str(&j).unwrap();
        assert!((0..3).all(|c| pior(&p, &q, c, 50, 25.0) < 1e-6) && p.usa_formato_5());
        assert_eq!(q.arrumar_simbolos(), 0);
        let ate = (p.duracao() as f64 - 1e-3).min(25.0);
        assert!((0..3).all(|c| pior(&p, &q, c, 50, ate) < 1e-6));
        // 1.0: apagar o symbol deixa as camadas Tweening dele vazias, prontas para outro
        let s = q.simbolos[0].id;
        let n = q.camadas.len();
        q.apagar_simbolo(s);
        assert_eq!(q.camadas.len(), n);
        assert!(q.camadas.iter().filter_map(|c| c.tween.as_ref()).all(|t| !t.simbolos().contains(&s)));
    }

    #[test]
    fn virar_frames_mostra_o_mesmo() {
        let mut r = Acaso(13);
        for _ in 0..60 {
            let a = r.familia();
            let mut b = a.clone();
            b.tween_em_frames(1);
            assert!(!b.camadas[1].tweening());
            for f in 0..a.duracao() {
                for c in 0..3 {
                    let ver = |p: &Projeto| p.celula_viva(c, f).and_then(|(x, t)| x.simbolos.first().map(|i| (i.clone(), i.quadro(5, t))));
                    let (x, y) = (ver(&a), ver(&b));
                    assert_eq!(x.as_ref().map(|x| x.1), y.as_ref().map(|x| x.1));
                    // a mão só é conferida nos frames em que tem keyframe: entre eles, o pai anda de frame em frame
                    if c != 2 {
                        perto("igual", longe(&x.map(|x| x.0), &y.map(|x| x.0)), 1e-5);
                    }
                }
            }
        }
    }
}
