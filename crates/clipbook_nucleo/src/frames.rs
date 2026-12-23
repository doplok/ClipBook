//! Operações de frames: em todas as camadas (layout Iniciante) e loops (Avançado).
//!
//! ## Como um loop é guardado
//!
//! As células continuam sendo a verdade: um loop de 3 desenhos esticado até 6
//! frames são 6 células de 1 frame, cada uma apontando para o [`Laco`] dela e para
//! o passo do ciclo. Por isso tocar, exportar e desenhar não precisam saber de
//! loops, e uma versão antiga do app abre o projeto como frames comuns.
//!
//! O [`Laco`] guarda o ciclo inteiro, mesmo quando o loop foi encurtado no meio de
//! uma volta, para poder esticar de novo sem perder desenho.

use std::ops::Range;

use serde::{Deserialize, Serialize};

use crate::simbolo::avancar_todas;
use crate::{Camada, Celula, Desenho, DesenhoId, Instancia, ModoSimbolo, Projeto, EXPOSICAO_MAX};

/// Um desenho do ciclo de um loop (mesmo sentido dos campos de [`Celula`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Passo {
    pub desenho: Option<DesenhoId>,
    #[serde(default)]
    pub copia: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub simbolos: Vec<Instancia>,
}

/// Um loop de uma camada.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Laco {
    pub id: u64,
    pub ciclo: Vec<Passo>,
}

/// Lugar de uma célula dentro de um loop.
#[derive(PartialOrd, Ord, Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct NoLaco {
    pub id: u64,
    pub passo: u16,
}

/// Frames copiados (um frame, um hold ou um loop inteiro), com os pixels do momento da cópia.
#[derive(Clone, Debug)]
pub struct FramesCopiados {
    desenhos: Vec<Desenho>,
    /// (desenho, symbols, exposição, passo do loop)
    celulas: Vec<(Option<usize>, Vec<Instancia>, u16, Option<u16>)>,
    ciclo: Vec<(Option<usize>, Vec<Instancia>)>,
    /// A camada de onde vieram: só nela as cópias continuam sendo as mesmas.
    camada: u64,
}

impl FramesCopiados {
    /// Symbols usados nos frames copiados.
    pub fn simbolos(&self) -> std::collections::BTreeSet<u64> {
        self.celulas.iter().map(|c| &c.1).chain(self.ciclo.iter().map(|c| &c.1)).flatten().map(|i| i.simbolo).collect()
    }
}

/// Estado da estrutura, para refazer um arrasto do zero a cada quadro.
#[derive(Clone, Debug)]
pub struct Instantaneo {
    pub camadas: Vec<Camada>,
    proximo_id: u64,
}

/// Quem usa um desenho: uma célula solta ou um passo de loop (todas as voltas juntas).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Dono {
    Celula(usize, usize),
    Passo(usize, NoLaco),
}

impl Camada {
    pub fn laco(&self, id: u64) -> Option<&Laco> {
        self.lacos.iter().find(|l| l.id == id)
    }

    /// O frame, hold ou loop inteiro de que a célula faz parte.
    pub fn bloco(&self, celula: usize) -> Range<usize> {
        let Some(no) = self.celulas[celula].laco else { return celula..celula + 1 };
        let igual = |i: &usize| self.celulas[*i].laco.is_some_and(|l| l.id == no.id);
        let ini = (0..celula).rev().take_while(igual).last().unwrap_or(celula);
        let fim = (celula..self.celulas.len()).take_while(igual).last().unwrap_or(celula);
        ini..fim + 1
    }

    /// O bloco da célula é um loop (ou um desenho segurado por mais de um frame)?
    pub fn e_laco(&self, celula: usize) -> bool {
        self.celulas.get(celula).is_some_and(|c| c.laco.is_some() || (c.exposicao > 1 && c.tem_conteudo()))
    }

    /// Ids de todos os desenhos que a camada usa, inclusive os guardados nos loops.
    pub fn desenhos_usados(&self) -> impl Iterator<Item = DesenhoId> + '_ {
        self.celulas.iter().filter_map(|c| c.desenho).chain(self.lacos.iter().flat_map(|l| l.ciclo.iter().filter_map(|p| p.desenho)))
    }

    /// Tira loops sem células e transforma loop de um frame só em frame comum.
    pub(crate) fn arrumar_lacos(&mut self) {
        // caminhos do Inbetween sem nenhum frame
        let celulas = &self.celulas;
        self.movimentos.retain(|m| celulas.iter().any(|c| c.movimento == Some(m.id)));
        let mut tirar = Vec::new();
        for l in &self.lacos {
            let n = self.celulas.iter().filter(|c| c.laco.is_some_and(|x| x.id == l.id)).count();
            if n == 0 || (n == 1 && l.ciclo.len() == 1) {
                tirar.push(l.id);
            }
        }
        self.lacos.retain(|l| !tirar.contains(&l.id));
        for c in &mut self.celulas {
            if c.laco.is_some_and(|x| tirar.contains(&x.id)) {
                c.laco = None;
            }
        }
        if self.celulas.is_empty() {
            self.celulas.push(Celula::vazia(1));
        }
    }

    /// Junta trechos vazios vizinhos.
    fn juntar_vazias(&mut self) {
        let vazia = |x: &Celula| !x.tem_conteudo() && x.laco.is_none() && x.movimento.is_none();
        self.celulas.dedup_by(|b, a| {
            let junta = vazia(a) && vazia(b) && a.exposicao + b.exposicao <= EXPOSICAO_MAX;
            if junta {
                a.exposicao += b.exposicao;
            }
            junta
        });
    }

    /// Frames vazios do fim da camada (`dur`) até `ate`.
    fn completar(&mut self, dur: u32, ate: u32) {
        let mut falta = ate.saturating_sub(dur);
        while falta > 0 {
            let n = falta.min(EXPOSICAO_MAX as u32);
            self.celulas.push(Celula::vazia(n as u16));
            falta -= n;
        }
    }

    fn celula_do_ciclo(&self, id: u64, passo: usize) -> Celula {
        let l = self.laco(id).expect("loop existe");
        let k = passo % l.ciclo.len();
        Celula { desenho: l.ciclo[k].desenho, copia: l.ciclo[k].copia, laco: Some(NoLaco { id, passo: k as u16 }), simbolos: l.ciclo[k].simbolos.clone(), ..Celula::vazia(1) }
    }
}

impl Projeto {
    pub fn instantaneo(&self) -> Instantaneo {
        Instantaneo { camadas: self.camadas.clone(), proximo_id: self.proximo_id }
    }

    /// Volta as camadas ao instantâneo e joga fora os desenhos criados depois dele.
    pub fn restaurar(&mut self, i: &Instantaneo) {
        self.camadas = i.camadas.clone();
        self.desenhos.retain(|&id, _| id < i.proximo_id);
        self.proximo_id = i.proximo_id;
    }

    // ---------------------------------------------------------------- quem usa o desenho

    fn dono(&self, camada: usize, celula: usize) -> Dono {
        match self.camadas[camada].celulas[celula].laco {
            Some(no) => Dono::Passo(camada, no),
            None => Dono::Celula(camada, celula),
        }
    }

    /// Passa por todas as referências a desenhos (células e ciclos dos loops).
    fn visitar(&mut self, mut f: impl FnMut(Dono, &mut Option<DesenhoId>, &mut bool)) {
        for (ci, c) in self.camadas.iter_mut().enumerate() {
            for (i, cel) in c.celulas.iter_mut().enumerate() {
                let dono = match cel.laco {
                    Some(no) => Dono::Passo(ci, no),
                    None => Dono::Celula(ci, i),
                };
                f(dono, &mut cel.desenho, &mut cel.copia);
            }
            for l in &mut c.lacos {
                for (k, p) in l.ciclo.iter_mut().enumerate() {
                    f(Dono::Passo(ci, NoLaco { id: l.id, passo: k as u16 }), &mut p.desenho, &mut p.copia);
                }
            }
        }
    }

    pub(crate) fn definir_desenho(&mut self, camada: usize, celula: usize, id: DesenhoId) {
        let dono = self.dono(camada, celula);
        self.visitar(|d, des, copia| {
            if d == dono {
                *des = Some(id);
                *copia = false;
            }
        });
    }

