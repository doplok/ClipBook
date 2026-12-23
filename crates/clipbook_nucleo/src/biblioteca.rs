//! Pastas da Biblioteca e symbols trazidos de outro projeto.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{Camada, Desenho, DesenhoId, Projeto, Retangulo, Simbolo, MAX_NIVEIS};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pasta {
    pub id: u64,
    pub nome: String,
}

/// O que fazer com um symbol trazido que tem o nome de um daqui.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repetido {
    /// O trazido ganha outro nome.
    FicarComOsDois,
    /// Não traz: usa o daqui.
    UsarODaqui,
    /// O daqui passa a ser o trazido, em todo lugar em que aparece.
    Trocar,
}

fn usados(camadas: &[Camada]) -> BTreeSet<u64> {
    let nas_celulas = camadas.iter().flat_map(|c| &c.celulas).flat_map(|c| &c.simbolos);
    nas_celulas.chain(camadas.iter().flat_map(|c| &c.lacos).flat_map(|l| &l.ciclo).flat_map(|p| &p.simbolos)).map(|i| i.simbolo).collect()
}

impl Projeto {
    pub fn nova_pasta(&mut self, nome: &str) -> u64 {
        let id = self.novo_id();
        self.pastas.push(Pasta { id, nome: nome.into() });
        id
    }

    /// Tira a pasta. Os symbols dela voltam para fora.
    pub fn apagar_pasta(&mut self, id: u64) {
        self.pastas.retain(|p| p.id != id);
        self.simbolos.iter_mut().filter(|s| s.pasta == Some(id)).for_each(|s| s.pasta = None);
    }

    pub fn mover_para_pasta(&mut self, simbolo: u64, pasta: Option<u64>) {
        let existe = pasta.is_none_or(|p| self.pastas.iter().any(|x| x.id == p));
        if let Some(s) = self.simbolos.iter_mut().find(|s| s.id == simbolo && existe) {
            s.pasta = pasta;
        }
    }

    /// Os symbols pedidos e os que estão dentro deles, os de dentro primeiro.
    pub fn com_os_de_dentro(&self, ids: &[u64]) -> Vec<u64> {
        fn entrar(p: &Projeto, id: u64, v: &mut Vec<u64>, resta: usize) {
            let Some(s) = p.simbolo(id).filter(|_| resta > 0 && !v.contains(&id)) else { return };
            usados(&s.camadas).into_iter().for_each(|f| entrar(p, f, v, resta - 1));
            if !v.contains(&id) {
                v.push(id);
            }
        }
        let mut v = Vec::new();
        ids.iter().for_each(|&id| entrar(self, id, &mut v, MAX_NIVEIS + 2));
        v
    }

    /// Nomes pedidos (e os de dentro) que já existem aqui.
    pub fn nomes_repetidos(&self, de: &Projeto, ids: &[u64]) -> Vec<String> {
        let nomes = de.com_os_de_dentro(ids).into_iter().filter_map(|id| de.simbolo(id)).map(|s| s.nome.clone());
        nomes.filter(|n| self.simbolos.iter().any(|s| s.nome == *n)).collect()
    }

    /// Traz symbols de outro projeto, com os que estão dentro deles. O outro não muda. Devolve os
    /// ids daqui dos que foram pedidos.
    pub fn trazer_simbolos(&mut self, de: &Projeto, ids: &[u64], repetido: Repetido, pasta: Option<u64>) -> Vec<u64> {
        let (simbolos, versao) = (self.simbolos.clone(), self.versao_formato);
        let r = self.trazer(de, ids, repetido, pasta);
        // trocar um symbol pode deixar um dentro dele mesmo: aí ficam os dois
        if repetido != Repetido::FicarComOsDois && self.simbolos.iter().any(|s| self.contem_simbolo(s.id, s.id) || !self.cabe(s.id)) {
            (self.simbolos, self.versao_formato) = (simbolos, versao);
            return self.trazer(de, ids, Repetido::FicarComOsDois, pasta);
        }
        r
    }

    fn trazer(&mut self, de: &Projeto, ids: &[u64], repetido: Repetido, pasta: Option<u64>) -> Vec<u64> {
        let mut novo_de: BTreeMap<u64, u64> = BTreeMap::new();
        let mut desenhos: BTreeMap<DesenhoId, DesenhoId> = BTreeMap::new();
        for id in de.com_os_de_dentro(ids) {
            let Some(s) = de.simbolo(id) else { continue };
            let daqui = self.simbolos.iter().position(|x| x.nome == s.nome);
            if let (Some(k), Repetido::UsarODaqui) = (daqui, repetido) {
                novo_de.insert(id, self.simbolos[k].id);
                continue;
            }
            let camadas = self.copiar_camadas(de, &s.camadas, &novo_de, &mut desenhos);
            let novo = match daqui {
                Some(k) if repetido == Repetido::Trocar => {
                    self.simbolos[k].camadas = camadas;
                    self.simbolos[k].id
                }
                _ => {
                    let nome = if daqui.is_some() { self.nome_sem_repetir(&s.nome) } else { s.nome.clone() };
                    let novo = self.novo_id();
                    self.simbolos.insert(0, Simbolo { id: novo, nome, camadas, pasta });
                    self.versao_formato = self.versao_formato.max(2);
                    novo
                }
            };
            novo_de.insert(id, novo);
        }
        ids.iter().filter_map(|i| novo_de.get(i).copied()).collect()
    }

