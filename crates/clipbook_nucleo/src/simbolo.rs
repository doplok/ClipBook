//! Symbols: um desenho (ou animação) guardado na Biblioteca do projeto, que aparece na cena
//! por **instâncias**, como o Graphic do Adobe Animate.
//!
//! Uma instância guarda números, nunca pixels. O symbol tem o tamanho do canvas por dentro,
//! então toda a edição de frames e camadas vale também para ele. Do symbol para a tela a conta
//! é: formato → inclinação → tamanho → giro → lugar.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::aparencia::arrumar as arrumar_aparencia;
use crate::prender::celula_viva;
use crate::{Camada, Celula, Cor, DesenhoId, Filtros, Projeto};

type P = [f64; 2];
/// x0, y0, x1, y1.
pub type Caixa = [f64; 4];

/// Symbols um dentro do outro, no máximo.
pub const MAX_NIVEIS: usize = 5;
/// Pontos por lado da malha de Deformar.
pub const MALHA: usize = 4;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Simbolo {
    pub id: u64,
    pub nome: String,
    pub camadas: Vec<Camada>,
    /// Pasta da Biblioteca; `None` = fora delas.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pasta: Option<u64>,
}

/// Como a animação de dentro do symbol anda.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModoSimbolo {
    #[default]
    Repetir,
    UmaVez,
    Parado,
    /// Toca sempre: conta desde que o symbol apareceu, sem recomeçar quando a célula muda e mesmo
    /// dentro de um symbol parado (ver [`crate::clipe`]). Era o "Sozinho" até a 1.0.
    #[serde(rename = "sozinho")]
    Clipe,
}

/// Perspectiva ou deformação, em pixels de dentro do symbol. `caixa` é o retângulo a que os
/// pontos se referem (o conteúdo do symbol quando o formato foi criado).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Formato {
    /// Cantos: sup-esq, sup-dir, inf-dir, inf-esq.
    Perspectiva { caixa: Caixa, p: [P; 4] },
    /// Grade de 4×4 pontos, linha por linha.
    Malha { caixa: Caixa, p: Vec<P> },
    /// No caminho entre dois formatos de tipos diferentes: cada ponto do desenho vai direto do
    /// lugar em `a` ao lugar em `b`.
    Mistura { a: Option<Box<Formato>>, b: Option<Box<Formato>>, e: f64 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Instancia {
    pub simbolo: u64,
    /// Onde o pivô fica no canvas.
    pub p: P,
    /// O pivô dentro do symbol.
    pub c: P,
    /// Graus, sentido horário na tela.
    #[serde(default, skip_serializing_if = "zero")]
    pub rot: f64,
    #[serde(default = "um", skip_serializing_if = "e_um")]
    pub sx: f64,
    #[serde(default = "um", skip_serializing_if = "e_um")]
    pub sy: f64,
    /// Inclinação, em graus.
    #[serde(default, skip_serializing_if = "zero")]
    pub inc: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formato: Option<Formato>,
    #[serde(default = "um", skip_serializing_if = "e_um")]
    pub opacidade: f64,
    #[serde(default)]
    pub modo: ModoSimbolo,
    /// Frame de dentro em que começa. Pode passar do fim ou ser negativo: a conta dá a volta.
    #[serde(default)]
    pub ini: i32,
    /// Tocar ao contrário.
    #[serde(default)]
    pub volta: bool,
    /// Velocidade da animação de dentro, só em [`ModoSimbolo::Clipe`].
    #[serde(default = "um", skip_serializing_if = "e_um")]
    pub vel: f64,
    /// Um Clipe que para no último frame, em vez de repetir.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub parar: bool,
    #[serde(default, skip_serializing_if = "Cor::neutra")]
    pub cor: Cor,
    #[serde(default, skip_serializing_if = "Filtros::padrao")]
    pub filtros: Filtros,
    /// Identidade: a mesma cópia em todos os frames de uma camada normal. 0 = ainda não tem.
    #[serde(default, skip_serializing_if = "sem_numero")]
    pub quem: u64,
    /// Quem leva esta cópia: uma camada Tweening ou outra cópia ([`Instancia::quem`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pai: Option<u64>,
    /// Presa, numa camada normal: onde o pai estava quando esta instância foi posta no lugar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<[f64; 6]>,
    /// Frames na tela antes desta célula. Só em [`crate::celula_viva`].
    #[serde(skip)]
    pub ja: i32,
    /// O que ela mostrou até agora, se tem um Clipe dentro. Só em [`Projeto::celula_viva_nas`].
    #[serde(skip)]
    pub passado: crate::clipe::Passado,
}

fn zero(v: &f64) -> bool {
    *v == 0.0
}
fn sem_numero(v: &u64) -> bool {
    *v == 0
}
fn um() -> f64 {
    1.0
}
fn e_um(v: &f64) -> bool {
    *v == 1.0
}

fn mix(a: f64, b: f64, e: f64) -> f64 {
    a + (b - a) * e
}
fn mix2(a: P, b: P, e: f64) -> P {
    [mix(a[0], b[0], e), mix(a[1], b[1], e)]
}

pub fn cantos(c: &Caixa) -> [P; 4] {
    [[c[0], c[1]], [c[2], c[1]], [c[2], c[3]], [c[0], c[3]]]
}

pub fn unir(a: Option<Caixa>, b: Option<Caixa>) -> Option<Caixa> {
    match (a, b) {
        (Some(a), Some(b)) => Some([a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]),
        (a, b) => a.or(b),
    }
}

/// Coeficientes do quadrado 0..1 para quatro cantos livres (Heckbert, 1989).
pub fn homografia(q: &[P; 4]) -> [f64; 8] {
    let [[x0, y0], [x1, y1], [x2, y2], [x3, y3]] = *q;
    let (a1, a2, sx) = (x1 - x2, x3 - x2, x0 - x1 + x2 - x3);
    let (b1, b2, sy) = (y1 - y2, y3 - y2, y0 - y1 + y2 - y3);
    let d = a1 * b2 - a2 * b1;
    let (g, h) = if d.abs() < 1e-9 { (0.0, 0.0) } else { ((sx * b2 - a2 * sy) / d, (a1 * sy - sx * b1) / d) };
    [x1 - x0 + g * x1, x3 - x0 + h * x3, x0, y1 - y0 + g * y1, y3 - y0 + h * y3, y0, g, h]
}

/// Catmull-Rom que passa por `l`, em `s` (0 a 1).
fn passa(l: &[P; MALHA], s: f64) -> P {
    let g = s * (MALHA - 1) as f64;
    let k = (g.floor().max(0.0) as usize).min(MALHA - 2);
    let t = g - k as f64;
    let em = |i: isize, c: usize| match i {
        i if i < 0 => 2.0 * l[0][c] - l[1][c],
        i if i as usize >= MALHA => 2.0 * l[MALHA - 1][c] - l[MALHA - 2][c],
        i => l[i as usize][c],
    };
    let k = k as isize;
    let eixo = |c: usize| {
        let (p, q, r, s) = (em(k - 1, c), em(k, c), em(k + 1, c), em(k + 2, c));
        0.5 * (2.0 * q + (r - p) * t + (2.0 * p - 5.0 * q + 4.0 * r - s) * t * t + (3.0 * q - p - 3.0 * r + s) * t * t * t)
    };
    [eixo(0), eixo(1)]
}

fn malha(p: &[P], u: f64, v: f64) -> P {
    let mut col = [[0.0; 2]; MALHA];
    for (j, c) in col.iter_mut().enumerate() {
        let mut l = [[0.0; 2]; MALHA];
        l.copy_from_slice(&p[j * MALHA..(j + 1) * MALHA]);
        *c = passa(&l, u);
    }
    passa(&col, v)
}

impl Formato {
    /// Para onde vai o ponto `q` do symbol.
    pub fn em(&self, q: P) -> P {
        let uv = |c: &Caixa| [(q[0] - c[0]) / (c[2] - c[0]).max(1e-6), (q[1] - c[1]) / (c[3] - c[1]).max(1e-6)];
        match self {
            Formato::Perspectiva { caixa, p } => {
                let ([u, v], h) = (uv(caixa), homografia(p));
                let w = (h[6] * u + h[7] * v + 1.0).max(0.02);
                [(h[0] * u + h[1] * v + h[2]) / w, (h[3] * u + h[4] * v + h[5]) / w]
            }
            Formato::Malha { caixa, p } => {
                // o que foi desenhado fora da caixa depois segue em linha reta
                let [u, v] = uv(caixa);
                let (a, b) = (u.clamp(0.0, 1.0), v.clamp(0.0, 1.0));
                let o = malha(p, a, b);
                let mut r = o;
                for (fora, e) in [(u - a, [if u < 0.0 { 1e-3 } else { -1e-3 }, 0.0]), (v - b, [0.0, if v < 0.0 { 1e-3 } else { -1e-3 }])] {
                    if fora != 0.0 {
                        let d = malha(p, a + e[0], b + e[1]);
                        let k = fora / (e[0] + e[1]);
                        r = [r[0] + (d[0] - o[0]) * k, r[1] + (d[1] - o[1]) * k];
                    }
                }
                r
            }
            Formato::Mistura { a, b, e } => {
                let f = |x: &Option<Box<Formato>>| x.as_ref().map_or(q, |f| f.em(q));
                mix2(f(a), f(b), *e)
            }
        }
    }

    pub fn caixa(&self) -> Option<Caixa> {
        match self {
            Formato::Perspectiva { caixa, .. } | Formato::Malha { caixa, .. } => Some(*caixa),
            Formato::Mistura { a, b, .. } => a.as_ref().and_then(|f| f.caixa()).or(b.as_ref().and_then(|f| f.caixa())),
        }
    }

    pub fn pontos(&self) -> &[P] {
        match self {
            Formato::Perspectiva { p, .. } => p,
            Formato::Malha { p, .. } => p,
            Formato::Mistura { .. } => &[],
        }
    }

    /// Move um ponto de controle. Na perspectiva, um lugar que dobraria o desenho não vale.
    pub fn mover(&mut self, i: usize, q: P) {
        match self {
            Formato::Perspectiva { p, .. } if i < 4 => {
                let antes = p[i];
                p[i] = q;
                if !sem_dobra(p) {
                    p[i] = antes;
                }
            }
            Formato::Malha { p, .. } if i < p.len() => p[i] = q,
            _ => {}
        }
    }

    /// 4 cantos livres, começando do formato atual.
    pub fn perspectiva(atual: &Option<Formato>, caixa: Caixa) -> Formato {
        let caixa = atual.as_ref().and_then(|f| f.caixa()).unwrap_or(caixa);
        Formato::Perspectiva { caixa, p: cantos(&caixa).map(|q| forma(atual, q)) }
    }

    /// Grade de pontos, começando do formato atual.
    pub fn malha(atual: &Option<Formato>, caixa: Caixa) -> Formato {
        let caixa = atual.as_ref().and_then(|f| f.caixa()).unwrap_or(caixa);
        let n = (MALHA - 1) as f64;
        let p = (0..MALHA * MALHA).map(|i| forma(atual, [mix(caixa[0], caixa[2], (i % MALHA) as f64 / n), mix(caixa[1], caixa[3], (i / MALHA) as f64 / n)])).collect();
        Formato::Malha { caixa, p }
    }

    fn valido(&self) -> bool {
        match self {
            Formato::Perspectiva { .. } => true,
            Formato::Malha { p, .. } => p.len() == MALHA * MALHA,
            Formato::Mistura { a, b, .. } => [a, b].iter().all(|x| x.as_ref().is_none_or(|f| f.valido())),
        }
    }
}

pub fn forma(f: &Option<Formato>, q: P) -> P {
    f.as_ref().map_or(q, |f| f.em(q))
}

/// Os 4 cantos formam uma folha sem dobra?
pub fn sem_dobra(q: &[P; 4]) -> bool {
    let z = |i: usize| {
        let (a, b, c) = (q[i], q[(i + 1) % 4], q[(i + 2) % 4]);
        (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0])
    };
    let s = z(0);
    s.abs() > 1e-6 && (1..4).all(|i| z(i).abs() > 1e-6 && z(i).signum() == s.signum())
}

