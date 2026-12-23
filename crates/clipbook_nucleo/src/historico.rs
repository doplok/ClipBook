//! Desfazer/refazer como lista de comandos.
//!
//! Mudanças de pixels guardam só a região alterada (antes e depois), para
//! caber 50 passos na memória do celular. Mudanças de estrutura (timeline,
//! camadas) guardam só as camadas, que são pequenas — os desenhos em si nunca
//! são apagados enquanto o histórico pode precisar deles.

use std::collections::BTreeMap;

use crate::{Camada, Camera, Desenho, DesenhoId, FaixaAudio, Pasta, Projeto, Retangulo, Simbolo};

#[derive(Clone, Debug)]
pub enum Mudanca {
    Pixels { desenho: DesenhoId, ret: Retangulo, antes: Vec<u8>, depois: Vec<u8> },
    Estrutura { antes: Vec<Camada>, depois: Vec<Camada> },
    Camera { antes: Option<Camera>, depois: Option<Camera> },
    /// Faixas de áudio (os bytes ficam em `arquivos_audio` e não são apagados).
    Audios { antes: Vec<FaixaAudio>, depois: Vec<FaixaAudio> },
    /// A Biblioteca (os pixels dos symbols ficam em `desenhos`, como os da cena).
    Simbolos { antes: Vec<Simbolo>, depois: Vec<Simbolo> },
    Pastas { antes: Vec<Pasta>, depois: Vec<Pasta> },
    /// Várias mudanças que o usuário vê como uma só (ex.: criar o frame + o traço).
    Grupo(Vec<Mudanca>),
    /// Arrumação interna que não muda nada na tela (separar uma cópia antes de desenhar).
    /// Desfazer e refazer passam direto por ela, junto com o passo vizinho.
    Silenciosa(Box<Mudanca>),
}

impl Mudanca {
    fn silenciosa(&self) -> bool {
        matches!(self, Mudanca::Silenciosa(_))
    }
}

/// O que um desfazer/refazer alterou, para atualizar caches e salvar.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Efeito {
    pub estrutura: bool,
    pub simbolos: bool,
    pub desenhos: Vec<DesenhoId>,
}

pub struct Historico {
    feitos: Vec<Mudanca>,
    desfeitos: Vec<Mudanca>,
    grupo: Option<Vec<Mudanca>>,
    pub limite: usize,
    /// Desenhos como eram antes dos passos que já saíram da lista (só dentro de um symbol, onde
    /// tudo o que foi feito ainda vira um passo de fora).
    originais: Option<BTreeMap<DesenhoId, Desenho>>,
}

impl Default for Historico {
    fn default() -> Self {
        Self { feitos: Vec::new(), desfeitos: Vec::new(), grupo: None, limite: 50, originais: None }
    }
}

impl Historico {
    /// A partir daqui, tudo o que for registrado vira um passo só (até [`Self::fechar_grupo`]).
    pub fn abrir_grupo(&mut self) {
        if self.grupo.is_none() {
            self.grupo = Some(Vec::new());
        }
    }

    /// Joga fora o grupo aberto sem registrar nada (quem chamou desfaz as mudanças).
    pub fn descartar_grupo(&mut self) {
        self.grupo = None;
    }

    pub fn fechar_grupo(&mut self) {
        if let Some(mut g) = self.grupo.take() {
            match g.len() {
                0 => {}
                1 => self.registrar(g.pop().unwrap()),
                _ => self.registrar(Mudanca::Grupo(g)),
            }
        }
    }

    pub fn registrar(&mut self, m: Mudanca) {
        self.desfeitos.clear();
        if let Some(g) = &mut self.grupo {
            g.push(m);
            return;
        }
        self.feitos.push(m);
        if self.feitos.len() > self.limite && self.originais.is_none() {
            self.feitos.remove(0);
        }
    }

    /// Registra o que mudou num desenho, em pedaços pequenos. Devolve se algo mudou.
    pub fn pixels(&mut self, id: DesenhoId, antes: &Desenho, depois: &Desenho) -> bool {
        let mut v = pedacos(id, antes, depois);
        match v.len() {
            0 => return false,
            1 => self.registrar(v.pop().unwrap()),
            _ => self.registrar(Mudanca::Grupo(v)),
        }
        true
    }

