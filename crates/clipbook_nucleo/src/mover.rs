//! Mexer em vários frames de uma vez: a cena toda, ou um pedaço dela, anda, gira e muda de tamanho
//! num passo só (o Edit Multiple Frames do Animate).

use std::collections::{BTreeMap, BTreeSet};

use crate::prender::{matriz_do_sujeito, reta, CORRENTE};
use crate::simbolo::unir;
use crate::tween::{mexer_chaves, Mexida};
use crate::{Caixa, Camada, Desenho, DesenhoId, Instancia, NoLaco, Projeto};

impl Projeto {
    /// Retângulo de tudo o que aparece nas camadas, nos frames `a..=b`.
    pub fn caixa_de_varios(&self, camadas: &[usize], (a, b): (u32, u32)) -> Option<Caixa> {
        let mut r = None;
        for &ci in camadas {
            let c = &self.camadas[ci];
            let mut ultima = None;
            for f in a..=b {
                // uma célula parada conta uma vez só
                let i = c.celula_no_frame(f);
                if !c.tem_presos() && !c.tweening() && (i.is_none() || i == ultima) {
                    continue;
                }
                ultima = i;
                if let Some((x, _)) = self.celula_viva(ci, f) {
                    r = unir(r, self.caixa_da_celula(&x));
                }
            }
        }
        r
    }

    /// Mexe nas `camadas`, em todos os frames ou só em `a..=b`. O que fica fora não sai do lugar.
    /// `passar(desenho, quanto já foi)` devolve o desenho mexido, sempre a partir do original, ou
    /// `None` para desistir (aí nada muda). Só a estrutura muda: os desenhos de antes continuam
    /// guardados, e desfazer é trocar as camadas.
    pub fn mexer_varios(&mut self, camadas: &[usize], frames: Option<(u32, u32)>, s: &Mexida, passar: &mut dyn FnMut(&Desenho, f32) -> Option<Desenho>) -> bool {
        let original = self.camadas.clone();
        let normais: Vec<usize> = camadas.iter().copied().filter(|&c| !self.camadas[c].tweening()).collect();
        if let Some((a, b)) = frames {
            for &c in &normais {
                for f in [b + 1, a] {
                    let cel = &self.camadas[c];
                    if cel.celula_no_frame(f).is_some_and(|i| cel.celulas[i].tem_conteudo() && (cel.inicio_da_celula(i) < f || cel.celulas[i].laco.is_some())) {
                        self.cortar_em(c, f);
                    }
                }
            }
        }
        let vai = |c: &Camada, i: usize| {
            let ini = c.inicio_da_celula(i);
            frames.is_none_or(|(a, b)| ini >= a && ini <= b)
        };
        // os desenhos: cada um passa uma vez, e quem ficou de fora continua com o de antes
        let mut ids: BTreeSet<DesenhoId> = BTreeSet::new();
        let mut escolhidas: BTreeSet<(usize, usize)> = BTreeSet::new();
        for &c in &normais {
            let cam = &self.camadas[c];
            for i in (0..cam.celulas.len()).filter(|&i| vai(cam, i)) {
                escolhidas.insert((c, i));
                ids.extend(cam.celulas[i].desenho);
            }
        }
        let mut novo_de: BTreeMap<DesenhoId, DesenhoId> = BTreeMap::new();
        let total = ids.len().max(1);
        for (k, id) in ids.into_iter().enumerate() {
            let Some(d) = self.desenhos.get(&id) else { continue };
            match passar(d, k as f32 / total as f32) {
                Some(n) => {
                    let n = self.adicionar_desenho(n);
                    novo_de.insert(id, n);
                }
                None => {
                    novo_de.values().for_each(|n| drop(self.desenhos.remove(n)));
                    self.camadas = original;
                    return false;
                }
            }
        }
        let velhas = self.camadas.clone();
        let m = s.matriz();
        for &c in &normais {
            let cam = &mut self.camadas[c];
            let mut lacos: BTreeSet<u64> = BTreeSet::new();
            let mut caminhos: BTreeMap<u64, bool> = BTreeMap::new();
            for i in 0..cam.celulas.len() {
                let foi = escolhidas.contains(&(c, i));
                // o caminho de um Inbetween vai se as duas pontas e tudo no meio forem
                let x = &cam.celulas[i];
                let vizinhos = [Some(i), i.checked_sub(1), (i + 1 < cam.celulas.len()).then_some(i + 1)];
                for id in vizinhos.into_iter().flatten().filter_map(|j| cam.celulas[j].movimento) {
                    *caminhos.entry(id).or_insert(true) &= foi;
                }
                if !foi {
                    continue;
                }
                lacos.extend(x.laco.map(|l| l.id));
                let x = &mut cam.celulas[i];
                x.desenho = x.desenho.map(|d| novo_de.get(&d).copied().unwrap_or(d));
                if x.desloc != [0, 0] {
                    x.desloc = reta(&m, x.desloc.map(f64::from)).map(|v| v.round() as i32);
                }
            }
            for p in cam.lacos.iter_mut().filter(|l| lacos.contains(&l.id)).flat_map(|l| &mut l.ciclo) {
                p.desenho = p.desenho.map(|d| novo_de.get(&d).copied().unwrap_or(d));
            }
            let quebrou: BTreeSet<u64> = caminhos.iter().filter(|(id, tudo)| !**tudo && algum(&escolhidas, &velhas[c], c, **id)).map(|(id, _)| *id).collect();
            for x in cam.celulas.iter_mut().filter(|x| x.movimento.is_some_and(|m| quebrou.contains(&m))) {
                x.movimento = None;
            }
            cam.movimentos.retain(|m| !quebrou.contains(&m.id));
            for mv in cam.movimentos.iter_mut().filter(|m| caminhos.get(&m.id) == Some(&true)) {
                mv.passar(&m);
                for a in mv.antes.iter_mut().flatten() {
                    *a = [a[0] + s.rot, a[1] * s.k, a[2] * s.k];
                }
            }
        }
        // os symbols: quem leva vai antes de quem é levado
        for id in self.em_ordem() {
            if let Some(c) = self.camadas.iter().position(|c| c.id == id && c.tweening()) {
                let foi = camadas.contains(&c);
                let t = velhas[c].tween.as_ref().unwrap();
                let vai = |k: &crate::ChaveTween| foi && frames.is_none_or(|(a, b)| k.frame >= a as f64 && k.frame < b as f64 + 1.0);
                let novas = mexer_chaves(&velhas, &self.camadas, t, &vai, s);
                self.camadas[c].tween.as_mut().unwrap().chaves = novas;
                continue;
            }
            for c in 0..self.camadas.len() {
                let mut feitos: BTreeSet<NoLaco> = BTreeSet::new();
                for i in 0..self.camadas[c].celulas.len() {
                    let x = &velhas[c].celulas[i];
                    let foi = escolhidas.contains(&(c, i));
                    if x.laco.is_some_and(|l| feitos.contains(&l)) || !x.simbolos.iter().any(|q| q.quem == id && (foi || q.pai.is_some())) {
                        continue;
                    }
                    let f = velhas[c].inicio_da_celula(i);
                    let soltos = self.vistos(&velhas, c, f);
                    let mut v = self.camadas[c].celulas[i].simbolos.clone();
                    for (k, q) in x.simbolos.iter().enumerate().filter(|(_, q)| q.quem == id) {
                        let w = if foi { s.no(&soltos[k]) } else { soltos[k].clone() };
                        let base = q.pai.map(|p| matriz_do_sujeito(&self.camadas, Some(p), f as f64, CORRENTE));
                        v[k] = Instancia { pai: q.pai, base, quem: q.quem, modo: q.modo, ini: q.ini, volta: q.volta, vel: q.vel, parar: q.parar, ja: 0, ..w };
                    }
                    feitos.extend(x.laco);
                    self.camadas[c].por_simbolos(i, v);
                }
            }
        }
        true
    }