impl Instancia {
    /// Symbol no lugar, sem nenhuma mudança, com o pivô em `c`.
    pub fn nova(simbolo: u64, c: P) -> Self {
        Self { simbolo, p: c, c, rot: 0.0, sx: 1.0, sy: 1.0, inc: 0.0, formato: None, opacidade: 1.0, modo: ModoSimbolo::Repetir, ini: 0, volta: false, vel: 1.0, parar: false, passado: Default::default(), cor: Cor::default(), filtros: Filtros::default(), quem: 0, pai: None, base: None, ja: 0 }
    }

    /// Matriz [a, b, c, d, e, f] (x' = a·x + c·y + e; y' = b·x + d·y + f), sem o formato.
    pub fn matriz(&self) -> [f64; 6] {
        let (s, c) = self.rot.to_radians().sin_cos();
        let k = self.inc.to_radians().tan();
        let (ax, ay, bx, by) = (self.sx * c, self.sx * s, self.sx * k * c - self.sy * s, self.sx * k * s + self.sy * c);
        [ax, ay, bx, by, self.p[0] - ax * self.c[0] - bx * self.c[1], self.p[1] - ay * self.c[0] - by * self.c[1]]
    }

    /// Ponto do symbol (já com o formato) → canvas.
    pub fn levar(&self, q: P) -> P {
        let m = self.matriz();
        [m[0] * q[0] + m[2] * q[1] + m[4], m[1] * q[0] + m[3] * q[1] + m[5]]
    }

    /// Canvas → ponto do symbol (antes do formato).
    pub fn trazer(&self, q: P) -> P {
        let m = self.matriz();
        let d = m[0] * m[3] - m[1] * m[2];
        let d = if d.abs() < 1e-9 { 1e-9 } else { d };
        let (x, y) = (q[0] - m[4], q[1] - m[5]);
        [(m[3] * x - m[2] * y) / d, (m[0] * y - m[1] * x) / d]
    }

    /// Ponto do desenho → canvas, com tudo.
    pub fn em(&self, q: P) -> P {
        self.levar(forma(&self.formato, q))
    }

    /// Troca o pivô sem mexer no que aparece.
    pub fn com_pivo(&self, c: P) -> Self {
        Self { p: self.levar(c), c, ..self.clone() }
    }

    /// Tira giro, tamanho, inclinação e formato.
    pub fn restaurar(&mut self) {
        (self.rot, self.sx, self.sy, self.inc, self.formato) = (0.0, 1.0, 1.0, 0.0, None);
    }

    /// Frame de dentro que aparece quando a instância está na tela há `n` frames.
    pub fn quadro(&self, total: u32, n: u32) -> u32 {
        self.quadro_aos(total, n as i64 + if self.modo == ModoSimbolo::Clipe { self.ja as i64 } else { 0 })
    }

    /// Como [`Self::quadro`], com o tempo já contado.
    pub(crate) fn quadro_aos(&self, total: u32, n: i64) -> u32 {
        let t = total.max(1) as i64;
        let (c, n) = match self.modo {
            // o começo dá a volta antes, senão um Clipe que para já nasceria parado
            ModoSimbolo::Clipe => ((self.ini as i64).rem_euclid(t), (n as f64 * self.vel + 1e-9).floor() as i64),
            _ => (self.ini as i64, n),
        };
        let x = match self.modo {
            ModoSimbolo::Parado => return c.clamp(0, t - 1) as u32,
            _ if self.volta => c - n,
            _ => c + n,
        };
        let para = self.modo == ModoSimbolo::UmaVez || (self.modo == ModoSimbolo::Clipe && self.parar);
        (if para { x.clamp(0, t - 1) } else { x.rem_euclid(t) }) as u32
    }

    /// Como a animação de dentro toca é igual?
    pub fn toca_igual(&self, o: &Self) -> bool {
        (self.modo, self.ini, self.volta, self.vel, self.parar) == (o.modo, o.ini, o.volta, o.vel, o.parar)
    }

    /// A animação de dentro passa a tocar como em `o`.
    pub fn tocar_como(&mut self, o: &Self) {
        (self.modo, self.ini, self.volta, self.vel, self.parar) = (o.modo, o.ini, o.volta, o.vel, o.parar);
    }

    /// A mesma instância, `n` frames depois (a animação de dentro continua de onde estava).
    pub fn avancar(&mut self, n: u32) {
        if !matches!(self.modo, ModoSimbolo::Parado | ModoSimbolo::Clipe) {
            let n = n.min(i32::MAX as u32) as i32;
            self.ini = if self.volta { self.ini.saturating_sub(n) } else { self.ini.saturating_add(n) };
        }
    }

