//! Prender um symbol em outro, de um instante até soltar.
//!
//! Quem leva é um **sujeito**: a camada Tweening inteira (pelo id dela) ou uma cópia de symbol numa
//! camada normal (pela identidade dela, [`Instancia::quem`], a mesma em todos os frames).
//!
//! - Numa camada Tweening, cada keyframe é escrito em relação a quem o leva.
//! - Numa camada normal, cada cópia presa guarda onde o pai estava quando ela foi posta no lugar
//!   ([`Instancia::base`]). O que aparece é `pai agora × pai daquela hora⁻¹ × cópia`.
//!
//! Prender e soltar não tiram nada do lugar, e se quem leva sumir, quem era levado fica onde estava.

use std::borrow::Cow;
use std::collections::BTreeSet;

use crate::tween::{alcas_noutro_pai, ha_quanto, na_cena, trocar_pai};
use crate::{Camada, Celula, Instancia, ModoSimbolo, NoLaco, Projeto, Simbolo};

pub type M = [f64; 6];
pub(crate) const NADA: M = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
/// Correntes mais compridas que isto não são seguidas.
pub(crate) const CORRENTE: usize = 32;

pub fn mul(m: &M, n: &M) -> M {
    [
        m[0] * n[0] + m[2] * n[1],
        m[1] * n[0] + m[3] * n[1],
        m[0] * n[2] + m[2] * n[3],
        m[1] * n[2] + m[3] * n[3],
        m[0] * n[4] + m[2] * n[5] + m[4],
        m[1] * n[4] + m[3] * n[5] + m[5],
    ]
}

pub fn inv(m: &M) -> Option<M> {
    let d = m[0] * m[3] - m[1] * m[2];
    (d.abs() > 1e-12 && d.is_finite())
        .then(|| [m[3] / d, -m[1] / d, -m[2] / d, m[0] / d, (m[2] * m[5] - m[3] * m[4]) / d, (m[1] * m[4] - m[0] * m[5]) / d])
}

pub fn aplicar(m: &M, p: [f64; 2]) -> [f64; 2] {
    [m[0] * p[0] + m[2] * p[1] + m[4], m[1] * p[0] + m[3] * p[1] + m[5]]
}

/// Só a parte que gira e estica: serve para direções.
pub(crate) fn reta(m: &M, v: [f64; 2]) -> [f64; 2] {
    [m[0] * v[0] + m[2] * v[1], m[1] * v[0] + m[3] * v[1]]
}

fn parada(m: &M) -> bool {
    (0..4).all(|k| (m[k] - NADA[k]).abs() < 1e-10) && (4..6).all(|k| m[k].abs() < 1e-7)
}

fn lado(v: f64) -> f64 {
    if v < 0.0 { -1.0 } else { 1.0 }
}

impl Instancia {
    /// A mesma instância com outra matriz (o pivô de dentro não muda). O giro fica o mais perto
    /// possível de `rot`, e `lado` diz se `sx` é negativo.
    fn com_matriz(&self, m: &M, rot: f64, lado: f64) -> Self {
        let sx = m[0].hypot(m[1]).max(1e-9) * lado;
        let (c, s) = (m[0] / sx, m[1] / sx);
        let sy = c * m[3] - s * m[2];
        let graus = s.atan2(c).to_degrees();
        let rot = graus + 360.0 * ((rot - graus) / 360.0).round();
        let sy = if sy.abs() < 1e-9 { 1e-9 } else { sy };
        // na segunda coluna de matriz(), a inclinação vem multiplicada por sx
        let inc = ((c * m[2] + s * m[3]) / sx).atan().to_degrees();
        Self { p: aplicar(m, self.c), rot, sx, sy, inc, ..self.clone() }
    }

    /// Como ela ficaria se o pai estivesse em `base` em vez de onde estava.
    pub(crate) fn noutra_base(&self, base: &Option<M>) -> Self {
        match (base, self.base.as_ref().and_then(inv)) {
            (Some(b), Some(i)) => self.levada(&mul(b, &i)),
            _ => self.clone(),
        }
    }

    /// Movida por `d`, sem conta nenhuma quando `d` não move.
    fn levada(&self, d: &M) -> Self {
        if parada(d) { self.clone() } else { self.com_matriz(&mul(d, &self.matriz()), self.rot, lado(self.sx)) }
    }
}

// ------------------------------------------------------------------ quem leva

/// Quem leva, num instante. Sem ninguém, é como uma folha parada.
pub(crate) struct Pai {
    i: Option<Instancia>,
    pub m: M,
}

impl Pai {
    pub fn em(camadas: &[Camada], pai: Option<u64>, f: f64, resta: usize) -> Self {
        let i = pai.and_then(|id| sujeito(camadas, id, f, resta)).filter(|i| inv(&i.matriz()).is_some());
        Self { m: i.as_ref().map_or(NADA, |i| i.matriz()), i }
    }

    /// `l`, escrito em relação a ele, na cena.
    pub fn para_fora(&self, l: &Instancia) -> Instancia {
        let Some(q) = &self.i else { return Instancia { pai: None, ..l.clone() } };
        Instancia { pai: None, ..l.com_matriz(&mul(&self.m, &l.matriz()), q.rot + lado(q.sx * q.sy) * l.rot, lado(q.sx * l.sx)) }
    }

    /// `n`, um lugar da cena, em relação a ele.
    pub fn para_dentro(&self, n: &Instancia) -> Instancia {
        let Some(q) = &self.i else { return n.clone() };
        let m = inv(&self.m).expect("conferido ao criar");
        n.com_matriz(&mul(&m, &n.matriz()), lado(q.sx * q.sy) * (n.rot - q.rot), lado(q.sx * n.sx))
    }
}

pub(crate) fn matriz_do_sujeito(camadas: &[Camada], id: Option<u64>, f: f64, resta: usize) -> M {
    Pai::em(camadas, id, f, resta).m
}

