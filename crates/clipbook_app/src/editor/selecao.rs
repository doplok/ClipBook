//! Laço, seleção flutuante e texto no editor.
//!
//! Enquanto existe uma seleção, os pixels levantados ficam fora do desenho
//! (num [`Flutuante`]) e aparecem por cima, na prévia. Ao confirmar, viram um
//! único passo de desfazer. Mudar de frame, camada ou ferramenta confirma.

use super::alcas::{self, PegaAlca};
use super::*;
use clipbook_ferramentas::{levantar, mascara_laco, rasterizar, Alinhamento, Deformacao, EstadoDaSelecao, Flutuante, FonteTexto, Moldura};
use clipbook_nucleo::Desenho;

pub(super) struct Selecao {
    pub flut: Flutuante,
    /// Desenho de onde saiu / onde vai ser carimbada (`None`: célula vazia, cria ao confirmar)
    pub desenho: Option<DesenhoId>,
    /// Cópia do desenho antes de levantar, para o desfazer e o cancelar
    pub original: Option<Desenho>,
    /// Buraco deixado no desenho
    pub ret_origem: Retangulo,
    pub camada: usize,
    pub frame: u32,
    /// É o texto que está no painel, com as letras feitas neste tamanho. O tamanho dele e o do
    /// painel são um só.
    pub texto: Option<f32>,
    /// No texto: quanto a letra foi esticada em X e em Y, fora o tamanho dela.
    pub estica: [f32; 2],
    /// Como a seleção estava antes de cada ação.
    pub passos: Vec<EstadoDaSelecao>,
}

pub(super) enum ArrastoSel {
    Mover { ponteiro: [f32; 2], centro: [f32; 2] },
    /// Girar, esticar ou mudar o pivô: como estava, onde o dedo encostou e o tamanho do texto.
    Alca { pega: PegaAlca, m: Moldura, de: [f64; 2], tamanho: f32 },
    /// Ponto de controle da perspectiva/deformação.
    Ponto(usize),
}

/// Camada criada só para uma imagem ou texto que ainda está sendo posicionado.
/// Confirmar mantém (tudo num passo de desfazer); cancelar apaga a camada.
pub(super) struct CamadaConteudo {
    antes: Vec<clipbook_nucleo::Camada>,
    camada_antes: usize,
}

pub(super) struct EdicaoTexto {
    pub texto: String,
    pub centro: [f32; 2],
    pub focar: bool,
}

const RAIO_ALCA: f32 = 13.0;
const ALCANCE_ALCA: f32 = 28.0;
const TAMANHOS_TEXTO: std::ops::RangeInclusive<f32> = 12.0..=1000.0;

impl Editor {
    // ------------------------------------------------------------ ciclo da seleção

    /// Cria uma camada só para a imagem/texto que vai entrar, logo acima da atual.
    /// Com 10 camadas, avisa e usa a atual.
    pub(super) fn abrir_camada_conteudo(&mut self, nome: &str) -> Option<String> {
        self.confirmar_selecao();
        if self.normais() >= super::camadas::MAX_CAMADAS {
            if self.projeto.camadas[self.camada].tweening() {
                self.sair_do_tween();
            }
            return Some(tf!("Limite de {} camadas: usando a camada atual", super::camadas::MAX_CAMADAS));
        }
        let antes = self.projeto.camadas.clone();
        let camada_antes = self.camada;
        self.historico.abrir_grupo();
        let c = self.camada;
        let nome = nome.to_string();
        self.camada = self.historico.estrutura(&mut self.projeto, |p| p.nova_camada_acima(c, &nome));
        self.mudou_estrutura(self.agora);
        self.camada_conteudo = Some(CamadaConteudo { antes, camada_antes });
        None
    }

    /// Fim da imagem/texto: `manter` fecha o passo de desfazer; senão a camada some.
    pub(super) fn fechar_camada_conteudo(&mut self, manter: bool) {
        let Some(cc) = self.camada_conteudo.take() else { return };
        if manter {
            self.historico.fechar_grupo();
        } else {
            self.historico.descartar_grupo();
            self.projeto.camadas = cc.antes;
            self.camada = cc.camada_antes.min(self.projeto.camadas.len() - 1);
            self.mudou_estrutura(self.agora);
            self.recompor = true;
        }
    }

    /// Começa uma seleção com os pixels de `flut`, por cima do desenho atual.
    pub(super) fn nova_selecao(&mut self, flut: Flutuante, ret_origem: Retangulo, original: Option<Desenho>) {
        let desenho = self.desenho_editavel();
        let original = original.or_else(|| desenho.map(|id| self.projeto.desenhos[&id].clone()));
        self.sujo_extra(flut.ret_destino(&self.projeto.area()));
        self.selecao = Some(Selecao { flut, desenho, original, ret_origem, camada: self.camada, frame: self.frame, texto: None, estica: [1.0; 2], passos: Vec::new() });
        self.recompor = true;
    }

