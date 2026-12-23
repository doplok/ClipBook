//! Inbetween com caminho: o desenho de A anda até o lugar de B por uma curva.
//!
//! Um frame criado é uma célula comum que aponta para o desenho de A com um
//! deslocamento ([`Celula::desloc`]): não gasta memória com pixels. Ao desenhar nele,
//! [`Projeto::separar_copia`] faz um desenho de verdade e ele sai do movimento.

use serde::{Deserialize, Serialize};

use crate::simbolo::{avancar_todas, entre};
use crate::{Camada, Celula, Giro, Instancia, ModoSimbolo, Projeto};

type P = [f64; 2];

/// Quantos frames dá para acrescentar de uma vez.
pub const MAX_FRAMES_MOVIMENTO: u32 = 60;
/// Pontos que se pode criar entre A e B.
pub const MAX_PONTOS: usize = 10;
/// Pedacinhos em que cada trecho é medido.
const PASSOS: usize = 256;

/// Ponto do caminho, em pixels do canvas. `e` e `s` são as alças de entrada e de saída,
/// relativas a `p`; as duas zeradas = canto reto.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PontoCaminho {
    pub p: P,
    #[serde(default)]
    pub e: P,
    #[serde(default)]
    pub s: P,
}

/// Como os frames criados foram feitos, para reabrir e mudar o caminho.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Movimento {
    pub id: u64,
    pub pontos: Vec<PontoCaminho>,
    /// Curva de tempo × distância, como a `cubic-bezier` do CSS, limitada a 0..1.
    pub velocidade: [f64; 4],
    /// Para que lado um symbol gira.
    #[serde(default, skip_serializing_if = "Giro::padrao")]
    pub giro: Giro,
    /// O symbol aponta para onde o caminho vai.
    #[serde(default, skip_serializing_if = "nao")]
    pub seguir: bool,
    /// Graus a mais, para um desenho que não foi feito virado para a direita.
    #[serde(default, skip_serializing_if = "zero")]
    pub girar_mais: f64,
    /// O symbol encolhe enquanto anda, como se fosse para longe.
    #[serde(default, skip_serializing_if = "nao")]
    pub encolher: bool,
    /// Giro e tamanho de A e B antes de seguir a curva ou encolher, para dar para voltar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub antes: Option<[[f64; 3]; 2]>,
}

fn nao(v: &bool) -> bool {
    !*v
}
fn zero(v: &f64) -> bool {
    *v == 0.0
}

/// Tamanho no fim do caminho de quem encolhe.
pub const FIM_DO_ENCOLHER: f64 = 0.35;