    /// Atalho: roda `f` sobre a estrutura do projeto (camadas e câmera) e registra o antes/depois.
    pub fn estrutura<R>(&mut self, p: &mut Projeto, f: impl FnOnce(&mut Projeto) -> R) -> R {
        let (antes, camera) = (p.camadas.clone(), p.camera.clone());
        let r = f(p);
        p.arrumar_presas(Some(&antes), &[]);
        let mut v = Vec::new();
        if p.camera != camera {
            v.push(Mudanca::Camera { antes: camera, depois: p.camera.clone() });
        }
        if p.camadas != antes {
            v.push(Mudanca::Estrutura { antes, depois: p.camadas.clone() });
        }
        match v.len() {
            0 => {}
            1 => self.registrar(v.pop().unwrap()),
            _ => self.registrar(Mudanca::Grupo(v)),
        }
        r
    }

    /// Como [`Self::estrutura`], para arrumações que não aparecem na tela.
    /// Fora de um grupo, não contam como um passo do desfazer.
    pub fn estrutura_silenciosa<R>(&mut self, p: &mut Projeto, f: impl FnOnce(&mut Projeto) -> R) -> R {
        let antes = p.camadas.clone();
        let r = f(p);
        if p.camadas != antes {
            let m = Mudanca::Estrutura { antes, depois: p.camadas.clone() };
            self.registrar(if self.grupo.is_some() { m } else { Mudanca::Silenciosa(Box::new(m)) });
        }
        r
    }

    /// Como [`Self::estrutura`], para o que mexe também na Biblioteca. Um passo só.
    pub fn tudo<R>(&mut self, p: &mut Projeto, f: impl FnOnce(&mut Projeto) -> R) -> R {
        let (camadas, simbolos, pastas) = (p.camadas.clone(), p.simbolos.clone(), p.pastas.clone());
        let r = f(p);
        p.arrumar_presas(Some(&camadas), &simbolos);
        let mut v = Vec::new();
        if p.pastas != pastas {
            v.push(Mudanca::Pastas { antes: pastas, depois: p.pastas.clone() });
        }
        if p.simbolos != simbolos {
            v.push(Mudanca::Simbolos { antes: simbolos, depois: p.simbolos.clone() });
        }
        if p.camadas != camadas {
            v.push(Mudanca::Estrutura { antes: camadas, depois: p.camadas.clone() });
        }
        match v.len() {
            0 => {}
            1 => self.registrar(v.pop().unwrap()),
            _ => self.registrar(Mudanca::Grupo(v)),
        }
        r
    }

    // ---- dentro de um symbol

    /// Histórico de uma visita a um symbol: nada se perde até [`Self::resumir`].
    pub fn de_dentro() -> Self {
        Self { originais: Some(BTreeMap::new()), ..Self::default() }
    }

    /// Tira os passos mais antigos que o limite, guardando como cada desenho era antes deles.
    pub fn podar(&mut self, p: &Projeto) {
        let Some(orig) = &mut self.originais else { return };
        while self.feitos.len() > self.limite {
            let mut regioes = Vec::new();
            pixels(&self.feitos[0], &mut |d, _, _, _| regioes.push(d));
            for id in regioes {
                if !orig.contains_key(&id) {
                    if let Some(d) = voltar_desenho(p, &self.feitos, id) {
                        orig.insert(id, d);
                    }
                }
            }
            self.feitos.remove(0);
        }
    }

    /// Tudo o que foi feito nos pixels, do começo ao fim, como uma lista de mudanças.
    pub fn resumir(mut self, p: &Projeto) -> Vec<Mudanca> {
        self.fechar_grupo();
        let mut ids = std::collections::BTreeSet::new();
        self.feitos.iter().for_each(|m| pixels(m, &mut |d, _, _, _| { ids.insert(d); }));
        let mut orig = self.originais.take().unwrap_or_default();
        ids.extend(orig.keys().copied());
        ids.into_iter()
            .flat_map(|id| {
                let antes = orig.remove(&id).or_else(|| voltar_desenho(p, &self.feitos, id));
                antes.zip(p.desenhos.get(&id)).map_or_else(Vec::new, |(a, d)| pedacos(id, &a, d))
            })
            .collect()
    }

    pub fn audios<R>(&mut self, p: &mut Projeto, f: impl FnOnce(&mut Projeto) -> R) -> R {
        let antes = p.audios.clone();
        let r = f(p);
        if p.audios != antes {
            self.registrar(Mudanca::Audios { antes, depois: p.audios.clone() });
        }
        r
    }

    pub fn pode_desfazer(&self) -> bool {
        self.feitos.iter().any(|m| !m.silenciosa())
    }
    pub fn pode_refazer(&self) -> bool {
        self.desfeitos.iter().any(|m| !m.silenciosa())
    }