    /// Carimba a seleção no desenho (um passo de desfazer).
    pub(super) fn confirmar_selecao(&mut self) {
        let Some(sel) = self.selecao.take() else {
            // texto começado mas nada escrito: a camada criada para ele sai
            if self.edicao_texto.take().is_some() {
                self.teclado.fechar();
            }
            self.fechar_camada_conteudo(false);
            return;
        };
        if self.edicao_texto.take().is_some() {
            self.teclado.fechar();
        }
        self.arrasto_sel = None;
        self.recompor = true;
        let area = self.projeto.area();
        let destino = sel.flut.ret_destino(&area);
        let agora = self.agora;
        self.historico.abrir_grupo();
        let id = match sel.desenho {
            Some(id) => id,
            None => {
                if destino.vazio() {
                    self.historico.fechar_grupo();
                    self.fechar_camada_conteudo(false);
                    return;
                }
                let (c, f) = (sel.camada, sel.frame);
                let (_, id) = self.historico.estrutura(&mut self.projeto, |p| p.preparar_para_desenhar(c, f));
                self.mudou_estrutura(agora);
                id
            }
        };
        let original = sel.original.unwrap_or_else(|| self.projeto.desenhos[&id].clone());
        let d = self.projeto.desenhos.get_mut(&id).unwrap();
        sel.flut.carimbar(d, &area);
        if self.historico.pixels(id, &original, d) {
            self.mudou_desenho(id, agora);
        }
        self.historico.fechar_grupo();
        self.fechar_camada_conteudo(true);
    }

    /// Devolve os pixels ao lugar e descarta a seleção.
    pub(super) fn cancelar_selecao(&mut self) {
        let Some(sel) = self.selecao.take() else {
            if self.edicao_texto.take().is_some() {
                self.teclado.fechar();
            }
            self.fechar_camada_conteudo(false);
            return;
        };
        if self.edicao_texto.take().is_some() {
            self.teclado.fechar();
        }
        self.arrasto_sel = None;
        if let (Some(id), Some(orig)) = (sel.desenho, sel.original) {
            if !sel.ret_origem.vazio() {
                self.projeto.desenhos.insert(id, orig);
            }
        }
        self.fechar_camada_conteudo(false);
        self.recompor = true;
    }

    fn apagar_selecao(&mut self) {
        if let Some(s) = &mut self.selecao {
            s.flut.px.fill(0);
        }
        self.confirmar_selecao();
    }

    fn duplicar_selecao(&mut self) {
        let Some(s) = &self.selecao else { return };
        let (mut copia, texto, estica) = (s.flut.clone(), s.texto, s.estica);
        self.confirmar_selecao();
        copia.centro[0] += 24.0;
        copia.centro[1] += 24.0;
        self.nova_selecao(copia, Retangulo::default(), None);
        let s = self.selecao.as_mut().unwrap();
        (s.texto, s.estica) = (texto, estica);
    }

    /// Há algo contornado (ou um symbol escolhido) para copiar?
    pub(super) fn pode_copiar(&self) -> bool {
        !self.tocando && ((self.selecao.is_some() && self.edicao_texto.is_none()) || self.simbolo_escolhido().is_some())
    }

    pub(super) fn pode_colar(&self) -> bool {
        self.area_transferencia.is_some() || self.simbolos.copiada.as_ref().is_some_and(|i| self.projeto.simbolo(i.simbolo).is_some())
    }

    /// Copia só o que está contornado.
    pub(super) fn copiar_selecao(&mut self) {
        if let Some((_, _, i)) = self.simbolo_escolhido() {
            (self.simbolos.copiada, self.area_transferencia) = (Some(clipbook_nucleo::Instancia { base: None, ja: 0, ..i }), None);
        } else if let Some(s) = &self.selecao {
            (self.area_transferencia, self.simbolos.copiada) = (Some(s.flut.clone()), None);
        } else {
            return;
        }
        self.aviso_pendente = Some(t!("Copiado. Vá para outro frame ou camada e toque em Colar.").into());
    }