    /// Contorno da caixa do symbol no canvas (`n` pontos por lado).
    pub fn contorno(&self, caixa: &Caixa, n: usize) -> Vec<P> {
        let c = cantos(caixa);
        let n = if self.formato.is_none() { 1 } else { n };
        (0..4).flat_map(|k| (0..n).map(move |i| (k, i as f64 / n as f64))).map(|(k, t)| self.em(mix2(c[k], c[(k + 1) % 4], t))).collect()
    }
}

pub(crate) fn avancar_todas(v: &mut [Instancia], n: u32) {
    v.iter_mut().for_each(|i| i.avancar(n));
}

// ------------------------------------------------------------------ Inbetween

/// Para que lado o symbol gira de A a B.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lado {
    /// O mais curto; num empate de 180°, horário.
    #[default]
    Automatico,
    Horario,
    AntiHorario,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Giro {
    #[serde(default)]
    pub lado: Lado,
    /// Voltas a mais (só em Horário e Anti-horário).
    #[serde(default)]
    pub voltas: u32,
}

impl Giro {
    pub fn padrao(&self) -> bool {
        *self == Self::default()
    }

    /// Graus a girar de `a` até `b`.
    pub fn graus(&self, a: f64, b: f64) -> f64 {
        let mut d = (b - a).rem_euclid(360.0);
        if !(1e-6..=360.0 - 1e-6).contains(&d) {
            d = 0.0;
        }
        let extra = 360.0 * self.voltas as f64;
        match self.lado {
            Lado::Automatico if d > 180.0 + 1e-6 => d - 360.0,
            Lado::Automatico => d,
            Lado::Horario => d + extra,
            Lado::AntiHorario => (if d > 0.0 { d - 360.0 } else { 0.0 }) - extra,
        }
    }
}

/// Formato em cada fração do caminho.
fn parear(a: &Option<Formato>, b: &Option<Formato>, fracoes: &[f64]) -> Vec<Option<Formato>> {
    use Formato::{Malha, Perspectiva};
    if a == b {
        return vec![a.clone(); fracoes.len()];
    }
    let caixa = a.as_ref().and_then(|f| f.caixa()).or(b.as_ref().and_then(|f| f.caixa())).unwrap_or_default();
    let persp = |f: &Option<Formato>| match f {
        None => Some(cantos(&caixa)),
        Some(Perspectiva { caixa: c, p }) if *c == caixa => Some(*p),
        _ => None,
    };
    if let (Some(x), Some(y)) = (persp(a), persp(b)) {
        let v: Vec<[P; 4]> = fracoes.iter().map(|&e| std::array::from_fn(|i| mix2(x[i], y[i], e))).collect();
        if v.iter().all(sem_dobra) {
            return v.into_iter().map(|p| Some(Perspectiva { caixa, p })).collect();
        }
    }
    let grade = |f: &Option<Formato>| match f {
        None => Some(Formato::malha(&None, caixa).pontos().to_vec()),
        Some(Malha { caixa: c, p }) if *c == caixa => Some(p.clone()),
        _ => None,
    };
    if let (Some(x), Some(y)) = (grade(a), grade(b)) {
        return fracoes.iter().map(|&e| Some(Malha { caixa, p: x.iter().zip(&y).map(|(p, q)| mix2(*p, *q, e)).collect() })).collect();
    }
    let caixinha = |f: &Option<Formato>| f.clone().map(Box::new);
    fracoes.iter().map(|&e| Some(Formato::Mistura { a: caixinha(a), b: caixinha(b), e })).collect()
}

/// As instâncias entre A e B. `lugares` e `fracoes` são a posição do pivô e quanto do caminho
/// já foi andado em cada frame. A animação de dentro não anda aqui.
pub fn entre(a: &Instancia, b: &Instancia, lugares: &[P], fracoes: &[f64], giro: &Giro) -> Vec<Instancia> {
    let d = giro.graus(a.rot, b.rot);
    let formatos = parear(&a.formato, &b.formato, fracoes);
    lugares
        .iter()
        .zip(fracoes)
        .zip(formatos)
        .map(|((&p, &e), formato)| Instancia {
            p,
            rot: a.rot + d * e,
            sx: mix(a.sx, b.sx, e),
            sy: mix(a.sy, b.sy, e),
            inc: mix(a.inc, b.inc, e),
            opacidade: mix(a.opacidade, b.opacidade, e),
            cor: a.cor.entre(&b.cor, e),
            filtros: a.filtros.entre(&b.filtros, e),
            formato,
            ..a.clone()
        })
        .collect()
}

// ------------------------------------------------------------------ symbol e projeto

fn duracao(camadas: &[Camada]) -> u32 {
    camadas.iter().map(Camada::duracao).max().unwrap_or(0).max(1)
}

pub(crate) fn instancias(camadas: &[Camada]) -> impl Iterator<Item = &Instancia> {
    camadas.iter().flat_map(|c| {
        let nas_celulas = c.celulas.iter().flat_map(|x| &x.simbolos).chain(c.lacos.iter().flat_map(|l| l.ciclo.iter().flat_map(|p| &p.simbolos)));
        // um keyframe vazio de uma camada que nasceu vazia não tem symbol (0)
        nas_celulas.chain(c.tween.iter().flat_map(|t| t.chaves.iter().filter(|k| !(k.vazio && k.i.simbolo == 0)).map(|k| &k.i)))
    })
}

/// Roda `f` na lista de instâncias de cada célula e de cada passo de loop.
fn mexer_em_todas(camadas: &mut [Camada], mut f: impl FnMut(&mut Vec<Instancia>)) {
    for c in camadas {
        c.celulas.iter_mut().for_each(|x| f(&mut x.simbolos));
        c.lacos.iter_mut().for_each(|l| l.ciclo.iter_mut().for_each(|p| f(&mut p.simbolos)));
    }
}

impl Simbolo {
    pub fn duracao(&self) -> u32 {
        duracao(&self.camadas)
    }

    pub fn usa(&self, id: u64) -> bool {
        instancias(&self.camadas).any(|i| i.simbolo == id)
    }
}

impl Projeto {
    pub fn simbolo(&self, id: u64) -> Option<&Simbolo> {
        self.simbolos.iter().find(|s| s.id == id)
    }

    /// Guarda um symbol na Biblioteca (na frente dos outros) e devolve o id.
    pub fn adicionar_simbolo(&mut self, nome: &str, camadas: Vec<Camada>) -> u64 {
        let id = self.novo_id();
        self.simbolos.insert(0, Simbolo { id, nome: nome.into(), camadas, pasta: None });
        self.versao_formato = self.versao_formato.max(2);
        id
    }

    /// "Symbol 1", "Symbol 2"... o primeiro que não existe.
    /// `nome`, ou "nome 2", "nome 3"… se já houver um symbol com ele.
    pub fn nome_livre_de(&self, nome: &str) -> String {
        if self.simbolos.iter().all(|s| s.nome != nome) {
            return nome.to_string();
        }
        (2..).map(|n| format!("{nome} {n}")).find(|n| self.simbolos.iter().all(|s| s.nome != *n)).unwrap()
    }

    pub fn nome_livre(&self, base: &str) -> String {
        (1..).map(|n| format!("{base} {n}")).find(|n| self.simbolos.iter().all(|s| s.nome != *n)).unwrap()
    }

    /// Uma camada de um frame só, para um symbol novo.
    pub fn camada_de_um_frame(&mut self, celula: Celula) -> Vec<Camada> {
        let mut c = Camada::nova(self.novo_id(), crate::nomes::camada(1));
        c.celulas.push(celula);
        vec![c]
    }

    /// `quem` tem `id` dentro dele, em qualquer nível?
    pub fn contem_simbolo(&self, quem: u64, id: u64) -> bool {
        self.niveis_ate(quem, &|s| s == id, MAX_NIVEIS + 2)
    }

    fn niveis_ate(&self, quem: u64, f: &dyn Fn(u64) -> bool, resta: usize) -> bool {
        resta > 0 && self.simbolo(quem).is_some_and(|s| instancias(&s.camadas).any(|i| f(i.simbolo) || self.niveis_ate(i.simbolo, f, resta - 1)))
    }