    /// Desfaz o último passo e diz o que mudou.
    pub fn desfazer(&mut self, p: &mut Projeto) -> Option<Efeito> {
        self.fechar_grupo();
        if !self.pode_desfazer() {
            return None;
        }
        let mut e = Efeito::default();
        while let Some(m) = self.feitos.pop() {
            aplicar(p, &m, true, &mut e);
            let fim = !m.silenciosa();
            self.desfeitos.push(m);
            if fim {
                break;
            }
        }
        Some(e)
    }

    pub fn refazer(&mut self, p: &mut Projeto) -> Option<Efeito> {
        self.fechar_grupo();
        if !self.pode_refazer() {
            return None;
        }
        let mut e = Efeito::default();
        while let Some(m) = self.desfeitos.pop() {
            aplicar(p, &m, false, &mut e);
            let fim = !m.silenciosa();
            self.feitos.push(m);
            if fim {
                break;
            }
        }
        Some(e)
    }
}

fn pedacos(id: DesenhoId, antes: &Desenho, depois: &Desenho) -> Vec<Mudanca> {
    antes.mudancas(depois).into_iter().map(|ret| Mudanca::Pixels { desenho: id, ret, antes: antes.copiar_regiao(&ret), depois: depois.copiar_regiao(&ret) }).collect()
}

/// Chama `f` em cada mudança de pixels, na ordem.
fn pixels<'a>(m: &'a Mudanca, f: &mut dyn FnMut(DesenhoId, &'a Retangulo, &'a [u8], &'a [u8])) {
    match m {
        Mudanca::Pixels { desenho, ret, antes, depois } => f(*desenho, ret, antes, depois),
        Mudanca::Grupo(v) => v.iter().for_each(|m| pixels(m, f)),
        Mudanca::Silenciosa(m) => pixels(m, f),
        _ => {}
    }
}

/// O desenho como era antes de todos estes passos.
fn voltar_desenho(p: &Projeto, feitos: &[Mudanca], id: DesenhoId) -> Option<Desenho> {
    let mut d = p.desenhos.get(&id)?.clone();
    let mut regioes = Vec::new();
    feitos.iter().for_each(|m| pixels(m, &mut |x, ret, antes, _| if x == id { regioes.push((ret, antes)) }));
    regioes.iter().rev().for_each(|(ret, antes)| d.colar_regiao(ret, antes));
    Some(d)
}