    /// O que foi colado fica solto: dá para arrastar, e tocar fora solta no desenho.
    pub(super) fn colar(&mut self) {
        self.tocando = false;
        if self.camada_bloqueada(self.camada) {
            return;
        }
        self.confirmar_selecao();
        if let Some(i) = self.simbolos.copiada.clone() {
            self.colocar_instancia(i);
            return;
        }
        let Some(f) = self.area_transferencia.clone() else { return };
        self.soltar_simbolo();
        self.laco.clear();
        (self.ferramenta, self.painel_aberto) = (Ferramenta::Laco, false);
        self.nova_selecao(f, Retangulo::default(), None);
    }

    pub(super) fn selecionar_tudo(&mut self) -> Option<String> {
        self.confirmar_selecao();
        let Some(id) = self.desenho_editavel() else { return self.sem_nada_para_selecionar() };
        let total = self.projeto.area();
        if self.grande_demais(id, &total) {
            return Some(t!("É muita coisa de uma vez. Contorne só uma parte.").into());
        }
        let original = self.projeto.desenhos[&id].clone();
        let d = self.projeto.desenhos.get_mut(&id).unwrap();
        match levantar(d, &total, None) {
            Some(f) => {
                self.nova_selecao(f, total, Some(original));
                None
            }
            None => self.sem_nada_para_selecionar(),
        }
    }

    /// Sem desenho no frame: escolhe o symbol dele, se tiver.
    fn sem_nada_para_selecionar(&mut self) -> Option<String> {
        let n = self.celula_atual().map_or(0, |i| self.projeto.camadas[self.camada].celulas[i].simbolos.len());
        if n > 0 {
            self.escolher_simbolo(n - 1);
            return None;
        }
        Some(t!("Não há desenho neste frame").into())
    }

    /// A seleção vira uma imagem só: dois desenhos muito longe um do outro não cabem na memória.
    fn grande_demais(&self, id: DesenhoId, r: &Retangulo) -> bool {
        self.projeto.desenhos[&id].caixa().is_some_and(|c| c.cortar(r).pixels() > 24_000_000)
    }

    /// Fecha o laço desenhado e levanta os pixels de dentro.
    fn fechar_laco(&mut self) -> Option<String> {
        let pontos = std::mem::take(&mut self.laco);
        self.recompor = true;
        // um laço enorme, com a câmera longe: só conta onde há desenho
        let caixa = self.celula_atual().and_then(|i| {
            let (id, d) = self.projeto.camadas[self.camada].celulas[i].imagem()?;
            Some(self.projeto.desenhos.get(&id)?.caixa()?.mover(d))
        });
        let area = self.projeto.canvas().uniao(&caixa.unwrap_or_default()).cortar(&self.projeto.area());
        let Some((ret, mascara)) = mascara_laco(&pontos, &area) else {
            // nada desenhado em volta, mas pode haver um symbol
            return (!self.laco_em_simbolo(&pontos)).then(|| t!("Nada desenhado dentro do laço").into());
        };
        let Some(id) = self.desenho_editavel() else {
            self.laco_em_simbolo(&pontos);
            return None;
        };
        if self.grande_demais(id, &ret) {
            return Some(t!("É muita coisa de uma vez. Contorne só uma parte.").into());
        }
        let original = self.projeto.desenhos[&id].clone();
        let d = self.projeto.desenhos.get_mut(&id).unwrap();
        match levantar(d, &ret, Some(&mascara)) {
            Some(f) => {
                self.nova_selecao(f, ret, Some(original));
                None
            }
            None => (!self.laco_em_simbolo(&pontos)).then(|| t!("Nada desenhado dentro do laço").into()),
        }
    }

    /// Altera o flutuante e marca a região da tela que precisa ser redesenhada.
    pub(super) fn mexer_selecao(&mut self, f: impl FnOnce(&mut Flutuante)) {
        let area = self.projeto.area();
        let Some(s) = &mut self.selecao else { return };
        let antes = s.flut.ret_destino(&area);
        f(&mut s.flut);
        let depois = s.flut.ret_destino(&area);
        self.sujo_extra(antes.uniao(&depois));
    }

    pub(super) fn sujo_extra(&mut self, r: Retangulo) {
        self.sujo_extra = Some(self.sujo_extra.unwrap_or_default().uniao(&r));
    }

    // ------------------------------------------------------------ toque no canvas

    /// O pivô e as alças da seleção. Na perspectiva e na deformação, quem manda são os pontos.
    fn moldura_da_selecao(&self) -> Option<Moldura> {
        self.selecao.as_ref().filter(|s| s.flut.deformacao().is_none()).map(|s| s.flut.moldura())
    }

    /// Guarda como a seleção está, para o desfazer voltar uma ação de cada vez.
    pub(super) fn marcar_passo(&mut self) {
        if let Some(s) = self.selecao.as_mut().filter(|s| s.texto.is_none()) {
            let e = s.flut.estado();
            if s.passos.last() != Some(&e) {
                s.passos.push(e);
            }
        }
    }