    /// "Boca" → "Boca 2"; "Boca 2" → "Boca 3".
    fn nome_sem_repetir(&self, nome: &str) -> String {
        let base = match nome.rsplit_once(' ') {
            Some((b, n)) if !b.is_empty() && n.parse::<u32>().is_ok() => b,
            _ => nome,
        };
        (2..).map(|n| format!("{base} {n}")).find(|n| self.simbolos.iter().all(|s| s.nome != *n)).unwrap()
    }

    fn copiar_camadas(&mut self, de: &Projeto, camadas: &[Camada], simbolos: &BTreeMap<u64, u64>, desenhos: &mut BTreeMap<DesenhoId, DesenhoId>) -> Vec<Camada> {
        let mut novas = camadas.to_vec();
        // números novos para camadas, loops e caminhos, com as ligações entre eles
        let das_camadas: BTreeMap<u64, u64> = novas.iter().map(|c| (c.id, self.novo_id())).collect();
        for c in &mut novas {
            c.id = das_camadas[&c.id];
            if let Some(m) = &mut c.mascara {
                m.camadas = m.camadas.iter().filter_map(|x| das_camadas.get(x).copied()).collect();
            }
            let mut outros: BTreeMap<u64, u64> = BTreeMap::new();
            for id in c.lacos.iter_mut().map(|l| &mut l.id).chain(c.movimentos.iter_mut().map(|m| &mut m.id)) {
                let n = self.novo_id();
                outros.insert(*id, n);
                *id = n;
            }
            for x in &mut c.celulas {
                x.movimento = x.movimento.and_then(|m| outros.get(&m).copied());
                if let Some(l) = &mut x.laco {
                    l.id = outros.get(&l.id).copied().unwrap_or(l.id);
                }
            }
            let celulas = c.celulas.iter_mut().map(|x| (&mut x.desenho, &mut x.simbolos));
            for (d, v) in celulas.chain(c.lacos.iter_mut().flat_map(|l| &mut l.ciclo).map(|p| (&mut p.desenho, &mut p.simbolos))) {
                *d = d.and_then(|id| match desenhos.get(&id) {
                    Some(n) => Some(*n),
                    None => {
                        let n = self.adicionar_desenho(outro_canvas(de.desenhos.get(&id)?, self.largura, self.altura));
                        desenhos.insert(id, n);
                        Some(n)
                    }
                });
                v.retain(|i| simbolos.contains_key(&i.simbolo));
                v.iter_mut().for_each(|i| i.simbolo = simbolos[&i.simbolo]);
            }
        }
        novas.retain(|c| c.tween.as_ref().is_none_or(|t| t.simbolos().iter().all(|s| simbolos.contains_key(s))));
        novas.iter_mut().filter_map(|c| c.tween.as_mut()).flat_map(|t| &mut t.chaves).for_each(|k| k.i.simbolo = simbolos.get(&k.i.simbolo).copied().unwrap_or(0));
        // quem leva quem: as camadas e as cópias também têm números novos aqui
        let copias = |c: &Camada| c.celulas.iter().flat_map(|x| &x.simbolos).map(|i| i.quem).filter(|q| *q != 0).collect::<Vec<_>>();
        let mut quem = das_camadas;
        for q in novas.iter().flat_map(copias).collect::<std::collections::BTreeSet<_>>() {
            let n = self.novo_id();
            quem.insert(q, n);
        }
        for c in &mut novas {
            let nas_celulas = c.celulas.iter_mut().flat_map(|x| &mut x.simbolos).chain(c.lacos.iter_mut().flat_map(|l| &mut l.ciclo).flat_map(|p| &mut p.simbolos));
            for i in nas_celulas.chain(c.tween.iter_mut().flat_map(|t| &mut t.chaves).map(|k| &mut k.i)) {
                i.quem = quem.get(&i.quem).copied().unwrap_or(0);
                i.pai = i.pai.map(|p| quem.get(&p).copied().unwrap_or(p));
            }
        }
        if novas.is_empty() {
            novas.push(Camada { celulas: vec![crate::Celula::vazia(1)], ..Camada::nova(self.novo_id(), crate::nomes::camada(1)) });
        }
        novas
    }
}