/// Onde o sujeito está no instante `f`. Num frame em que ele não aparece, vale o último lugar em
/// que apareceu (ou o primeiro, antes disso).
pub(crate) fn sujeito(camadas: &[Camada], id: u64, f: f64, resta: usize) -> Option<Instancia> {
    let resta = resta.checked_sub(1)?;
    if let Some(t) = camadas.iter().find(|c| c.id == id).and_then(|c| c.tween.as_ref()) {
        return na_cena(camadas, t, f, true, resta);
    }
    let frame = f.max(0.0) as u32;
    // (distância, cópia, frame): antes de `frame` vale mais que depois
    let mut perto: Option<((bool, u32), &Instancia, u32)> = None;
    for c in camadas {
        let mut ini = 0;
        for x in &c.celulas {
            let fim = ini + x.exposicao as u32;
            if let Some(i) = x.simbolos.iter().find(|i| i.quem == id) {
                let (d, onde) = if frame < ini { ((true, ini - frame), ini) } else if frame >= fim { ((false, frame - fim + 1), fim - 1) } else { ((false, 0), frame) };
                if perto.as_ref().is_none_or(|p| d < p.0) {
                    perto = Some((d, i, onde));
                }
            }
            ini = fim;
        }
    }
    let (_, i, onde) = perto?;
    Some(mundo(camadas, i, onde, resta))
}

/// A cópia de uma camada normal como aparece no `frame`.
fn mundo(camadas: &[Camada], i: &Instancia, frame: u32, resta: usize) -> Instancia {
    let Some(b) = i.base.as_ref().and_then(inv).filter(|_| i.pai.is_some()) else { return i.clone() };
    let p = Pai::em(camadas, i.pai, frame as f64, resta);
    if p.i.is_none() { i.clone() } else { i.levada(&mul(&p.m, &b)) }
}

/// Os sujeitos que levam `id` em algum momento.
fn pais_de(camadas: &[Camada], id: u64) -> BTreeSet<u64> {
    if let Some(t) = camadas.iter().find(|c| c.id == id).and_then(|c| c.tween.as_ref()) {
        return t.chaves.iter().filter_map(|k| k.i.pai).collect();
    }
    camadas.iter().flat_map(|c| &c.celulas).flat_map(|x| &x.simbolos).filter(|i| i.quem == id).filter_map(|i| i.pai).collect()
}

/// `id` é `de`, ou é levado por ele, direto ou não, em algum momento?
pub fn depende(camadas: &[Camada], id: u64, de: u64) -> bool {
    let (mut vistos, mut fila) = (BTreeSet::new(), vec![id]);
    while let Some(k) = fila.pop() {
        if k == de {
            return true;
        }
        if vistos.insert(k) {
            fila.extend(pais_de(camadas, k));
        }
    }
    false
}

// ------------------------------------------------------------------ o que aparece

/// A célula da camada `ci` como aparece no `frame`, e há quantos frames ela está na tela: os symbols
/// presos no lugar, e os que tocam sozinhos sabendo há quanto tempo.
pub fn celula_viva(camadas: &[Camada], ci: usize, frame: u32) -> Option<(Cow<'_, Celula>, u32)> {
    celula_viva_em(camadas, ci, frame as f64)
}

/// Como [`celula_viva`], em qualquer instante. Entre dois frames, só as camadas Tweening mudam.
pub fn celula_viva_em(camadas: &[Camada], ci: usize, f: f64) -> Option<(Cow<'_, Celula>, u32)> {
    let c = &camadas[ci];
    if let Some(t) = &c.tween {
        let i = na_cena(camadas, t, f, false, CORRENTE)?;
        return Some((Cow::Owned(Celula { simbolos: vec![i], ..Celula::vazia(1) }), ha_quanto(t, f)));
    }
    let frame = f as u32;
    let (i, t) = c.celula_e_tempo(frame)?;
    let cel = &c.celulas[i];
    if cel.simbolos.iter().all(|s| s.modo != ModoSimbolo::Clipe && (s.pai.is_none() || s.base.is_none())) {
        return Some((Cow::Borrowed(cel), t));
    }
    let mut nova = cel.clone();
    for s in &mut nova.simbolos {
        *s = mundo(camadas, s, frame, CORRENTE);
        s.ja = (c.ha_quanto_tempo(i, s) + frame - c.inicio_da_celula(i)) as i32 - t as i32;
    }
    Some((Cow::Owned(nova), t))
}

impl Camada {
    /// Frames desde que um symbol que toca sozinho apareceu na camada, até o começo da célula.
    pub fn ha_quanto_tempo(&self, celula: usize, s: &Instancia) -> u32 {
        if s.modo != ModoSimbolo::Clipe {
            return self.decorrido(celula);
        }
        let antes = self.celulas[..celula].iter().rev().take_while(|c| c.simbolos.iter().any(|x| x.simbolo == s.simbolo && x.modo == ModoSimbolo::Clipe));
        antes.map(|c| c.exposicao as u32).sum()
    }

    /// Troca as instâncias da célula; num loop, em todas as voltas daquele passo.
    pub(crate) fn por_simbolos(&mut self, celula: usize, novos: Vec<Instancia>) {
        let Some(no) = self.celulas[celula].laco else {
            self.celulas[celula].simbolos = novos;
            return;
        };
        self.celulas.iter_mut().filter(|x| x.laco == Some(no)).for_each(|x| x.simbolos = novos.clone());
        if let Some(p) = self.lacos.iter_mut().find(|l| l.id == no.id).and_then(|l| l.ciclo.get_mut(no.passo as usize)) {
            p.simbolos = novos;
        }
    }

    /// Algum symbol preso em outro?
    pub fn tem_presos(&self) -> bool {
        self.celulas.iter().any(|x| x.simbolos.iter().any(|s| s.pai.is_some())) || self.tween.as_ref().is_some_and(|t| t.chaves.iter().any(|k| k.i.pai.is_some()))
    }
}

/// As instâncias da camada, nas células e nos passos de loop.
fn de_todas(c: &mut Camada) -> impl Iterator<Item = &mut Instancia> {
    c.celulas.iter_mut().map(|x| &mut x.simbolos).chain(c.lacos.iter_mut().flat_map(|l| l.ciclo.iter_mut().map(|p| &mut p.simbolos))).flatten()
}

impl Projeto {
    /// Ver [`celula_viva`], nas camadas da cena.
    pub fn celula_viva(&self, camada: usize, frame: u32) -> Option<(Cow<'_, Celula>, u32)> {
        self.celula_viva_em(camada, frame as f64)
    }