    /// Deixa o desenho pronto para ser alterado sem mudar quem só o pegou emprestado.
    ///
    /// - Cópia (frame duplicado ou repetido de importação): ganha um desenho só dela.
    /// - Original com cópias: as cópias ficam com uma cópia do desenho como ele está agora.
    fn separar(&mut self, dono: Dono) -> Option<DesenhoId> {
        let mut atual = None;
        self.visitar(|d, des, copia| {
            if d == dono {
                atual = des.map(|id| (id, *copia));
            }
        });
        let (id, copia) = atual?;
        let (mut outros, mut copias_fora) = (false, false);
        self.visitar(|d, des, c| {
            if d != dono && *des == Some(id) {
                outros = true;
                copias_fora |= *c;
            }
        });
        if copia {
            let novo = if outros { self.adicionar_desenho(self.desenhos[&id].clone()) } else { id };
            self.visitar(|d, des, c| {
                if d == dono {
                    *des = Some(novo);
                    *c = false;
                }
            });
            return Some(novo);
        }
        if copias_fora {
            let novo = self.adicionar_desenho(self.desenhos[&id].clone());
            self.visitar(|d, des, c| {
                if d != dono && *des == Some(id) && *c {
                    *des = Some(novo);
                }
            });
        }
        Some(id)
    }

    /// Desenho da célula, pronto para ser alterado (ver [`Celula::copia`]). Num loop, vale para
    /// todas as voltas daquele desenho.
    pub fn separar_copia(&mut self, camada: usize, celula: usize) -> Option<DesenhoId> {
        let c = &mut self.camadas[camada].celulas[celula];
        c.movimento = None;
        // frame do Inbetween: vira um desenho de verdade, já no lugar
        if let Some((id, d)) = c.imagem().filter(|i| i.1 != [0, 0]) {
            let novo = self.adicionar_desenho(self.no_lugar(&self.desenhos[&id], d));
            let c = &mut self.camadas[camada].celulas[celula];
            (c.desenho, c.copia, c.desloc) = (Some(novo), false, [0, 0]);
            return Some(novo);
        }
        let dono = self.dono(camada, celula);
        self.separar(dono)
    }

    // ---------------------------------------------------------------- cortes

    /// Garante que uma célula comece exatamente em `frame` e devolve o índice dela (ou o fim).
    /// As duas partes de um hold ou loop cortado continuam ligadas: mudar uma muda a outra.
    pub(crate) fn cortar_em(&mut self, camada: usize, frame: u32) -> usize {
        let Some(i) = self.camadas[camada].celula_no_frame(frame) else { return self.camadas[camada].celulas.len() };
        let ini = self.camadas[camada].inicio_da_celula(i);
        if ini == frame {
            if i > 0 && self.camadas[camada].bloco(i).start < i {
                self.partir_laco(camada, i, true);
            }
            return i;
        }
        if self.camadas[camada].celulas[i].copia {
            self.separar_copia(camada, i);
        }
        let cs = &mut self.camadas[camada].celulas;
        let antes = (frame - ini) as u16;
        let mut depois = cs[i].clone();
        depois.exposicao -= antes;
        avancar_todas(&mut depois.simbolos, antes as u32);
        cs[i].exposicao = antes;
        cs.insert(i + 1, depois);
        i + 1
    }

    /// Da célula até o fim do loop vira outro loop, que continua a sequência de onde estava.
    fn partir_laco(&mut self, camada: usize, celula: usize, ligadas: bool) {
        let bloco = self.camadas[camada].bloco(celula);
        let Some(no) = self.camadas[camada].celulas[celula].laco else { return };
        if celula == bloco.start {
            return;
        }
        if ligadas {
            let passos = self.camadas[camada].laco(no.id).map_or(0, |l| l.ciclo.len());
            for k in 0..passos {
                self.separar(Dono::Passo(camada, NoLaco { id: no.id, passo: k as u16 }));
            }
        }
        let novo = self.novo_id();
        // num loop de um frame só, a animação dos symbols segue de onde estava
        let andou = self.camadas[camada].decorrido(celula);
        let c = &mut self.camadas[camada];
        let mut ciclo = c.laco(no.id).expect("loop existe").ciclo.clone();
        if !ligadas {
            ciclo.iter_mut().for_each(|p| p.copia = p.desenho.is_some());
        }
        for cel in &mut c.celulas[celula..bloco.end] {
            if let Some(l) = &mut cel.laco {
                l.id = novo;
            }
            cel.copia |= !ligadas && cel.desenho.is_some();
            avancar_todas(&mut cel.simbolos, andou);
        }
        ciclo.iter_mut().for_each(|p| avancar_todas(&mut p.simbolos, andou));
        c.lacos.push(Laco { id: novo, ciclo });
    }

    // ---------------------------------------------------------------- loops (Avançado)

    /// Transforma as células `de..=ate` num loop de uma volta. Devolve o id dele.
    pub fn criar_laco(&mut self, camada: usize, de: usize, ate: usize) -> u64 {
        for i in de..=ate {
            let c = &self.camadas[camada].celulas[i];
            if c.copia && (c.exposicao > 1 || c.desloc != [0, 0]) {
                self.separar_copia(camada, i);
            }
        }
        let id = self.novo_id();
        let c = &mut self.camadas[camada];
        let mut ciclo = Vec::new();
        for cel in &c.celulas[de..=ate] {
            for k in 0..cel.exposicao {
                let mut simbolos = cel.simbolos.clone();
                avancar_todas(&mut simbolos, k as u32);
                ciclo.push(Passo { desenho: cel.desenho, copia: cel.copia, simbolos });
            }
        }
        ciclo.truncate(EXPOSICAO_MAX as usize);
        // um hold é um ciclo de um desenho só
        let total = ciclo.len();
        if de == ate && c.celulas[de].laco.is_none() {
            ciclo.truncate(1);
        }
        c.lacos.push(Laco { id, ciclo });
        let novas: Vec<Celula> = (0..total).map(|k| c.celula_do_ciclo(id, k)).collect();
        c.celulas.splice(de..=ate, novas);
        // sobras de loops antigos que entraram neste
        let usados: Vec<u64> = c.celulas.iter().filter_map(|x| x.laco.map(|l| l.id)).collect();
        c.lacos.retain(|l| l.id == id || usados.contains(&l.id));
        id
    }

    /// O loop da célula; um frame comum ou hold vira loop.
    pub fn como_laco(&mut self, camada: usize, celula: usize) -> u64 {
        match self.camadas[camada].celulas[celula].laco {
            Some(l) => l.id,
            None => self.criar_laco(camada, celula, celula),
        }
    }

    fn celulas_do_laco(&self, camada: usize, id: u64) -> Option<Range<usize>> {
        let c = &self.camadas[camada];
        c.celulas.iter().position(|x| x.laco.is_some_and(|l| l.id == id)).map(|i| c.bloco(i))
    }

    /// Puxa a borda direita: o loop passa a durar `duracao` frames. Os frames seguintes da
    /// camada são empurrados, nunca cobertos.
    pub fn esticar_laco(&mut self, camada: usize, id: u64, duracao: u32) {
        let Some(r) = self.celulas_do_laco(camada, id) else { return };
        let alvo = duracao.clamp(1, EXPOSICAO_MAX as u32) as usize;
        let c = &mut self.camadas[camada];
        if alvo < r.len() {
            c.celulas.drain(r.start + alvo..r.end);
        } else {
            let primeiro = c.celulas[r.start].laco.map_or(0, |l| l.passo as usize);
            let novas: Vec<Celula> = (r.len()..alvo).map(|k| c.celula_do_ciclo(id, primeiro + k)).collect();
            c.celulas.splice(r.end..r.end, novas);
        }
    }

    /// Puxa a borda esquerda: o fim do loop fica parado. Para crescer, só ocupa frames vazios
    /// que estiverem logo antes; ao encolher, deixa frames vazios no lugar.
    pub fn esticar_inicio_laco(&mut self, camada: usize, id: u64, duracao: u32) {
        let Some(r) = self.celulas_do_laco(camada, id) else { return };
        let alvo = duracao.clamp(1, EXPOSICAO_MAX as u32) as usize;
        let c = &mut self.camadas[camada];
        if alvo < r.len() {
            let tirar = r.len() - alvo;
            c.celulas.splice(r.start..r.start + tirar, [Celula::vazia(tirar as u16)]);
            return;
        }
        let mut falta = alvo - r.len();
        let passo0 = c.celulas[r.start].laco.map_or(0, |l| l.passo as usize);
        let n = c.laco(id).expect("loop existe").ciclo.len();
        let (mut i, mut ganhou) = (r.start, 0usize);
        while falta > 0 && i > 0 && !c.celulas[i - 1].tem_conteudo() && c.celulas[i - 1].laco.is_none() {
            let usa = falta.min(c.celulas[i - 1].exposicao as usize);
            falta -= usa;
            ganhou += usa;
            c.celulas[i - 1].exposicao -= usa as u16;
            if c.celulas[i - 1].exposicao == 0 {
                c.celulas.remove(i - 1);
                i -= 1;
            }
        }
        let novas: Vec<Celula> = (1..=ganhou).rev().map(|k| c.celula_do_ciclo(id, (passo0 + n * k - k) % n)).collect();
        c.celulas.splice(i..i, novas);
    }