    /// Como as cópias da célula aparecem no frame, com as camadas dadas.
    fn vistos(&self, camadas: &[Camada], c: usize, f: u32) -> Vec<Instancia> {
        crate::celula_viva(camadas, c, f).map_or_else(Vec::new, |(x, _)| x.simbolos.clone())
    }

    /// Todos os sujeitos da cena, com quem leva antes de quem é levado. O 0 (cópias sem
    /// identidade, que não levam ninguém) vem no fim.
    fn em_ordem(&self) -> Vec<u64> {
        let copias = self.camadas.iter().flat_map(|c| &c.celulas).flat_map(|x| &x.simbolos);
        let mut faltam: Vec<(u64, BTreeSet<u64>)> = Vec::new();
        let mut pais: BTreeMap<u64, BTreeSet<u64>> = BTreeMap::new();
        for c in &self.camadas {
            if let Some(t) = &c.tween {
                pais.entry(c.id).or_default().extend(t.chaves.iter().filter_map(|k| k.i.pai));
            }
        }
        for i in copias.filter(|i| i.quem != 0) {
            pais.entry(i.quem).or_default().extend(i.pai);
        }
        let todos: BTreeSet<u64> = pais.keys().copied().collect();
        for (id, v) in pais {
            faltam.push((id, v.intersection(&todos).copied().collect()));
        }
        let mut ordem = Vec::new();
        while !faltam.is_empty() {
            // numa roda (arquivo estragado), alguém sai assim mesmo
            let i = faltam.iter().position(|(_, p)| p.iter().all(|x| ordem.contains(x))).unwrap_or(0);
            ordem.push(faltam.remove(i).0);
        }
        ordem.push(0);
        ordem
    }
}

/// Alguma célula escolhida faz parte do caminho, ou é ponta dele?
fn algum(escolhidas: &BTreeSet<(usize, usize)>, cam: &Camada, c: usize, id: u64) -> bool {
    let dele = |i: usize| cam.celulas.get(i).is_some_and(|x| x.movimento == Some(id));
    (0..cam.celulas.len()).any(|i| escolhidas.contains(&(c, i)) && (dele(i) || dele(i + 1) || i > 0 && dele(i - 1)))
}
