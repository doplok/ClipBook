//! O Clipe: um symbol que toca sempre, mesmo dentro de outro que está parado (o MovieClip do
//! Animate). Ver `docs/relatorio-clipe-1.0.md`.
//!
//! Por dentro de um symbol, um Clipe conta desde que apareceu **na tela**, e não pelo frame do
//! symbol de fora. Para isso, quem tem um Clipe dentro leva junto o que mostrou em cada frame até
//! agora ([`Passado`]). A conta só olha para trás: o mesmo frame dá sempre a mesma imagem.

use std::borrow::Cow;
use std::collections::hash_map::DefaultHasher;
use std::collections::BTreeSet;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use crate::prender::celula_viva_em;
use crate::simbolo::instancias;
use crate::tween::ha_quanto;
use crate::{Camada, Celula, Instancia, ModoSimbolo, Projeto, MAX_NIVEIS};

/// Os frames de dentro que a instância mostrou, do agora para trás, até ela aparecer. Só existe
/// nas células vivas, e é sempre refeito: não conta ao comparar duas instâncias.
#[derive(Clone, Debug, Default)]
pub struct Passado(Option<Arc<[u32]>>);

impl PartialEq for Passado {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Projeto {
    /// Algum Clipe dentro do symbol, em qualquer nível?
    pub fn tem_clipe_dentro(&self, id: u64) -> bool {
        self.algum_clipe() && self.clipe_ate(id, MAX_NIVEIS + 1)
    }

    fn algum_clipe(&self) -> bool {
        self.simbolos.iter().any(|s| instancias(&s.camadas).any(|i| i.modo == ModoSimbolo::Clipe))
    }

    fn clipe_ate(&self, id: u64, resta: usize) -> bool {
        let Some(s) = self.simbolo(id).filter(|_| resta > 0) else { return false };
        let mut filhos = BTreeSet::new();
        for i in instancias(&s.camadas) {
            if i.modo == ModoSimbolo::Clipe {
                return true;
            }
            filhos.insert(i.simbolo);
        }
        filhos.into_iter().any(|f| self.clipe_ate(f, resta - 1))
    }

    /// Como [`celula_viva_em`], com o passado de quem tem um Clipe dentro. `camadas` = as da cena.
    pub fn celula_viva_nas<'a>(&self, camadas: &'a [Camada], ci: usize, f: f64) -> Option<(Cow<'a, Celula>, u32)> {
        let (mut cel, t) = celula_viva_em(camadas, ci, f)?;
        let algum = !cel.simbolos.is_empty() && self.algum_clipe();
        for k in 0..cel.simbolos.len() {
            let id = cel.simbolos[k].simbolo;
            if algum && self.clipe_ate(id, MAX_NIVEIS + 1) {
                let v = self.o_que_mostrou(camadas, ci, (0..=f as u32).rev(), &cel.simbolos, k, true);
                cel.to_mut().simbolos[k].passado = Passado(Some(v.into_iter().map(|x| x.0).collect()));
            } else if cel.simbolos[k].passado.0.is_some() {
                cel.to_mut().simbolos[k].passado = Passado::default();
            }
        }
        Some((cel, t))
    }