/// O mesmo desenho num projeto de outro tamanho: nada muda de lugar nem é cortado.
fn outro_canvas(d: &Desenho, largura: u32, altura: u32) -> Desenho {
    if (d.largura, d.altura) == (largura, altura) {
        return d.clone();
    }
    let mut n = Desenho::vazio(largura, altura);
    if let Some(c) = d.caixa() {
        // em faixas, para não copiar um cenário enorme de uma vez
        for y in (c.y0..c.y1).step_by(256) {
            let r = Retangulo::novo(c.x0, y, c.x1, (y + 256).min(c.y1));
            n.colar_regiao(&r, &d.copiar_regiao(&r));
        }
        n.arrumar();
    }
    n
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::{Celula, Historico, Instancia};

    fn com(w: u32, h: u32, nomes: &[&str]) -> Projeto {
        let mut p = Projeto::novo("t", w, h, 12);
        for (k, n) in nomes.iter().enumerate() {
            let mut d = p.desenho_vazio();
            d.por(k as i32 + 3, 4, [k as u8 + 1, 0, 0, 255]);
            d.por(w as i32 + 40, 4, [9, 9, 9, 255]);
            let d = p.adicionar_desenho(d);
            let mut camadas = p.camada_de_um_frame(Celula::com(d, 1));
            // cada um tem o anterior dentro
            if let Some(a) = p.simbolos.first().map(|s| s.id) {
                camadas[0].celulas[0].simbolos.push(Instancia::nova(a, [1.0, 1.0]));
            }
            p.adicionar_simbolo(n, camadas);
        }
        p
    }

    #[test]
    fn pastas() {
        let mut p = com(8, 8, &["Olho", "Boca"]);
        let mut h = Historico::default();
        let boca = p.simbolos[0].id;
        let pasta = h.tudo(&mut p, |p| p.nova_pasta("Rosto"));
        h.tudo(&mut p, |p| p.mover_para_pasta(boca, Some(pasta)));
        h.tudo(&mut p, |p| p.apagar_pasta(pasta));
        assert!(p.pastas.is_empty() && p.simbolos.len() == 2 && p.simbolos[0].pasta.is_none());
        h.desfazer(&mut p);
        assert!(p.pastas.len() == 1 && p.simbolos[0].pasta == Some(pasta));
        h.desfazer(&mut p);
        h.desfazer(&mut p);
        assert!(p.pastas.is_empty() && p.simbolos[0].pasta.is_none());
    }

    #[test]
    fn trazer_leva_os_de_dentro_e_nao_muda_a_origem() {
        let de = com(8, 8, &["Olho", "Rosto", "Corpo"]);
        let antes = (de.simbolos.clone(), de.desenhos.clone());
        let mut p = com(20, 10, &["Casa"]);
        let mut h = Historico::default();
        let v = h.tudo(&mut p, |p| p.trazer_simbolos(&de, &[de.simbolos[0].id], Repetido::FicarComOsDois, None));
        assert_eq!((v.len(), p.simbolos.len()), (1, 4));
        assert_eq!((de.simbolos.clone(), de.desenhos.clone()), antes);
        let corpo = p.simbolo(v[0]).unwrap();
        assert_eq!(corpo.nome, "Corpo");
        let d = &p.desenhos[&corpo.camadas[0].celulas[0].desenho.unwrap()];
        assert_eq!((d.largura, d.pixel(5, 4), d.pixel(48, 4)), (20, [3, 0, 0, 255], [9, 9, 9, 255]), "no mesmo lugar, sem cortar");
        assert_eq!(p.com_os_de_dentro(&v).len(), 3);
        assert!(p.simbolos.iter().all(|s| !p.contem_simbolo(s.id, s.id)));
        h.desfazer(&mut p);
        assert_eq!(p.simbolos.len(), 1);
    }

    #[test]
    fn nomes_que_se_repetem() {
        let de = com(8, 8, &["Olho", "Rosto"]);
        let rosto = de.simbolos[0].id;
        let base = com(8, 8, &["Olho"]);
        let olho = base.simbolos[0].id;
        assert_eq!(base.nomes_repetidos(&de, &[rosto]), ["Olho"]);
        let mut p = base.clone();
        p.trazer_simbolos(&de, &[rosto], Repetido::FicarComOsDois, None);
        assert_eq!(p.simbolos.iter().map(|s| s.nome.as_str()).collect::<Vec<_>>(), ["Rosto", "Olho 2", "Olho"]);
        let mut p = base.clone();
        let v = p.trazer_simbolos(&de, &[rosto], Repetido::UsarODaqui, None);
        assert!(p.simbolos.len() == 2 && p.contem_simbolo(v[0], olho));
        let mut p = base.clone();
        p.trazer_simbolos(&de, &[rosto], Repetido::Trocar, None);
        assert!(p.simbolos.len() == 2 && p.simbolo(olho).unwrap().camadas != base.simbolo(olho).unwrap().camadas);
        // aqui o Olho tem o Rosto dentro; lá é o contrário. Trocar daria uma volta: ficam os dois
        let mut p = com(8, 8, &["Rosto", "Olho"]);
        p.trazer_simbolos(&de, &[rosto], Repetido::Trocar, None);
        assert!(p.simbolos.iter().all(|s| !p.contem_simbolo(s.id, s.id)));
        let mut p = com(8, 8, &["Rosto", "Olho"]);
        p.trazer_simbolos(&de, &[de.simbolos[1].id, rosto], Repetido::UsarODaqui, None);
        assert_eq!(p.simbolos.len(), 2);
    }
}