    /// Quantos níveis de symbols existem de `id` para dentro (1 = só ele).
    fn altura(&self, id: u64, resta: usize) -> usize {
        if resta == 0 {
            return 1;
        }
        let filhos: BTreeSet<u64> = self.simbolo(id).map(|s| instancias(&s.camadas).map(|i| i.simbolo).collect()).unwrap_or_default();
        1 + filhos.into_iter().map(|f| self.altura(f, resta - 1)).max().unwrap_or(0)
    }

    /// O symbol e os de dentro dele respeitam o limite de níveis?
    pub(crate) fn cabe(&self, id: u64) -> bool {
        self.altura(id, MAX_NIVEIS + 1) <= MAX_NIVEIS
    }

    /// Quantos níveis existem por fora de `id`, contando com ele.
    fn profundidade(&self, id: u64, resta: usize) -> usize {
        if resta == 0 {
            return 1;
        }
        1 + self.simbolos.iter().filter(|s| s.usa(id)).map(|s| self.profundidade(s.id, resta - 1)).max().unwrap_or(0)
    }

    /// Dá para colocar `id` dentro de `dentro`, com `acima` níveis abertos?
    pub fn pode_conter(&self, dentro: u64, id: u64, acima: usize) -> bool {
        id != dentro && !self.contem_simbolo(id, dentro) && acima.max(self.profundidade(dentro, MAX_NIVEIS + 1)) + self.altura(id, MAX_NIVEIS + 1) <= MAX_NIVEIS
    }

    /// Em quantos lugares (frames) cada symbol aparece, na cena e dentro de outros.
    pub fn usos_dos_simbolos(&self) -> BTreeMap<u64, usize> {
        let mut m = BTreeMap::new();
        for c in self.camadas.iter().chain(self.simbolos.iter().flat_map(|s| &s.camadas)) {
            for cel in &c.celulas {
                let ids: BTreeSet<u64> = cel.simbolos.iter().map(|i| i.simbolo).collect();
                ids.into_iter().for_each(|id| *m.entry(id).or_default() += 1);
            }
            if let Some(t) = &c.tween {
                t.simbolos().into_iter().collect::<BTreeSet<_>>().into_iter().for_each(|id| *m.entry(id).or_default() += 1);
            }
        }
        m
    }

    /// Tira o symbol da Biblioteca e todas as instâncias dele.
    pub fn apagar_simbolo(&mut self, id: u64) {
        self.simbolos.retain(|s| s.id != id);
        self.tirar_instancias(&|i| i.simbolo == id);
        self.sem_listas_vazias();
    }

    /// Toda lista de camadas tem ao menos uma.
    fn sem_listas_vazias(&mut self) {
        let n = std::iter::once(&self.camadas).chain(self.simbolos.iter().map(|s| &s.camadas)).filter(|l| l.is_empty()).count();
        let mut novas: Vec<Camada> = (0..n).map(|_| Camada { celulas: vec![Celula::vazia(1)], ..Camada::nova(self.novo_id(), crate::nomes::camada(1)) }).collect();
        for l in std::iter::once(&mut self.camadas).chain(self.simbolos.iter_mut().map(|s| &mut s.camadas)).filter(|l| l.is_empty()) {
            l.extend(novas.pop());
        }
    }

    fn tirar_instancias(&mut self, sai: &dyn Fn(&Instancia) -> bool) {
        let listas = std::iter::once(&mut self.camadas).chain(self.simbolos.iter_mut().map(|s| &mut s.camadas));
        for l in listas {
            mexer_em_todas(l, |v| v.retain(|i| !sai(i)));
            // na camada Tweening, o trecho do symbol que sai fica vazio; a camada fica
            for t in l.iter_mut().filter_map(|c| c.tween.as_mut()) {
                for k in t.chaves.iter_mut().filter(|k| !(k.vazio && k.i.simbolo == 0) && sai(&k.i)) {
                    (k.vazio, k.tween, k.fim, k.i.simbolo) = (true, None, None, 0);
                }
            }
        }
    }

    /// Outro symbol, separado do primeiro (os desenhos também são copiados).
    pub fn duplicar_simbolo(&mut self, id: u64, nome: &str) -> Option<u64> {
        let mut camadas = self.simbolo(id)?.camadas.clone();
        self.separar_desenhos(&mut camadas, |_| true);
        Some(self.adicionar_simbolo(nome, camadas))
    }

    /// Troca por cópias os desenhos das camadas dadas que `quais` escolher.
    pub fn separar_desenhos(&mut self, camadas: &mut [Camada], quais: impl Fn(DesenhoId) -> bool) {
        let mut novos: BTreeMap<DesenhoId, DesenhoId> = BTreeMap::new();
        for c in camadas {
            let ids = c.celulas.iter_mut().map(|x| &mut x.desenho).chain(c.lacos.iter_mut().flat_map(|l| l.ciclo.iter_mut().map(|p| &mut p.desenho)));
            for id in ids.flatten().filter(|id| quais(**id)) {
                let novo = match novos.get(id) {
                    Some(n) => *n,
                    None => {
                        let Some(d) = self.desenhos.get(id).cloned() else { continue };
                        let n = self.adicionar_desenho(d);
                        novos.insert(*id, n);
                        n
                    }
                };
                *id = novo;
            }
        }
    }

    /// Retângulo de tudo o que o symbol mostra, em todos os frames.
    pub fn caixa_do_simbolo(&self, id: u64) -> Option<Caixa> {
        self.caixa_das_camadas(&self.simbolo(id)?.camadas, MAX_NIVEIS + 1, false)
    }

    fn caixa_das_camadas(&self, camadas: &[Camada], resta: usize, folga: bool) -> Option<Caixa> {
        let mut vistos = BTreeSet::new();
        let mut r = None;
        for (ci, c) in camadas.iter().enumerate().filter(|(_, c)| c.visivel) {
            let mut f = 0;
            if c.tweening() {
                for (cel, _) in (0..duracao(camadas)).filter_map(|f| celula_viva(camadas, ci, f)) {
                    r = unir(r, self.caixa_dos_simbolos(&cel, resta, folga));
                }
            }
            for cel in &c.celulas {
                if cel.imagem().is_none_or(|i| vistos.insert(i)) {
                    r = unir(r, self.caixa_do_desenho(cel));
                }
                if cel.simbolos.iter().any(|s| s.pai.is_some()) {
                    // quem é levado por outro symbol pode andar dentro de uma célula só
                    for (cel, _) in (f..f + cel.exposicao as u32).filter_map(|f| celula_viva(camadas, ci, f)) {
                        r = unir(r, self.caixa_dos_simbolos(&cel, resta, folga));
                    }
                } else {
                    r = unir(r, self.caixa_dos_simbolos(cel, resta, folga));
                }
                f += cel.exposicao as u32;
            }
        }
        r
    }

    pub(crate) fn caixa_do_desenho(&self, cel: &Celula) -> Option<Caixa> {
        let (id, d) = cel.imagem()?;
        let r = self.desenhos.get(&id)?.caixa()?;
        Some([(r.x0 as i64 + d[0] as i64) as f64, (r.y0 as i64 + d[1] as i64) as f64, (r.x1 as i64 + d[0] as i64) as f64, (r.y1 as i64 + d[1] as i64) as f64])
    }

    /// `folga` = contar também o que sombras e desfoques pintam em volta.
    fn caixa_dos_simbolos(&self, cel: &Celula, resta: usize, folga: bool) -> Option<Caixa> {
        if resta == 0 {
            return None;
        }
        cel.simbolos.iter().fold(None, |r, i| {
            let Some(c) = self.simbolo(i.simbolo).and_then(|s| self.caixa_das_camadas(&s.camadas, resta - 1, folga)) else { return r };
            let g = if folga { i.filtros.folga() } else { 0.0 };
            i.contorno(&c, 8).iter().fold(r, |r, p| unir(r, Some([p[0] - g, p[1] - g, p[0] + g, p[1] + g])))
        })
    }

    /// Retângulo de tudo o que aparece na célula.
    pub fn caixa_da_celula(&self, cel: &Celula) -> Option<Caixa> {
        unir(self.caixa_do_desenho(cel), self.caixa_dos_simbolos(cel, MAX_NIVEIS + 1, false))
    }

    /// Como [`Self::caixa_da_celula`], com o que os filtros pintam em volta.
    pub fn caixa_pintada(&self, cel: &Celula) -> Option<Caixa> {
        unir(self.caixa_do_desenho(cel), self.caixa_dos_simbolos(cel, MAX_NIVEIS + 1, true))
    }