fn aplicar(p: &mut Projeto, m: &Mudanca, voltar: bool, e: &mut Efeito) {
    match m {
        Mudanca::Pixels { desenho, ret, antes, depois } => {
            if let Some(d) = p.desenhos.get_mut(desenho) {
                d.colar_regiao(ret, if voltar { antes } else { depois });
            }
            if !e.desenhos.contains(desenho) {
                e.desenhos.push(*desenho);
            }
        }
        Mudanca::Estrutura { antes, depois } => {
            p.camadas = if voltar { antes.clone() } else { depois.clone() };
            e.estrutura = true;
        }
        Mudanca::Camera { antes, depois } => {
            p.camera = if voltar { antes.clone() } else { depois.clone() };
            e.estrutura = true;
        }
        Mudanca::Simbolos { antes, depois } => {
            p.simbolos = if voltar { antes.clone() } else { depois.clone() };
            e.simbolos = true;
        }
        Mudanca::Pastas { antes, depois } => {
            p.pastas = if voltar { antes.clone() } else { depois.clone() };
            e.simbolos = true;
        }
        Mudanca::Audios { antes, depois } => {
            p.audios = if voltar { antes.clone() } else { depois.clone() };
            e.estrutura = true;
        }
        Mudanca::Silenciosa(m) => aplicar(p, m, voltar, e),
        Mudanca::Grupo(lista) => {
            if voltar {
                lista.iter().rev().for_each(|m| aplicar(p, m, true, e));
            } else {
                lista.iter().for_each(|m| aplicar(p, m, false, e));
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn desfaz_e_refaz_pixels_e_estrutura() {
        let mut p = Projeto::novo("t", 4, 4, 12);
        let mut h = Historico::default();
        let id = p.garantir_desenho(0, 0);
        let ret = Retangulo { x0: 1, y0: 1, x1: 3, y1: 3 };
        let antes = p.desenhos[&id].copiar_regiao(&ret);
        let d = p.desenhos.get_mut(&id).unwrap();
        d.por(1, 1, [0, 0, 0, 255]);
        let depois = p.desenhos[&id].copiar_regiao(&ret);
        h.registrar(Mudanca::Pixels { desenho: id, ret, antes, depois });
        h.estrutura(&mut p, |p| p.definir_exposicao(0, 0, 4));
        assert_eq!(p.duracao(), 4);

        h.desfazer(&mut p);
        assert_eq!(p.duracao(), 1);
        h.desfazer(&mut p);
        assert_eq!(p.desenhos[&id].pixel(1, 1)[3], 0);
        h.refazer(&mut p);
        assert_eq!(p.desenhos[&id].pixel(1, 1)[3], 255);
        h.refazer(&mut p);
        assert_eq!(p.duracao(), 4);
        assert!(!h.pode_refazer());
    }

    #[test]
    fn separar_copia_nao_conta_como_passo() {
        let mut p = Projeto::novo("t", 4, 4, 12);
        let mut h = Historico::default();
        let id = h.estrutura(&mut p, |p| p.garantir_desenho(0, 0));
        h.estrutura(&mut p, |p| p.duplicar_em_todas(0, 1));
        let novo = h.estrutura_silenciosa(&mut p, |p| p.separar_copia(0, 1)).unwrap();
        assert_ne!(novo, id);
        let ret = Retangulo { x0: 0, y0: 0, x1: 1, y1: 1 };
        h.registrar(Mudanca::Pixels { desenho: novo, ret, antes: vec![0; 4], depois: vec![9, 9, 9, 255] });
        h.desfazer(&mut p); // pixels
        h.desfazer(&mut p); // a separação e o duplicar, juntos
        assert_eq!(p.duracao(), 1);
        h.refazer(&mut p);
        assert_eq!(p.duracao(), 2);
        h.refazer(&mut p);
        let visto = p.camadas[0].desenho_no_frame(1).unwrap();
        assert_eq!(p.desenhos[&visto].pixel(0, 0), [9, 9, 9, 255]);
        assert!(!h.pode_refazer());
    }

    /// Muitos passos dentro de um symbol viram um só, exato, mesmo depois da poda.
    #[test]
    fn visita_ao_symbol_vira_um_passo_exato() {
        let mut p = Projeto::novo("t", 8, 8, 12);
        let id = p.garantir_desenho(0, 0);
        p.desenhos.get_mut(&id).unwrap().por(1, 0, [0, 0, 0, 200]);
        let original = p.desenhos[&id].clone();
        let mut h = Historico::de_dentro();
        for k in 0..130i32 {
            let ret = Retangulo { x0: k % 7, y0: k % 5, x1: k % 7 + 2, y1: k % 5 + 3 };
            let d = p.desenhos.get_mut(&id).unwrap();
            let antes = d.copiar_regiao(&ret);
            d.colar_regiao(&ret, &vec![k as u8 + 1; 24]);
            let depois = d.copiar_regiao(&ret);
            h.registrar(Mudanca::Pixels { desenho: id, ret, antes, depois });
            h.podar(&p);
        }
        let fim = p.desenhos[&id].clone();
        assert_eq!(h.feitos.len(), 50);
        (0..3).for_each(|_| drop(h.desfazer(&mut p)));
        (0..3).for_each(|_| drop(h.refazer(&mut p)));
        let m = h.resumir(&p);
        assert_eq!(m.len(), 1);
        let mut fora = Historico::default();
        fora.registrar(Mudanca::Grupo(m));
        fora.desfazer(&mut p);
        assert_eq!(p.desenhos[&id], original);
        fora.refazer(&mut p);
        assert_eq!(p.desenhos[&id], fim);
    }

    #[test]
    fn grupo_desfaz_de_uma_vez() {
        let mut p = Projeto::novo("t", 4, 4, 12);
        let mut h = Historico::default();
        h.abrir_grupo();
        let id = h.estrutura(&mut p, |p| p.garantir_desenho(0, 0));
        let ret = Retangulo { x0: 0, y0: 0, x1: 1, y1: 1 };
        let antes = p.desenhos[&id].copiar_regiao(&ret);
        p.desenhos.get_mut(&id).unwrap().por(0, 0, [0, 0, 0, 255]);
        let depois = p.desenhos[&id].copiar_regiao(&ret);
        h.registrar(Mudanca::Pixels { desenho: id, ret, antes, depois });
        h.fechar_grupo();
        let e = h.desfazer(&mut p).unwrap();
        assert!(e.estrutura && e.desenhos == [id]);
        assert!(p.camadas[0].celulas[0].desenho.is_none());
        assert!(!h.pode_desfazer());
        h.refazer(&mut p);
        assert_eq!(p.camadas[0].celulas[0].desenho, Some(id));
        assert_eq!(p.desenhos[&id].pixel(0, 0)[3], 255);
    }
}