    /// Ver [`celula_viva_em`], nas camadas da cena.
    pub fn celula_viva_em(&self, camada: usize, f: f64) -> Option<(Cow<'_, Celula>, u32)> {
        self.celula_viva_nas(&self.camadas, camada, f)
    }

    /// Quem é a cópia `k` do que aparece na camada no instante `f`: o id da camada Tweening, ou a
    /// identidade dela (0 se ainda não tem uma).
    pub fn quem_e(&self, camada: usize, k: usize, f: f64) -> Option<u64> {
        let c = self.camadas.get(camada)?;
        if c.tweening() {
            return Some(c.id);
        }
        Some(c.celulas[c.celula_no_frame(f as u32)?].simbolos.get(k)?.quem)
    }

    /// Quem leva essa cópia no instante `f`.
    pub fn quem_leva(&self, camada: usize, k: usize, f: f64) -> Option<u64> {
        let c = self.camadas.get(camada)?;
        match &c.tween {
            Some(t) => t.chaves[t.antes_de(f).unwrap_or(0)].i.pai,
            None => c.celulas[c.celula_no_frame(f as u32)?].simbolos.get(k)?.pai,
        }
    }

    /// Nome de um sujeito: o da camada Tweening, ou o do symbol.
    pub fn nome_do_sujeito(&self, id: u64) -> Option<&str> {
        if let Some(c) = self.camadas.iter().find(|c| c.id == id && c.tweening()) {
            return Some(&c.nome);
        }
        let i = self.camadas.iter().flat_map(|c| &c.celulas).flat_map(|x| &x.simbolos).find(|i| i.quem == id)?;
        self.simbolo(i.simbolo).map(|s| s.nome.as_str())
    }

    /// Dá (ou descobre) a identidade da cópia `k` da célula: a mesma cópia nos outros frames da
    /// camada, para os dois lados, ganha o mesmo número.
    pub fn identificar(&mut self, camada: usize, celula: usize, k: usize) -> u64 {
        let eu = &self.camadas[camada].celulas[celula].simbolos[k];
        if eu.quem != 0 {
            return eu.quem;
        }
        let simbolo = eu.simbolo;
        let id = self.novo_id();
        let c = &mut self.camadas[camada];
        // entre cópias iguais no mesmo frame, vale a ordem em que estão
        let sem = |x: &Celula| x.simbolos.iter().enumerate().filter(|(_, i)| i.simbolo == simbolo && i.quem == 0).map(|(j, _)| j).collect::<Vec<_>>();
        let n = sem(&c.celulas[celula]).iter().position(|&j| j == k).unwrap_or(0);
        for i in std::iter::once(celula).chain(celula + 1..c.celulas.len()).chain((0..celula).rev()) {
            let Some(&j) = sem(&c.celulas[i]).get(n) else { continue };
            if c.celulas[i].simbolos.iter().any(|s| s.quem == id) {
                continue;
            }
            let mut v = c.celulas[i].simbolos.clone();
            v[j].quem = id;
            c.por_simbolos(i, v);
        }
        id
    }

    /// Prende a cópia `k` da camada no sujeito `pai` (`None` = solta) do instante `f` em diante,
    /// até onde a pessoa já tinha mudado. Nada sai do lugar. `false` = fecharia uma roda.
    pub fn prender(&mut self, camada: usize, k: usize, pai: Option<u64>, f: f64) -> bool {
        if self.camadas[camada].tweening() {
            return self.prender_tween(camada, pai, f);
        }
        let frame = f as u32;
        let Some(mut i) = self.camadas[camada].celula_no_frame(frame) else { return false };
        if self.camadas[camada].celulas[i].simbolos.get(k).is_none() {
            return false;
        }
        let quem = self.identificar(camada, i, k);
        if pai.is_some_and(|p| p == 0 || depende(&self.camadas, p, quem) || sujeito(&self.camadas, p, f, CORRENTE).is_none()) {
            return false;
        }
        let era = self.camadas[camada].celulas[i].simbolos[k].pai;
        if era == pai {
            return true;
        }
        // se alguém andou no meio do frame longo, o que já passou não pode mudar
        let ini = self.camadas[camada].inicio_da_celula(i);
        let onde = |p: &Self, f: u32| [era, pai].map(|id| matriz_do_sujeito(&p.camadas, id, f as f64, CORRENTE));
        let aqui = onde(self, frame);
        if (ini..frame).any(|f| onde(self, f) != aqui) || self.camadas[camada].celulas[i].laco.is_some() && self.camadas[camada].bloco(i).start < i {
            i = self.cortar_em(camada, frame);
        }
        let velhas = self.camadas.clone();
        let mut feitos: BTreeSet<NoLaco> = BTreeSet::new();
        let mut ini = self.camadas[camada].inicio_da_celula(i);
        for j in i..self.camadas[camada].celulas.len() {
            let x = &self.camadas[camada].celulas[j];
            let (laco, desde, dura) = (x.laco, ini, x.exposicao as u32);
            ini += dura;
            if laco.is_some_and(|l| feitos.contains(&l)) {
                continue;
            }
            let Some(q) = x.simbolos.iter().position(|s| s.quem == quem) else { continue };
            if x.simbolos[q].pai != era {
                break;
            }
            let r = if j == i { frame.clamp(desde, desde + dura - 1) } else { desde };
            let mut v = x.simbolos.clone();
            v[q] = Instancia { pai, base: pai.map(|p| matriz_do_sujeito(&velhas, Some(p), r as f64, CORRENTE)), ..mundo(&velhas, &v[q], r, CORRENTE) };
            self.camadas[camada].por_simbolos(j, v);
            feitos.extend(laco);
        }
        true
    }

    fn prender_tween(&mut self, camada: usize, pai: Option<u64>, f: f64) -> bool {
        let id = self.camadas[camada].id;
        if pai.is_some_and(|p| p == 0 || depende(&self.camadas, p, id) || sujeito(&self.camadas, p, f, CORRENTE).is_none()) {
            return false;
        }
        let t = self.camadas[camada].tween.as_ref().unwrap();
        if t.chaves[t.antes_de(f).unwrap_or(0)].i.pai == pai {
            return true;
        }
        let Some(i) = self.chave_nova(camada, f) else { return false };
        let t = self.camadas[camada].tween.clone().unwrap();
        let era = t.chaves[i].i.pai;
        let mut novas = t.chaves.clone();
        for (j, k) in t.chaves.iter().enumerate().skip(i).take_while(|(_, k)| k.i.pai == era) {
            novas[j].i = trocar_pai(&self.camadas, &k.i, pai, k.frame, CORRENTE);
            novas[j].tween = alcas_noutro_pai(&self.camadas, &t, j, pai);
        }
        self.camadas[camada].tween.as_mut().unwrap().chaves = novas;
        true
    }