    /// Fim de um arrasto de borda.
    pub fn arrumar_camada(&mut self, camada: usize) {
        self.camadas[camada].arrumar_lacos();
    }

    /// Corta o loop (ou hold) que está no `frame`: a segunda parte começa nele. As duas partes
    /// ficam independentes e a animação não muda. `false` se não há o que cortar.
    pub fn dividir_laco(&mut self, camada: usize, frame: u32) -> bool {
        if !self.pode_dividir(camada, frame) {
            return false;
        }
        let i = self.camadas[camada].celula_no_frame(frame).expect("conferido acima");
        self.como_laco(camada, i);
        let i = self.camadas[camada].celula_no_frame(frame).expect("mesma duração");
        self.partir_laco(camada, i, false);
        self.camadas[camada].arrumar_lacos();
        true
    }

    pub fn pode_dividir(&self, camada: usize, frame: u32) -> bool {
        let c = &self.camadas[camada];
        c.celula_no_frame(frame).is_some_and(|i| c.e_laco(i) && c.inicio_da_celula(c.bloco(i).start) < frame)
    }

    /// Desfaz o loop (ou hold): cada frame fica solto e independente, sem mudar a duração.
    pub fn desagrupar(&mut self, camada: usize, celula: usize) -> bool {
        if !self.camadas[camada].e_laco(celula) {
            return false;
        }
        let id = self.como_laco(camada, celula);
        let c = &mut self.camadas[camada];
        for i in 0..c.celulas.len() {
            let n = c.decorrido(i);
            if n > 0 && c.celulas[i].laco.is_some_and(|l| l.id == id) {
                avancar_todas(&mut c.celulas[i].simbolos, n);
            }
        }
        for cel in c.celulas.iter_mut().filter(|x| x.laco.is_some_and(|l| l.id == id)) {
            cel.laco = None;
            cel.copia = cel.desenho.is_some();
        }
        c.arrumar_lacos();
        true
    }

    // ---------------------------------------------------------------- blocos de uma camada

    /// Duplica o frame, hold ou loop logo depois dele, independente. Devolve a primeira célula nova.
    pub fn duplicar_bloco(&mut self, camada: usize, celula: usize) -> usize {
        let r = self.camadas[camada].bloco(celula);
        let antigo = self.camadas[camada].celulas[celula].laco;
        let novo = antigo.map(|_| self.novo_id());
        let c = &mut self.camadas[camada];
        // a animação de dentro dos symbols continua (um loop de vários frames recomeça)
        let andou = match antigo {
            Some(l) if c.laco(l.id).is_some_and(|l| l.ciclo.len() > 1) => 0,
            _ => c.celulas[r.clone()].iter().map(|x| x.exposicao as u32).sum(),
        };
        let mut novas = c.celulas[r.clone()].to_vec();
        for x in &mut novas {
            x.copia = x.desenho.is_some();
            x.movimento = None;
            avancar_todas(&mut x.simbolos, andou);
            if let (Some(l), Some(id)) = (&mut x.laco, novo) {
                l.id = id;
            }
        }
        if let (Some(a), Some(id)) = (antigo, novo) {
            let mut ciclo = c.laco(a.id).expect("loop existe").ciclo.clone();
            for p in &mut ciclo {
                p.copia = p.desenho.is_some();
                avancar_todas(&mut p.simbolos, andou);
            }
            c.lacos.push(Laco { id, ciclo });
        }
        c.celulas.splice(r.end..r.end, novas);
        r.end
    }

    /// Tira os blocos das células dadas. Os frames seguintes da camada andam para trás.
    pub fn excluir_blocos(&mut self, camada: usize, celulas: &[usize]) {
        let c = &mut self.camadas[camada];
        let mut tirar = vec![false; c.celulas.len()];
        for &i in celulas.iter().filter(|&&i| i < c.celulas.len()) {
            c.bloco(i).for_each(|k| tirar[k] = true);
        }
        let mut k = 0;
        c.celulas.retain(|_| {
            k += 1;
            !tirar[k - 1]
        });
        c.arrumar_lacos();
    }

    /// Apaga o desenho e deixa o lugar vazio: nada anda.
    pub fn limpar_bloco(&mut self, camada: usize, celula: usize) {
        let c = &mut self.camadas[camada];
        let r = c.bloco(celula);
        let total: u32 = c.celulas[r.clone()].iter().map(|x| x.exposicao as u32).sum();
        c.celulas.splice(r, [Celula::vazia(total.min(EXPOSICAO_MAX as u32) as u16)]);
        c.arrumar_lacos();
    }

    /// As células do bloco (e o ciclo, se for um loop) com os symbols onde aparecem. Quem é levado por
    /// outro continua preso: o lugar do pai é medido de novo onde o bloco for parar.
    fn bloco_solto(&self, camada: usize, celula: usize) -> (Vec<Celula>, Vec<Passo>) {
        let c = &self.camadas[camada];
        let r = c.bloco(celula);
        let mut ciclo = c.celulas[celula].laco.and_then(|l| c.laco(l.id)).map(|l| l.ciclo.clone()).unwrap_or_default();
        let mut celulas = c.celulas[r.clone()].to_vec();
        if c.tem_presos() {
            for (k, x) in celulas.iter_mut().enumerate() {
                let soltos = self.simbolos_soltos(camada, c.inicio_da_celula(r.start + k));
                x.simbolos = x.simbolos.iter().zip(soltos).map(|(i, s)| Instancia { pai: i.pai, ..s }).collect();
            }
            // num loop, todas as voltas ficam como a primeira
            for (k, p) in ciclo.iter_mut().enumerate() {
                if let Some(v) = celulas.iter().find(|x| x.laco.is_some_and(|l| l.passo as usize == k)).map(|x| x.simbolos.clone()) {
                    p.simbolos = v;
                }
            }
            for x in &mut celulas {
                if let Some(p) = x.laco.and_then(|l| ciclo.get(l.passo as usize)) {
                    x.simbolos = p.simbolos.clone();
                }
            }
        }
        (celulas, ciclo)
    }

    /// Leva o frame, hold ou loop da célula para a camada `para`, começando em `frame`. O lugar de
    /// onde saiu fica vazio e o que estava embaixo é coberto; nada mais anda. Um loop coberto no
    /// meio vira dois. Devolve a primeira célula no lugar novo.
    pub fn mover_bloco(&mut self, de: usize, celula: usize, para: usize, frame: u32) -> usize {
        let c = &self.camadas[de];
        let r = c.bloco(celula);
        if de == para && c.inicio_da_celula(r.start) == frame {
            return r.start;
        }
        let laco = c.celulas[celula].laco.and_then(|l| c.laco(l.id)).map(|l| l.id);
        let (mut celulas, ciclo) = if de == para { (c.celulas[r.clone()].to_vec(), laco.and_then(|id| c.laco(id)).map(|l| l.ciclo.clone()).unwrap_or_default()) } else { self.bloco_solto(de, celula) };
        debug_assert!(!self.camadas[para].tweening());
        celulas.iter_mut().for_each(|x| x.movimento = None);
        let n: u32 = celulas.iter().map(|x| x.exposicao as u32).sum();
        self.limpar_bloco(de, celula);
        let dur = self.camadas[para].duracao();
        self.camadas[para].completar(dur, frame + n);
        for f in [frame, frame + n] {
            if !self.dividir_laco(para, f) {
                self.cortar_em(para, f);
            }
        }
        let c = &mut self.camadas[para];
        let a = c.celula_no_frame(frame).expect("a camada chega até aqui");
        let b = c.celula_no_frame(frame + n).unwrap_or(c.celulas.len());
        c.celulas.splice(a..b, celulas);
        if let Some(id) = laco {
            c.lacos.push(Laco { id, ciclo });
        }
        c.arrumar_lacos();
        self.camadas[de].juntar_vazias();
        self.camadas[para].juntar_vazias();
        self.camadas[para].celula_no_frame(frame).expect("acabou de entrar")
    }