    /// Centro do symbol, onde começa o pivô.
    pub fn centro_do_simbolo(&self, id: u64) -> P {
        let c = self.caixa_do_simbolo(id).unwrap_or([0.0, 0.0, self.largura as f64, self.altura as f64]);
        [(c[0] + c[2]) / 2.0, (c[1] + c[3]) / 2.0]
    }

    /// Muda as instâncias de uma célula. Num loop, vale para todas as voltas daquele passo.
    /// Um frame criado pelo Inbetween sai do movimento.
    pub fn mexer_simbolos(&mut self, camada: usize, celula: usize, f: impl FnOnce(&mut Vec<Instancia>)) {
        let c = &mut self.camadas[camada];
        let cel = &mut c.celulas[celula];
        cel.movimento = None;
        let mut novos = cel.simbolos.clone();
        f(&mut novos);
        novos.iter_mut().for_each(|s| s.ja = 0);
        c.por_simbolos(celula, novos);
    }

    /// Põe `i` em todos os frames que mostram o desenho `id` (vinculados, loops e frames do
    /// Inbetween), contando a partir da célula `de`. `tirar` = o desenho sai deles.
    pub fn instancia_no_desenho(&mut self, id: DesenhoId, i: &Instancia, de: (usize, usize), tirar: bool) {
        let d0 = self.camadas[de.0].celulas[de.1].desloc;
        let t0 = self.camadas[de.0].inicio_da_celula(de.1);
        for (ci, c) in self.camadas.iter_mut().enumerate() {
            let mut t = 0;
            for x in &mut c.celulas {
                let inicio = t;
                t += x.exposicao as u32;
                if x.desenho != Some(id) {
                    continue;
                }
                let mut nova = i.clone();
                nova.p = [i.p[0] + (x.desloc[0] - d0[0]) as f64, i.p[1] + (x.desloc[1] - d0[1]) as f64];
                if x.movimento.is_some() && ci == de.0 && inicio > t0 {
                    nova.avancar(inicio - t0);
                }
                x.simbolos.push(nova);
                if tirar {
                    (x.desenho, x.copia, x.desloc) = (None, false, [0, 0]);
                }
            }
            for p in c.lacos.iter_mut().flat_map(|l| &mut l.ciclo).filter(|p| p.desenho == Some(id)) {
                p.simbolos.push(i.clone());
                if tirar {
                    (p.desenho, p.copia) = (None, false);
                }
            }
        }
    }

    /// As duas células têm só um desenho, e é o mesmo (talvez em outro lugar)?
    pub fn desenhos_iguais(&self, camada: usize, a: usize, b: usize) -> bool {
        let c = &self.camadas[camada].celulas;
        if !c[a].simbolos.is_empty() || !c[b].simbolos.is_empty() {
            return false;
        }
        let (Some(x), Some(y)) = (c[a].desenho, c[b].desenho) else { return false };
        if x == y {
            return true;
        }
        let (Some(x), Some(y)) = (self.desenhos.get(&x), self.desenhos.get(&y)) else { return false };
        let (Some(r), Some(s)) = (x.caixa(), y.caixa()) else { return false };
        r.largura() == s.largura() && r.altura() == s.altura() && x.copiar_regiao(&r) == y.copiar_regiao(&s)
    }

    /// O desenho das duas células (veja [`Self::desenhos_iguais`]) vira um symbol só.
    pub fn iguais_para_simbolo(&mut self, camada: usize, a: usize, b: usize, nome: &str) -> Option<u64> {
        let c = &self.camadas[camada].celulas;
        let (x, y, cb) = (c[a].desenho?, c[b].desenho?, c[b].clone());
        let caixa = self.caixa_do_desenho(&c[a])?;
        let outra = self.caixa_do_desenho(&cb)?;
        let d = [c[a].desloc[0] as f64, c[a].desloc[1] as f64];
        let copia = self.desenhos.get(&x)?.clone();
        let dentro = self.adicionar_desenho(copia);
        let camadas = self.camada_de_um_frame(Celula::com(dentro, 1));
        let id = self.adicionar_simbolo(nome, camadas);
        let meio = |c: &Caixa| [(c[0] + c[2]) / 2.0, (c[1] + c[3]) / 2.0];
        let centro = [meio(&caixa)[0] - d[0], meio(&caixa)[1] - d[1]];
        let mut i = Instancia::nova(id, centro);
        i.p = meio(&caixa);
        self.instancia_no_desenho(x, &i, (camada, a), true);
        if y != x {
            i.p = meio(&outra);
            self.instancia_no_desenho(y, &i, (camada, b), true);
        }
        Some(id)
    }

    /// Nada desenhado nestas camadas?
    pub fn desenhos_vazios(&self, camadas: &[Camada]) -> bool {
        camadas.iter().flat_map(|c| &c.celulas).all(|x| x.simbolos.is_empty() && x.desenho.and_then(|d| self.desenhos.get(&d)).is_none_or(|d| d.esta_vazio()))
    }

    /// A célula tem uma coisa só: uma instância, sem desenho junto.
    pub fn so_um_simbolo(&self, cel: &Celula) -> Option<Instancia> {
        (cel.simbolos.len() == 1 && self.caixa_do_desenho(cel).is_none()).then(|| cel.simbolos[0].clone())
    }

    /// Leva as instâncias de `id` da camada para uma camada nova logo acima, com o mesmo tempo.
    pub fn simbolo_para_camada(&mut self, camada: usize, id: u64, nome: &str) -> usize {
        let alvo = self.nova_camada_acima(camada, nome);
        let c = &self.camadas[camada];
        let mut novas: Vec<Celula> = Vec::new();
        for (i, x) in c.celulas.iter().enumerate() {
            let mut simbolos: Vec<Instancia> = x.simbolos.iter().filter(|s| s.simbolo == id).cloned().collect();
            avancar_todas(&mut simbolos, c.decorrido(i));
            match novas.last_mut() {
                Some(u) if simbolos.is_empty() && u.simbolos.is_empty() && u.exposicao as u32 + x.exposicao as u32 <= crate::EXPOSICAO_MAX as u32 => u.exposicao += x.exposicao,
                // frame do meio de um Inbetween que só tem o symbol: o caminho vai junto
                _ => {
                    let movimento = x.movimento.filter(|_| !simbolos.is_empty() && x.desenho.is_none() && simbolos.len() == x.simbolos.len());
                    novas.push(Celula { simbolos, movimento, ..Celula::vazia(x.exposicao) });
                }
            }
        }
        let foi = |m: u64, v: &[Celula]| v.iter().any(|x| x.movimento == Some(m));
        let movimentos = c.movimentos.iter().filter(|m| foi(m.id, &novas)).cloned().collect();
        self.camadas[alvo].celulas = novas;
        self.camadas[alvo].movimentos = movimentos;
        let c = &mut self.camadas[camada];
        mexer_em_todas(std::slice::from_mut(c), |v| v.retain(|s| s.simbolo != id));
        c.celulas.iter_mut().filter(|x| !x.tem_conteudo()).for_each(|x| x.movimento = None);
        let celulas = &c.celulas;
        c.movimentos.retain(|m| foi(m.id, celulas));
        alvo
    }