    /// Roda `f` com as camadas do symbol (pela posição na lista) no lugar das da cena.
    pub fn nas_camadas_do<R>(&mut self, simbolo: Option<usize>, f: impl FnOnce(&mut Self) -> R) -> R {
        let Some(i) = simbolo else { return f(self) };
        let dele = std::mem::take(&mut self.simbolos[i].camadas);
        let cena = std::mem::replace(&mut self.camadas, dele);
        let r = f(self);
        self.simbolos[i].camadas = std::mem::replace(&mut self.camadas, cena);
        r
    }

    /// Depois de mexer na estrutura: ninguém fica preso em quem não existe mais, nem recortado por
    /// uma máscara que não vale. `cena` e `simbolos` são como eram antes: quem perdeu o pai fica
    /// onde aparecia.
    pub fn arrumar_presas(&mut self, cena: Option<&[Camada]>, simbolos: &[Simbolo]) {
        self.arrumar_a_cena(cena);
        for i in 0..self.simbolos.len() {
            let id = self.simbolos[i].id;
            let antes = simbolos.iter().find(|s| s.id == id).map(|s| s.camadas.as_slice());
            self.nas_camadas_do(Some(i), |p| p.arrumar_a_cena(antes));
        }
    }

    fn arrumar_a_cena(&mut self, antes: Option<&[Camada]>) {
        self.arrumar_mascaras();
        if !self.camadas.iter().any(|c| c.tem_presos() || c.celulas.iter().flat_map(|x| &x.simbolos).any(|s| s.base.is_some() || s.quem != 0)) {
            return;
        }
        // duas cópias com a mesma identidade no mesmo frame: a de cima é outra
        for c in &mut self.camadas {
            for v in c.celulas.iter_mut().map(|x| &mut x.simbolos).chain(c.lacos.iter_mut().flat_map(|l| l.ciclo.iter_mut().map(|p| &mut p.simbolos))) {
                let mut vistos = BTreeSet::new();
                v.iter_mut().filter(|s| s.quem != 0).for_each(|s| if !vistos.insert(s.quem) { s.quem = 0 });
            }
        }
        let tem: BTreeSet<u64> = self.camadas.iter().filter(|c| c.tweening()).map(|c| c.id).chain(self.camadas.iter().flat_map(|c| &c.celulas).flat_map(|x| &x.simbolos).map(|s| s.quem)).filter(|q| *q != 0).collect();
        for ci in 0..self.camadas.len() {
            let c = &self.camadas[ci];
            let eu = c.id;
            if let Some(t) = &c.tween {
                let mut novas = t.chaves.clone();
                for (j, k) in t.chaves.iter().enumerate() {
                    let Some(p) = k.i.pai else { continue };
                    if tem.contains(&p) && !depende(&self.camadas, p, eu) {
                        continue;
                    }
                    if let Some(a) = antes {
                        novas[j].i = trocar_pai(a, &k.i, None, k.frame, CORRENTE);
                        novas[j].tween = alcas_noutro_pai(a, t, j, None);
                    }
                    novas[j].i.pai = None;
                }
                self.camadas[ci].tween.as_mut().unwrap().chaves = novas;
                continue;
            }
            let mut feitos: BTreeSet<NoLaco> = BTreeSet::new();
            let mut ini = 0;
            for j in 0..self.camadas[ci].celulas.len() {
                let x = &self.camadas[ci].celulas[j];
                let (f, laco) = (ini, x.laco);
                ini += x.exposicao as u32;
                let certo = |s: &Instancia| match s.pai {
                    None => s.base.is_none(),
                    Some(p) => s.base.is_some() && tem.contains(&p) && (s.quem == 0 || !depende(&self.camadas, p, s.quem)),
                };
                if laco.is_some_and(|l| feitos.contains(&l)) || x.simbolos.iter().all(certo) {
                    continue;
                }
                let novos = x
                    .simbolos
                    .iter()
                    .map(|s| match s.pai {
                        _ if certo(s) => s.clone(),
                        Some(p) if tem.contains(&p) && s.base.is_none() && (s.quem == 0 || !depende(&self.camadas, p, s.quem)) => Instancia { base: Some(matriz_do_sujeito(&self.camadas, Some(p), f as f64, CORRENTE)), ..s.clone() },
                        _ => Instancia { pai: None, base: None, ..antes.map_or_else(|| s.clone(), |a| mundo(a, s, f, CORRENTE)) },
                    })
                    .collect();
                self.camadas[ci].por_simbolos(j, novos);
                feitos.extend(laco);
            }
            // passos de loop que não estão em nenhuma célula
            de_todas(&mut self.camadas[ci]).filter(|s| s.pai.is_none()).for_each(|s| s.base = None);
        }
    }

    /// Tira a camada. O que estava preso nela fica onde está.
    pub fn apagar_camada(&mut self, camada: usize) -> Camada {
        let antes = self.camadas.clone();
        let c = self.camadas.remove(camada);
        self.arrumar_a_cena(Some(&antes));
        c
    }

    /// As instâncias da célula como aparecem no instante, soltas de quem as leva.
    pub fn simbolos_soltos(&self, camada: usize, f: impl Into<f64>) -> Vec<Instancia> {
        self.celula_viva_em(camada, f.into()).map_or_else(Vec::new, |(c, _)| c.simbolos.iter().map(|s| Instancia { pai: None, base: None, ja: 0, ..s.clone() }).collect())
    }