    /// O que a instância `k` da célula do `frame` mostra por dentro passa a ser sempre `quadro`,
    /// deste frame até a próxima escolha (o Frame Picker do Animate). Num loop de vários frames,
    /// vale só para aquele passo, em todas as voltas.
    pub fn escolher_quadro(&mut self, camada: usize, frame: u32, k: usize, quadro: u32) {
        let escolha = |s: &Instancia| (s.modo == ModoSimbolo::Parado).then_some(s.ini);
        let Some(i) = self.camadas[camada].celula_no_frame(frame) else { return };
        let Some(era) = self.camadas[camada].celulas[i].simbolos.get(k).map(|s| (s.simbolo, escolha(s))) else { return };
        let c = &self.camadas[camada];
        let varios = |c: &Camada, i: usize| c.celulas[i].laco.and_then(|l| c.laco(l.id)).is_some_and(|l| l.ciclo.len() > 1);
        let so_este = varios(c, i);
        if !so_este && c.inicio_da_celula(c.bloco(i).start) < frame {
            if c.celulas[i].laco.is_some() {
                self.dividir_laco(camada, frame);
            } else {
                self.cortar_em(camada, frame);
            }
        }
        let c = &self.camadas[camada];
        let Some(mut i) = c.celula_no_frame(frame) else { return };
        while i < self.camadas[camada].celulas.len() {
            let c = &self.camadas[camada];
            if !c.celulas[i].simbolos.get(k).is_some_and(|s| (s.simbolo, escolha(s)) == era) || (varios(c, i) && !so_este) {
                break;
            }
            let fim = c.bloco(i).end;
            self.mexer_simbolos(camada, i, |v| (v[k].modo, v[k].ini) = (ModoSimbolo::Parado, quadro as i32));
            if so_este {
                break;
            }
            i = fim;
        }
    }

    pub fn copiar_bloco(&self, camada: usize, celula: usize) -> FramesCopiados {
        let mut ids: Vec<(DesenhoId, [i32; 2])> = Vec::new();
        let mut desenhos = Vec::new();
        let mut indice = |d: Option<(DesenhoId, [i32; 2])>| {
            let id = d?;
            let px = self.desenhos.get(&id.0)?;
            Some(ids.iter().position(|&x| x == id).unwrap_or_else(|| {
                ids.push(id);
                desenhos.push(self.no_lugar(px, id.1));
                ids.len() - 1
            }))
        };
        // symbols levados por outra camada são copiados como aparecem, soltos dela
        let (soltos, ciclo) = self.bloco_solto(camada, celula);
        let celulas = soltos.iter().map(|x| (indice(x.imagem()), x.simbolos.clone(), x.exposicao, x.laco.map(|l| l.passo))).collect();
        let ciclo = ciclo.iter().map(|p| (indice(p.desenho.map(|d| (d, [0, 0]))), p.simbolos.clone())).collect();
        FramesCopiados { desenhos, celulas, ciclo, camada: self.camadas[camada].id }
    }

    /// Cola depois do bloco da célula (empurrando), ou no lugar dele se for um frame vazio.
    /// Devolve a primeira célula colada.
    pub fn colar_bloco(&mut self, camada: usize, celula: usize, f: &FramesCopiados) -> usize {
        let ids: Vec<DesenhoId> = f.desenhos.iter().map(|d| self.adicionar_desenho(d.clone())).collect();
        let pegar = |i: &Option<usize>| i.map(|k| ids[k]);
        // o symbol pode ter saído da Biblioteca depois de copiar
        let existem: Vec<u64> = self.simbolos.iter().map(|s| s.id).collect();
        let mesma = self.camadas[camada].id == f.camada;
        let vivos = |v: &Vec<Instancia>| {
            let vale = v.iter().filter(|i| existem.contains(&i.simbolo));
            vale.map(|i| if mesma { i.clone() } else { Instancia { quem: 0, pai: None, ..i.clone() } }).collect::<Vec<_>>()
        };
        let laco = (!f.ciclo.is_empty()).then(|| self.novo_id());
        let c = &mut self.camadas[camada];
        if let Some(id) = laco {
            c.lacos.push(Laco { id, ciclo: f.ciclo.iter().map(|(d, s)| Passo { desenho: pegar(d), copia: false, simbolos: vivos(s) }).collect() });
        }
        let novas: Vec<Celula> = f
            .celulas
            .iter()
            .map(|(d, s, exposicao, passo)| Celula {
                desenho: pegar(d),
                laco: laco.zip(*passo).map(|(id, passo)| NoLaco { id, passo }),
                simbolos: vivos(s),
                ..Celula::vazia(*exposicao)
            })
            .collect();
        let r = c.bloco(celula);
        let alvo = &c.celulas[celula];
        if !alvo.tem_conteudo() && alvo.exposicao == 1 && alvo.laco.is_none() {
            c.celulas.splice(r.clone(), novas);
            r.start
        } else {
            c.celulas.splice(r.end..r.end, novas);
            r.end
        }
    }

    // ---------------------------------------------------------------- todas as camadas (Iniciante)

    /// Tirar `ini..fim` desta camada faria sumir algum desenho que não aparece em outro frame dela?
    fn perde_desenho(&self, camada: usize, ini: u32, fim: u32) -> bool {
        let c = &self.camadas[camada];
        let (mut sai, mut fica) = (Vec::new(), Vec::new());
        let (mut saem, mut ficam) = (Vec::new(), Vec::new());
        let mut f = 0u32;
        for cel in &c.celulas {
            let g = f + cel.exposicao as u32;
            for s in &cel.simbolos {
                if f < fim && g > ini {
                    saem.push(s.simbolo);
                }
                if f < ini || g > fim {
                    ficam.push(s.simbolo);
                }
            }
            if let Some(id) = cel.imagem() {
                if f < fim && g > ini {
                    sai.push(id);
                }
                if f < ini || g > fim {
                    fica.push(id);
                }
            }
            f = g;
        }
        saem.iter().any(|s| !ficam.contains(s)) || sai.iter().any(|id| !fica.contains(id) && self.desenhos.get(&id.0).is_some_and(|d| !d.esta_vazio()))
    }

    fn remover_frames(&mut self, camada: usize, ini: u32, fim: u32) {
        let c = &mut self.camadas[camada];
        if let Some(t) = &mut c.tween {
            t.fechar(ini, fim);
            return;
        }
        let Some(i) = c.celula_no_frame(ini) else { return };
        let n = fim - ini;
        let comeco = c.inicio_da_celula(i);
        // dentro de um hold: só encurta
        if c.celulas[i].exposicao as u32 > n && fim <= comeco + c.celulas[i].exposicao as u32 {
            c.celulas[i].exposicao -= n as u16;
            return;
        }
        if let Some(no) = c.celulas[i].laco {
            let r = c.bloco(i);
            if c.laco(no.id).is_some_and(|l| l.ciclo.len() == 1) && i + n as usize <= r.end && r.len() > n as usize {
                c.celulas.drain(i..i + n as usize);
                c.arrumar_lacos();
                return;
            }
        }
        let a = self.cortar_em(camada, ini);
        let b = self.cortar_em(camada, fim);
        self.camadas[camada].celulas.drain(a..b);
        self.camadas[camada].arrumar_lacos();
    }

    /// Apaga os frames `ini..fim` de todas as camadas. Se isso eliminar um desenho de uma camada
    /// travada, não apaga nada e devolve o nome dela.
    pub fn apagar_em_todas(&mut self, ini: u32, fim: u32) -> Result<(), String> {
        if let Some(i) = (0..self.camadas.len()).find(|&i| !self.camadas[i].background && self.camadas[i].travada && self.perde_desenho(i, ini, fim)) {
            return Err(self.camadas[i].nome.clone());
        }
        for i in self.primeira_normal()..self.camadas.len() {
            self.remover_frames(i, ini, fim);
        }
        if let Some(c) = &mut self.camera {
            c.fechar(ini, fim);
        }
        self.fechar_o_fundo(ini, fim);
        Ok(())
    }