    /// A célula da camada de um symbol que mostrou os frames `tempos` (do agora para trás): os
    /// Clipes contam desde que apareceram.
    pub fn celula_viva_dentro<'a>(&self, camadas: &'a [Camada], ci: usize, tempos: &[u32]) -> Option<(Cow<'a, Celula>, u32)> {
        let (mut cel, t) = celula_viva_em(camadas, ci, *tempos.first()? as f64)?;
        let algum = !cel.simbolos.is_empty() && self.algum_clipe();
        for k in 0..cel.simbolos.len() {
            let s = &cel.simbolos[k];
            let (clipe, dentro) = (s.modo == ModoSimbolo::Clipe, algum && self.clipe_ate(s.simbolo, MAX_NIVEIS + 1));
            if clipe || dentro {
                let v = self.o_que_mostrou(camadas, ci, tempos.iter().copied(), &cel.simbolos, k, false);
                let s = &mut cel.to_mut().simbolos[k];
                if let Some((_, idade)) = v.first().filter(|_| clipe) {
                    s.ja = *idade as i32 - t as i32;
                }
                s.passado = Passado(dentro.then(|| v.into_iter().map(|x| x.0).collect()));
            }
        }
        Some((cel, t))
    }

    /// O que a instância `k` de `agora` mostrou em cada um dos `tempos` da camada, até ela aparecer:
    /// o frame de dentro e há quanto tempo ele contava.
    fn o_que_mostrou(&self, camadas: &[Camada], ci: usize, tempos: impl Iterator<Item = u32>, agora: &[Instancia], k: usize, na_cena: bool) -> Vec<(u32, u32)> {
        let (c, id) = (&camadas[ci], agora[k].simbolo);
        // com duas cópias do mesmo symbol, cada uma segue a sua
        let qual = agora[..k].iter().filter(|s| s.simbolo == id).count();
        // (como toca, há quantos frames pela conta da camada, trecho)
        let mut v: Vec<(&Instancia, u32, usize)> = Vec::new();
        // célula, começo, fim, contado antes dela
        let mut onde: Option<(usize, u32, u32, u32)> = None;
        for f in tempos {
            if let Some(t) = &c.tween {
                let Some(i) = t.antes_de(f as f64).filter(|&i| !t.chaves[i].vazio && !t.chaves[i].acabou(f as f64) && t.chaves[i].i.simbolo == id) else { break };
                let de = t.conta_de(i);
                v.push((&t.chaves[de].i, ha_quanto(t, f as f64), de));
                continue;
            }
            let (i, ini, _, antes) = match onde {
                Some(o) if (o.1..o.2).contains(&f) => o,
                _ => {
                    let novo = match onde {
                        Some((i, ini, ..)) if i > 0 && f + 1 == ini => Some((i - 1, ini - c.celulas[i - 1].exposicao as u32)),
                        _ => c.celula_no_frame(f).map(|i| (i, c.inicio_da_celula(i))),
                    };
                    let Some((i, ini)) = novo else { break };
                    *onde.insert((i, ini, ini + c.celulas[i].exposicao as u32, c.decorrido(i)))
                }
            };
            let mut iguais = c.celulas[i].simbolos.iter().filter(|s| s.simbolo == id);
            let Some(s) = iguais.clone().nth(qual).or_else(|| iguais.next()) else { break };
            v.push((s, antes + f - ini, 0));
        }
        let total = self.simbolo(id).map_or(1, |s| s.duracao());
        let mut out = vec![(0, 0); v.len()];
        let mut ultimo: Option<(usize, u32)> = None;
        for (n, &(s, t, trecho)) in v.iter().enumerate().rev() {
            let idade = if s.modo != ModoSimbolo::Clipe || (na_cena && c.tweening()) { t } else { ultimo.filter(|u| u.0 == trecho).map_or(0, |u| u.1 + 1) };
            ultimo = (s.modo == ModoSimbolo::Clipe).then_some((trecho, idade));
            out[n] = (s.quadro_aos(total, idade as i64), idade);
        }
        out
    }

    /// Muda quando muda o que os Clipes de dentro mostram. 0 = não tem nenhum.
    pub fn estado_dos_clipes(&self, id: u64, tempos: &[u32]) -> u64 {
        if self.tem_clipe_dentro(id) { self.estado_ate(id, tempos, MAX_NIVEIS + 1) } else { 0 }
    }

    fn estado_ate(&self, id: u64, tempos: &[u32], resta: usize) -> u64 {
        let Some(s) = self.simbolo(id).filter(|_| resta > 0 && self.clipe_ate(id, resta)) else { return 0 };
        let mut h = DefaultHasher::new();
        for ci in (0..s.camadas.len()).filter(|&c| s.camadas[c].visivel) {
            let Some((cel, t)) = self.celula_viva_dentro(&s.camadas, ci, tempos) else { continue };
            for i in &cel.simbolos {
                let q = i.quadro(self.simbolo(i.simbolo).map_or(1, |s| s.duracao()), t);
                (ci, q, self.estado_ate(i.simbolo, &i.tempos(q), resta - 1)).hash(&mut h);
            }
        }
        // 0 é de quem não tem Clipe
        h.finish().max(1)
    }
}

impl Instancia {
    /// Os frames de dentro mostrados até `quadro`, que aparece agora, do agora para trás. Sem um
    /// passado (miniaturas), é como se o symbol tocasse desde o começo.
    pub fn tempos(&self, quadro: u32) -> Cow<'_, [u32]> {
        match &self.passado.0 {
            Some(v) if v.first() == Some(&quadro) => Cow::Borrowed(v),
            _ => Cow::Owned((0..=quadro).rev().collect()),
        }
    }
}