    /// Leva as células `de..=ate` para dentro de um symbol novo. No lugar fica uma instância que
    /// toca a mesma coisa. Devolve o id.
    pub fn frames_para_simbolo(&mut self, camada: usize, de: usize, ate: usize, nome: &str) -> u64 {
        // por dentro, nada é levado por quem ficou de fora: o que aparece é o mesmo
        let ate = self.assar(camada, de, ate);
        let c = &self.camadas[camada];
        let mut dentro = Camada { celulas: c.celulas[de..=ate].to_vec(), movimentos: Vec::new(), ..Camada::nova(0, crate::nomes::camada(1)) };
        dentro.lacos = c.lacos.iter().filter(|l| dentro.celulas.iter().any(|x| x.laco.is_some_and(|n| n.id == l.id))).cloned().collect();
        dentro.celulas.iter_mut().for_each(|x| x.movimento = None);
        // um Clipe já tinha começado antes destes frames
        let totais: BTreeMap<u64, u32> = self.simbolos.iter().map(|s| (s.id, s.duracao())).collect();
        for (k, x) in dentro.celulas.iter_mut().enumerate() {
            for s in x.simbolos.iter_mut().filter(|s| s.modo == ModoSimbolo::Clipe) {
                let n = c.ha_quanto_tempo(de + k, s) - (c.inicio_da_celula(de + k) - c.inicio_da_celula(de)).min(c.ha_quanto_tempo(de + k, s));
                s.ini = s.quadro_aos(totais.get(&s.simbolo).copied().unwrap_or(1), n as i64) as i32;
            }
        }
        mexer_em_todas(std::slice::from_mut(&mut dentro), |v| v.iter_mut().for_each(|s| (s.quem, s.pai, s.base) = (0, None, None)));
        let total = dentro.duracao();
        let c = &mut self.camadas[camada];
        c.celulas.splice(de..=ate, [Celula::vazia(total.min(crate::EXPOSICAO_MAX as u32) as u16)]);
        c.arrumar_lacos();
        dentro.id = self.novo_id();
        // o que continua sendo usado fora ganha uma cópia
        let fora: BTreeSet<DesenhoId> = self.camadas.iter().flat_map(|c| c.desenhos_usados()).collect();
        let mut camadas = vec![dentro];
        self.separar_desenhos(&mut camadas, |id| fora.contains(&id));
        let id = self.adicionar_simbolo(nome, camadas);
        let centro = self.centro_do_simbolo(id);
        self.camadas[camada].celulas[de].simbolos = vec![Instancia::nova(id, centro)];
        id
    }