    /// Entraram `n` frames: os keyframes da câmera e das camadas Tweening andam junto.
    fn abrir_os_keyframes(&mut self, frame: u32, n: u32) {
        if let Some(c) = &mut self.camera {
            c.abrir(frame, n);
        }
        self.camadas.iter_mut().filter_map(|c| c.tween.as_mut()).for_each(|t| t.abrir(frame, n));
        self.abrir_o_fundo(frame, n);
    }

    /// Entraram `n` frames em `frame`: os cortes do fundo andam junto com a animação. Cresce o
    /// pedaço de antes do frame (o último pedaço já vai até o fim).
    fn abrir_o_fundo(&mut self, frame: u32, n: u32) {
        let Some(b) = self.background() else { return };
        let c = &mut self.camadas[b];
        let Some(i) = c.celula_no_frame(frame.saturating_sub(1)) else { return };
        if i + 1 < c.celulas.len() {
            c.celulas[i].exposicao = (c.celulas[i].exposicao as u32 + n).min(EXPOSICAO_MAX as u32) as u16;
        }
    }

    /// Saíram os frames `a..b`: os pedaços do fundo encolhem junto. Pedaço que some inteiro sai,
    /// menos o último, que vai até o fim.
    fn fechar_o_fundo(&mut self, a: u32, b: u32) {
        let Some(bg) = self.background() else { return };
        let c = &mut self.camadas[bg];
        let n = c.celulas.len();
        let mut inicio = 0u32;
        let mut sai = Vec::new();
        for (i, x) in c.celulas.iter_mut().enumerate() {
            let fim = inicio + x.exposicao as u32;
            if i + 1 < n {
                let tira = fim.min(b).saturating_sub(inicio.max(a));
                if tira >= x.exposicao as u32 {
                    sai.push(i);
                } else {
                    x.exposicao -= tira as u16;
                }
            }
            inicio = fim;
        }
        for i in sai.into_iter().rev() {
            c.celulas.remove(i);
        }
    }

    /// O que aparece no `frame` dura um frame a mais, em todas as camadas.
    fn alongar_em_todas(&mut self, frame: u32) {
        self.abrir_os_keyframes(frame + 1, 1);
        for ci in self.primeira_normal()..self.camadas.len() {
            let Some(mut i) = self.camadas[ci].celula_no_frame(frame) else { continue };
            if let Some(no) = self.camadas[ci].celulas[i].laco {
                let c = &mut self.camadas[ci];
                if c.laco(no.id).is_some_and(|l| l.ciclo.len() == 1) {
                    let igual = c.celulas[i].clone();
                    c.celulas.insert(i, igual);
                    continue;
                }
                i = self.cortar_em(ci, frame);
                self.cortar_em(ci, frame + 1);
                self.camadas[ci].celulas[i].laco = None;
            }
            let c = &mut self.camadas[ci];
            c.celulas[i].exposicao = (c.celulas[i].exposicao + 1).min(EXPOSICAO_MAX);
            c.arrumar_lacos();
        }
    }

    /// Muda a exposição da célula e, junto, o tempo de todas as camadas. Encurtar nunca some com
    /// um desenho de outra camada: nesse caso nada muda e volta o nome da camada.
    pub fn exposicao_em_todas(&mut self, camada: usize, celula: usize, nova: u16) -> Result<(), String> {
        let nova = nova.clamp(1, EXPOSICAO_MAX) as u32;
        let exp = self.camadas[camada].celulas[celula].exposicao as u32;
        let ini = self.camadas[camada].inicio_da_celula(celula);
        if nova < exp {
            let (a, b) = (ini + nova, ini + exp);
            if let Some(i) = (0..self.camadas.len()).find(|&i| !self.camadas[i].background && self.perde_desenho(i, a, b)) {
                return Err(self.camadas[i].nome.clone());
            }
            for i in self.primeira_normal()..self.camadas.len() {
                self.remover_frames(i, a, b);
            }
            if let Some(c) = &mut self.camera {
                c.fechar(a, b);
            }
            self.fechar_o_fundo(a, b);
        }
        for _ in exp..nova {
            self.alongar_em_todas(ini + exp - 1);
        }
        Ok(())
    }

    /// Abre um frame vazio em `frame`, em todas as camadas que chegam até ali.
    pub fn inserir_vazio_em_todas(&mut self, frame: u32) {
        self.abrir_os_keyframes(frame, 1);
        for ci in self.primeira_normal()..self.camadas.len() {
            if self.camadas[ci].duracao() < frame || self.camadas[ci].tweening() {
                continue;
            }
            if let Some(i) = self.camadas[ci].celula_no_frame(frame) {
                // no meio de um trecho vazio, o trecho só cresce
                let c = &mut self.camadas[ci];
                let x = &c.celulas[i];
                if !x.tem_conteudo() && x.laco.is_none() && x.exposicao < EXPOSICAO_MAX && c.inicio_da_celula(i) < frame {
                    c.celulas[i].exposicao += 1;
                    continue;
                }
            }
            let i = self.cortar_em(ci, frame);
            self.camadas[ci].celulas.insert(i, Celula::vazia(1));
            self.camadas[ci].arrumar_lacos();
        }
    }

    /// Duplica os frames `ini..fim` logo depois deles, em todas as camadas. As cópias são
    /// independentes (só ocupam memória quando alguém mexe nelas ou no original).
    pub fn duplicar_em_todas(&mut self, ini: u32, fim: u32) {
        self.abrir_os_keyframes(fim, fim.saturating_sub(ini));
        for ci in self.primeira_normal()..self.camadas.len() {
            let c = &mut self.camadas[ci];
            let dur = c.duracao();
            if dur <= ini || c.tweening() {
                continue;
            }
            let mut copias: Vec<Celula> = Vec::new();
            let mut f = 0u32;
            for cel in &c.celulas {
                let g = f + cel.exposicao as u32;
                let (a, b) = (f.max(ini), g.min(fim));
                if a < b {
                    let mut simbolos = cel.simbolos.clone();
                    avancar_todas(&mut simbolos, a - f + fim - ini);
                    copias.push(Celula { desenho: cel.desenho, copia: cel.desenho.is_some(), desloc: cel.desloc, simbolos, ..Celula::vazia((b - a) as u16) });
                }
                f = g;
            }
            if dur < fim {
                c.celulas.push(Celula::vazia((fim - dur) as u16));
                copias.push(Celula::vazia((fim - dur) as u16));
            }
            // trecho vazio que continua depois: só cresce
            if let (true, Some(i)) = (copias.iter().all(|x| !x.tem_conteudo()), c.celula_no_frame(fim)) {
                let x = &c.celulas[i];
                if !x.tem_conteudo() && x.laco.is_none() && x.exposicao as u32 + (fim - ini) <= EXPOSICAO_MAX as u32 && c.inicio_da_celula(i) < fim {
                    c.celulas[i].exposicao += (fim - ini) as u16;
                    continue;
                }
            }
            let i = self.cortar_em(ci, fim);
            self.camadas[ci].celulas.splice(i..i, copias);
            self.camadas[ci].arrumar_lacos();
        }
    }