    /// Desfaz a última ação dentro da seleção. `false` = não há nenhuma.
    pub(super) fn desfazer_na_selecao(&mut self) -> bool {
        let Some(s) = &mut self.selecao else { return false };
        let agora = s.flut.estado();
        while let Some(e) = s.passos.pop() {
            if e != agora {
                self.arrasto_sel = None;
                self.mexer_selecao(|f| f.voltar_ao_estado(e));
                return true;
            }
        }
        false
    }

    /// Laço e Texto: arrastar dentro move, alças escalam/giram, tocar fora confirma.
    pub(super) fn usar_selecao(
        &mut self,
        ctx: &egui::Context,
        resp: &egui::Response,
        para_canvas: &impl Fn(Pos2) -> Pos2,
        para_tela: &impl Fn([f32; 2]) -> Pos2,
    ) -> Option<String> {
        let mut aviso = None;
        let px = (para_canvas(pos2(100.0, 0.0)) - para_canvas(Pos2::ZERO)).length() as f64 / 100.0;
        if self.ferramenta == Ferramenta::Laco && self.usar_simbolo(ctx, resp, para_canvas, para_tela) {
            return None;
        }
        if resp.drag_started() {
            let origem = ctx.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos()).unwrap_or_default();
            let oc = para_canvas(origem);
            self.arrasto_sel = None;
            self.eixo.soltar();
            self.marcar_passo();
            // ponto de controle mais perto do dedo (perspectiva/deformação)
            if let Some(s) = &self.selecao {
                let perto = s
                    .flut
                    .pontos_controle()
                    .iter()
                    .enumerate()
                    .map(|(i, &c)| (i, origem.distance(para_tela(c))))
                    .filter(|&(_, d)| d < ALCANCE_ALCA)
                    .min_by(|a, b| a.1.total_cmp(&b.1));
                if let Some((i, _)) = perto {
                    self.arrasto_sel = Some(ArrastoSel::Ponto(i));
                } else if s.flut.deformacao().is_some() {
                    if s.flut.contem(oc.x, oc.y) {
                        self.arrasto_sel = Some(ArrastoSel::Mover { ponteiro: [oc.x, oc.y], centro: s.flut.centro });
                    } else if self.edicao_texto.is_none() {
                        self.confirmar_selecao();
                    }
                }
            }
            if self.arrasto_sel.is_some() || self.selecao.as_ref().is_some_and(|s| s.flut.deformacao().is_some()) {
                // já resolvido acima
            } else if let (Some(m), Some(s)) = (self.moldura_da_selecao(), &self.selecao) {
                let centro = s.flut.centro;
                let de = [oc.x as f64, oc.y as f64];
                if let Some(pega) = alcas::pegar(&m, de, px) {
                    self.arrasto_sel = Some(ArrastoSel::Alca { pega, m, de, tamanho: self.texto.tamanho });
                } else if s.flut.contem(oc.x, oc.y) {
                    self.arrasto_sel = Some(ArrastoSel::Mover { ponteiro: [oc.x, oc.y], centro });
                } else if self.edicao_texto.is_none() {
                    // com o painel do texto aberto, errar a alça não fecha nada
                    self.confirmar_selecao();
                }
            }
            if self.arrasto_sel.is_none() && self.selecao.is_none() && self.ferramenta == Ferramenta::Laco {
                self.laco = vec![[oc.x, oc.y]];
            }
        }
        if resp.dragged() {
            if let Some(pos) = resp.interact_pointer_pos() {
                let c = para_canvas(pos);
                match self.arrasto_sel {
                    Some(ArrastoSel::Mover { ponteiro, centro }) => {
                        let no = |c: [f32; 2]| c.map(|v| v as f64);
                        let d = self.com_eixo(no(centro), [(c.x - ponteiro[0]) as f64, (c.y - ponteiro[1]) as f64], px);
                        self.mexer_selecao(|f| f.centro = [centro[0] + d[0] as f32, centro[1] + d[1] as f32]);
                    }
                    Some(ArrastoSel::Ponto(i)) => {
                        self.mexer_selecao(|f| f.mover_ponto(i, [c.x, c.y]));
                    }
                    Some(ArrastoSel::Alca { pega, m, de, tamanho }) => {
                        let (n, fixo) = alcas::arrastar(pega, &m, de, [c.x as f64, c.y as f64], px);
                        let texto = self.selecao.as_ref().and_then(|s| s.texto);
                        match (pega, texto) {
                            // no texto, o canto muda o tamanho da letra e o lado estica
                            (PegaAlca::Tamanho([x, y]), Some(_)) if x != 0 && y != 0 => self.puxar_tamanho_do_texto(tamanho * (n.e[0] / m.e[0]) as f32, &m, fixo),
                            (PegaAlca::Tamanho(_), Some(feito)) => {
                                let k = self.texto.tamanho / feito;
                                self.mexer_selecao(|f| f.por_moldura(&n));
                                if let Some(s) = &mut self.selecao {
                                    s.estica = s.flut.escala.map(|e| e / k);
                                }
                            }
                            _ => self.mexer_selecao(|f| f.por_moldura(&n)),
                        }
                    }
                    None => {
                        if !self.laco.is_empty() {
                            let ultimo = *self.laco.last().unwrap();
                            if (c.x - ultimo[0]).hypot(c.y - ultimo[1]) > 1.5 {
                                self.laco.push([c.x, c.y]);
                            }
                        }
                    }
                }
            }
        }
        if resp.drag_stopped() {
            if matches!(self.arrasto_sel, Some(ArrastoSel::Alca { pega: PegaAlca::Tamanho(_), .. })) && self.selecao.as_ref().is_some_and(|s| s.texto.is_some()) {
                self.refazer_texto();
            }
            self.arrasto_sel = None;
            self.eixo.soltar();
            if !self.laco.is_empty() {
                aviso = self.fechar_laco();
            }
        }
        if resp.clicked() {
            let pos = resp.interact_pointer_pos().unwrap_or_default();
            let c = para_canvas(pos);
            let dentro = self.selecao.as_ref().is_some_and(|s| s.flut.contem(c.x, c.y));
            if self.moldura_da_selecao().is_some_and(|m| alcas::no_pivo(&m, [c.x as f64, c.y as f64], px)) {
                // dois toques no pivô: volta ao centro
                if self.agora - self.toque_no_pivo < super::simbolos::DOIS_TOQUES {
                    self.marcar_passo();
                    self.mexer_selecao(|f| f.pivo = [0.0; 2]);
                }
                self.toque_no_pivo = self.agora;
                return aviso;
            }
            if self.ferramenta == Ferramenta::Texto && self.edicao_texto.is_none() && !dentro {
                // cada texto novo ganha a sua camada
                if let Some(a) = self.abrir_camada_conteudo(t!("Texto")) {
                    aviso = Some(a);
                }
                self.texto.cor = self.pincel.cor;
                self.edicao_texto = Some(EdicaoTexto { texto: String::new(), centro: [c.x, c.y], focar: true });
            } else if !dentro && self.edicao_texto.is_none() {
                self.confirmar_selecao();
            }
        }
        aviso
    }

    // ------------------------------------------------------------ desenho na tela

    pub(super) fn desenhar_selecao(&mut self, p: &egui::Painter, para_tela: &impl Fn([f32; 2]) -> Pos2, agora: f64) {
        let mut lugar = None;
        let tracejado = |p: &egui::Painter, pts: &[Pos2], fechar: bool| {
            let mut pts = pts.to_vec();
            if fechar && pts.len() > 2 {
                pts.push(pts[0]);
            }
            p.add(egui::Shape::line(pts.clone(), Stroke::new(2.5, Color32::from_black_alpha(160))));
            // "formigas andando": o tracejado se move com o tempo
            let fase = (agora * 20.0 % 12.0) as f32;
            p.extend(egui::Shape::dashed_line_with_offset(&pts, Stroke::new(1.5, Color32::WHITE), &[6.0], &[6.0], fase));
        };
        if self.laco.len() > 1 {
            let pts: Vec<Pos2> = self.laco.iter().map(|&c| para_tela(c)).collect();
            tracejado(p, &pts, false);
        }
        if let Some(s) = &self.selecao {
            let contorno: Vec<Pos2> = s.flut.contorno().iter().map(|&c| para_tela(c)).collect();
            tracejado(p, &contorno, true);
            // perspectiva / deformação: linhas da grade e pontos de controle
            if let Some(d) = s.flut.deformacao() {
                let ctrl: Vec<Pos2> = s.flut.pontos_controle().iter().map(|&c| para_tela(c)).collect();
                let fina = Stroke::new(1.0, Color32::from_white_alpha(150));
                if let Deformacao::Malha { colunas, linhas, .. } = d {
                    let (c, l) = (*colunas, *linhas);
                    for j in 0..l {
                        for i in 0..c {
                            if i + 1 < c {
                                p.line_segment([ctrl[j * c + i], ctrl[j * c + i + 1]], fina);
                            }
                            if j + 1 < l {
                                p.line_segment([ctrl[j * c + i], ctrl[(j + 1) * c + i]], fina);
                            }
                        }
                    }
                }
                let raio = if matches!(d, Deformacao::Malha { .. }) { 9.0 } else { RAIO_ALCA };
                for c in ctrl {
                    p.circle(c, raio, DESTAQUE, Stroke::new(2.0, Color32::WHITE));
                }
            }
            if let Some(m) = self.moldura_da_selecao() {
                let px = 1.0 / (para_tela([100.0, 0.0]) - para_tela([0.0, 0.0])).length().max(1e-6) as f64 * 100.0;
                let pega = match self.arrasto_sel {
                    Some(ArrastoSel::Alca { pega, .. }) => Some(pega),
                    _ => None,
                };
                lugar = Some(alcas::desenhar(p, &m, px, para_tela, DESTAQUE, pega));
                if let (Some(PegaAlca::Tamanho(_)), Some(d)) = (pega, p.ctx().input(|i| i.pointer.latest_pos())) {
                    alcas::medida(p, d, m.e);
                }
            }
        }
        if let Some(l) = lugar {
            self.linhas.lugares.guardar_alcas(l);
        }
    }

    // ------------------------------------------------------------ barras e painéis

    /// Ações da seleção. Ficam no lugar da barra de ferramentas (fora do canvas),
    /// numa fileira que rola para o lado se não couber.
    pub(super) fn acoes_selecao(&mut self, ui: &mut Ui) -> Option<String> {
        // modos de transformar: livre (mover/girar/escala), perspectiva, deformar
        let modo = self.selecao.as_ref().and_then(|s| s.flut.deformacao().cloned());
        let em_persp = matches!(modo, Some(Deformacao::Perspectiva(_)));
        let em_malha = matches!(modo, Some(Deformacao::Malha { .. }));
        let texto = self.ferramenta == Ferramenta::Texto && self.selecao.as_ref().is_some_and(|s| s.texto.is_some()) && self.edicao_texto.is_none();
        let mut nomes = vec![("Perspectiva", em_persp), ("Deformar", em_malha)];
        if texto {
            nomes.push(("Editar texto", false));
        }
        nomes.extend([("Duplicar", false), ("Espelhar ↔", false), ("Espelhar ↕", false), ("Tamanho original", false)]);
        if self.layout == crate::configuracoes::Layout::Avancado && self.edicao_texto.is_none() && !self.projeto.camadas[self.camada].background {
            nomes.push(("Virar Tweening", false));
        }
        match crate::pecas::barra_de_acoes(ui, Id::unique("acoes_selecao"), &nomes, true, true) {
            Some(crate::pecas::ToqueBarra::Ok) => self.confirmar_selecao(),
            Some(crate::pecas::ToqueBarra::Cancelar) => self.cancelar_selecao(),
            Some(crate::pecas::ToqueBarra::Lixeira) => {
                self.apagar_selecao();
                self.mostrar_apagado();
            }
            Some(crate::pecas::ToqueBarra::Botao(k)) => match nomes[k].0 {
                "Perspectiva" if !em_persp => {
                    self.marcar_passo();
                    self.mexer_selecao(|f| f.iniciar_perspectiva());
                }
                "Deformar" if !em_malha => {
                    self.marcar_passo();
                    self.mexer_selecao(|f| f.iniciar_malha(4));
                }
                "Editar texto" => {
                    self.edicao_texto = Some(EdicaoTexto { texto: self.ultimo_texto.clone(), centro: self.selecao.as_ref().unwrap().flut.centro, focar: true });
                }
                "Duplicar" => self.duplicar_selecao(),
                "Espelhar ↔" => {
                    self.marcar_passo();
                    self.mexer_selecao(|f| f.espelhar(true));
                }
                "Espelhar ↕" => {
                    self.marcar_passo();
                    self.mexer_selecao(|f| f.espelhar(false));
                }
                "Tamanho original" => {
                    self.marcar_passo();
                    if let Some(s) = &mut self.selecao {
                        s.estica = [1.0; 2];
                    }
                    self.mexer_selecao(|f| f.restaurar());
                }
                "Virar Tweening" => return self.virar_tweening(),
                _ => {}
            },
            None => {}
        }
        None
    }

    /// Dica pequena no pé do canvas quando o Laço/Texto está ativo sem seleção.
    pub(super) fn dica_selecao(&mut self, ctx: &egui::Context) -> Option<String> {
        let mut aviso = None;
        let area = self.area_canvas;
        egui::Area::new(Id::unique("dica_selecao"))
            .pivot(Align2::CENTER_BOTTOM)
            .fixed_pos(pos2(area.center().x, area.max.y - 8.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::NONE.fill(PAINEL.gamma_multiply(0.9)).corner_radius(14).inner_margin(6).show(ui, |ui| {
                    ui.set_max_width(area.width() - 16.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().button_padding = vec2(10.0, 8.0);
                        if self.ferramenta == Ferramenta::Laco {
                            let tem = self.celula_atual().is_some_and(|i| !self.projeto.camadas[self.camada].celulas[i].simbolos.is_empty());
                            let dica = if tem { t!("Toque no symbol ou contorne") } else { t!("Contorne o que quer mover") };
                            ui.label(egui::RichText::new(crate::idioma::tr(&dica)).color(TEXTO_FRACO));
                            if ui.button(t!("Selecionar tudo")).clicked() {
                                aviso = self.selecionar_tudo();
                            }
                        } else {
                            ui.label(egui::RichText::new(t!("Toque no canvas para escrever")).color(TEXTO_FRACO));
                        }
                    });
                });
            });
        aviso
    }

    /// Painel de edição do texto (aparece por cima da timeline).
    pub(super) fn painel_texto(&mut self, ctx: &egui::Context) {
        let Some(ed) = &mut self.edicao_texto else { return };
        let mut mudou = false;
        let mut fechar = false;
        let mut cancelar = false;
        let mut abrir_cor = None;
        let r = ctx.content_rect();
        egui::Area::new(Id::unique("painel_texto"))
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -8.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::NONE.fill(PAINEL).corner_radius(16).inner_margin(14).show(ui, |ui| {
                    let largura = (r.width() - 44.0).min(420.0);
                    ui.set_width(largura);
                    ui.set_max_width(largura);
                    // Slider + número + rótulo cabem na largura da tela.
                    ui.spacing_mut().slider_width = (largura - 150.0).max(80.0);
                    mudou |= self.teclado.campo(ui, Id::unique("campo_texto_canvas"), &mut ed.texto, t!("Digite o texto"), true, ed.focar);
                    ed.focar = false;
                    let o = &mut self.texto;
                    ui.horizontal(|ui| {
                        if super::cor::botao_amostra(ui, o.cor, 40.0).clicked() {
                            abrir_cor = Some(super::cor::AlvoCor::Texto);
                        }
                        ui.spacing_mut().slider_width = (largura - 190.0).max(70.0);
                        mudou |= ui.add(egui::Slider::new(&mut o.tamanho, TAMANHOS_TEXTO).logarithmic(true).fixed_decimals(0).text(t!("Tamanho"))).changed();
                    });
                    ui.horizontal_wrapped(|ui| {
                        mudou |= ui.selectable_value(&mut o.fonte, FonteTexto::Normal, "Normal").changed();
                        mudou |= ui.selectable_value(&mut o.fonte, FonteTexto::Mono, t!("Mono")).changed();
                        mudou |= ui.checkbox(&mut o.negrito, t!("Negrito")).changed();
                    });
                    ui.horizontal_wrapped(|ui| {
                        mudou |= ui.selectable_value(&mut o.alinhamento, Alinhamento::Esquerda, t!("Esquerda")).changed();
                        mudou |= ui.selectable_value(&mut o.alinhamento, Alinhamento::Centro, t!("Centro")).changed();
                        mudou |= ui.selectable_value(&mut o.alinhamento, Alinhamento::Direita, t!("Direita")).changed();
                    });
                    ui.horizontal(|ui| {
                        if o.contorno > 0.0 {
                            if super::cor::botao_amostra(ui, o.cor_contorno, 40.0).clicked() {
                                abrir_cor = Some(super::cor::AlvoCor::ContornoTexto);
                            }
                            ui.spacing_mut().slider_width = (largura - 190.0).max(70.0);
                        }
                        mudou |= ui.add(egui::Slider::new(&mut o.contorno, 0.0..=12.0).text(t!("Contorno"))).changed();
                    });
                    ui.horizontal(|ui| {
                        if ui.button(t!("Cancelar")).clicked() {
                            cancelar = true;
                        }
                        if ui.add(egui::Button::new(egui::RichText::new(t!("Pronto")).strong()).fill(DESTAQUE)).clicked() {
                            fechar = true;
                        }
                    });
                });
            });
        if mudou {
            let (texto, centro) = (ed.texto.clone(), ed.centro);
            self.atualizar_texto(&texto, centro);
        }
        if let Some(alvo) = abrir_cor {
            self.abrir_seletor_cor(alvo);
        }
        if cancelar || fechar {
            self.teclado.fechar();
        }
        let vazio = self.edicao_texto.as_ref().is_some_and(|e| e.texto.trim().is_empty());
        if cancelar || (fechar && vazio) {
            self.cancelar_selecao();
            self.edicao_texto = None;
        } else if fechar {
            self.edicao_texto = None;
        }
    }

    /// Recria os pixels do texto mantendo posição e giro. O tamanho é sempre o do painel.
    pub(super) fn atualizar_texto(&mut self, texto: &str, centro: [f32; 2]) {
        self.ultimo_texto = texto.to_string();
        // grande demais para caber numa imagem: diminui até caber, e o painel mostra
        let mut novo = rasterizar(texto, &self.texto);
        while novo.is_none() && !texto.trim().is_empty() && self.texto.tamanho > *TAMANHOS_TEXTO.start() {
            self.texto.tamanho = (self.texto.tamanho * 0.9).floor().max(*TAMANHOS_TEXTO.start());
            novo = rasterizar(texto, &self.texto);
        }
        let cresceu = self.selecao.as_ref().and_then(|s| s.texto).map_or(1.0, |t| self.texto.tamanho / t);
        let estica = self.selecao.as_ref().map_or([1.0; 2], |s| s.estica);
        let novo = novo.map(|(px, w, h)| Flutuante::novo(px, w, h, 0.0, 0.0));
        match (novo, self.selecao.is_some()) {
            (Some(mut f), true) => self.mexer_selecao(|atual| {
                atual.escalar_deformacao(cresceu);
                f.centro = atual.centro;
                f.rotacao = atual.rotacao;
                f.escala = estica;
                f.espelho_h = atual.espelho_h;
                f.espelho_v = atual.espelho_v;
                if atual.deformacao().is_some() {
                    f.copiar_deformacao(atual);
                } else {
                    // quem fica parado é o pivô, no mesmo ponto das letras
                    let era = atual.moldura();
                    f.pivo = [atual.pivo[0] * f.largura as f32 / atual.largura.max(1) as f32, atual.pivo[1] * f.altura as f32 / atual.altura.max(1) as f32];
                    let (m, p) = (f.moldura(), era.pivo());
                    let q = m.pivo();
                    f.centro = [f.centro[0] + (p[0] - q[0]) as f32, f.centro[1] + (p[1] - q[1]) as f32];
                }
                *atual = f;
            }),
            (Some(mut f), false) => {
                f.centro = centro;
                self.nova_selecao(f, Retangulo::default(), None);
            }
            (None, true) => self.mexer_selecao(|atual| atual.px.fill(0)),
            (None, false) => {}
        }
        if let Some(s) = &mut self.selecao {
            s.texto = Some(self.texto.tamanho);
        }
    }

    /// Puxando a alça: o tamanho do painel muda junto. As letras são refeitas, nítidas, ao soltar.
    /// `m` = como estava ao encostar; `fixo` = o ponto que não se mexe.
    pub(super) fn puxar_tamanho_do_texto(&mut self, tamanho: f32, m: &Moldura, fixo: [f64; 2]) {
        let Some((feito, estica)) = self.selecao.as_ref().and_then(|s| Some((s.texto?, s.estica))) else { return };
        self.texto.tamanho = tamanho.round().clamp(*TAMANHOS_TEXTO.start(), *TAMANHOS_TEXTO.end());
        let k = (self.texto.tamanho / feito) as f64;
        let n = m.com_tamanho_em(fixo, estica.map(|e| e as f64 * k));
        self.mexer_selecao(|f| f.por_moldura(&n));
    }

    pub(super) fn painel_opcoes_texto(&mut self, ui: &mut Ui) {
        ui.label(egui::RichText::new(t!("Toque no canvas para escrever. Depois arraste para mover. Os cantos mudam o tamanho da letra, os lados esticam, e a bolinha de cima gira.")).color(TEXTO_FRACO));
    }

    pub(super) fn painel_opcoes_laco(&mut self, ui: &mut Ui) {
        ui.label(egui::RichText::new(t!("Contorne o desenho com o dedo. Depois arraste para mover. Os cantos mudam o tamanho, as barrinhas dos lados esticam e a bolinha de cima gira. A bolinha branca do meio é o pivô: ele gira e estica em volta dela. Toque fora para confirmar.")).color(TEXTO_FRACO));
    }

    /// Prévia: o que o canvas mostra no pixel `(x, y)` da camada ativa.
    pub(super) fn flutuante_visivel(&self) -> Option<&Flutuante> {
        self.selecao.as_ref().filter(|s| s.camada == self.camada && s.frame == self.frame).map(|s| &s.flut)
    }
}