    /// Arquivo aberto do disco: tira instâncias sem symbol, estragadas ou que dariam voltas.
    /// Devolve quantas saíram.
    pub fn arrumar_simbolos(&mut self) -> usize {
        let ids: BTreeSet<u64> = self.simbolos.iter().map(|s| s.id).collect();
        let total = |p: &Self| instancias(&p.camadas).chain(p.simbolos.iter().flat_map(|s| instancias(&s.camadas))).count();
        let antes = total(self);
        self.tirar_instancias(&|i| !ids.contains(&i.simbolo) || i.formato.as_ref().is_some_and(|f| !f.valido()));
        for l in std::iter::once(&mut self.camadas).chain(self.simbolos.iter_mut().map(|s| &mut s.camadas)) {
            l.retain_mut(|c| c.tween.as_mut().is_none_or(|t| t.arrumar()));
            // até a 1.0.1 o tweening não dizia onde acabava: ia até o fim da animação
            let total = duracao(l) as f64;
            l.iter_mut().filter_map(|c| c.tween.as_mut()).for_each(|t| t.por_em_ordem(total));
        }
        self.sem_listas_vazias();
        let mut listas = std::mem::take(&mut self.simbolos);
        for l in std::iter::once(&mut self.camadas).chain(listas.iter_mut().map(|s| &mut s.camadas)) {
            mexer_em_todas(l, |v| v.iter_mut().for_each(|i| {
                arrumar_aparencia(&mut i.cor, &mut i.filtros);
                i.vel = if i.vel.is_finite() { i.vel.clamp(0.1, 8.0) } else { 1.0 };
                // na 0.9 quem prendia era a camada: cada symbol fica onde foi posto
                i.base = i.base.filter(|b| i.pai.is_some() && b.iter().all(|v| v.is_finite()));
            }));
            for k in l.iter_mut().filter_map(|c| c.tween.as_mut()).flat_map(|t| &mut t.chaves) {
                arrumar_aparencia(&mut k.i.cor, &mut k.i.filtros);
                k.i.vel = if k.i.vel.is_finite() { k.i.vel.clamp(0.1, 8.0) } else { 1.0 };
            }
        }
        for s in &mut listas {
            s.pasta = s.pasta.filter(|id| self.pastas.iter().any(|p| p.id == *id));
        }
        self.simbolos = listas;
        self.arrumar_presas(None, &[]);
        for id in ids {
            if self.contem_simbolo(id, id) || self.altura(id, MAX_NIVEIS + 1) > MAX_NIVEIS {
                if let Some(s) = self.simbolos.iter_mut().find(|s| s.id == id) {
                    mexer_em_todas(&mut s.camadas, |v| v.clear());
                    s.camadas.retain(|c| !c.tweening());
                }
            }
        }
        self.sem_listas_vazias();
        antes - total(self)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::{Desenho, Historico, Movimento, PontoCaminho};

    const CAIXA: Caixa = [100.0, 50.0, 320.0, 310.0];

    struct Acaso(u64);
    impl Acaso {
        fn n(&mut self, a: f64, b: f64) -> f64 {
            self.0 = (self.0 * 1103515245 + 12345) % 2147483648;
            a + (b - a) * self.0 as f64 / 2147483648.0
        }
        fn p(&mut self) -> P {
            [self.n(0.0, 700.0), self.n(0.0, 600.0)]
        }
        fn instancia(&mut self) -> Instancia {
            let c = [self.n(100.0, 320.0), self.n(50.0, 310.0)];
            let tipo = self.n(0.0, 3.0) as u32;
            let mut formato = match tipo {
                0 => None,
                1 => Some(Formato::perspectiva(&None, CAIXA)),
                _ => Some(Formato::malha(&None, CAIXA)),
            };
            if let Some(f) = &mut formato {
                for (i, q) in f.pontos().to_vec().into_iter().enumerate() {
                    f.mover(i, [q[0] + self.n(-60.0, 60.0), q[1] + self.n(-60.0, 60.0)]);
                }
            }
            let (rot, sx, sy, inc, op) = (self.n(-400.0, 400.0), self.n(0.3, 2.0), self.n(0.3, 2.0), self.n(-30.0, 30.0), self.n(0.1, 1.0));
            Instancia { rot, sx, sy, inc, opacidade: op, formato, p: self.p(), ..Instancia::nova(1, c) }
        }
    }

    fn pontos() -> Vec<P> {
        (0..25).map(|i| [mix(CAIXA[0], CAIXA[2], (i % 5) as f64 / 4.0), mix(CAIXA[1], CAIXA[3], (i / 5) as f64 / 4.0)]).collect()
    }
    fn dist(a: P, b: P) -> f64 {
        (a[0] - b[0]).hypot(a[1] - b[1])
    }
    fn longe(a: &Instancia, b: &Instancia) -> f64 {
        pontos().iter().map(|&q| dist(a.em(q), b.em(q))).fold(0.0, f64::max)
    }
    /// A, os do meio (em fração igual) e B, com o pivô de A.
    fn caminho(a: &Instancia, b: &Instancia, n: usize, g: &Giro) -> Vec<Instancia> {
        let b = b.com_pivo(a.c);
        let fr: Vec<f64> = (0..=n).map(|k| k as f64 / n as f64).collect();
        let lugares: Vec<P> = fr.iter().map(|&e| mix2(a.p, b.p, e)).collect();
        entre(a, &b, &lugares, &fr, g)
    }

    #[test]
    fn pontas_exatas_e_sem_salto() {
        let mut r = Acaso(5);
        for _ in 0..3000 {
            let (a, b) = (r.instancia(), r.instancia());
            let v = caminho(&a, &b, 1000, &Giro::default());
            assert!(longe(&v[0], &a) < 1e-6 && longe(&v[1000], &b) < 1e-6, "A e B exatos");
            assert!(longe(&v[0], &v[1]) < 8.0 && longe(&v[999], &v[1000]) < 8.0, "sem salto nas pontas");
        }
    }

    #[test]
    fn giro_pelo_lado_certo() {
        let mut r = Acaso(9);
        let g = |lado, voltas| Giro { lado, voltas };
        for _ in 0..20_000 {
            let (a, b) = (r.n(-900.0, 900.0), r.n(-900.0, 900.0));
            for (lado, voltas) in [(Lado::Automatico, 0), (Lado::Horario, 2), (Lado::AntiHorario, 1)] {
                let d = g(lado, voltas).graus(a, b);
                let resto = (a + d - b).rem_euclid(360.0);
                assert!(resto.min(360.0 - resto) < 1e-5, "termina em B");
                assert!(match lado {
                    Lado::Automatico => d.abs() <= 180.0 + 1e-6,
                    Lado::Horario => (720.0..1080.0).contains(&d),
                    Lado::AntiHorario => d <= -360.0 && d > -720.0,
                });
            }
        }
        assert_eq!(g(Lado::Automatico, 0).graus(0.0, 180.0), 180.0);
        assert_eq!(g(Lado::Automatico, 0).graus(180.0, 0.0), 180.0);
        assert_eq!(g(Lado::Automatico, 0).graus(10.0, 350.0), -20.0);
        assert_eq!(g(Lado::Horario, 0).graus(45.0, 45.0 - 1e-12), 0.0);
    }

    #[test]
    fn pivo_nao_mexe_no_desenho_e_o_toque_volta() {
        let mut r = Acaso(21);
        for _ in 0..5000 {
            let a = r.instancia();
            assert!(longe(&a, &a.com_pivo(r.p())) < 1e-6);
            let m = r.p();
            assert!(dist(a.levar(a.trazer(m)), m) < 1e-6);
        }
        // pêndulo: o que está no pivô não sai do lugar, e a distância até ele não muda
        let a = Instancia::nova(1, [200.0, 60.0]);
        let b = Instancia { rot: 70.0, ..a.clone() };
        for i in caminho(&a, &b, 20, &Giro::default()) {
            assert!(dist(i.em([200.0, 60.0]), [200.0, 60.0]) < 1e-9);
            assert!((dist(i.em([200.0, 300.0]), [200.0, 60.0]) - 240.0).abs() < 1e-9);
        }
        // B com outro pivô dá o mesmo movimento
        let b2 = b.com_pivo([300.0, 250.0]);
        for (x, y) in caminho(&a, &b, 20, &Giro::default()).iter().zip(caminho(&a, &b2, 20, &Giro::default())) {
            assert!(longe(x, &y) < 1e-6);
        }
    }

    #[test]
    fn de_b_para_a_e_o_contrario() {
        let mut r = Acaso(33);
        for _ in 0..300 {
            let (a, mut b) = (r.instancia(), r.instancia());
            b.c = a.c;
            if (Giro::default().graus(a.rot, b.rot).abs() - 180.0).abs() < 1e-3 {
                continue;
            }
            let (ida, mut volta) = (caminho(&a, &b, 12, &Giro::default()), caminho(&b, &a, 12, &Giro::default()));
            volta.reverse();
            for (x, y) in ida.iter().zip(&volta) {
                assert!(longe(x, y) < 1e-6);
            }
        }
    }

    #[test]
    fn perspectiva_nao_dobra_e_formatos_convertem() {
        let mut r = Acaso(41);
        for _ in 0..2000 {
            let (mut f, mut g) = (Formato::perspectiva(&None, CAIXA), Formato::perspectiva(&None, CAIXA));
            for i in 0..4 {
                let q = f.pontos()[i];
                f.mover(i, [q[0] + r.n(-150.0, 150.0), q[1] + r.n(-150.0, 150.0)]);
                g.mover(i, [q[0] + r.n(-150.0, 150.0), q[1] + r.n(-150.0, 150.0)]);
            }
            let fr: Vec<f64> = (0..=10).map(|k| k as f64 / 10.0).collect();
            for x in parear(&Some(f.clone()), &Some(g), &fr) {
                assert!(pontos().iter().all(|&q| forma(&x, q).iter().all(|v| v.is_finite() && v.abs() < 5000.0)));
            }
            // a malha que nasce de uma perspectiva passa pelos mesmos pontos de controle
            let m = Formato::malha(&Some(f.clone()), CAIXA);
            assert!(dist(m.em([CAIXA[0], CAIXA[1]]), f.em([CAIXA[0], CAIXA[1]])) < 1e-6);
        }
        // sem mexer nos pontos, nada muda, nem fora da caixa
        for f in [Formato::perspectiva(&None, CAIXA), Formato::malha(&None, CAIXA)] {
            for q in [[100.0, 50.0], [210.0, 99.0], [40.0, 400.0], [350.0, -20.0]] {
                assert!(dist(f.em(q), q) < 1e-6, "{q:?} {:?}", f.em(q));
            }
        }
        let mut f = Formato::perspectiva(&None, CAIXA);
        f.mover(0, [900.0, 900.0]);
        assert_eq!(f, Formato::perspectiva(&None, CAIXA), "um canto do outro lado não vale");
    }

    #[test]
    fn animacao_de_dentro() {
        let mut i = Instancia::nova(1, [0.0, 0.0]);
        let ve = |i: &Instancia| (0..7).map(|n| i.quadro(3, n)).collect::<Vec<_>>();
        assert_eq!(ve(&i), [0, 1, 2, 0, 1, 2, 0]);
        i.volta = true;
        assert_eq!(ve(&i), [0, 2, 1, 0, 2, 1, 0]);
        (i.modo, i.ini) = (ModoSimbolo::UmaVez, 2);
        assert_eq!(ve(&i), [2, 1, 0, 0, 0, 0, 0]);
        i.volta = false;
        i.ini = 1;
        assert_eq!(ve(&i), [1, 2, 2, 2, 2, 2, 2]);
        i.modo = ModoSimbolo::Parado;
        assert_eq!(ve(&i), [1; 7]);
        // avançar n e esperar n dão o mesmo
        for (modo, volta) in [(ModoSimbolo::Repetir, false), (ModoSimbolo::Repetir, true), (ModoSimbolo::UmaVez, false), (ModoSimbolo::UmaVez, true)] {
            let a = Instancia { modo, volta, ini: 1, ..i.clone() };
            let mut b = a.clone();
            b.avancar(4);
            assert!((0..9).all(|n| a.quadro(5, n + 4) == b.quadro(5, n)));
        }
    }

    /// Um symbol de 3 frames (um ponto em x = 1, 2, 3) na camada 0.
    fn projeto() -> (Projeto, u64) {
        let mut p = Projeto::novo("t", 32, 16, 12);
        let mut ids = Vec::new();
        for x in 1..4 {
            let mut d = Desenho::vazio(32, 16);
            d.por(x as i32, 2, [x as u8, 0, 0, 255]);
            ids.push(p.adicionar_desenho(d));
        }
        let mut camadas = p.camada_de_um_frame(Celula::com(ids[0], 1));
        camadas[0].celulas.extend([Celula::com(ids[1], 1), Celula::com(ids[2], 1)]);
        let s = p.adicionar_simbolo("Robô", camadas);
        p.camadas[0].celulas[0].simbolos = vec![Instancia::nova(s, p.centro_do_simbolo(s))];
        (p, s)
    }

    /// Frame de dentro em cada frame da camada 0.
    fn dentro(p: &Projeto) -> Vec<Option<u32>> {
        let c = &p.camadas[0];
        (0..c.duracao())
            .map(|f| {
                let i = c.celula_no_frame(f)?;
                let s = c.celulas[i].simbolos.first()?;
                Some(s.quadro(p.simbolo(s.simbolo)?.duracao(), c.decorrido(i) + f - c.inicio_da_celula(i)))
            })
            .collect()
    }

    #[test]
    fn a_animacao_continua_em_holds_copias_e_loops() {
        let seguida = |n: u32| (0..n).map(|k| Some(k % 3)).collect::<Vec<_>>();
        let (base, _) = projeto();
        assert_eq!(base.caixa_do_simbolo(base.simbolos[0].id), Some([1.0, 2.0, 4.0, 3.0]));
        // hold
        let mut p = base.clone();
        p.definir_exposicao(0, 0, 7);
        assert_eq!(dentro(&p), seguida(7));
        // duplicar no Iniciante (hold de 2) e no Avançado
        let mut p = base.clone();
        p.definir_exposicao(0, 0, 2);
        p.duplicar_em_todas(0, 2);
        assert_eq!(dentro(&p), seguida(4));
        p.duplicar_bloco(0, 1);
        assert_eq!(dentro(&p), seguida(6));
        // puxar a borda (loop de um frame), dividir e desagrupar
        let mut p = base.clone();
        let id = p.como_laco(0, 0);
        p.esticar_laco(0, id, 8);
        assert_eq!(dentro(&p), seguida(8));
        assert!(p.dividir_laco(0, 5));
        assert_eq!(dentro(&p), seguida(8), "dividir não muda nada");
        assert!(p.desagrupar(0, 0));
        assert_eq!(dentro(&p), seguida(8), "desagrupar não muda nada");
        // cortar um hold no meio
        let mut p = base.clone();
        p.definir_exposicao(0, 0, 6);
        p.inserir_vazio_em_todas(4);
        let mut certo = seguida(6);
        certo.insert(4, None);
        assert_eq!(dentro(&p), certo);
        // apagar um pedaço de um frame com symbol em outra camada conta como perder desenho
        p.nova_camada();
        assert!(p.apagar_em_todas(0, 1).is_ok());
    }

    #[test]
    fn desenhar_junto_e_loops_com_symbols() {
        let (mut p, s) = projeto();
        let (i, id) = p.preparar_para_desenhar(0, 0);
        assert_eq!((i, p.camadas[0].celulas[0].desenho, p.camadas[0].celulas[0].simbolos.len()), (0, Some(id), 1), "o desenho fica junto com o symbol");
        p.camadas[0].celulas.push(Celula::vazia(1));
        let l = p.criar_laco(0, 0, 1);
        p.esticar_laco(0, l, 5);
        p.mexer_simbolos(0, 1, |v| v.push(Instancia::nova(s, [5.0, 5.0])));
        assert_eq!(p.camadas[0].celulas.iter().map(|c| c.simbolos.len()).collect::<Vec<_>>(), [1, 1, 1, 1, 1], "todas as voltas");
        p.esticar_laco(0, l, 1);
        p.esticar_laco(0, l, 4);
        assert!(p.camadas[0].celulas.iter().all(|c| c.simbolos.len() == 1));
        let f = p.copiar_bloco(0, 0);
        let k = p.colar_bloco(0, 0, &f);
        assert_eq!(p.camadas[0].celulas[k].simbolos.len(), 1, "copiar e colar leva o symbol");
    }

    #[test]
    fn dentro_de_outro_mas_nunca_dele_mesmo() {
        let (mut p, s) = projeto();
        let dentro = |p: &mut Projeto, id: u64| {
            let camadas = p.camada_de_um_frame(Celula { simbolos: vec![Instancia::nova(id, [1.0, 1.0])], ..Celula::vazia(1) });
            p.adicionar_simbolo("fora", camadas)
        };
        let a = dentro(&mut p, s);
        assert!(!p.pode_conter(s, s, 1) && !p.pode_conter(s, a, 1) && p.contem_simbolo(a, s));
        let b = dentro(&mut p, a);
        let c = dentro(&mut p, b);
        let solto = p.camada_de_um_frame(Celula::vazia(1));
        let solto = p.adicionar_simbolo("solto", solto);
        assert!(p.pode_conter(solto, c, 1), "5 níveis");
        assert!(!p.pode_conter(solto, c, 2), "6 não");
        assert_eq!(p.arrumar_simbolos(), 0);
        // arquivo estragado: um symbol dentro dele mesmo não trava
        p.simbolos.iter_mut().find(|x| x.id == s).unwrap().camadas[0].celulas[0].simbolos.push(Instancia::nova(c, [0.0, 0.0]));
        assert!(p.caixa_do_simbolo(c).is_some());
        assert!(p.arrumar_simbolos() > 0);
        assert!(p.simbolos.iter().all(|x| !p.contem_simbolo(x.id, x.id)));
    }

    #[test]
    fn apagar_e_desfazer() {
        let (mut p, s) = projeto();
        let antes = (p.camadas.clone(), p.simbolos.clone());
        let mut h = Historico::default();
        assert_eq!(p.usos_dos_simbolos().get(&s), Some(&1));
        let novo = h.tudo(&mut p, |p| p.duplicar_simbolo(s, "Robô 2")).unwrap();
        assert!(p.simbolo(novo).unwrap().camadas[0].celulas[0].desenho != p.simbolo(s).unwrap().camadas[0].celulas[0].desenho, "desenhos separados");
        h.tudo(&mut p, |p| p.apagar_simbolo(s));
        assert!(p.camadas[0].celulas[0].simbolos.is_empty() && p.simbolos.len() == 1);
        assert!(h.desfazer(&mut p).unwrap().simbolos);
        h.desfazer(&mut p);
        assert_eq!((p.camadas.clone(), p.simbolos.clone()), antes);
    }

    #[test]
    fn frames_viram_um_symbol_animado() {
        let mut p = Projeto::novo("t", 8, 8, 12);
        p.camadas[0].celulas.clear();
        let ids: Vec<_> = (0..3)
            .map(|k| {
                let mut d = p.desenho_vazio();
                d.por(k as i32, 0, [0, 0, 0, 255]);
                p.adicionar_desenho(d)
            })
            .collect();
        p.camadas[0].celulas = vec![Celula::com(ids[0], 1), Celula::com(ids[1], 2), Celula::copia_de(ids[0]), Celula::com(ids[2], 1)];
        let s = p.frames_para_simbolo(0, 0, 1, "Anda");
        assert_eq!((p.camadas[0].duracao(), p.simbolo(s).unwrap().duracao()), (5, 3));
        assert_eq!(dentro(&p), [Some(0), Some(1), Some(2), None, None]);
        let d = p.simbolo(s).unwrap().camadas[0].celulas[0].desenho.unwrap();
        assert_ne!(d, ids[0], "o frame 4 ainda usa o desenho antigo");
        assert_eq!(p.desenhos[&d], p.desenhos[&ids[0]]);
    }

    #[test]
    fn inbetween_de_symbols() {
        let (mut p, s) = projeto();
        let a = p.camadas[0].celulas[0].simbolos[0].clone();
        let b = Instancia { p: [20.0, 10.0], rot: 90.0, sx: 2.0, opacidade: 0.5, ..a.clone() }.com_pivo([0.0, 0.0]);
        p.camadas[0].celulas.extend([Celula::vazia(4), Celula { simbolos: vec![b.clone()], ..Celula::vazia(1) }]);
        let pts = vec![PontoCaminho::em(a.p), PontoCaminho::em(b.com_pivo(a.c).p)];
        let m = Movimento { id: 50, pontos: pts, velocidade: [1.0 / 3.0, 1.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0], giro: Giro { lado: Lado::Horario, voltas: 1 }, ..Movimento::vazio() };
        p.criar_movimento(0, 0, 2, m, 4);
        let c = &p.camadas[0].celulas;
        assert_eq!((c.len(), c[0].simbolos[0].clone()), (6, a.clone()));
        let rot: Vec<f64> = c.iter().map(|x| x.simbolos[0].rot.round()).collect();
        assert_eq!(rot, [0.0, 90.0, 180.0, 270.0, 360.0, 90.0], "uma volta a mais, e B fica como estava");
        assert!((c[1].simbolos[0].opacidade - 0.9).abs() < 1e-6 && (c[1].simbolos[0].sx - 1.2).abs() < 1e-6);
        assert_eq!(dentro(&p), (0..6).map(|k| Some(k % 3)).collect::<Vec<_>>(), "a animação de dentro continua, inclusive em B");
        assert_eq!(p.camadas[0].pontas_do_movimento(50), Some((0, 5)));
        // symbols diferentes: só o lugar
        let outro = p.duplicar_simbolo(s, "x").unwrap();
        p.camadas[0].celulas[5].simbolos[0].simbolo = outro;
        let (ca, cb) = (p.centro_da_celula(0, 0).unwrap(), p.centro_da_celula(0, 5).unwrap());
        let m = Movimento { id: 51, pontos: vec![PontoCaminho::em(ca), PontoCaminho::em(cb)], velocidade: [1.0 / 3.0, 1.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0], giro: Giro::default(), ..Movimento::vazio() };
        p.criar_movimento(0, 0, 5, m, 4);
        let c = &p.camadas[0].celulas;
        assert!(c[1..5].iter().all(|x| x.simbolos[0].rot == 0.0 && x.simbolos[0].simbolo == s));
        let e = [c[2].simbolos[0].p[0] - a.p[0], c[2].simbolos[0].p[1] - a.p[1]];
        assert!(dist(e, [(cb[0] - ca[0]) * 0.4, (cb[1] - ca[1]) * 0.4]) < 0.01);
    }

    #[test]
    fn symbol_vai_para_camada_propria() {
        let (mut p, s) = projeto();
        p.preparar_para_desenhar(0, 0);
        p.camadas[0].celulas.push(Celula::vazia(3));
        p.duplicar_bloco(0, 0);
        assert!(p.so_um_simbolo(&p.camadas[0].celulas[0]).is_some(), "desenho em branco não conta");
        let k = p.simbolo_para_camada(0, s, "Robô");
        assert_eq!((k, p.camadas[1].duracao(), p.camadas[0].duracao()), (1, 5, 5));
        assert!(p.camadas[0].celulas.iter().all(|c| c.simbolos.is_empty()));
        assert_eq!(p.camadas[1].celulas.iter().map(|c| (c.simbolos.len(), c.exposicao)).collect::<Vec<_>>(), [(1, 1), (1, 1), (0, 3)]);
    }
}