    /// Repete o que aparece no `frame` logo depois dele, em todas as camadas, com os mesmos
    /// desenhos (mudar um muda o outro).
    pub fn vincular_em_todas(&mut self, frame: u32) {
        self.abrir_os_keyframes(frame + 1, 1);
        for ci in self.primeira_normal()..self.camadas.len() {
            let Some(i) = self.camadas[ci].celula_no_frame(frame) else { continue };
            self.separar_copia(ci, i);
            let c = &mut self.camadas[ci];
            let fim = c.inicio_da_celula(i) + c.celulas[i].exposicao as u32;
            if fim > frame + 1 && c.celulas[i].exposicao < EXPOSICAO_MAX {
                c.celulas[i].exposicao += 1; // no meio de um hold: ele dura mais um
                continue;
            }
            let mut nova = Celula { exposicao: 1, laco: None, copia: false, movimento: None, ..c.celulas[i].clone() };
            avancar_todas(&mut nova.simbolos, c.decorrido(i) + c.celulas[i].exposicao as u32);
            let j = self.cortar_em(ci, frame + 1);
            self.camadas[ci].celulas.insert(j, nova);
            self.camadas[ci].arrumar_lacos();
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::Historico;

    /// Projeto em que cada desenho tem uma cor: a lista dá o "valor" de cada célula e a exposição
    /// (0 = vazio).
    fn projeto(camadas: &[&[(u8, u16)]]) -> Projeto {
        let mut p = Projeto::novo("t", 2, 2, 12);
        p.camadas.clear();
        for (k, lista) in camadas.iter().enumerate() {
            let id = p.novo_id();
            let mut c = Camada::nova(id, format!("C{k}"));
            for &(v, e) in lista.iter() {
                c.celulas.push(if v == 0 {
                    Celula::vazia(e)
                } else {
                    let d = p.adicionar_desenho(Desenho::de_px(2, 2, &[v, v, v, 255].repeat(4)));
                    Celula::com(d, e)
                });
            }
            p.camadas.push(c);
        }
        p
    }

    /// O que aparece em cada frame da camada.
    fn ver(p: &Projeto, c: usize) -> Vec<u8> {
        (0..p.camadas[c].duracao()).map(|f| p.camadas[c].desenho_no_frame(f).map_or(0, |id| p.desenhos[&id].pixel(0, 0)[0])).collect()
    }

    fn pintar(p: &mut Projeto, c: usize, frame: u32, v: u8) {
        let (_, id) = p.preparar_para_desenhar(c, frame);
        p.desenhos.get_mut(&id).unwrap().colar_regiao(&crate::Retangulo::novo(0, 0, 2, 2), &[v, v, v, 255].repeat(4));
    }

    /// Toda célula de loop bate com o ciclo, e os passos seguem em ordem.
    fn conferir(p: &Projeto) {
        for c in &p.camadas {
            assert!(!c.celulas.is_empty());
            for (i, x) in c.celulas.iter().enumerate() {
                assert!(x.exposicao >= 1);
                let Some(no) = x.laco else { continue };
                let l = c.laco(no.id).expect("loop da célula existe");
                assert_eq!(x.exposicao, 1);
                assert_eq!((x.desenho, x.copia), (l.ciclo[no.passo as usize].desenho, l.ciclo[no.passo as usize].copia));
                if let Some(ant) = i.checked_sub(1).and_then(|j| c.celulas[j].laco).filter(|a| a.id == no.id) {
                    assert_eq!(no.passo as usize, (ant.passo as usize + 1) % l.ciclo.len(), "passos em ordem");
                }
            }
            for l in &c.lacos {
                let pos: Vec<usize> = (0..c.celulas.len()).filter(|&i| c.celulas[i].laco.is_some_and(|x| x.id == l.id)).collect();
                assert!(!pos.is_empty(), "loop sem célula");
                assert_eq!(pos.len(), pos[pos.len() - 1] - pos[0] + 1, "loop partido");
            }
            c.desenhos_usados().for_each(|id| assert!(p.desenhos.contains_key(&id)));
        }
    }

    #[test]
    fn loop_repete_o_ciclo_e_para_no_meio_da_volta() {
        let mut p = projeto(&[&[(1, 1), (2, 1), (3, 1), (9, 1)]]);
        let id = p.criar_laco(0, 0, 2);
        p.esticar_laco(0, id, 7);
        assert_eq!(ver(&p, 0), [1, 2, 3, 1, 2, 3, 1, 9], "o 9 foi empurrado, não coberto");
        conferir(&p);
        // encurtar abaixo de uma volta e esticar de novo não perde desenho
        p.esticar_laco(0, id, 1);
        assert_eq!(ver(&p, 0), [1, 9]);
        p.esticar_laco(0, id, 5);
        assert_eq!(ver(&p, 0), [1, 2, 3, 1, 2, 9]);
        conferir(&p);
        // desenhar numa volta muda todas
        pintar(&mut p, 0, 3, 50);
        assert_eq!(ver(&p, 0), [50, 2, 3, 50, 2, 9]);
        conferir(&p);
    }

    #[test]
    fn hold_de_um_frame_e_desenho_em_loop_vazio() {
        let mut p = projeto(&[&[(1, 1), (2, 1)]]);
        let id = p.como_laco(0, 0);
        p.esticar_laco(0, id, 4);
        assert_eq!(ver(&p, 0), [1, 1, 1, 1, 2]);
        // de volta a um frame, deixa de ser loop
        p.esticar_laco(0, id, 1);
        p.arrumar_camada(0);
        assert!(p.camadas[0].lacos.is_empty() && p.camadas[0].celulas[0].laco.is_none());
        let mut p = projeto(&[&[(1, 1), (0, 1)]]);
        let id = p.criar_laco(0, 0, 1);
        p.esticar_laco(0, id, 4);
        pintar(&mut p, 0, 1, 7);
        assert_eq!(ver(&p, 0), [1, 7, 1, 7]);
        conferir(&p);
    }

    #[test]
    fn borda_esquerda_so_ocupa_vazio() {
        let mut p = projeto(&[&[(9, 1), (0, 2), (1, 1), (2, 1), (3, 1)]]);
        let id = p.criar_laco(0, 2, 4);
        p.esticar_inicio_laco(0, id, 10);
        assert_eq!(ver(&p, 0), [9, 2, 3, 1, 2, 3]);
        conferir(&p);
        p.esticar_inicio_laco(0, id, 2);
        assert_eq!(ver(&p, 0), [9, 0, 0, 0, 2, 3]);
        conferir(&p);
    }

    #[test]
    fn dividir_em_cada_ponto_mantem_a_animacao_e_separa_as_partes() {
        for corte in 1..7u32 {
            let mut p = projeto(&[&[(1, 1), (2, 1), (3, 1)]]);
            let id = p.criar_laco(0, 0, 2);
            p.esticar_laco(0, id, 7);
            let antes = ver(&p, 0);
            assert!(p.dividir_laco(0, corte));
            assert_eq!(ver(&p, 0), antes, "corte no frame {corte}");
            conferir(&p);
            let i = p.camadas[0].celula_no_frame(corte).unwrap();
            assert_eq!(p.camadas[0].bloco(0).end, i);
            // mexer numa parte não muda a outra, nos dois sentidos
            pintar(&mut p, 0, 0, 80);
            assert_eq!(ver(&p, 0)[corte as usize..], antes[corte as usize..]);
            let ate_aqui = ver(&p, 0);
            pintar(&mut p, 0, corte, 90);
            assert_eq!(ver(&p, 0)[..corte as usize], ate_aqui[..corte as usize]);
            conferir(&p);
        }
        // no primeiro frame ou fora de loop não há o que cortar
        let mut p = projeto(&[&[(1, 3), (2, 1)]]);
        assert!(!p.dividir_laco(0, 0) && !p.dividir_laco(0, 3));
        // hold também divide
        assert!(p.dividir_laco(0, 1));
        assert_eq!(ver(&p, 0), [1, 1, 1, 2]);
        pintar(&mut p, 0, 0, 5);
        assert_eq!(ver(&p, 0), [5, 1, 1, 2]);
        conferir(&p);
    }

    #[test]
    fn segunda_parte_continua_a_sequencia() {
        let mut p = projeto(&[&[(1, 1), (2, 1), (3, 1)]]);
        let id = p.criar_laco(0, 0, 2);
        p.esticar_laco(0, id, 6);
        p.dividir_laco(0, 4);
        let seg = p.camadas[0].celulas[4].laco.unwrap().id;
        p.esticar_laco(0, seg, 4);
        assert_eq!(ver(&p, 0), [1, 2, 3, 1, 2, 3, 1, 2]);
        conferir(&p);
    }

    #[test]
    fn desagrupar_solta_cada_frame() {
        let mut p = projeto(&[&[(1, 1), (2, 1)]]);
        let id = p.criar_laco(0, 0, 1);
        p.esticar_laco(0, id, 4);
        assert!(p.desagrupar(0, 2));
        assert!(p.camadas[0].lacos.is_empty());
        assert_eq!(ver(&p, 0), [1, 2, 1, 2]);
        pintar(&mut p, 0, 2, 60);
        assert_eq!(ver(&p, 0), [1, 2, 60, 2]);
        let mut p = projeto(&[&[(1, 3)]]);
        assert!(p.desagrupar(0, 0));
        assert_eq!(p.camadas[0].celulas.len(), 3);
        pintar(&mut p, 0, 1, 60);
        assert_eq!(ver(&p, 0), [1, 60, 1]);
        conferir(&p);
    }

    #[test]
    fn duplicar_copiar_colar_limpar_e_excluir_blocos() {
        let mut p = projeto(&[&[(1, 1), (2, 1), (9, 1)]]);
        let id = p.criar_laco(0, 0, 1);
        p.esticar_laco(0, id, 3);
        let j = p.duplicar_bloco(0, 1);
        assert_eq!((j, ver(&p, 0)), (3, vec![1, 2, 1, 1, 2, 1, 9]));
        // a cópia é independente; mexer no original não muda a cópia
        pintar(&mut p, 0, 0, 70);
        assert_eq!(ver(&p, 0), [70, 2, 70, 1, 2, 1, 9]);
        conferir(&p);
        let copiado = p.copiar_bloco(0, 0);
        pintar(&mut p, 0, 0, 71); // depois de copiar: o colado tem o desenho de antes
        let k = p.colar_bloco(0, 6, &copiado);
        assert_eq!((k, ver(&p, 0)), (7, vec![71, 2, 71, 1, 2, 1, 9, 70, 2, 70]));
        conferir(&p);
        p.limpar_bloco(0, 4);
        assert_eq!(ver(&p, 0), [71, 2, 71, 0, 0, 0, 9, 70, 2, 70]);
        p.excluir_blocos(0, &[0]);
        assert_eq!(ver(&p, 0), [0, 0, 0, 9, 70, 2, 70]);
        conferir(&p);
        // colar num frame vazio usa o lugar dele
        let mut p = projeto(&[&[(1, 1), (0, 1), (3, 1)]]);
        let c = p.copiar_bloco(0, 0);
        p.colar_bloco(0, 1, &c);
        assert_eq!(ver(&p, 0), [1, 1, 3]);
        let todas: Vec<usize> = (0..3).collect();
        p.excluir_blocos(0, &todas);
        assert_eq!(ver(&p, 0), [0], "a camada nunca fica sem frames");
    }

    #[test]
    fn arrastar_so_mexe_na_origem_e_no_destino() {
        let mut p = projeto(&[&[(1, 1), (2, 2), (3, 1)], &[(5, 1), (6, 1), (7, 1), (8, 1)]]);
        p.mover_bloco(0, 1, 1, 1);
        assert_eq!((ver(&p, 0), ver(&p, 1)), (vec![1, 0, 0, 3], vec![5, 2, 2, 8]));
        p.mover_bloco(1, 0, 1, 9);
        assert_eq!(ver(&p, 1), [0, 2, 2, 8, 0, 0, 0, 0, 0, 5], "onde não há nada, o lugar nasce");
        // no próprio lugar, nada muda; andar um frame por cima de si mesmo também funciona
        let antes = p.camadas.clone();
        p.mover_bloco(1, 1, 1, 1);
        assert_eq!(p.camadas, antes);
        let i = p.camadas[1].celula_no_frame(1).unwrap();
        p.mover_bloco(1, i, 1, 2);
        assert_eq!(ver(&p, 1), [0, 0, 2, 2, 0, 0, 0, 0, 0, 5]);
        // no meio de um loop: vira dois
        let mut p = projeto(&[&[(1, 1), (2, 1)], &[(9, 1)]]);
        let id = p.criar_laco(0, 0, 1);
        p.esticar_laco(0, id, 7);
        p.mover_bloco(1, 0, 0, 3);
        assert_eq!((ver(&p, 0), ver(&p, 1)), (vec![1, 2, 1, 9, 1, 2, 1], vec![0]));
        assert_eq!((p.camadas[0].bloco(0), p.camadas[0].bloco(4)), (0..3, 4..7));
        conferir(&p);
        // o loop inteiro vai junto e continua sendo um loop
        let k = p.mover_bloco(0, 5, 1, 2);
        assert_eq!((k, ver(&p, 1), ver(&p, 0)), (1, vec![0, 0, 1, 2, 1], vec![1, 2, 1, 9, 0, 0, 0]));
        let id = p.camadas[1].celulas[k].laco.unwrap().id;
        p.esticar_laco(1, id, 5);
        assert_eq!(ver(&p, 1), [0, 0, 1, 2, 1, 2, 1]);
        conferir(&p);
    }

    #[test]
    fn cinco_mil_arrastos_ao_acaso() {
        let mut s = 99u64;
        let mut r = |n: usize| {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((s >> 33) as usize) % n.max(1)
        };
        let mut p = projeto(&[&[(1, 1), (2, 2), (0, 1), (3, 1)], &[(5, 4), (6, 1)], &[(7, 1), (0, 3), (8, 1)]]);
        let id = p.criar_laco(1, 0, 1);
        p.esticar_laco(1, id, 9);
        let inicio = p.clone();
        let mut h = Historico::default();
        for k in 0..5000 {
            if k % 10 == 0 {
                p = inicio.clone();
                h = Historico::default();
            }
            let (de, para) = (r(3), r(3));
            let i = r(p.camadas[de].celulas.len());
            if !p.camadas[de].celulas[i].tem_conteudo() {
                continue;
            }
            let b = p.camadas[de].bloco(i);
            let (ini, novo) = (p.camadas[de].inicio_da_celula(b.start) as usize, r(16));
            let n: usize = p.camadas[de].celulas[b].iter().map(|c| c.exposicao as usize).sum();
            let antes: Vec<Vec<u8>> = (0..3).map(|c| ver(&p, c)).collect();
            let camadas = p.camadas.clone();
            h.estrutura(&mut p, |p| p.mover_bloco(de, i, para, novo as u32));
            let mut certo = antes.clone();
            let bloco = antes[de][ini..ini + n].to_vec();
            certo[de][ini..ini + n].fill(0);
            let t = certo[para].len().max(novo + n);
            certo[para].resize(t, 0);
            certo[para][novo..novo + n].copy_from_slice(&bloco);
            assert_eq!((0..3).map(|c| ver(&p, c)).collect::<Vec<_>>(), certo, "{de}:{ini}+{n} → {para}:{novo}");
            conferir(&p);
            if p.camadas != camadas {
                h.desfazer(&mut p);
                assert_eq!(p.camadas, camadas);
                h.refazer(&mut p);
            }
        }
    }

    #[test]
    fn escolher_o_que_o_symbol_mostra() {
        let mut p = projeto(&[&[(0, 1)]]);
        let mut dentro = p.camada_de_um_frame(Celula::vazia(1));
        dentro[0].celulas[0].exposicao = 5;
        let s = p.adicionar_simbolo("Boca", dentro);
        let i = Instancia::nova(s, [0.0, 0.0]);
        p.camadas[0].celulas = vec![Celula { simbolos: vec![i.clone()], ..Celula::vazia(8) }];
        let q = |p: &Projeto| (0..8).map(|f| p.celula_viva(0, f).map(|(c, t)| c.simbolos[0].quadro(5, t)).unwrap()).collect::<Vec<_>>();
        assert_eq!(q(&p), [0, 1, 2, 3, 4, 0, 1, 2]);
        p.escolher_quadro(0, 2, 0, 4);
        assert_eq!(q(&p), [0, 1, 4, 4, 4, 4, 4, 4]);
        p.escolher_quadro(0, 5, 0, 1);
        p.escolher_quadro(0, 3, 0, 2);
        assert_eq!(q(&p), [0, 1, 4, 2, 2, 1, 1, 1], "até a próxima escolha");
        p.escolher_quadro(0, 2, 0, 3);
        assert_eq!(q(&p), [0, 1, 3, 2, 2, 1, 1, 1]);
        // um frame só esticado (no Avançado, um loop) também
        p.camadas[0] = Camada { celulas: vec![Celula { simbolos: vec![i.clone()], ..Celula::vazia(1) }], ..Camada::nova(50, "x") };
        let id = p.como_laco(0, 0);
        p.esticar_laco(0, id, 8);
        p.escolher_quadro(0, 4, 0, 2);
        assert_eq!(q(&p), [0, 1, 2, 3, 2, 2, 2, 2]);
        p.escolher_quadro(0, 6, 0, 0);
        assert_eq!(q(&p), [0, 1, 2, 3, 2, 2, 0, 0]);
        conferir(&p);
    }

    #[test]
    fn duplicar_vale_para_todas_as_camadas() {
        // cabeça: um desenho por frame; corpo: um desenho segurado por 10; fundo curto
        let cabeca: Vec<(u8, u16)> = (1..=10).map(|v| (v, 1)).collect();
        let mut p = projeto(&[&cabeca, &[(100, 10)], &[(200, 2)], &[(0, 10)]]);
        let mut h = Historico::default();
        let antes = p.camadas.clone();
        let n = p.desenhos.len();
        h.estrutura(&mut p, |p| p.duplicar_em_todas(4, 5));
        assert_eq!(ver(&p, 0), [1, 2, 3, 4, 5, 5, 6, 7, 8, 9, 10]);
        assert_eq!(ver(&p, 1), [100; 11]);
        assert_eq!(ver(&p, 2), [200; 2], "acabou antes: não muda");
        assert_eq!(p.camadas[3].celulas.len(), 1, "trecho vazio só cresce");
        assert_eq!(p.desenhos.len(), n, "duplicar não gasta memória");
        // corpo: antes e depois ligados, a cópia independente
        pintar(&mut p, 1, 0, 101);
        assert_eq!(ver(&p, 1), [101, 101, 101, 101, 101, 100, 101, 101, 101, 101, 101]);
        // mexer no original não muda a cópia
        pintar(&mut p, 0, 4, 55);
        assert_eq!(&ver(&p, 0)[4..6], [55, 5]);
        conferir(&p);
        h.desfazer(&mut p);
        assert_eq!(p.camadas, antes, "um desfazer volta todas");
    }

    #[test]
    fn exposicao_vale_para_todas_e_nao_some_com_desenho() {
        let mut p = projeto(&[&[(1, 1), (2, 1), (3, 1)], &[(100, 3)], &[(5, 1), (6, 1), (7, 1)]]);
        p.exposicao_em_todas(0, 1, 3).unwrap();
        assert_eq!(ver(&p, 0), [1, 2, 2, 2, 3]);
        assert_eq!(ver(&p, 1), [100; 5]);
        assert_eq!(ver(&p, 2), [5, 6, 6, 6, 7]);
        p.exposicao_em_todas(0, 1, 1).unwrap();
        assert_eq!(ver(&p, 2), [5, 6, 7]);
        assert_eq!(p.camadas[1].celulas.len(), 1);
        // a camada 0 segura 2 frames, mas a outra tem um desenho só naquele
        let mut p = projeto(&[&[(1, 2)], &[(5, 1), (6, 1)]]);
        let antes = p.camadas.clone();
        assert_eq!(p.exposicao_em_todas(0, 0, 1), Err("C1".into()));
        assert_eq!(p.camadas, antes);
    }

    #[test]
    fn apagar_respeita_a_camada_travada() {
        let mut p = projeto(&[&[(1, 1), (2, 1), (3, 1)], &[(5, 1), (6, 1), (7, 1)]]);
        p.camadas[1].travada = true;
        let antes = p.camadas.clone();
        assert_eq!(p.apagar_em_todas(1, 2), Err("C1".into()));
        assert_eq!(p.camadas, antes, "nada apagado pela metade");
        p.camadas[1].travada = false;
        p.apagar_em_todas(1, 2).unwrap();
        assert_eq!((ver(&p, 0), ver(&p, 1)), (vec![1, 3], vec![5, 7]));
        // travada com o desenho segurado: perde tempo, não desenho
        let mut p = projeto(&[&[(1, 1), (2, 1), (3, 1)], &[(5, 3)]]);
        p.camadas[1].travada = true;
        p.apagar_em_todas(1, 2).unwrap();
        assert_eq!((ver(&p, 0), ver(&p, 1)), (vec![1, 3], vec![5, 5]));
    }

    #[test]
    fn vazio_e_repetir_em_todas() {
        let mut p = projeto(&[&[(1, 1), (2, 1)], &[(5, 2)], &[(0, 2)]]);
        p.inserir_vazio_em_todas(1);
        assert_eq!((ver(&p, 0), ver(&p, 1), ver(&p, 2)), (vec![1, 0, 2], vec![5, 0, 5], vec![0, 0, 0]));
        let mut p = projeto(&[&[(1, 1), (2, 1)], &[(5, 2)]]);
        p.vincular_em_todas(0);
        assert_eq!((ver(&p, 0), ver(&p, 1)), (vec![1, 1, 2], vec![5, 5, 5]));
        pintar(&mut p, 0, 1, 40);
        assert_eq!(ver(&p, 0), [40, 40, 2], "é o mesmo desenho");
        // depois de duplicar, repetir liga mesmo a cópia
        let mut p = projeto(&[&[(1, 1)]]);
        p.duplicar_em_todas(0, 1);
        p.vincular_em_todas(1);
        pintar(&mut p, 0, 1, 40);
        assert_eq!(ver(&p, 0), [1, 40, 40]);
    }

    #[test]
    fn funcoes_do_iniciante_em_cima_de_um_loop() {
        let base = || {
            let mut p = projeto(&[&[(1, 1), (2, 1), (3, 1)], &[(11, 1), (12, 1), (13, 1), (14, 1), (15, 1), (16, 1)]]);
            let id = p.criar_laco(0, 0, 2);
            p.esticar_laco(0, id, 6);
            p
        };
        let mut p = base();
        p.duplicar_em_todas(3, 4);
        assert_eq!(ver(&p, 0), [1, 2, 3, 1, 1, 2, 3]);
        assert_eq!(ver(&p, 1), [11, 12, 13, 14, 14, 15, 16]);
        conferir(&p);
        let mut p = base();
        p.apagar_em_todas(1, 2).unwrap();
        assert_eq!(ver(&p, 0), [1, 3, 1, 2, 3]);
        conferir(&p);
        // as partes do loop continuam ligadas
        pintar(&mut p, 0, 0, 30);
        assert_eq!(ver(&p, 0), [30, 3, 30, 2, 3]);
        let mut p = base();
        p.exposicao_em_todas(1, 4, 3).unwrap();
        assert_eq!(ver(&p, 0), [1, 2, 3, 1, 2, 2, 2, 3]);
        conferir(&p);
        let mut p = base();
        p.inserir_vazio_em_todas(2);
        assert_eq!(ver(&p, 0), [1, 2, 0, 3, 1, 2, 3]);
        conferir(&p);
    }

    #[test]
    fn operacoes_ao_acaso_mantem_tudo_consistente() {
        // gerador simples e fixo: o mesmo teste sempre
        let mut s = 12345u64;
        let mut r = |n: usize| {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((s >> 33) as usize) % n.max(1)
        };
        for _ in 0..150 {
            let mut p = projeto(&[&[(1, 1), (2, 2), (0, 1), (3, 1)], &[(5, 4), (6, 1)], &[(7, 1), (0, 3)]]);
            let mut h = Historico::default();
            h.limite = 1000;
            let inicio: Vec<Vec<u8>> = (0..3).map(|c| ver(&p, c)).collect();
            let mut passos = 0;
            for _ in 0..25 {
                let c = r(3);
                let n = p.camadas[c].celulas.len();
                let (i, f) = (r(n), r(p.duracao() as usize) as u32);
                let (op, x) = (r(13), r(9) as u32 + 1);
                let antes = p.camadas.clone();
                h.estrutura(&mut p, |p| match op {
                    0 => {
                        let a = i.min(n - 1);
                        let b = p.camadas[c].bloco((a + 2).min(n - 1)).end - 1;
                        p.criar_laco(c, p.camadas[c].bloco(a).start, b);
                    }
                    1 => {
                        let id = p.como_laco(c, i);
                        p.esticar_laco(c, id, x);
                    }
                    2 => {
                        let id = p.como_laco(c, i);
                        p.esticar_inicio_laco(c, id, x);
                    }
                    3 => drop(p.dividir_laco(c, f)),
                    4 => drop(p.desagrupar(c, i)),
                    5 => drop(p.duplicar_bloco(c, i)),
                    6 => p.excluir_blocos(c, &[i]),
                    7 => p.limpar_bloco(c, i),
                    8 => p.duplicar_em_todas(f, f + 1 + x % 2),
                    9 => drop(p.apagar_em_todas(f, f + 1)),
                    10 => drop(p.exposicao_em_todas(c, i, x as u16)),
                    11 => p.inserir_vazio_em_todas(f),
                    _ => p.vincular_em_todas(f),
                });
                p.arrumar_camada(c);
                if p.camadas != antes {
                    passos += 1;
                }
                // loop de um frame só some ao arrumar; a estrutura continua válida
                conferir(&p);
            }
            while h.pode_desfazer() {
                h.desfazer(&mut p);
            }
            assert!(passos > 0);
            assert_eq!((0..3).map(|c| ver(&p, c)).collect::<Vec<_>>(), inicio);
        }
    }
}