    /// Muda os symbols do instante como eles aparecem ali. Num loop, vale para todas as voltas. Um
    /// frame criado pelo Inbetween sai do movimento. Numa camada Tweening, cria o keyframe.
    pub fn mexer_no_frame(&mut self, camada: usize, f: impl Into<f64>, mexer: impl FnOnce(&mut Vec<Instancia>)) {
        let f = f.into();
        if let Some(t) = &self.camadas[camada].tween {
            let mut v: Vec<Instancia> = self.tween_em(camada, f).into_iter().collect();
            let Some(i) = v.first_mut() else { return };
            i.avancar(ha_quanto(t, f));
            let antes = i.clone();
            mexer(&mut v);
            let Some(i) = v.first() else { return };
            let Some(k) = self.por_no_tween(camada, f, i) else { return };
            let t = self.camadas[camada].tween.as_mut().unwrap();
            if i.simbolo != t.chaves[k].i.simbolo {
                let r = t.trecho(k);
                t.chaves[r].iter_mut().for_each(|k| k.i.simbolo = i.simbolo);
            }
            if !i.toca_igual(&antes) {
                let c = &mut t.chaves[k];
                c.i.tocar_como(i);
                c.conta = true;
            }
            return;
        }
        let frame = f as u32;
        let Some(i) = self.camadas[camada].celula_no_frame(frame) else { return };
        let mut v: Vec<Instancia> = self.celula_viva(camada, frame).map_or_else(Vec::new, |(c, _)| c.simbolos.clone());
        mexer(&mut v);
        for s in &mut v {
            s.ja = 0;
            s.base = s.pai.map(|p| matriz_do_sujeito(&self.camadas, Some(p), f, CORRENTE));
        }
        self.camadas[camada].por_simbolos(i, v);
        self.camadas[camada].celulas[i].movimento = None;
    }

    /// Separa as células `de..=ate` em pedaços em que nada é levado por outro symbol: o que aparece
    /// não muda, e elas já não dependem de ninguém. Devolve o novo fim.
    pub fn assar(&mut self, camada: usize, de: usize, ate: usize) -> usize {
        if !self.camadas[camada].tem_presos() {
            return ate;
        }
        let c = &self.camadas[camada];
        let mut novas: Vec<Celula> = Vec::new();
        let mut f = c.inicio_da_celula(de);
        for i in de..=ate {
            let cel = &c.celulas[i];
            let ini = f;
            f += cel.exposicao as u32;
            if cel.simbolos.iter().all(|s| s.pai.is_none()) {
                novas.push(cel.clone());
                continue;
            }
            let mut ant: Option<Vec<Instancia>> = None;
            for q in ini..f {
                let v = self.simbolos_soltos(camada, q);
                if ant.as_ref() == Some(&v) {
                    novas.last_mut().expect("já tem uma").exposicao += 1;
                    continue;
                }
                let mut s = v.clone();
                s.iter_mut().for_each(|s| s.avancar(c.decorrido(i) + q - ini));
                novas.push(Celula { simbolos: s, laco: None, copia: cel.desenho.is_some() && (cel.copia || cel.laco.is_some() || q > ini), exposicao: 1, ..cel.clone() });
                ant = Some(v);
            }
        }
        let n = novas.len();
        let c = &mut self.camadas[camada];
        c.celulas.splice(de..=ate, novas);
        c.arrumar_lacos();
        de + n - 1
    }