fn soma(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1]]
}
fn menos(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}
fn mix(a: P, b: P, t: f64) -> P {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}
fn dist(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Ponto de uma Bézier cúbica.
pub fn bezier(s: &[P; 4], t: f64) -> P {
    let u = 1.0 - t;
    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    let eixo = |k: usize| a * s[0][k] + b * s[1][k] + c * s[2][k] + d * s[3][k];
    [eixo(0), eixo(1)]
}

/// Corta a curva em `t` sem mudar a forma (De Casteljau).
fn cortar(s: &[P; 4], t: f64) -> ([P; 4], [P; 4]) {
    let (a, b, c) = (mix(s[0], s[1], t), mix(s[1], s[2], t), mix(s[2], s[3], t));
    let (d, e) = (mix(a, b, t), mix(b, c, t));
    let f = mix(d, e, t);
    ([s[0], a, d, f], [f, e, c, s[3]])
}

/// As curvas entre os pontos.
pub fn trechos(pts: &[PontoCaminho]) -> Vec<[P; 4]> {
    pts.windows(2).map(|w| [w[0].p, soma(w[0].p, w[0].s), soma(w[1].p, w[1].e), w[1].p]).collect()
}

/// Distância andada em cada pedacinho do caminho.
struct Regua {
    trechos: Vec<[P; 4]>,
    /// (distância, trecho, t)
    marcas: Vec<(f64, usize, f64)>,
}

impl Regua {
    fn nova(pts: &[PontoCaminho]) -> Self {
        let trechos = trechos(pts);
        let mut marcas = vec![(0.0, 0, 0.0)];
        let mut d = 0.0;
        for (i, s) in trechos.iter().enumerate() {
            let mut ant = s[0];
            for k in 1..=PASSOS {
                let t = k as f64 / PASSOS as f64;
                let p = bezier(s, t);
                d += dist(ant, p);
                ant = p;
                marcas.push((d, i, t));
            }
        }
        Self { trechos, marcas }
    }

    fn total(&self) -> f64 {
        self.marcas.last().map_or(0.0, |m| m.0)
    }

    /// Posição depois de andar a fração `f` da distância.
    fn em(&self, f: f64) -> P {
        if f <= 0.0 || self.total() == 0.0 {
            return self.trechos[0][0];
        }
        if f >= 1.0 {
            return self.trechos[self.trechos.len() - 1][3];
        }
        let alvo = f * self.total();
        let b = self.marcas.partition_point(|m| m.0 <= alvo).clamp(1, self.marcas.len() - 1);
        let (m, n) = (self.marcas[b - 1], self.marcas[b]);
        let k = if n.0 > m.0 { (alvo - m.0) / (n.0 - m.0) } else { 0.0 };
        let t0 = if m.1 == n.1 { m.2 } else { 0.0 };
        bezier(&self.trechos[n.1], t0 + (n.2 - t0) * k)
    }
}

/// Quanto do caminho já foi andado (0 a 1) na fração `x` do tempo.
pub fn andado(c: &[f64; 4], x: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let f = |a: f64, b: f64, t: f64| 3.0 * (1.0 - t) * (1.0 - t) * t * a + 3.0 * (1.0 - t) * t * t * b + t * t * t;
    let df = |a: f64, b: f64, t: f64| 3.0 * (1.0 - t) * (1.0 - t) * a + 6.0 * (1.0 - t) * t * (b - a) + 3.0 * t * t * (1.0 - b);
    // Newton, com a bisseção de rede
    let (mut lo, mut hi, mut t) = (0.0, 1.0, x);
    for _ in 0..60 {
        let e = f(c[0], c[2], t) - x;
        if e.abs() < 1e-10 {
            break;
        }
        if e > 0.0 { hi = t } else { lo = t }
        let d = df(c[0], c[2], t);
        let n = if d > 1e-6 { t - e / d } else { -1.0 };
        t = if n > lo && n < hi { n } else { (lo + hi) / 2.0 };
    }
    f(c[1], c[3], t).clamp(0.0, 1.0)
}

/// Posição de cada frame, de A a B, com `meio` frames entre eles.
pub fn posicoes(pts: &[PontoCaminho], velocidade: &[f64; 4], meio: u32) -> Vec<P> {
    let r = Regua::nova(pts);
    (0..=meio + 1).map(|k| r.em(andado(velocidade, k as f64 / (meio + 1) as f64))).collect()
}

/// Para onde o caminho vai (graus) em cada fração dele. Soma os passos curtos: pode dar voltas.
pub fn direcoes(pts: &[PontoCaminho], fracoes: &[f64]) -> Vec<f64> {
    const N: usize = 400;
    let r = Regua::nova(pts);
    let v: Vec<P> = (0..=N).map(|k| r.em(k as f64 / N as f64)).collect();
    let mut graus: Vec<Option<f64>> = Vec::with_capacity(N + 1);
    let mut ult: Option<f64> = None;
    for k in 0..=N {
        let d = menos(v[(k + 1).min(N)], v[k.saturating_sub(1)]);
        if d[0].hypot(d[1]) > 1e-6 {
            let g = d[1].atan2(d[0]).to_degrees();
            ult = Some(ult.map_or(g, |a| g + 360.0 * ((a - g) / 360.0).round()));
        }
        graus.push(ult);
    }
    // parado no começo: já virado para onde vai
    let primeiro = graus.iter().flatten().next().copied().unwrap_or(0.0);
    let em = |k: usize| graus[k.min(N)].unwrap_or(primeiro);
    fracoes
        .iter()
        .map(|f| {
            let x = f.clamp(0.0, 1.0) * N as f64;
            em(x as usize) + (em(x as usize + 1) - em(x as usize)) * x.fract()
        })
        .collect()
}

/// Lugar do caminho mais perto de `m`: (distância, trecho, t, ponto).
pub fn mais_perto(pts: &[PontoCaminho], m: P) -> (f64, usize, f64, P) {
    let mut melhor = (f64::INFINITY, 0, 0.5, m);
    for (i, s) in trechos(pts).iter().enumerate() {
        for k in 1..400 {
            let t = k as f64 / 400.0;
            let p = bezier(s, t);
            let d = dist(p, m);
            if d < melhor.0 {
                melhor = (d, i, t, p);
            }
        }
    }
    melhor
}

/// Cria um ponto no trecho `i`, em `t`, sem mudar o caminho. Devolve o índice dele.
pub fn adicionar_ponto(pts: &mut Vec<PontoCaminho>, i: usize, t: f64) -> usize {
    let (a, b) = cortar(&trechos(pts)[i], t);
    pts[i].s = menos(a[1], a[0]);
    pts[i + 1].e = menos(b[2], b[3]);
    pts.insert(i + 1, PontoCaminho { p: a[3], e: menos(a[2], a[3]), s: menos(b[1], b[0]) });
    i + 1
}

impl Movimento {
    /// Sem caminho nem opções.
    /// Leva o caminho inteiro pela matriz.
    pub(crate) fn passar(&mut self, m: &crate::prender::M) {
        for q in &mut self.pontos {
            (q.p, q.e, q.s) = (crate::prender::aplicar(m, q.p), crate::prender::reta(m, q.e), crate::prender::reta(m, q.s));
        }
    }

    pub fn vazio() -> Self {
        Self { id: 0, pontos: Vec::new(), velocidade: crate::VEL_CONSTANTE, giro: Giro::default(), seguir: false, girar_mais: 0.0, encolher: false, antes: None }
    }
}

impl Movimento {
    /// O giro e o tamanho que A e B voltam a ter se o movimento deixar de seguir a curva ou de
    /// encolher. O que foi mudado à mão depois vale mais que o guardado.
    pub fn antes_de_hoje(&self, a: &Instancia, b: &Instancia) -> Option<[[f64; 3]; 2]> {
        let [mut p, mut q] = self.antes?;
        let igual = |x: f64, y: f64| (x - y).abs() < 1e-6;
        let k = if self.encolher { FIM_DO_ENCOLHER } else { 1.0 };
        let b_era = if self.encolher { p } else { q };
        if !self.seguir {
            (p[0], q[0]) = (a.rot, b.rot);
        }
        if !igual(b.sx, b_era[1] * k) || !igual(b.sy, b_era[2] * k) {
            (q[1], q[2]) = (b.sx, b.sy);
        }
        (p[1], p[2]) = (a.sx, a.sy);
        Some([p, q])
    }
}

impl PontoCaminho {
    pub fn em(p: P) -> Self {
        Self { p, ..Default::default() }
    }

    pub fn reto(&self) -> bool {
        self.e == [0.0; 2] && self.s == [0.0; 2]
    }

    /// Leva uma alça até `ate`; a outra gira junto e fica do comprimento que tinha.
    pub fn puxar_alca(&mut self, entrada: bool, ate: P) {
        let nova = menos(ate, self.p);
        let n = nova[0].hypot(nova[1]).max(1e-9);
        let outra = if entrada { &mut self.s } else { &mut self.e };
        let l = outra[0].hypot(outra[1]);
        *outra = [-nova[0] / n * l, -nova[1] / n * l];
        *(if entrada { &mut self.e } else { &mut self.s }) = nova;
    }
}

/// Troca o ponto `i` entre canto reto e curva.
pub fn alternar_curva(pts: &mut [PontoCaminho], i: usize) {
    if !pts[i].reto() {
        (pts[i].e, pts[i].s) = ([0.0; 2], [0.0; 2]);
        return;
    }
    let (a, p, b) = (pts[i - 1].p, pts[i].p, pts[i + 1].p);
    let d = menos(b, a);
    let n = d[0].hypot(d[1]);
    let d = if n > 0.0 { [d[0] / n, d[1] / n] } else { [1.0, 0.0] };
    let (l1, l2) = (dist(p, a) / 3.0, dist(p, b) / 3.0);
    pts[i].e = [-d[0] * l1, -d[1] * l1];
    pts[i].s = [d[0] * l2, d[1] * l2];
}

impl Camada {
    pub fn movimento(&self, id: u64) -> Option<&Movimento> {
        self.movimentos.iter().find(|m| m.id == id)
    }

    /// As células de A e B de um movimento que já existe.
    pub fn pontas_do_movimento(&self, id: u64) -> Option<(usize, usize)> {
        let e = |c: &Celula| c.movimento == Some(id);
        let a = self.celulas.iter().position(e)?.checked_sub(1)?;
        let b = self.celulas.iter().rposition(e)? + 1;
        (self.celulas[a].tem_conteudo() && self.celulas.get(b)?.tem_conteudo()).then_some((a, b))
    }

    /// Células de A e B para ir do bloco da célula `x` ao da `y`: de um loop saem o último frame
    /// (A) e o primeiro (B). `None` se são o mesmo bloco.
    pub fn pontas(&self, x: usize, y: usize) -> Option<(usize, usize)> {
        let (p, q) = (self.bloco(x.min(y)), self.bloco(x.max(y)));
        (p != q).then(|| (p.end - 1, q.start))
    }

    /// Frames entre as células `a` e `b`.
    pub fn frames_entre(&self, a: usize, b: usize) -> u32 {
        self.celulas[a + 1..b].iter().map(|c| c.exposicao as u32).sum()
    }

    /// Quantos desenhos feitos à mão existem entre `a` e `b`.
    pub fn desenhos_entre(&self, a: usize, b: usize) -> usize {
        let feitas = || self.celulas[a + 1..b].iter().filter(|c| c.movimento.is_none() && c.tem_conteudo());
        let desenhos: std::collections::BTreeSet<_> = feitas().filter_map(|c| c.desenho).collect();
        desenhos.len() + feitas().filter(|c| c.desenho.is_none()).count()
    }
}

impl Projeto {
    /// Centro de tudo o que aparece na célula, em pixels do canvas.
    pub fn centro_da_celula(&self, camada: usize, celula: usize) -> Option<P> {
        let c = self.caixa_da_celula(&self.camadas[camada].celulas[celula])?;
        Some([(c[0] + c[2]) / 2.0, (c[1] + c[3]) / 2.0])
    }

    /// A e B têm só o mesmo symbol: o Inbetween capta giro, tamanho e formato. B volta com o
    /// pivô de A (sem mudar o que aparece).
    pub fn par_de_simbolos(&self, camada: usize, a: usize, b: usize) -> Option<(Instancia, Instancia)> {
        let c = &self.camadas[camada].celulas;
        let (x, y) = (self.so_um_simbolo(&c[a])?, self.so_um_simbolo(&c[b])?);
        if x.simbolo != y.simbolo {
            return None;
        }
        // numa camada presa, o caminho é em relação a quem a leva: B como se o pai estivesse onde
        // estava em A
        let y = Instancia { base: x.base, ..y.noutra_base(&x.base) };
        Some((x.clone(), y.com_pivo(x.c)))
    }

    /// Onde o caminho começa e termina: no pivô do symbol, ou no centro do que está desenhado.
    pub fn pontas_do_caminho(&self, camada: usize, a: usize, b: usize) -> Option<(P, P)> {
        if let Some((x, y)) = self.par_de_simbolos(camada, a, b) {
            return Some((x.p, y.p));
        }
        Some((self.centro_da_celula(camada, a)?, self.centro_da_celula(camada, b)?))
    }

    /// Troca o que há entre as células `a` e `b` por `meio` frames do movimento. O resto da
    /// camada anda; as outras camadas não mudam.
    pub fn criar_movimento(&mut self, camada: usize, a: usize, b: usize, mut m: Movimento, meio: u32) {
        let mut par = self.par_de_simbolos(camada, a, b);
        if let Some((x, y)) = &mut par {
            self.pontas_pela_curva(camada, [a, b], [x, y], &mut m);
        }
        let c = &mut self.camadas[camada];
        let base = c.celulas[a].clone();
        let pos = posicoes(&m.pontos, &m.velocidade, meio);
        // há quantos frames A está na tela quando o movimento começa
        let ja = c.decorrido(a) + base.exposicao as u32 - 1;
        let fracoes: Vec<f64> = (0..=meio + 1).map(|k| andado(&m.velocidade, k as f64 / (meio + 1) as f64)).collect();
        let instancias = par.as_ref().map(|(x, y)| {
            let mut v = entre(x, y, &pos, &fracoes, &m.giro);
            if m.seguir {
                v.iter_mut().zip(direcoes(&m.pontos, &fracoes)).for_each(|(i, d)| i.rot = d + m.girar_mais);
            }
            v
        });
        let novas: Vec<Celula> = (1..pos.len() - 1)
            .map(|k| {
                let andou = ja + k as u32;
                if let Some(v) = &instancias {
                    let mut simbolos = vec![v[k].clone()];
                    avancar_todas(&mut simbolos, andou);
                    return Celula { movimento: Some(m.id), simbolos, ..Celula::vazia(1) };
                }
                let d = menos(pos[k], pos[0]);
                let desloc = [base.desloc[0] + d[0].round() as i32, base.desloc[1] + d[1].round() as i32];
                let mut simbolos = base.simbolos.clone();
                avancar_todas(&mut simbolos, andou);
                simbolos.iter_mut().for_each(|s| s.p = soma(s.p, d));
                Celula { desenho: base.desenho, copia: base.desenho.is_some(), desloc, movimento: Some(m.id), simbolos, ..Celula::vazia(1) }
            })
            .collect();
        // a animação de dentro chega em B sem repetir nem pular frame (o Sync do Animate)
        if let Some((mut x, y)) = par.filter(|(x, y)| x.modo == y.modo && x.volta == y.volta && x.modo != ModoSimbolo::Parado) {
            x.avancar(ja + meio + 1);
            if c.celulas[b].laco.is_none() && y.ini != x.ini {
                c.celulas[b].simbolos[0].ini = x.ini;
            }
        }
        c.celulas.splice(a + 1..b, novas);
        c.movimentos.retain(|x| x.id != m.id);
        c.movimentos.push(m);
        c.arrumar_lacos();
    }

    /// Seguir a curva e encolher valem também para A e B, senão haveria um pulo nas pontas. Ao
    /// desligar, A e B voltam a ser como eram.
    fn pontas_pela_curva(&mut self, camada: usize, celulas: [usize; 2], par: [&mut Instancia; 2], m: &mut Movimento) {
        let [x, y] = par;
        let numeros = |i: &Instancia| [i.rot, i.sx, i.sy];
        let agora = [numeros(x), numeros(y)];
        let [mut p, mut q] = m.antes.unwrap_or(agora);
        // o que a pessoa mudou à mão depois vale mais que o guardado
        if !m.seguir && m.antes.is_none() && !m.encolher {
            return;
        }
        m.antes = (m.seguir || m.encolher).then_some([p, q]);
        if m.seguir {
            let d = direcoes(&m.pontos, &[0.0, 1.0]);
            (p[0], q[0]) = (d[0] + m.girar_mais, d[1] + m.girar_mais);
        }
        if m.encolher {
            (q[1], q[2]) = (p[1] * FIM_DO_ENCOLHER, p[2] * FIM_DO_ENCOLHER);
        }
        for (i, n, cel) in [(x, p, celulas[0]), (y, q, celulas[1])] {
            if numeros(i) != n {
                (i.rot, i.sx, i.sy) = (n[0], n[1], n[2]);
                let mut novo = i.clone();
                let dono = &self.camadas[camada].celulas[cel];
                // a contagem da animação de dentro é a da célula
                novo.ini = dono.simbolos[0].ini;
                self.camadas[camada].por_simbolos(cel, vec![novo]);
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::{Desenho, Historico};

    const CONSTANTE: [f64; 4] = [1.0 / 3.0, 1.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0];
    const SUAVE: [f64; 4] = [0.42, 0.0, 0.58, 1.0];

    struct Acaso(u64);
    impl Acaso {
        fn n(&mut self) -> f64 {
            self.0 = (self.0 * 1103515245 + 12345) % 2147483648;
            self.0 as f64 / 2147483648.0
        }
        fn p(&mut self, x: f64, y: f64) -> P {
            [self.n() * x, self.n() * y]
        }
    }

    fn curva() -> Vec<PontoCaminho> {
        vec![PontoCaminho::em([190.0, 470.0]), PontoCaminho { p: [120.0, 120.0], e: [-10.0, 200.0], s: [4.0, -80.0] }, PontoCaminho::em([540.0, 190.0])]
    }

    /// Medida independente: integra o caminho em 200 mil pedacinhos.
    fn medida_fina(pts: &[PontoCaminho]) -> Vec<(f64, P)> {
        let (mut d, mut v) = (0.0, vec![(0.0, pts[0].p)]);
        for s in trechos(pts) {
            for k in 1..=100_000 {
                let p = bezier(&s, k as f64 / 100_000.0);
                d += dist(v[v.len() - 1].1, p);
                v.push((d, p));
            }
        }
        v
    }

    #[test]
    fn anda_distancias_iguais_mesmo_na_curva_forte() {
        let (pts, fina) = (curva(), medida_fina(&curva()));
        let total = fina[fina.len() - 1].0;
        assert!((Regua::nova(&pts).total() - total).abs() / total < 1e-4, "comprimento");
        for (k, p) in posicoes(&pts, &CONSTANTE, 39).iter().enumerate() {
            let alvo = k as f64 / 40.0 * total;
            let certo = fina[fina.partition_point(|m| m.0 < alvo).min(fina.len() - 1)].1;
            assert!(dist(*p, certo) < 0.1, "frame {k}: {}", dist(*p, certo));
        }
    }

    #[test]
    fn linha_reta_constante() {
        for (k, p) in posicoes(&[PontoCaminho::em([0.0, 0.0]), PontoCaminho::em([100.0, 50.0])], &CONSTANTE, 4).iter().enumerate() {
            assert!((p[0] - 20.0 * k as f64).abs() < 0.01 && (p[1] - 10.0 * k as f64).abs() < 0.01, "{k}: {p:?}");
        }
    }

    #[test]
    fn velocidade_bate_com_a_bissecao() {
        let mut r = Acaso(7);
        let f = |a: f64, b: f64, q: f64| 3.0 * (1.0 - q).powi(2) * q * a + 3.0 * (1.0 - q) * q * q * b + q.powi(3);
        for _ in 0..20_000 {
            let (c, x) = ([r.n(), r.n(), r.n(), r.n()], r.n());
            let (mut lo, mut hi) = (0.0, 1.0);
            for _ in 0..80 {
                let m = (lo + hi) / 2.0;
                if f(c[0], c[2], m) < x { lo = m } else { hi = m }
            }
            let y = andado(&c, x);
            assert!((y - f(c[1], c[3], lo)).abs() < 1e-4 && (0.0..=1.0).contains(&y));
        }
        for _ in 0..2000 {
            let c = [r.n(), r.n(), r.n(), r.n()];
            let v: Vec<f64> = (0..=50).map(|k| andado(&c, k as f64 / 50.0)).collect();
            assert!(c[1] > c[3] || v.windows(2).all(|w| w[1] >= w[0] - 1e-9), "andou para trás");
        }
        for (c, meio) in [([0.42, 0.0, 1.0, 1.0], 0.3153), ([0.0, 0.0, 0.58, 1.0], 0.6847), (SUAVE, 0.5)] {
            assert!((andado(&c, 0.5) - meio).abs() < 2e-4);
        }
        for c in [[0.0; 4], [1.0; 4], [1.0, 0.0, 0.0, 1.0], [0.0, 1.0, 1.0, 0.0]] {
            assert!((0..=100).all(|k| andado(&c, k as f64 / 100.0).is_finite()));
            assert_eq!((andado(&c, 0.0), andado(&c, 1.0)), (0.0, 1.0));
        }
    }

    #[test]
    fn ponto_novo_nao_deforma() {
        let mut r = Acaso(11);
        for _ in 0..200 {
            let s = [0; 4].map(|_| r.p(700.0, 600.0));
            let q = r.n().clamp(0.01, 0.99);
            let mut pts = vec![PontoCaminho { p: s[0], e: [0.0; 2], s: menos(s[1], s[0]) }, PontoCaminho { p: s[3], e: menos(s[2], s[3]), s: [0.0; 2] }];
            assert_eq!(adicionar_ponto(&mut pts, 0, q), 1);
            let t = trechos(&pts);
            for k in 0..=20 {
                let u = k as f64 / 20.0;
                let z = if u < q { bezier(&t[0], u / q) } else { bezier(&t[1], (u - q) / (1.0 - q)) };
                assert!(dist(bezier(&s, u), z) < 1e-6);
            }
        }
        let mut pts = curva();
        let (d, i, ..) = mais_perto(&pts, [120.0, 121.0]);
        assert!(d < 3.0 && i < 2);
        alternar_curva(&mut pts, 1);
        assert!(pts[1].reto());
        alternar_curva(&mut pts, 1);
        assert!(!pts[1].reto());
        pts[1].puxar_alca(true, [20.0, 120.0]);
        assert!(pts[1].e == [-100.0, 0.0] && pts[1].s[0] > 0.0 && pts[1].s[1].abs() < 1e-9, "as alças ficam alinhadas");
    }

    #[test]
    fn caminhos_ao_acaso_comecam_em_a_e_terminam_em_b() {
        let mut r = Acaso(3);
        for _ in 0..1000 {
            let n = 2 + (r.n() * 6.0) as usize;
            let alca = |r: &mut Acaso| menos(r.p(400.0, 400.0), [200.0, 200.0]);
            let pts: Vec<_> = (0..n).map(|_| PontoCaminho { p: r.p(700.0, 600.0), e: alca(&mut r), s: alca(&mut r) }).collect();
            let k = 1 + (r.n() * 30.0) as u32;
            let q = posicoes(&pts, &[r.n(), r.n(), r.n(), r.n()], k);
            assert!(q.len() == k as usize + 2 && q[0] == pts[0].p && q[q.len() - 1] == pts[n - 1].p && q.iter().flatten().all(|v| v.is_finite()));
        }
        let parado = posicoes(&[PontoCaminho::em([5.0, 5.0]), PontoCaminho::em([5.0, 5.0])], &CONSTANTE, 3);
        assert!(parado.iter().all(|p| *p == [5.0, 5.0]));
    }

    /// Duas camadas; a primeira tem um ponto em (2,2), `entre` vazios e um ponto em (12,2).
    fn projeto(entre: u16) -> Projeto {
        let mut p = Projeto::novo("t", 16, 8, 12);
        p.nova_camada();
        let ponto = |x: u32| {
            let mut d = Desenho::vazio(16, 8);
            d.por(x as i32, 2, [9, 9, 9, 255]);
            d
        };
        let (a, b, c) = (p.adicionar_desenho(ponto(2)), p.adicionar_desenho(ponto(12)), p.adicionar_desenho(ponto(7)));
        p.camadas[0].celulas = vec![Celula::com(a, 1)];
        if entre > 0 {
            p.camadas[0].celulas.push(Celula::vazia(entre));
        }
        p.camadas[0].celulas.extend([Celula::com(b, 1), Celula::com(c, 2)]);
        p
    }

    fn reta(p: &Projeto, b: usize) -> Movimento {
        Movimento { id: 900, pontos: vec![PontoCaminho::em(p.centro_da_celula(0, 0).unwrap()), PontoCaminho::em(p.centro_da_celula(0, b).unwrap())], velocidade: CONSTANTE, giro: Giro::default(), ..Movimento::vazio() }
    }

    #[test]
    fn segue_a_curva_sem_pular_e_volta_ao_que_era() {
        // um círculo quase fechado: gira os 360 graus sem salto
        let k = 0.5523;
        let pt = |p: P, e: P, s: P| PontoCaminho { p, e, s };
        let pts = vec![
            pt([300.0, 100.0], [0.0; 2], [100.0 * k, 0.0]),
            pt([400.0, 200.0], [0.0, -100.0 * k], [0.0, 100.0 * k]),
            pt([300.0, 300.0], [100.0 * k, 0.0], [-100.0 * k, 0.0]),
            pt([200.0, 200.0], [0.0, 100.0 * k], [0.0, -100.0 * k]),
            pt([300.0, 100.0], [-100.0 * k, 0.0], [0.0; 2]),
        ];
        let fr: Vec<f64> = (0..=100).map(|k| k as f64 / 100.0).collect();
        let d = direcoes(&pts, &fr);
        assert!(d[0].abs() < 2.0 && (d[100] - 360.0).abs() < 2.0 && d.windows(2).all(|w| (w[1] - w[0] - 3.6).abs() < 0.6), "{d:?}");
        assert_eq!(direcoes(&[PontoCaminho::em([5.0; 2]), PontoCaminho::em([5.0; 2])], &[0.0, 1.0]), [0.0, 0.0]);

        let mut p = projeto(4);
        let camadas = p.camada_de_um_frame(p.camadas[0].celulas[0].clone());
        let s = p.adicionar_simbolo("seta", camadas);
        let a = Instancia { rot: 10.0, ..Instancia::nova(s, [2.5, 2.5]) };
        let b = Instancia { p: [2.5, 42.5], rot: 20.0, ..a.clone() };
        p.camadas[0].celulas[0] = Celula { simbolos: vec![a.clone()], ..Celula::vazia(1) };
        p.camadas[0].celulas[2] = Celula { simbolos: vec![b.clone()], ..Celula::vazia(1) };
        let base = Movimento { id: 70, pontos: vec![PontoCaminho::em(a.p), PontoCaminho::em(b.p)], ..Movimento::vazio() };
        let rot = |p: &Projeto| p.camadas[0].celulas[..6].iter().map(|c| c.simbolos[0].rot.round()).collect::<Vec<_>>();
        let tam = |p: &Projeto| p.camadas[0].celulas[..6].iter().map(|c| (c.simbolos[0].sx * 100.0).round()).collect::<Vec<_>>();
        let mut h = Historico::default();
        h.estrutura(&mut p, |p| p.criar_movimento(0, 0, 2, Movimento { seguir: true, girar_mais: 5.0, encolher: true, ..base.clone() }, 4));
        assert_eq!((rot(&p), tam(&p)), (vec![95.0; 6], vec![100.0, 87.0, 74.0, 61.0, 48.0, 35.0]));
        // desligar traz A e B de volta
        let antes = p.camadas[0].movimento(70).unwrap().antes;
        h.estrutura(&mut p, |p| p.criar_movimento(0, 0, 5, Movimento { antes, ..base }, 4));
        assert_eq!((rot(&p), tam(&p)), (vec![10.0, 12.0, 14.0, 16.0, 18.0, 20.0], vec![100.0; 6]));
        h.desfazer(&mut p);
        h.desfazer(&mut p);
        assert_eq!(p.camadas[0].celulas[0].simbolos[0], a);
    }

    #[test]
    fn criar_usa_os_frames_ou_empurra_so_a_camada() {
        let mut p = projeto(4);
        let m = reta(&p, 2);
        assert_eq!(m.pontos[0].p, [2.5, 2.5]);
        let (antes, outra) = (p.camadas[0].duracao(), p.camadas[1].clone());
        assert_eq!((p.camadas[0].frames_entre(0, 2), p.camadas[0].desenhos_entre(0, 2)), (4, 0));
        let mut h = Historico::default();
        h.estrutura(&mut p, |p| p.criar_movimento(0, 0, 2, m.clone(), 4));
        assert_eq!(p.camadas[0].duracao(), antes, "usar os frames não muda a duração");
        assert_eq!(p.camadas[0].celulas[1..5].iter().map(|c| c.desloc).collect::<Vec<_>>(), [[2, 0], [4, 0], [6, 0], [8, 0]]);
        assert_eq!(p.camadas[0].pontas_do_movimento(900), Some((0, 5)));
        assert_eq!(p.camadas[0].movimento(900), Some(&m), "o caminho fica guardado");
        // de novo, com mais 3 frames: o de B em diante anda; a outra camada não
        h.estrutura(&mut p, |p| p.criar_movimento(0, 0, 5, m.clone(), 7));
        assert_eq!(p.camadas[0].duracao(), antes + 3);
        assert_eq!((p.camadas[0].movimentos.len(), &p.camadas[1]), (1, &outra));
        h.desfazer(&mut p);
        h.desfazer(&mut p);
        assert!(p.camadas[0].movimentos.is_empty() && p.camadas[0].celulas.len() == 4);
    }

    #[test]
    fn desenhar_num_frame_criado_o_separa() {
        let mut p = projeto(4);
        let m = reta(&p, 2);
        p.criar_movimento(0, 0, 2, m, 4);
        let antes = p.desenhos.len();
        let (i, id) = p.preparar_para_desenhar(0, 2);
        assert_eq!((i, p.desenhos.len()), (2, antes + 1), "só agora gasta memória");
        assert_eq!(p.desenhos[&id].caixa().unwrap().x0, 2 + 4);
        let c = &p.camadas[0].celulas[2];
        assert!(c.movimento.is_none() && c.desloc == [0, 0] && !c.copia);
        assert_eq!(p.camadas[0].desenhos_entre(0, 5), 1, "conta como desenho: o app pergunta antes de trocar");
        // mexer em A não muda os frames já criados
        let a = p.separar_copia(0, 0).unwrap();
        p.desenhos.get_mut(&a).unwrap().limpar();
        assert_eq!(p.centro_da_celula(0, 1), Some([4.5, 2.5]));
        // num loop, o deslocamento vira desenho
        let id = p.criar_laco(0, 1, 1);
        assert!(p.camadas[0].celulas[1].desloc == [0, 0] && p.camadas[0].laco(id).is_some());
        assert_eq!(p.centro_da_celula(0, 1), Some([4.5, 2.5]));
    }

    #[test]
    fn loops_nas_pontas_e_copias() {
        let mut p = projeto(0);
        p.criar_laco(0, 0, 0);
        let id = p.camadas[0].celulas[0].laco.unwrap().id;
        p.esticar_laco(0, id, 3);
        let c = &p.camadas[0];
        assert_eq!((c.pontas(1, 3), c.pontas(3, 0), c.pontas(0, 2)), (Some((2, 3)), Some((2, 3)), None));
        let m = reta(&p, 3);
        p.criar_movimento(0, 2, 3, m, 3);
        assert_eq!(p.camadas[0].bloco(0), 0..3, "o loop fica inteiro");
        // duplicar um frame criado copia o lugar, não o movimento
        let j = p.duplicar_bloco(0, 4);
        let c = &p.camadas[0].celulas[j];
        assert!(c.movimento.is_none() && c.desloc == p.camadas[0].celulas[4].desloc);
        let f = p.copiar_bloco(0, 4);
        let ultimo = p.camadas[0].celulas.len() - 1;
        let k = p.colar_bloco(0, ultimo, &f);
        assert_eq!(p.centro_da_celula(0, k), p.centro_da_celula(0, 4));
    }
}