    /// A camada Tweening vira uma normal, com um frame para cada lugar, até o fim da animação.
    pub fn tween_em_frames(&mut self, camada: usize) {
        if !self.camadas[camada].tweening() {
            return;
        }
        let mut celulas: Vec<Celula> = Vec::new();
        for f in 0..self.duracao() {
            let t = self.camadas[camada].tween.as_ref().map_or(0, |t| ha_quanto(t, f as f64));
            let mut v = self.simbolos_soltos(camada, f);
            v.iter_mut().for_each(|s| s.avancar(t));
            match celulas.last_mut() {
                Some(u) if u.simbolos.is_empty() && v.is_empty() && u.exposicao < crate::EXPOSICAO_MAX => u.exposicao += 1,
                _ => celulas.push(Celula { simbolos: v, ..Celula::vazia(1) }),
            }
        }
        let antes = self.camadas.clone();
        // quem era levado pela camada passa a ser levado pela cópia, que tem o mesmo número
        let id = self.camadas[camada].id;
        celulas.iter_mut().flat_map(|x| &mut x.simbolos).for_each(|s| s.quem = id);
        let novo = self.novo_id();
        let c = &mut self.camadas[camada];
        (c.tween, c.celulas, c.id) = (None, celulas, novo);
        for m in self.camadas.iter_mut().filter_map(|c| c.mascara.as_mut()) {
            m.camadas.iter_mut().filter(|x| **x == id).for_each(|x| *x = novo);
        }
        self.arrumar_a_cena(Some(&antes));
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::{Desenho, Historico, Mexida, Movimento, PontoCaminho, Retangulo, Tween};

    struct Acaso(u64);
    impl Acaso {
        fn n(&mut self, a: f64, b: f64) -> f64 {
            self.0 = (self.0 * 1103515245 + 12345) % 2147483648;
            a + (b - a) * self.0 as f64 / 2147483648.0
        }
        fn inst(&mut self, s: u64) -> Instancia {
            let mut i = Instancia::nova(s, [self.n(0.0, 400.0), self.n(0.0, 300.0)]);
            i.p = [self.n(-200.0, 900.0), self.n(-200.0, 700.0)];
            (i.rot, i.sx, i.sy, i.inc) = (self.n(-700.0, 700.0), self.n(0.2, 3.0), self.n(0.2, 3.0), self.n(-40.0, 40.0));
            if self.n(0.0, 1.0) < 0.3 {
                i.sx = -i.sx;
            }
            if self.n(0.0, 1.0) < 0.3 {
                i.sy = -i.sy;
            }
            i
        }
    }

    fn longe(a: &Instancia, b: &Instancia) -> f64 {
        [[0.0, 0.0], [400.0, 0.0], [400.0, 300.0], [0.0, 300.0], [133.0, 77.0]]
            .iter()
            .map(|&q| {
                let (p, q) = (a.em(q), b.em(q));
                (p[0] - q[0]).hypot(p[1] - q[1])
            })
            .fold(0.0, f64::max)
    }

    /// Três camadas com um symbol em cada (corpo, braço, mão), `n` frames cada uma.
    fn cena(r: &mut Acaso, n: u16) -> Projeto {
        let mut p = Projeto::novo("t", 400, 300, 12);
        let camadas = p.camada_de_um_frame(Celula::vazia(1));
        let s = p.adicionar_simbolo("x", camadas);
        p.nova_camada();
        p.nova_camada();
        for c in &mut p.camadas {
            c.celulas = (0..n).map(|_| Celula { simbolos: vec![r.inst(s)], ..Celula::vazia(1) }).collect();
        }
        p
    }
    fn ver(p: &Projeto, c: usize, f: u32) -> Instancia {
        p.celula_viva(c, f).unwrap().0.simbolos[0].clone()
    }

    #[test]
    fn a_matriz_vai_e_volta() {
        let mut r = Acaso(3);
        for _ in 0..5000 {
            let i = r.inst(1);
            let j = i.com_matriz(&i.matriz(), i.rot, lado(i.sx));
            assert!(longe(&i, &j) < 1e-5 && (i.rot - j.rot).abs() < 1e-6 && (i.sx - j.sx).abs() < 1e-9 && (i.sy - j.sy).abs() < 1e-9 && (i.inc - j.inc).abs() < 1e-6, "{i:?}\n{j:?}");
        }
    }

    fn preso(p: &mut Projeto, filha: usize, pai: Option<usize>, f: u32) -> bool {
        let i = p.camadas[pai.unwrap_or(0)].celula_no_frame(f).unwrap();
        let pai = pai.map(|c| p.identificar(c, i, 0));
        p.prender(filha, 0, pai, f as f64)
    }

    #[test]
    fn prender_e_soltar_nao_tiram_do_lugar() {
        let mut r = Acaso(7);
        for k in 0..600u32 {
            let mut p = cena(&mut r, 3);
            let antes: Vec<Vec<Instancia>> = (0..3).map(|c| (0..3).map(|f| ver(&p, c, f)).collect()).collect();
            assert!(preso(&mut p, 2, Some(1), k % 3) && preso(&mut p, 1, Some(0), k % 3));
            for c in 0..3 {
                for f in 0..3 {
                    assert!(longe(&ver(&p, c, f as u32), &antes[c][f]) < 1e-5);
                }
            }
            // vale do frame em diante
            assert!((0..3).all(|f| p.camadas[1].celulas[f].simbolos[0].pai.is_some() == (f as u32 >= k % 3)));
            // mexer o corpo leva o braço e a mão; a mão continua igual vista do braço
            let rel = |p: &Projeto| mul(&inv(&ver(p, 1, 2).matriz()).unwrap(), &ver(p, 2, 2).matriz());
            let (antes_rel, novo) = (rel(&p), r.inst(p.simbolos[0].id));
            p.mexer_no_frame(0, 2u32, |v| v[0] = Instancia { quem: v[0].quem, ..novo.clone() });
            assert!(rel(&p).iter().zip(antes_rel).all(|(a, b)| (a - b).abs() < 1e-5));
            assert!(longe(&ver(&p, 0, 2), &novo) < 1e-6, "o corpo foi para onde pedi");
            assert!(longe(&ver(&p, 2, 0), &antes[2][0]) < 1e-5, "os outros frames não mudam");
            // mexer a mão não leva o braço
            let braco = ver(&p, 1, 2);
            let mao = r.inst(p.simbolos[0].id);
            p.mexer_no_frame(2, 2u32, |v| v[0] = Instancia { quem: v[0].quem, pai: v[0].pai, ..mao.clone() });
            assert!(longe(&ver(&p, 2, 2), &mao) < 1e-5 && longe(&ver(&p, 1, 2), &braco) < 1e-9);
            let agora: Vec<Instancia> = (0..3).map(|f| ver(&p, 2, f)).collect();
            assert!(p.prender(2, 0, None, (k % 3) as f64));
            assert!(p.camadas[2].celulas.iter().all(|c| c.simbolos[0].pai.is_none()) && (0..3).all(|f| longe(&ver(&p, 2, f as u32), &agora[f]) < 1e-5));
        }
    }

    #[test]
    fn duas_copias_iguais_nao_se_confundem() {
        let mut r = Acaso(23);
        let mut p = cena(&mut r, 4);
        let s = p.simbolos[0].id;
        // dois braços do mesmo symbol, na mesma camada, e a ordem deles troca no meio
        for c in &mut p.camadas[1].celulas {
            c.simbolos.push(r.inst(s));
        }
        let (a, b) = (p.identificar(1, 0, 0), p.identificar(1, 0, 1));
        assert!(a != b && p.camadas[1].celulas.iter().all(|c| (c.simbolos[0].quem, c.simbolos[1].quem) == (a, b)));
        p.camadas[1].celulas[2].simbolos.swap(0, 1);
        let corpo = p.identificar(0, 0, 0);
        assert!(p.prender(1, 0, Some(corpo), 0.0));
        assert!(p.camadas[1].celulas.iter().flat_map(|c| &c.simbolos).all(|i| i.pai.is_some() == (i.quem == a)));
        // um frame copiado leva a identidade; em outra camada, vira outra cópia
        let f = p.copiar_bloco(1, 0);
        let k = p.colar_bloco(1, 3, &f);
        p.arrumar_presas(None, &[]);
        let x = &p.camadas[1].celulas[k].simbolos[0];
        assert!(x.quem == a && x.pai == Some(corpo) && x.base.is_some() && longe(&ver(&p, 1, 4), &ver(&p, 1, 0)) < 1e-5);
        let k = p.colar_bloco(2, 0, &f);
        assert!(p.camadas[2].celulas[k].simbolos.iter().all(|i| i.quem == 0 && i.pai.is_none()));
    }

    #[test]
    fn rodas_camadas_apagadas_e_desfazer() {
        let mut r = Acaso(11);
        let mut p = cena(&mut r, 2);
        assert!(preso(&mut p, 1, Some(0), 0) && preso(&mut p, 2, Some(1), 0));
        assert!(!preso(&mut p, 0, Some(2), 0) && !preso(&mut p, 0, Some(1), 1) && !preso(&mut p, 1, Some(1), 0));
        let antes = p.camadas.clone();
        let vistos: Vec<Instancia> = (0..2).map(|f| ver(&p, 2, f)).collect();
        let mut h = Historico::default();
        h.estrutura(&mut p, |p| drop(p.apagar_camada(1)));
        assert!(!p.camadas[1].tem_presos() && (0..2).all(|f| longe(&ver(&p, 1, f as u32), &vistos[f]) < 1e-6));
        h.desfazer(&mut p);
        assert_eq!(p.camadas, antes);
        // apagar o frame em que o braço está também solta a mão, se não sobrar nenhum
        h.estrutura(&mut p, |p| p.camadas[1].celulas.iter_mut().for_each(|c| c.simbolos.clear()));
        assert!((0..2).all(|f| longe(&ver(&p, 2, f as u32), &vistos[f]) < 1e-6));
        h.desfazer(&mut p);
        // arquivo estragado: uma roda, e um pai que não existe
        let mao = p.camadas[2].celulas[0].simbolos[0].quem;
        p.camadas[0].celulas[0].simbolos[0].pai = Some(mao);
        p.arrumar_presas(None, &[]);
        let quem = |c: usize| p.camadas[c].celulas[0].simbolos[0].quem;
        assert!(!(depende(&p.camadas, quem(0), quem(2)) && depende(&p.camadas, quem(2), quem(0))));
        p.camadas[0].celulas[0].simbolos[0].pai = Some(999);
        p.arrumar_presas(None, &[]);
        assert!(p.camadas[0].celulas[0].simbolos[0].pai.is_none());
    }

    #[test]
    fn segura_a_mao_enquanto_o_braco_anda() {
        let mut r = Acaso(19);
        let mut p = cena(&mut r, 1);
        let (braco, mao) = (ver(&p, 0, 0), ver(&p, 1, 0));
        p.camadas[0].celulas = (0..6).map(|k| Celula { simbolos: vec![Instancia { rot: braco.rot + 10.0 * k as f64, ..braco.clone() }], ..Celula::vazia(1) }).collect();
        p.camadas[1].celulas[0].exposicao = 6;
        assert!(preso(&mut p, 1, Some(0), 3));
        assert!((0..=3).all(|f| longe(&ver(&p, 1, f), &mao) < 1e-6), "até o frame em que foi presa, nada mudou");
        assert!(p.camadas[1].celulas.len() == 2 && p.camadas[1].duracao() == 6);
        let pivo = ver(&p, 0, 0).p;
        let d = |f: u32| (ver(&p, 1, f).p[0] - pivo[0]).hypot(ver(&p, 1, f).p[1] - pivo[1]);
        assert!((3..6).all(|f| (d(f) - d(3)).abs() < 1e-6), "a mão gira em volta da junta");
        assert!((3..5).all(|f| (ver(&p, 1, f + 1).rot - ver(&p, 1, f).rot - 10.0).abs() < 1e-6));
        // separar em pedaços, sem ninguém preso, mostra a mesma coisa
        let visto: Vec<Instancia> = (0..6).map(|f| ver(&p, 1, f)).collect();
        assert_eq!(p.assar(1, 0, 1), 3);
        assert!(!p.camadas[1].tem_presos() && (0..6).all(|f| longe(&ver(&p, 1, f as u32), &visto[f]) < 1e-6));
    }

    #[test]
    fn preso_numa_camada_tweening() {
        let mut r = Acaso(31);
        for _ in 0..200 {
            let mut p = cena(&mut r, 8);
            let s = p.simbolos[0].id;
            let t = p.nova_tweening(2, r.inst(s), 1.0);
            p.por_no_tween(t, 6.5, &Instancia { c: p.camadas[t].tween.as_ref().unwrap().chaves[0].i.c, ..r.inst(s) });
            let id = p.camadas[t].id;
            let antes: Vec<Instancia> = (0..8).map(|f| ver(&p, 0, f)).collect();
            assert!(p.prender(0, 0, Some(id), 3.0));
            assert!((0..8).all(|f| longe(&ver(&p, 0, f as u32), &antes[f]) < 1e-5));
            // e o contrário não fecha roda
            let q = p.camadas[0].celulas[0].simbolos[0].quem;
            assert!(!p.prender(t, 0, Some(q), 2.0));
            // mexer num keyframe leva quem está preso
            let rel = |p: &Projeto| mul(&inv(&p.tween_em(t, 5.0).unwrap().matriz()).unwrap(), &ver(p, 0, 5).matriz());
            let a = rel(&p);
            p.camadas[t].tween.as_mut().unwrap().chaves[1].tween = Some(Tween::default());
            p.por_no_tween(t, 6.5, &r.inst(s));
            assert!(rel(&p).iter().zip(a).all(|(a, b)| (a - b).abs() < 1e-5));
            // sem a camada, fica onde aparecia
            let antes: Vec<Instancia> = (0..8).map(|f| ver(&p, 0, f)).collect();
            p.apagar_camada(t);
            assert!((0..8).all(|f| longe(&ver(&p, 0, f as u32), &antes[f]) < 1e-5) && !p.camadas[0].tem_presos());
        }
    }

    #[test]
    fn projeto_da_0_9_abre_com_cada_symbol_onde_foi_posto() {
        let mut r = Acaso(5);
        let mut p = cena(&mut r, 2);
        let certo: Vec<Instancia> = (0..2).map(|f| ver(&p, 1, f)).collect();
        for c in &mut p.camadas[1].celulas {
            c.simbolos[0].base = Some(r.inst(1).matriz());
        }
        let j = serde_json::to_string(&p).unwrap().replacen("\"nome\":\"Camada 2\"", "\"pai\":1,\"nome\":\"Camada 2\"", 1);
        let mut q: Projeto = serde_json::from_str(&j).unwrap();
        q.arrumar_simbolos();
        assert!((0..2).all(|f| longe(&ver(&q, 1, f as u32), &certo[f]) < 1e-9) && !q.usa_formato_5());
    }

    fn com_desenho(p: &mut Projeto, x: i32) -> u64 {
        let mut d = Desenho::vazio(400, 300);
        d.colar_regiao(&Retangulo::novo(x, 10, x + 4, 14), &[9, 9, 9, 255].repeat(16));
        p.adicionar_desenho(d)
    }

    #[test]
    fn mover_varios_frames_de_camadas_normais() {
        let mut r = Acaso(41);
        for volta in 0..200 {
            let mut p = cena(&mut r, 10);
            preso(&mut p, 2, Some(1), 4);
            preso(&mut p, 1, Some(0), 2);
            p.nova_camada();
            let d: Vec<u64> = (0..4).map(|k| com_desenho(&mut p, 20 + 40 * k)).collect();
            // um frame longo, um loop, e o mesmo desenho dentro e fora do pedaço
            p.camadas[3].celulas = vec![Celula::com(d[0], 5), Celula::com(d[1], 1), Celula::com(d[2], 1), Celula::com(d[0], 3)];
            p.criar_laco(3, 1, 2);
            let (a, b) = if volta % 2 == 0 { (3, 7) } else { (0, 99) };
            let s = Mexida { d: [31.0, -7.0], ..if volta % 4 < 2 { Mexida::nada([200.0, 150.0]) } else { Mexida { rot: 40.0, k: 1.3, ..Mexida::nada([200.0, 150.0]) } } };
            let quais: Vec<usize> = if volta % 3 == 0 { vec![0, 3] } else { vec![0, 1, 2, 3] };
            let onde = |p: &Projeto, f: u32| p.camadas[3].imagem_no_frame(f).and_then(|(d, _)| p.desenhos[&d].caixa()).map(|c| (c.x0, c.y0));
            let antes = p.clone();
            let mut vezes = 0;
            let mut h = Historico::default();
            let ok = h.estrutura(&mut p, |p| {
                p.mexer_varios(&quais, if a == 0 { None } else { Some((a, b)) }, &s, &mut |d, _| {
                    vezes += 1;
                    Some(d.deslocado([31, -7]))
                })
            });
            assert!(ok && vezes <= 3, "cada desenho passa uma vez só: {vezes}");
            for f in 0..10u32 {
                let foi = f >= a && f <= b;
                for c in 0..3 {
                    let w = ver(&antes, c, f);
                    let certo = if foi && quais.contains(&c) { s.no(&w) } else { w };
                    assert!(longe(&ver(&p, c, f), &certo) < 1e-4, "camada {c} frame {f}");
                }
                assert_eq!(onde(&p, f), onde(&antes, f).map(|(x, y)| if foi { (x + 31, y - 7) } else { (x, y) }), "frame {f}");
            }
            assert_eq!(p.camadas[3].duracao(), 10);
            h.desfazer(&mut p);
            assert_eq!(p.camadas, antes.camadas);
            // desistir no meio não muda nada
            assert!(!p.mexer_varios(&quais, None, &s, &mut |_, _| None));
            assert!(p.camadas == antes.camadas);
        }
    }

    #[test]
    fn mover_leva_o_caminho_do_inbetween() {
        let mut p = Projeto::novo("t", 400, 300, 12);
        let d = com_desenho(&mut p, 20);
        p.camadas[0].celulas = vec![Celula::com(d, 1), Celula::com(d, 1)];
        let d2 = com_desenho(&mut p, 200);
        p.camadas[0].celulas[1].desenho = Some(d2);
        let m = Movimento { id: 77, pontos: vec![PontoCaminho::em([22.0, 12.0]), PontoCaminho::em([202.0, 12.0])], ..Movimento::vazio() };
        p.criar_movimento(0, 0, 1, m, 4);
        let a = p.clone();
        let s = Mexida { d: [5.0, 9.0], ..Mexida::nada([0.0, 0.0]) };
        let mut passar = |d: &Desenho, _: f32| Some(d.deslocado([5, 9]));
        assert!(p.mexer_varios(&[0], None, &s, &mut passar));
        assert_eq!(p.camadas[0].movimentos[0].pontos[1].p, [207.0, 21.0]);
        assert_eq!((0..6).map(|f| p.camadas[0].celulas[f].desloc).collect::<Vec<_>>(), (0..6).map(|f| a.camadas[0].celulas[f].desloc).collect::<Vec<_>>());
        // só metade foi: os frames continuam, mas o caminho não vale mais
        let mut q = a.clone();
        assert!(q.mexer_varios(&[0], Some((2, 3)), &s, &mut passar));
        assert!(q.camadas[0].movimentos.is_empty() && q.camadas[0].celulas.iter().all(|c| c.movimento.is_none()) && q.duracao() == 6);
        // nenhum frame dele foi: fica igual
        let mut q = a.clone();
        q.camadas[0].celulas.push(Celula::com(d, 1));
        q.camadas[0].celulas.push(Celula::com(d, 1));
        assert!(q.mexer_varios(&[0], Some((7, 7)), &s, &mut passar) && q.camadas[0].movimentos.len() == 1);
    }

    #[test]
    fn sozinho_continua_entre_celulas() {
        let mut p = Projeto::novo("t", 8, 8, 12);
        let camadas = p.camada_de_um_frame(Celula::vazia(5));
        let s = p.adicionar_simbolo("x", camadas);
        let i = Instancia { modo: ModoSimbolo::Clipe, ..Instancia::nova(s, [0.0, 0.0]) };
        let com = |e: u16, i: &Instancia| Celula { simbolos: vec![i.clone()], ..Celula::vazia(e) };
        p.camadas[0].celulas = vec![Celula::vazia(2), com(3, &i), com(1, &i), com(4, &i)];
        let q = |p: &Projeto| {
            (0..p.duracao())
                .map(|f| {
                    let (c, t) = p.celula_viva(0, f).unwrap();
                    c.simbolos.first().map(|s| s.quadro(5, t))
                })
                .collect::<Vec<_>>()
        };
        let certo: Vec<Option<u32>> = [None, None].into_iter().chain((0..8).map(|k| Some(k % 5))).collect();
        assert_eq!(q(&p), certo);
        // cortar, virar loop e dividir não mudam nada
        p.camadas[0].celulas[3].exposicao = 4;
        let l = p.como_laco(0, 1);
        p.dividir_laco(0, 3);
        let _ = l;
        assert_eq!(q(&p), certo);
        // em Repetir, cada célula recomeça
        p.camadas[0].celulas = vec![com(3, &Instancia { modo: ModoSimbolo::Repetir, ..i.clone() }), com(3, &Instancia { modo: ModoSimbolo::Repetir, ..i.clone() })];
        assert_eq!(q(&p), [0, 1, 2, 0, 1, 2].map(Some));
        // velocidade de dentro
        for (v, certo) in [(0.5, [0, 0, 1, 1, 2, 2]), (2.0, [0, 2, 4, 1, 3, 0])] {
            p.camadas[0].celulas = vec![com(2, &Instancia { vel: v, ..i.clone() }), com(4, &Instancia { vel: v, ..i.clone() })];
            assert_eq!(q(&p), certo.map(Some));
        }
    }
}
