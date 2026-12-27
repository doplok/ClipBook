//! Timeline do Animador Avançado: uma linha por camada, loops e áudio junto.
//!
//! Fechada, é a tira de frames com um puxador. Puxada para cima, abre: o triângulo
//! fica parado no meio e todas as linhas deslizam juntas por baixo dele. As funções
//! daqui mexem só na camada do frame tocado.

use std::collections::BTreeSet;

use clipbook_nucleo::{Camada, FramesCopiados, Instantaneo, Mudanca, Projeto};
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Id, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, Vec2};

use super::audio::linha_do_tempo::tempo_texto;
use super::deslize::Deslize;
use super::pegar::{anda_na_beira, toque_sem_limite, PARADO, SEGURAR_E_PEGAR, SEGURAR_NO_TWEEN};
use super::tweening::Pega;
use super::{Acao, Editor};
use crate::icones::{self, Icone};
use crate::tema::*;

/// Largura de um frame nas linhas.
pub(super) const FRAME: f32 = 58.0;
const ALT_LINHA: f32 = 50.0;
const ALT_AUDIO: f32 = 46.0;
const CABECA: f32 = 78.0;
const PUXADOR: f32 = 22.0;
const CONTROLES: f32 = 44.0;
const REGUA: f32 = 30.0;
const BARRA_MARCADOS: f32 = 52.0;
const RODAPE_AUDIO: f32 = 88.0;
/// Altura do painel fechado: puxador + fileira de play + tira.
const FECHADO: f32 = ALTURA_TIMELINE + 54.0 + PUXADOR;
/// Perto da borda, a fita anda sozinha enquanto se puxa um loop.
const BEIRA: f32 = 44.0;

#[derive(Default)]
pub(super) struct Linhas {
    desliza: Deslize,
    iniciada: bool,
    /// O toque atual já virou rolar, marcar ou puxar: segurar não pega mais o frame.
    decidido: bool,
    segurou: bool,
    /// A fita andou sozinha com algo do tweening na mão.
    rolou: bool,
    /// Já avisou que é preciso segurar o keyframe.
    ensinou: bool,
    menu: Option<MenuBloco>,
    /// 0 = fechada, 1 = aberta (no meio enquanto desliza).
    abertura: f32,
    aberta: bool,
    /// Puxando a timeline: y do dedo no começo e a abertura que tinha.
    puxando: Option<(f32, f32)>,
    rolagem_y: f32,
    arrasto_y: Option<f32>,
    selecionando: bool,
    /// Frames marcados (camada, célula).
    marcados: BTreeSet<(usize, usize)>,
    /// Nas camadas Tweening, que não têm células: (camada, frame).
    marcados_tween: BTreeSet<(usize, u32)>,
    marcando: Option<Marcando>,
    pub lugares: Lugares,
}

/// A camada e o frame em que o dedo começou a marcar, e o que já estava marcado.
type Marcando = (usize, u32, BTreeSet<(usize, usize)>, BTreeSet<(usize, u32)>);

impl Linhas {
    pub fn marcando_frames(&self) -> bool {
        self.selecionando || self.tem_marcados()
    }

    fn tem_marcados(&self) -> bool {
        !self.marcados.is_empty() || !self.marcados_tween.is_empty()
    }

    fn desmarcar(&mut self) {
        self.marcados.clear();
        self.marcados_tween.clear();
    }

    /// `true` = havia um menu aberto.
    pub fn largar_menu(&mut self) -> bool {
        self.menu.take().is_some()
    }

    pub fn esta_aberta(&self) -> bool {
        self.aberta
    }

    pub fn em_movimento(&self) -> bool {
        self.desliza.em_movimento()
    }

    pub fn andando(&self) -> bool {
        self.desliza.em_movimento()
    }

    pub fn parar(&mut self) {
        self.desliza.parar();
    }

    pub fn sair_de_selecionar(&mut self) {
        self.selecionando = false;
        self.desmarcar();
    }

    pub fn vel(&mut self) -> &mut f32 {
        &mut self.desliza.vel
    }

    pub fn fechar_menu(&mut self) {
        self.menu = None;
    }

    /// Os índices das células mudaram: o que apontava para elas não vale mais.
    pub fn estrutura_mudou(&mut self) {
        self.menu = None;
        self.desmarcar();
        self.marcando = None;
    }
}

struct MenuBloco {
    camada: usize,
    celula: usize,
    onde: Pos2,
    aberto_em: f64,
    /// O botão que abriu: tocar nele de novo fecha.
    botao: Rect,
}

/// Borda de um loop sendo puxada. Cada quadro refaz tudo a partir de `base`.
pub(super) struct ArrastoLaco {
    camada: usize,
    id: u64,
    /// Antes de o frame virar loop (para cancelar e para o desfazer).
    antes: Instantaneo,
    base: Instantaneo,
    dur0: u32,
    dur: u32,
    esquerda: bool,
    x0: f32,
    /// Quanto a fita andou sozinha durante o arrasto.
    andou: f32,
    px_frame: f32,
}

impl ArrastoLaco {
    pub fn e_da_borda(&self, camada: usize, esquerda: bool) -> bool {
        self.camada == camada && self.esquerda == esquerda
    }
}

pub(super) const ACOES_BLOCO: [(&str, &str); 5] =
    [("Copiar", "copiar"), ("Colar", "colar"), ("Duplicar", "duplicar"), ("Limpar", "limpar"), ("Apagar", "excluir")];

impl Editor {
    // ------------------------------------------------------------ abrir e fechar

    pub(super) fn altura_linhas(&self, tela: f32) -> f32 {
        let aberta = self.altura_aberta(tela);
        FECHADO + (aberta - FECHADO) * self.linhas.abertura
    }

    fn altura_aberta(&self, tela: f32) -> f32 {
        let linhas = self.projeto.camadas.len() as f32 * ALT_LINHA + self.pistas_da_timeline() as f32 * ALT_AUDIO;
        let extra = if self.audio_escolhido() { RODAPE_AUDIO } else { 0.0 };
        (PUXADOR + CONTROLES + REGUA + self.altura_da_camera() + linhas + extra + 14.0).clamp(FECHADO + 60.0, (tela * 0.52).max(FECHADO + 60.0))
    }

    fn pistas_da_timeline(&self) -> usize {
        if self.dentro_de_simbolo() {
            return 0; // o áudio é da cena
        }
        if self.projeto.audios.is_empty() { 1 } else { self.pistas_visiveis() }
    }

    fn audio_escolhido(&self) -> bool {
        self.audio_sel < self.projeto.audios.len()
    }

    pub(super) fn abrir_linhas(&mut self, aberta: bool) {
        self.linhas.aberta = aberta;
        if !aberta {
            self.linhas.selecionando = false;
            self.linhas.desmarcar();
        }
    }

    /// A tira foi arrastada para cima: puxa a timeline junto com o dedo.
    pub(super) fn comecar_a_puxar(&mut self, y: f32) {
        if self.linhas.abertura <= 0.0 {
            self.audio_sel = usize::MAX; // o áudio só é escolhido com um toque nele
        }
        self.linhas.puxando = Some((y, self.linhas.abertura));
    }

    fn animar_abertura(&mut self, ctx: &egui::Context, tela: f32) {
        let l = &self.linhas;
        if let Some((y0, a0)) = l.puxando {
            let curso = (self.altura_aberta(tela) - FECHADO).max(1.0);
            // (na tela de toque, a posição some no quadro em que o dedo solta)
            let (embaixo, y) = ctx.input(|i| (i.pointer.any_down(), i.pointer.latest_pos().map(|p| p.y)));
            let l = &mut self.linhas;
            if let Some(y) = y {
                l.abertura = (a0 + (y0 - y) / curso).clamp(0.0, 1.0);
            }
            if !embaixo {
                l.puxando = None;
                // um puxão curto já basta, para qualquer lado
                let abrir = if a0 < 0.5 { l.abertura > 0.15 } else { l.abertura > 0.85 };
                self.abrir_linhas(abrir);
            }
            ctx.request_repaint();
            return;
        }
        let alvo = if l.aberta { 1.0 } else { 0.0 };
        if l.abertura != alvo {
            let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
            let nova = l.abertura + (alvo - l.abertura) * (dt * 16.0).min(1.0);
            self.linhas.abertura = if (nova - alvo).abs() < 0.01 { alvo } else { nova };
            ctx.request_repaint();
        }
    }

    fn puxador(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 2.0;
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), PUXADOR), Sense::hover());
        self.linhas.lugares.puxador = r.center();
        debug_assert!(r.min.y >= ui.clip_rect().min.y - 0.5, "o puxador saiu do painel");
        // escolhendo o frame final ou mexendo no caminho, a timeline fica aberta
        let sentido = if self.inbetween_em_uso() { Sense::hover() } else { Sense::click_and_drag() };
        let resp = ui.interact(r.expand2(vec2(0.0, 4.0)), Id::unique("puxador_timeline"), sentido);
        // aba com um traço: dá para puxar
        let aba = Rect::from_center_size(r.center(), vec2(132.0, r.height()));
        ui.painter().rect_filled(aba, 9, PAINEL);
        ui.painter().rect_filled(Rect::from_center_size(r.center(), vec2(56.0, 4.0)), 2, if self.linhas.puxando.is_some() { DESTAQUE } else { TEXTO_FRACO });
        if resp.drag_started() {
            let y = ui.input(|i| i.pointer.press_origin()).map_or(r.center().y, |p| p.y);
            self.comecar_a_puxar(y);
        } else if resp.clicked() {
            self.audio_sel = usize::MAX;
            self.abrir_linhas(!self.linhas.aberta);
        }
    }

    /// O painel de baixo inteiro do Animador Avançado.
    pub(super) fn timeline_avancada(&mut self, ui: &mut Ui, agora: f64) -> Option<Acao> {
        let ctx = ui.ctx().clone();
        self.animar_abertura(&ctx, ctx.content_rect().height());
        self.puxador(ui);
        if self.linhas.abertura <= 0.0 {
            self.linhas.iniciada = false;
            self.timeline(ui, agora);
            return None;
        }
        self.controles(ui);
        self.linhas_abertas(ui, agora)
    }

    fn controles(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.set_height(CONTROLES);
            if self.caminho_aberto() {
                self.controles_caminho(ui);
                return;
            }
            ui.spacing_mut().item_spacing.x = 0.0;
            let lado = 36.0;
            let total = self.projeto.duracao();
            if icones::botao(ui, Icone::Inicio, lado, TEXTO, true).on_hover_text(t!("Frame anterior")).clicked() {
                match self.vizinho(-1) {
                    Some(t) => self.ir_para_instante(t),
                    None => self.ir_para(self.frame.checked_sub(1).unwrap_or(total - 1)),
                }
            }
            if icones::botao(ui, if self.tocando { Icone::Pausa } else { Icone::Play }, lado, TEXTO, true).clicked() {
                self.tocando = !self.tocando;
                self.acumulado = 0.0;
                self.recompor = true;
            }
            if icones::botao(ui, Icone::Fim, lado, TEXTO, true).on_hover_text(t!("Próximo frame")).clicked() {
                match self.vizinho(1) {
                    Some(t) => self.ir_para_instante(t),
                    None => self.ir_para((self.frame + 1) % total),
                }
            }
            ui.add_space(4.0);
            let fps = self.projeto.fps.max(1) as f64;
            let tempo = if self.agulha_livre() { super::audio::linha_do_tempo::tempo_em_milissegundos(self.instante() / fps) } else { tempo_texto(self.frame as f64 / fps) };
            ui.label(egui::RichText::new(tempo).monospace().size(12.0).color(TEXTO_FRACO));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                if self.mover.is_some() {
                    ui.label(egui::RichText::new(t!("Toque no nome: vai ou fica")).size(13.0).color(TEXTO_FRACO));
                    return;
                }
                // no fps do projeto a câmera só para no começo dos frames: não há o que ligar
                if self.agulha_livre() && !self.camera_no_projeto() {
                    let r = botao_compacto(ui, Icone::Ima, true, self.cam.ima).on_hover_text(t!("Ímã: gruda no começo dos frames"));
                    self.linhas.lugares.botoes.insert("ímã", r.rect.center());
                    if r.clicked() {
                        self.cam.ima = !self.cam.ima;
                        self.aviso_pendente = Some(if self.cam.ima { t!("Ímã ligado: gruda no começo dos frames") } else { t!("Ímã desligado: para em qualquer instante") }.into());
                    }
                    let no_tween = self.tween_escolhida();
                    if no_tween {
                        let r = botao_compacto(ui, Icone::Eixo, true, self.eixo.ligado).on_hover_text(t!("Trava de eixo: só para os lados, ou só para cima e para baixo"));
                        self.linhas.lugares.botoes.insert("eixo", r.rect.center());
                        if r.clicked() {
                            self.trocar_eixo();
                        }
                        let r = botao_compacto(ui, Icone::Dividir, self.pode_cortar_tween(), false).on_hover_text(t!("Dividir"));
                        self.linhas.lugares.botoes.insert("cortar", r.rect.center());
                        if r.clicked() {
                            self.cortar_tween_na_agulha();
                        }
                    }
                    let n = match &self.projeto.camadas[self.camada].tween {
                        Some(t) if !self.cam.escolhida => t.chaves.len(),
                        _ => self.projeto.camera.as_ref().map_or(0, |c| c.chaves.len()),
                    };
                    if no_tween {
                        // com os três botões, só cabe a bolinha com o número
                        ui.add_space(3.0);
                        ui.label(egui::RichText::new(n.to_string()).size(13.5).color(TEXTO_FRACO));
                        let (r, _) = ui.allocate_exact_size(vec2(9.0, 20.0), Sense::hover());
                        ui.painter().circle_filled(r.center(), 4.0, TEXTO_FRACO);
                        return;
                    }
                    ui.label(egui::RichText::new(if n == 1 { t!("1 keyframe").into() } else { tf!("{n} keyframes", n = n) }).size(13.5).color(TEXTO_FRACO));
                    return;
                }
                if self.agulha_livre() {
                    return;
                }
                self.botao_do_menu(ui);
                let celula = self.celula_atual();
                let camada = self.camada;
                let pode = celula.is_some_and(|i| self.projeto.camadas[camada].e_laco(i));
                let r = botao_compacto(ui, Icone::Desagrupar, pode, false).on_hover_text(t!("Desagrupar"));
                self.linhas.lugares.desagrupar = r.rect.center();
                if r.clicked() {
                    self.desagrupar_atual();
                }
                let no_audio = self.audio_escolhido();
                let pode = if no_audio { self.pode_dividir_audio() } else { self.projeto.pode_dividir(camada, self.frame) };
                let r = botao_compacto(ui, Icone::Dividir, pode, false).on_hover_text(t!("Dividir"));
                self.linhas.lugares.dividir = r.rect.center();
                if r.clicked() && no_audio {
                    self.dividir_audio_escolhido();
                } else if r.clicked() {
                    self.dividir_atual();
                }
                let r = botao_compacto(ui, Icone::Selecionar, true, self.linhas.selecionando).on_hover_text(t!("Selecionar"));
                self.linhas.lugares.selecionar = r.rect.center();
                if r.clicked() {
                    self.cancelar_inbetween();
                    self.linhas.selecionando = !self.linhas.selecionando;
                    self.linhas.desmarcar();
                    if self.linhas.selecionando {
                        self.aviso_pendente = Some(t!("Arraste na timeline para marcar os frames").into());
                    }
                }
                self.botao_inbetween(ui);
            });
        });
    }

    /// Menu do frame (ou loop) que está no triângulo. Sem nenhum, fica meio transparente.
    pub(super) fn botao_do_menu(&mut self, ui: &mut Ui) {
        let celula = self.celula_atual().filter(|_| self.mover.is_none() && !self.agulha_livre() && !self.inbetween_em_uso());
        let r = ui.scope(|ui| {
            if celula.is_none() {
                ui.set_opacity(0.45);
            }
            botao_compacto(ui, Icone::Menu, true, self.linhas.menu.is_some())
        });
        let r = r.inner.on_hover_text(t!("Copiar, colar, duplicar, limpar, apagar"));
        self.linhas.lugares.botoes.insert("menu do frame", r.rect.center());
        if !r.clicked() {
            return;
        }
        if self.linhas.menu.take().is_some() {
            return;
        }
        match celula {
            Some(i) => self.linhas.menu = Some(MenuBloco { camada: self.camada, celula: i, onde: r.rect.right_top() - vec2(0.0, 6.0), aberto_em: self.agora, botao: r.rect }),
            None => self.aviso_pendente = Some(t!("Toque num frame da timeline primeiro.").into()),
        }
    }

    /// `true` (com aviso) se a camada está travada.
    pub(super) fn camada_bloqueada(&mut self, camada: usize) -> bool {
        let c = &self.projeto.camadas[camada];
        if c.travada {
            self.aviso_pendente = Some(tf!("A camada {} está travada", c.nome));
        }
        c.travada
    }

    pub(super) fn dividir_atual(&mut self) {
        let (c, f, agora) = (self.camada, self.frame, self.agora);
        if self.projeto.camadas[c].background {
            self.cortar_fundo_na_agulha();
        } else if !self.projeto.pode_dividir(c, f) {
            self.aviso_pendente = Some(t!("Para dividir, deixe o triângulo no meio de um loop ou escolha um áudio.").into());
        } else if !self.camada_bloqueada(c) {
            self.estrutura(agora, |p| {
                p.dividir_laco(c, f);
            });
        }
    }

    pub(super) fn desagrupar_atual(&mut self) {
        let (c, agora) = (self.camada, self.agora);
        match self.celula_atual().filter(|&i| self.projeto.camadas[c].e_laco(i)) {
            None => self.aviso_pendente = Some(t!("Não há um loop neste frame.").into()),
            Some(i) if !self.camada_bloqueada(c) => self.estrutura(agora, |p| {
                p.desagrupar(c, i);
            }),
            _ => {}
        }
    }

    /// Ações do menu do frame no Avançado: valem para o frame ou loop inteiro, só nessa camada.
    pub(super) fn acao_bloco(&mut self, camada: usize, celula: usize, chave: &str) {
        let agora = self.agora;
        if celula >= self.projeto.camadas[camada].celulas.len() {
            return;
        }
        if chave == "copiar" {
            self.confirmar_selecao();
            self.copiados = Some(self.projeto.copiar_bloco(camada, celula));
            self.aviso_pendente = Some(t!("Copiado. Escolha outro frame e toque em Menu, Colar.").into());
            return;
        }
        if self.camada_bloqueada(camada) {
            return;
        }
        let copiados = self.copiados.clone();
        if let Some(c) = copiados.as_ref().filter(|_| chave == "colar") {
            for id in c.simbolos() {
                if self.projeto.simbolo(id).is_none() {
                    self.aviso_pendente = Some(t!("O symbol desse frame não existe mais.").into());
                    return;
                }
                if let Err(e) = self.pode_colocar(id) {
                    self.aviso_pendente = Some(e);
                    return;
                }
            }
        }
        let mut ir = None;
        self.camada = camada;
        self.estrutura(agora, |p| match chave {
            "duplicar" => ir = Some(p.duplicar_bloco(camada, celula)),
            "limpar" => p.limpar_bloco(camada, celula),
            "excluir" => p.excluir_blocos(camada, &[celula]),
            "colar" => ir = copiados.map(|c: FramesCopiados| p.colar_bloco(camada, celula, &c)),
            _ => {}
        });
        if let Some(i) = ir {
            self.ir_para(self.projeto.camadas[camada].inicio_da_celula(i));
        }
    }

    /// Conteúdo do menu do frame. Devolve a ação tocada.
    pub(super) fn itens_menu_bloco(&self, ui: &mut Ui, camada: usize, celula: usize) -> Option<&'static str> {
        let c = &self.projeto.camadas[camada];
        let r = c.bloco(celula);
        let n: u32 = c.celulas[r.clone()].iter().map(|x| x.exposicao as u32).sum();
        let titulo = if c.e_laco(celula) { tf!("Loop · {n} frames", n = n) } else { tf!("Frame {}", c.inicio_da_celula(r.start) + 1) };
        ui.label(egui::RichText::new(crate::idioma::tr(&titulo)).small().color(TEXTO_FRACO));
        let mut acao = None;
        for (rotulo, chave) in ACOES_BLOCO {
            if (chave != "colar" || self.copiados.is_some()) && ui.button(crate::idioma::tr(rotulo)).clicked() {
                acao = Some(chave);
            }
        }
        acao
    }

    // ------------------------------------------------------------ puxar a borda de um loop

    pub(super) fn comecar_arrasto_laco(&mut self, celula: usize, esquerda: bool, x: f32, px_frame: f32) {
        let camada = self.camada;
        self.confirmar_selecao();
        if self.camada_bloqueada(camada) || celula >= self.projeto.camadas[camada].celulas.len() {
            return;
        }
        let antes = self.projeto.instantaneo();
        let id = self.projeto.como_laco(camada, celula);
        let dur0 = self.projeto.camadas[camada].bloco(celula).len() as u32;
        let base = self.projeto.instantaneo();
        self.linhas.menu = None;
        self.arrasto_laco = Some(ArrastoLaco { camada, id, antes, base, dur0, dur: dur0, esquerda, x0: x, andou: 0.0, px_frame });
    }

    /// Continua (ou termina) o arrasto da borda. Devolve quanto a fita deve andar sozinha.
    pub(super) fn seguir_arrasto_laco(&mut self, ctx: &egui::Context, area: Rect, agora: f64) -> f32 {
        let Some(mut a) = self.arrasto_laco.take() else { return 0.0 };
        let (embaixo, pos, dt) = ctx.input(|i| (i.pointer.any_down(), i.pointer.latest_pos(), i.stable_dt.clamp(0.001, 0.05)));
        let mut anda = 0.0;
        if let Some(p) = pos {
            if embaixo && p.x > area.max.x - BEIRA {
                anda = 420.0 * dt;
            } else if embaixo && p.x < area.min.x + BEIRA {
                anda = -420.0 * dt;
            }
            a.andou += anda;
            let d = ((p.x - a.x0 + a.andou) / a.px_frame).round() as i64;
            let alvo = (a.dur0 as i64 + if a.esquerda { -d } else { d }).clamp(1, 999) as u32;
            if alvo != a.dur {
                a.dur = alvo;
                self.projeto.restaurar(&a.base);
                if a.esquerda {
                    self.projeto.esticar_inicio_laco(a.camada, a.id, alvo);
                } else {
                    self.projeto.esticar_laco(a.camada, a.id, alvo);
                }
                self.recompor = true;
            }
        }
        if embaixo {
            ctx.request_repaint();
            self.arrasto_laco = Some(a);
            return anda;
        }
        // soltou: o arrasto inteiro é um passo só no desfazer
        self.projeto.arrumar_camada(a.camada);
        if a.dur == a.dur0 || self.projeto.camadas == a.base.camadas {
            self.projeto.restaurar(&a.antes);
            self.recompor = true;
            return 0.0;
        }
        let fim = self.projeto.camadas[a.camada].celulas.iter().rposition(|c| c.laco.is_some_and(|l| l.id == a.id));
        self.historico.registrar(Mudanca::Estrutura { antes: a.antes.camadas, depois: self.projeto.camadas.clone() });
        self.mudou_estrutura(agora);
        // a borda puxada volta para perto do triângulo, para dar para puxar mais
        if let (false, true, Some(i)) = (a.esquerda, a.andou != 0.0, fim) {
            self.ir_para(self.projeto.camadas[a.camada].inicio_da_celula(i));
        } else {
            self.ir_para(self.frame);
        }
        0.0
    }

    /// Alça roxa numa borda do bloco atual.
    pub(super) fn alca_laco(&mut self, ui: &mut Ui, borda: Pos2, altura: f32, celula: usize, esquerda: bool, px_frame: f32) {
        let lado = if esquerda { 1.0 } else { -1.0 };
        let r = Rect::from_center_size(borda + vec2(lado * 4.0, 0.0), vec2(26.0, altura + 6.0));
        let resp = ui.interact(r, Id::unique(("alca_laco", esquerda)), Sense::drag());
        let barra = Rect::from_center_size(borda + vec2(lado * 5.0, 0.0), vec2(10.0, altura));
        let p = ui.painter();
        p.rect_filled(barra, 4, ROXO);
        for k in -1..=1 {
            p.circle_filled(barra.center() + vec2(0.0, k as f32 * 6.0), 1.6, Color32::WHITE);
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        if resp.drag_started() {
            let x = ui.input(|i| i.pointer.press_origin()).map_or(borda.x, |p| p.x);
            self.comecar_arrasto_laco(celula, esquerda, x, px_frame);
        }
    }

    /// Dá para puxar a borda esquerda? (o bloco é um loop, ou há vazio antes dele)
    fn borda_esquerda(&self, camada: usize, celula: usize) -> bool {
        let c = &self.projeto.camadas[camada];
        let ini = c.bloco(celula).start;
        c.e_laco(celula) || (ini > 0 && !c.celulas[ini - 1].tem_conteudo() && c.celulas[ini - 1].laco.is_none())
    }

    // ------------------------------------------------------------ linhas

    fn linhas_abertas(&mut self, ui: &mut Ui, agora: f64) -> Option<Acao> {
        let ctx = ui.ctx().clone();
        let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.1);
        let acao = None;
        let todo = ui.available_rect_before_wrap();
        ui.allocate_rect(todo, Sense::hover());
        let n = self.projeto.camadas.len();
        let n_pistas = self.pistas_da_timeline();
        let marcados = self.linhas.tem_marcados();
        let pe = if marcados {
            BARRA_MARCADOS
        } else if self.audio_escolhido() {
            RODAPE_AUDIO
        } else {
            0.0
        };
        let regua = Rect::from_min_max(pos2(todo.min.x + CABECA, todo.min.y), pos2(todo.max.x, todo.min.y + REGUA));
        let area = Rect::from_min_max(pos2(regua.min.x, regua.max.y), pos2(todo.max.x, (todo.max.y - pe).max(regua.max.y + 1.0)));
        let meio = area.center().x;

        // --- puxando a borda de um loop: a fita pode andar sozinha
        let anda = self.seguir_arrasto_laco(&ctx, area, agora);
        let total = self.projeto.duracao();
        let fim = total as f32 * FRAME;
        let bloco = self.bloco_na_mao.is_some();
        let levando = self.seguir_bloco(&ctx, area);
        // com um bloco na mão dá para passar um pouco do fim
        let ate = if bloco { fim + 3.0 * FRAME } else { fim };
        // com um tweening ou um keyframe na mão, a fita anda sozinha perto das beiras
        let moveu = ctx.input(|i| i.pointer.press_origin().zip(i.pointer.latest_pos()).is_some_and(|(a, b)| a.distance(b) > PARADO));
        let na_beira = if moveu && (self.com_tween_na_mao() || self.com_chave_na_mao()) { anda_na_beira(ctx.input(|i| i.pointer.latest_pos()), area, dt) } else { 0.0 };
        if na_beira != 0.0 {
            self.linhas.rolou = true;
            ctx.request_repaint();
        }
        let ate = if self.com_tween_na_mao() { fim + 3.0 * FRAME } else { ate };
        self.linhas.desliza.desloc = (self.linhas.desliza.desloc + anda + na_beira + levando.map_or(0.0, |v| v.x)).clamp(0.0, ate);

        let alvo_atual = self.lugar_na_fita();
        if !self.linhas.iniciada {
            self.linhas.desliza = Deslize::default();
            self.linhas.desliza.desloc = alvo_atual;
            self.linhas.iniciada = true;
        }
        let alt_cam = self.altura_da_camera();
        let altura_total = alt_cam + n as f32 * ALT_LINHA + n_pistas as f32 * ALT_AUDIO;
        let max_y = (altura_total - area.height()).max(0.0);
        self.linhas.rolagem_y = (self.linhas.rolagem_y + levando.map_or(0.0, |v| v.y)).clamp(0.0, max_y);

        // --- gestos: a régua sempre folheia; nas linhas depende da direção e do modo
        let r_regua = ui.interact(regua, Id::unique("linhas_regua"), Sense::click_and_drag());
        let r_area = ui.interact(area, Id::unique("linhas_area"), Sense::click_and_drag());
        let (origem, dedo) = ctx.input(|i| (i.pointer.press_origin(), i.pointer.latest_pos()));
        let y0 = area.min.y - self.linhas.rolagem_y + alt_cam;
        let desloc = self.linhas.desliza.desloc;
        let na_camera = |y: f32| y >= y0 - alt_cam && y < y0 && y >= area.min.y;
        let camada_em = |y: f32| {
            let k = ((y - y0) / ALT_LINHA).floor();
            (k >= 0.0 && (k as usize) < n).then(|| n - 1 - k as usize)
        };
        let frame_em = |x: f32| ((x - meio + desloc) / FRAME).floor();
        let no_tween = |ed: &Self, o: Pos2| {
            let livre = !na_camera(o.y) && !ed.linhas.selecionando && !ed.inbetween_em_uso() && ed.mover.is_none() && area.contains(o);
            let c = camada_em(o.y).filter(|_| livre)?;
            Some((c, ed.pega_no_ponto(c, o.x, &|f| meio + f * FRAME - desloc)?))
        };
        if r_regua.drag_started() {
            self.linhas.desliza.comecar(agora, origem.map_or(meio, |p| p.x));
        }
        // parado, o toque ainda pode ser para pegar o frame
        let apertada = r_area.is_pointer_button_down_on() || r_area.dragged();
        let andou = origem.zip(dedo).map_or(Vec2::ZERO, |(o, p)| p - o);
        if !apertada && !r_area.drag_stopped() {
            self.linhas.decidido = false;
        }
        if (r_area.dragged() || r_area.drag_stopped()) && !self.linhas.decidido && !bloco && andou.length() >= PARADO && self.arrasto_laco.is_none() {
            self.linhas.decidido = true;
            let o = origem.unwrap_or(area.center());
            let d = andou;
            // as abas das pontas são só para puxar: não precisa segurar. O resto se move depois de
            // segurar parado; antes disso, o dedo só rola a timeline
            let tem_chave = na_camera(o.y) && self.chave_no_ponto(o.x, &|f| meio + f * FRAME - desloc).is_some() || matches!(no_tween(self, o), Some((_, Pega::Chave(_))));
            if tem_chave && d.x.abs() >= d.y.abs() && !std::mem::replace(&mut self.linhas.ensinou, true) {
                self.aviso_pendente = Some(t!("Para mover um keyframe, segure ele um instante e arraste").into());
            }
            let aba = no_tween(self, o).filter(|(_, q)| d.x.abs() >= d.y.abs() && matches!(q, Pega::Comeco(_) | Pega::Fim(_)));
            if let Some((c, q)) = aba {
                self.pegar_no_tween(c, q);
            } else if self.linhas.selecionando {
                if let Some(c) = camada_em(o.y) {
                    self.linhas.marcando = Some((c, frame_em(o.x).max(0.0) as u32, self.linhas.marcados.clone(), self.linhas.marcados_tween.clone()));
                }
            } else if max_y > 0.0 && d.y.abs() > d.x.abs() {
                self.linhas.arrasto_y = Some(o.y);
            } else {
                self.linhas.desliza.comecar(agora, o.x);
            }
        }
        if self.com_chave_na_mao() {
            self.seguir_chave(dedo.map(|p| ((p.x - meio + desloc) / FRAME) as f64), apertada);
        }
        if self.com_tween_na_mao() {
            self.seguir_no_tween(dedo.map(|p| ((p.x - meio + desloc) / FRAME) as f64), apertada);
            if !apertada && std::mem::take(&mut self.linhas.rolou) {
                // a fita andou junto: a agulha fica onde ela parou
                self.ir_para_instante(self.com_ima((desloc / FRAME) as f64));
            }
        }
        if let (Some(y), Some(p)) = (self.linhas.arrasto_y, dedo) {
            self.linhas.rolagem_y = (self.linhas.rolagem_y + y - p.y).clamp(0.0, max_y);
            self.linhas.arrasto_y = Some(p.y);
        }
        if !r_area.dragged() {
            self.linhas.arrasto_y = None;
        }
        if let (Some((c0, f0, base, base_tween)), Some(p)) = (self.linhas.marcando.clone(), dedo) {
            // marca o retângulo entre onde o dedo começou e onde está
            let c1 = camada_em(p.y).unwrap_or(if p.y < area.center().y { n - 1 } else { 0 });
            let f1 = frame_em(p.x).max(0.0) as u32;
            (self.linhas.marcados, self.linhas.marcados_tween) = (base, base_tween);
            for c in c0.min(c1)..=c0.max(c1).min(n - 1) {
                self.marcar(c, f0.min(f1), f0.max(f1));
            }
        }
        if !r_area.dragged() {
            self.linhas.marcando = None;
        }
        if self.linhas.desliza.arrastando {
            self.linhas.desliza.mover(agora, dedo.map(|p| p.x), 0.0, fim);
            self.folhear_na_fita();
            if !r_regua.dragged() && !r_area.dragged() {
                self.linhas.desliza.soltar(dt);
                self.recompor = true; // o onion volta
                if self.linhas.desliza.vel == 0.0 {
                    self.folheando = None;
                }
            }
        }
        let rolar = ctx.input(|i| i.smooth_scroll_delta);
        if r_area.hovered() || r_regua.hovered() {
            self.linhas.rolagem_y = (self.linhas.rolagem_y - rolar.y).clamp(0.0, max_y);
        }

        let mut anel = None;
        // segurar parado: o frame ou loop sai do lugar
        if apertada && !self.linhas.decidido && !self.linhas.segurou && !self.linhas.selecionando && self.mover.is_none() && !self.inbetween_em_uso() && self.arrasto_laco.is_none() {
            let inicio = ctx.input(|i| i.pointer.press_start_time()).unwrap_or(agora);
            let da_camera = origem.filter(|o| area.contains(*o) && na_camera(o.y)).and_then(|o| self.chave_no_ponto(o.x, &|f| meio + f * FRAME - desloc));
            let do_tween = origem.and_then(|o| no_tween(self, o));
            if da_camera.is_some() || do_tween.is_some() {
                // um keyframe ou um tweening: o anel fecha, e ele sai do lugar
                toque_sem_limite(&ctx, true);
                ctx.request_repaint();
                let k = ((agora - inicio) / SEGURAR_NO_TWEEN).min(1.0) as f32;
                let x = |f: f64| meio + f as f32 * FRAME - desloc;
                let ox = match (da_camera, do_tween) {
                    (Some(i), _) => x(self.projeto.camera.as_ref().unwrap().chaves[i].frame),
                    (_, Some((c, Pega::Chave(i)))) => x(self.projeto.camadas[c].tween.as_ref().unwrap().chaves[i].frame),
                    _ => origem.unwrap().x,
                };
                let y = origem.map_or(0.0, |o| if na_camera(o.y) { y0 - alt_cam / 2.0 } else { y0 + (((o.y - y0) / ALT_LINHA).floor() + 0.5) * ALT_LINHA });
                anel = Some((pos2(ox, y), k)).filter(|_| k > 0.25 && k < 1.0);
                if k >= 1.0 {
                    self.linhas.segurou = true;
                    self.linhas.decidido = true;
                    self.linhas.rolou = false;
                    self.linhas.desliza.parar();
                    match (da_camera, do_tween) {
                        (Some(i), _) => self.pegar_chave(i),
                        (_, Some((c, q))) => self.pegar_no_tween(c, q),
                        _ => {}
                    }
                    self.teclado.chamar_java("vibrar", "12", "");
                }
            } else if agora - inicio >= SEGURAR_E_PEGAR {
                self.linhas.segurou = true;
                if let Some((c, o)) = origem.and_then(|o| camada_em(o.y).map(|c| (c, o))) {
                    let (f, n_camadas) = (frame_em(o.x), n);
                    if f >= 0.0 && area.contains(o) {
                        self.linhas.desliza.parar();
                        self.pegar_bloco(c, f as u32, |ini, n| Rect::from_min_size(pos2(meio + ini as f32 * FRAME - desloc, y0 + (n_camadas - 1 - c) as f32 * ALT_LINHA + 5.0), vec2(n as f32 * FRAME, ALT_LINHA - 10.0)), dedo.unwrap_or(o));
                    }
                }
            } else {
                toque_sem_limite(&ctx, true);
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(SEGURAR_E_PEGAR - (agora - inicio) + 0.01));
            }
        }
        // onde o bloco vai cair
        let lugar = |c: usize, f: u32, q: u32| Rect::from_min_size(pos2(meio + f as f32 * FRAME - desloc, y0 + (n - 1 - c) as f32 * ALT_LINHA + 5.0), vec2(q as f32 * FRAME, ALT_LINHA - 10.0));
        if let Some(b) = &mut self.bloco_na_mao {
            let (o, d) = (b.canto(), b.dedo());
            let na_timeline = d.y > area.min.y && d.y < area.max.y && d.x > todo.min.x;
            let f = ((o.x - meio + desloc) / FRAME).round().max(0.0) as u32;
            b.alvo = camada_em(d.y).filter(|_| na_timeline).map(|c| (c, f));
            if levando.is_none() && bloco {
                self.soltar_bloco(|c, f, q| Some(lugar(c, f, q)));
            }
        }
        let mut novo_frame = None;
        if let Some(p) = r_regua.interact_pointer_pos().filter(|_| r_regua.clicked()) {
            let f = frame_em(p.x).clamp(0.0, (total - 1) as f32) as u32;
            self.ir_para(f);
            self.linhas.desliza.alvo = Some(self.lugar_na_fita());
            self.linhas.desliza.vel = 0.0;
        }
        if let Some(p) = r_area.interact_pointer_pos().filter(|_| r_area.clicked() && !self.linhas.segurou) {
            let f = frame_em(p.x);
            self.audio_sel = usize::MAX;
            let tween = camada_em(p.y).filter(|&c| self.projeto.camadas[c].tweening() && !self.inbetween_em_uso());
            if self.mover.is_some() {
                self.ir_para(f.clamp(0.0, (total - 1) as f32) as u32);
                self.linhas.desliza.alvo = Some(self.lugar_na_fita());
                self.linhas.desliza.vel = 0.0;
            } else if let (Some(c), true) = (tween.filter(|_| !na_camera(p.y)), f >= 0.0) {
                if self.linhas.selecionando {
                    self.marcar_no_tween(c, f as u32, f as u32, true);
                } else {
                    self.tocar_na_faixa(c, p, &|f| meio + f * FRAME - desloc, true);
                    self.linhas.desliza.alvo = Some(self.lugar_na_fita());
                    self.linhas.desliza.vel = 0.0;
                }
            } else if na_camera(p.y) && !self.inbetween_em_uso() {
                self.tocar_na_linha_da_camera(p, &|f| meio + f * FRAME - desloc);
                self.linhas.desliza.alvo = Some(self.lugar_na_fita());
                self.linhas.desliza.vel = 0.0;
            } else if let (Some(c), true) = (camada_em(p.y), f >= 0.0) {
                let f = f as u32;
                let dur = self.projeto.camadas[c].duracao();
                if self.inbetween_em_uso() {
                    self.escolher_final(c, f);
                } else if self.linhas.selecionando {
                    if f < dur && !self.camada_bloqueada(c) {
                        let i = self.projeto.camadas[c].celula_no_frame(f).unwrap_or(0);
                        if self.linhas.marcados.contains(&(c, i)) {
                            for k in self.projeto.camadas[c].bloco(i) {
                                self.linhas.marcados.remove(&(c, k));
                            }
                        } else {
                            self.marcar(c, f, f);
                        }
                    }
                } else if f == dur {
                    novo_frame = Some(c);
                } else {
                    self.escolher_camada(c);
                    let f = f.min(total - 1);
                    self.ir_para(f);
                    self.linhas.desliza.alvo = Some(self.lugar_na_fita());
                    self.linhas.desliza.vel = 0.0;
                }
            }
        }
        if !r_area.is_pointer_button_down_on() && !r_area.clicked() {
            self.linhas.segurou = false;
        }

        // --- movimento sozinho: peteleco com freio, ímã, seguir o play
        if !self.linhas.desliza.arrastando && self.arrasto_laco.is_none() && self.bloco_na_mao.is_none() && !self.com_tween_na_mao() && !self.com_chave_na_mao() {
            if self.linhas.desliza.vel != 0.0 {
                let parou = self.linhas.desliza.frear(dt, 0.0, fim);
                self.folhear_na_fita();
                if parou {
                    self.recompor = true;
                    self.folheando = None;
                    self.linhas.desliza.alvo = Some(self.lugar_na_fita());
                }
            } else if self.linhas.desliza.alvo.is_none() && (self.linhas.desliza.desloc - alvo_atual).abs() > 0.5 {
                if self.tocando || self.previa_do_caminho() {
                    self.linhas.desliza.desloc = alvo_atual;
                } else {
                    self.linhas.desliza.alvo = Some(alvo_atual);
                }
            }
            self.linhas.desliza.seguir_alvo(dt);
            // o retângulo da câmera termina de chegar junto com a fita
            let t = (self.linhas.desliza.desloc / FRAME) as f64 - 0.5;
            let chegando = self.linhas.desliza.vel == 0.0 && self.linhas.desliza.alvo.is_some() && !self.agulha_livre() && (t - self.frame as f64).abs() < 0.5;
            if self.linhas.desliza.vel == 0.0 {
                self.folheando = chegando.then_some(t.max(0.0));
            }
            if self.linhas.desliza.vel != 0.0 || self.linhas.desliza.alvo.is_some() {
                ctx.request_repaint();
            }
        }

        // --- desenho
        let desloc = self.linhas.desliza.desloc;
        let y0 = area.min.y - self.linhas.rolagem_y + alt_cam;
        let x_de = |f: f32| meio + f * FRAME - desloc;
        let f_ini = ((area.min.x - meio + desloc) / FRAME).floor().max(0.0) as u32;
        let f_fim = ((area.max.x - meio + desloc) / FRAME).ceil().max(0.0) as u32;
        let l = &mut self.linhas.lugares;
        (l.n, l.x0, l.y0, l.cabeca_x) = (n, x_de(0.0), y0, todo.min.x + CABECA / 2.0);
        // a coluna da agulha, pintada de cima a baixo (a parte das linhas mais apagada)
        let agulha = if self.agulha_livre() { None } else { Some(self.frame) };
        if let Some(f) = agulha {
            let col = Rect::from_min_max(pos2(x_de(f as f32) + 1.0, regua.min.y + 2.0), pos2(x_de(f as f32 + 1.0) - 1.0, area.max.y));
            let p = ui.painter_at(Rect::from_min_max(regua.min, area.max));
            p.rect_filled(col, CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 }, DESTAQUE);
            p.rect_filled(Rect::from_min_max(pos2(col.min.x, regua.max.y - 4.0), col.max), 0, PAINEL.gamma_multiply(0.72));
        }
        let pr = ui.painter_at(regua);
        for f in f_ini..f_fim.min(total) {
            let atual = agulha == Some(f);
            let r = Rect::from_min_max(pos2(x_de(f as f32) + 2.0, regua.min.y), pos2(x_de(f as f32 + 1.0) - 2.0, regua.max.y - 6.0));
            let fonte = if atual { FontId::new(12.5, egui::FontFamily::Proportional) } else { FontId::proportional(12.0) };
            pr.text(r.center(), Align2::CENTER_CENTER, format!("{}", f + 1), fonte, if atual { SOBRE_DESTAQUE } else { TEXTO_FRACO });
        }
        if self.tween_escolhida() && !self.dentro_de_simbolo() {
            // o fim do último frame é um lugar de verdade para parar
            let (x, no_fim) = (x_de(total as f32), self.instante() > total as f64 - 1e-3);
            let cor = if no_fim { DESTAQUE } else { TEXTO_FRACO };
            pr.line_segment([pos2(x, regua.min.y + 3.0), pos2(x, regua.max.y - 7.0)], Stroke::new(2.0, cor));
            pr.text(pos2(x + 6.0, regua.center().y - 3.0), Align2::LEFT_CENTER, t!("Fim"), FontId::proportional(12.0), cor);
        }
        let clip = ui.painter_at(area);
        if alt_cam > 0.0 {
            let linha = Rect::from_min_size(pos2(area.min.x, y0 - alt_cam), vec2(area.width(), alt_cam));
            self.desenhar_linha_da_camera(&clip, linha, &x_de);
        }
        for k in 0..n {
            let c = n - 1 - k;
            let linha = Rect::from_min_size(pos2(area.min.x, y0 + k as f32 * ALT_LINHA), vec2(area.width(), ALT_LINHA));
            if linha.max.y < area.min.y || linha.min.y > area.max.y {
                continue;
            }
            if self.projeto.camadas[c].background {
                self.linha_do_fundo(ui, &clip, linha, c, f_ini, f_fim, &x_de, meio, desloc);
            } else {
                self.desenhar_linha(&ctx, &clip, linha, c, f_ini, f_fim, &x_de);
            }
        }
        if let Some((c, f)) = self.bloco_na_mao.as_ref().and_then(|b| b.alvo) {
            let q = self.bloco_na_mao.as_ref().unwrap().frames();
            self.marcar_alvo(&clip, Rect::from_min_size(pos2(x_de(f as f32) + 1.0, y0 + (n - 1 - c) as f32 * ALT_LINHA + 4.0), vec2(q as f32 * FRAME - 2.0, ALT_LINHA - 8.0)));
        }
        if let Some(f) = self.cola_do_ima() {
            let x = x_de(f as f32);
            clip.line_segment([pos2(x, area.min.y), pos2(x, area.max.y)], Stroke::new(3.0, DESTAQUE));
        }
        if let Some((o, k)) = anel {
            let pts = (0..=24).map(|i| i as f32 / 24.0 * k * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2).map(|a| o + 17.0 * vec2(a.cos(), a.sin())).collect();
            clip.add(Shape::line(pts, Stroke::new(4.0, Color32::WHITE)));
        }
        // instante livre (câmera, Tweening): a linha fina e o triângulo marcam o instante exato
        if agulha.is_none() {
            clip.line_segment([pos2(meio, area.min.y), pos2(meio, area.max.y)], Stroke::new(1.5, DESTAQUE.gamma_multiply(0.8)));
            let ty = regua.max.y - 8.0;
            ui.painter().add(Shape::convex_polygon(vec![pos2(meio - 6.0, ty), pos2(meio + 6.0, ty), pos2(meio, ty + 8.0)], DESTAQUE, Stroke::NONE));
        }

        // alças do bloco que está no triângulo, na camada escolhida
        if !self.linhas.selecionando && self.bloco_na_mao.is_none() && !self.tocando && self.mover.is_none() && !self.agulha_livre() && !self.inbetween_em_uso() && !self.projeto.camadas[self.camada].travada {
            let celula = match &self.arrasto_laco {
                Some(a) => self.projeto.camadas[a.camada].celulas.iter().position(|x| x.laco.is_some_and(|l| l.id == a.id)),
                None => self.celula_atual(),
            };
            let ly = y0 + (n - 1 - self.camada) as f32 * ALT_LINHA + ALT_LINHA / 2.0;
            if let Some(i) = celula.filter(|_| ly > area.min.y + 8.0 && ly < area.max.y - 8.0) {
                let cam = &self.projeto.camadas[self.camada];
                let b = cam.bloco(i);
                let (a, z) = (cam.inicio_da_celula(b.start), cam.inicio_da_celula(b.end));
                let (xa, xz) = (x_de(a as f32) + 1.0, x_de(z as f32) - 1.0);
                let puxando = |e: bool| self.arrasto_laco.as_ref().is_some_and(|a| a.e_da_borda(self.camada, e));
                let (pd, pe) = (puxando(false), puxando(true));
                if pd || (!pe && xz > area.min.x && xz < area.max.x + 10.0) {
                    self.linhas.lugares.borda_direita = pos2(xz - 4.0, ly);
                    self.alca_laco(ui, pos2(xz, ly), ALT_LINHA - 8.0, i, false, FRAME);
                }
                if pe || (!pd && xa > area.min.x - 10.0 && xa < area.max.x && self.borda_esquerda(self.camada, i)) {
                    self.alca_laco(ui, pos2(xa, ly), ALT_LINHA - 8.0, i, true, FRAME);
                }
            }
        }

        // áudio: sempre embaixo das camadas
        let y_audio = y0 + n as f32 * ALT_LINHA;
        let zoom = FRAME * self.projeto.fps.max(1) as f32;
        let x_zero = x_de(0.0);
        if self.pistas_na_timeline(ui, area, y_audio, ALT_AUDIO, n_pistas, zoom, x_zero, agora) {
            self.abrir_escolha_audio(self.audio.pista_pedida);
        }

        // cabeças das linhas (por cima, paradas)
        let cab = Rect::from_min_max(todo.min, pos2(area.min.x, area.max.y));
        ui.painter().rect_filled(cab, 0, PAINEL);
        self.cabecas(ui, regua, area, y0, y_audio, n_pistas, agora);

        // pé: ações dos marcados ou o áudio escolhido
        let r_pe = Rect::from_min_max(pos2(todo.min.x, area.max.y), todo.max);
        if marcados {
            self.barra_marcados(ui, r_pe, agora);
        } else if self.audio_escolhido() && pe > 0.0 {
            self.rodape_audio(ui, r_pe, self.projeto.fps.max(1) as f64, agora);
        }
        if let Some(c) = novo_frame.filter(|&c| !self.camada_bloqueada(c)) {
            let f = self.projeto.camadas[c].duracao();
            self.camada = c;
            self.estrutura(agora, |p| p.camadas[c].celulas.push(clipbook_nucleo::Celula::vazia(1)));
            self.ir_para(f);
        }
        self.menu_das_linhas(&ctx, agora);
        self.desenhar_bloco_na_mao(&ctx);
        if self.caminho_aberto() {
            // nada na timeline muda até Pronto ou Cancelar
            ui.interact(todo, Id::unique("linhas_paradas"), Sense::click_and_drag());
        }
        acao
    }

    /// Posição da fita para o instante atual ficar embaixo do triângulo. Uma camada mostra o meio
    /// do frame; a câmera, o instante exato.
    fn lugar_na_fita(&self) -> f32 {
        if self.agulha_livre() { self.instante() as f32 * FRAME } else { (self.frame as f32 + 0.5) * FRAME }
    }

    /// A fita andou: mostra o que está embaixo do triângulo.
    fn folhear_na_fita(&mut self) {
        let total = self.projeto.duracao();
        let t = (self.linhas.desliza.desloc / FRAME).max(0.0) as f64;
        if self.agulha_livre() {
            let t = self.com_ima(t).min(self.ultimo_instante());
            self.folhear_para(t as u32, true);
            self.fracao = t.fract();
        } else {
            self.folhear_para(frame_de(self.linhas.desliza.desloc, total), true);
            self.folheando = Some((t - 0.5).clamp(0.0, total as f64 - 1.0));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn desenhar_linha(&mut self, ctx: &egui::Context, p: &Painter, linha: Rect, c: usize, f_ini: u32, f_fim: u32, x_de: &impl Fn(f32) -> f32) {
        let ativa = c == self.camada && !self.cam.escolhida && self.mover.is_none();
        if ativa {
            p.rect_filled(linha.shrink2(vec2(0.0, 1.0)), 0, Color32::from_white_alpha(5));
        }
        if self.projeto.camadas[c].tweening() {
            self.desenhar_faixa(p, linha, c, x_de, true);
            if ativa {
                self.marcar_abas(linha.center().y, x_de);
            }
            let r = |a: u32, b: u32| Rect::from_min_max(pos2(x_de(a as f32) + 2.0, linha.min.y + 5.0), pos2(x_de(b as f32) - 2.0, linha.max.y - 5.0));
            for &(_, f) in self.linhas.marcados_tween.iter().filter(|m| m.0 == c) {
                p.rect_filled(r(f, f + 1), 6, DESTAQUE.gamma_multiply(0.4));
                p.rect_stroke(r(f, f + 1), 6, Stroke::new(2.5, DESTAQUE), StrokeKind::Inside);
            }
            return self.pintar_quem_vai(p, linha, c, x_de);
        }
        let cam = self.projeto.camadas[c].clone();
        let dur = cam.duracao();
        let tinta = if cam.visivel { Color32::WHITE } else { Color32::from_white_alpha(80) };
        let quadro = |f: u32| Rect::from_min_max(pos2(x_de(f as f32) + 2.0, linha.min.y + 5.0), pos2(x_de(f as f32 + 1.0) - 2.0, linha.max.y - 5.0));
        // fundo roxo dos loops, um por bloco
        let mut f = 0u32;
        let mut i = 0;
        while i < cam.celulas.len() && f < f_fim {
            let b = cam.bloco(i);
            let fim = f + cam.celulas[b.clone()].iter().map(|x| x.exposicao as u32).sum::<u32>();
            if fim > f_ini && cam.e_laco(i) {
                let r = Rect::from_min_max(pos2(x_de(f as f32), linha.min.y + 2.0), pos2(x_de(fim as f32), linha.max.y - 2.0));
                let escolhido = ativa && (f..fim).contains(&self.frame);
                p.rect_filled(r, 9, ROXO.gamma_multiply(if escolhido { 0.95 } else { 0.55 }));
            }
            f = fim;
            i = b.end;
        }
        for f in f_ini..f_fim.min(dur) {
            let Some(i) = cam.celula_no_frame(f) else { break };
            let r = quadro(f);
            if self.bloco_na_mao.as_ref().is_some_and(|b| b.tem(c, f)) {
                // saiu do lugar: aqui vai ficar vazio
                p.rect_filled(r, 6, PAPEL.gamma_multiply(0.22));
                continue;
            }
            let cheia = cam.celulas[i].tem_conteudo();
            let papel = Color32::from_rgb(0xE9, 0xE8, 0xE3);
            p.rect_filled(r, 7, if !cheia { Color32::from_white_alpha(12) } else if cam.visivel { papel } else { papel.gamma_multiply(0.5) });
            if cheia {
                let (w, h) = (self.projeto.largura as f32, self.projeto.altura as f32);
                let esc = (r.width() / w).min(r.height() / h);
                self.pintar_frame(ctx, p, c, f, Rect::from_center_size(r.center(), vec2(w * esc, h * esc)), tinta);
            }
            if cam.celulas[i].movimento.is_some() {
                Self::marca_inbetween(p, r);
            }
            if !cam.celulas[i].simbolos.is_empty() {
                Self::selo_de_simbolo(p, r.left_bottom() + vec2(15.0, -19.0));
            }
            if self.linhas.marcados.contains(&(c, i)) {
                p.rect_filled(r, 6, DESTAQUE.gamma_multiply(0.4));
                p.rect_stroke(r, 6, Stroke::new(2.5, DESTAQUE), StrokeKind::Inside);
            } else if ativa && f == self.frame {
                p.rect_stroke(r.expand(1.0), 8, Stroke::new(2.5, DESTAQUE), StrokeKind::Outside);
            }
            self.marcar_pontas(p, c, f, r);
        }
        // nome do loop na ponta
        let mut f = 0u32;
        let mut i = 0;
        while i < cam.celulas.len() && f < f_fim {
            let b = cam.bloco(i);
            let fim = f + cam.celulas[b.clone()].iter().map(|x| x.exposicao as u32).sum::<u32>();
            if fim > f_ini && cam.e_laco(i) {
                let x = x_de(f as f32) + 12.0;
                let g = p.layout_no_wrap("Loop".into(), FontId::proportional(10.5), Color32::WHITE);
                let r = Rect::from_min_size(pos2(x, linha.min.y + 3.0), g.size() + vec2(8.0, 2.0));
                p.rect_filled(r, 4, ROXO);
                p.galley(r.min + vec2(4.0, 1.0), g, Color32::WHITE);
            }
            f = fim;
            i = b.end;
        }
        self.pintar_quem_vai(p, linha, c, x_de);
        self.presos_da_linha(p, linha, c, x_de);
        // "+" depois do último frame
        let r = quadro(dur).shrink(2.0);
        if r.min.x < linha.max.x && self.mover.is_none() {
            let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
            for w in pts.windows(2) {
                p.extend(Shape::dashed_line(&[w[0], w[1]], Stroke::new(1.0, DESATIVADO), 4.0, 4.0));
            }
            icones::desenhar(p, icones::area(r.center(), 18.0), Icone::Mais, TEXTO_FRACO);
        }
    }

    /// "Fundo" ou "3 pedaços", embaixo do nome do Background.
    fn resumo_do_fundo(&self) -> String {
        let n = self.projeto.background().map_or(1, |b| self.projeto.camadas[b].celulas.len());
        if n > 1 { tf!("{n} pedaços", n = n) } else { t!("Fundo").into() }
    }

    /// A linha do Background: cada pedaço do começo ao fim dele, com a cor (ou o quadriculado) e o
    /// desenho; entre dois pedaços, a divisa que dá para puxar.
    #[allow(clippy::too_many_arguments)]
    fn linha_do_fundo(&mut self, ui: &mut Ui, p: &Painter, linha: Rect, c: usize, f_ini: u32, f_fim: u32, x_de: &impl Fn(f32) -> f32, meio: f32, desloc: f32) {
        let ativa = c == self.camada && !self.cam.escolhida && self.mover.is_none();
        let total = self.projeto.duracao();
        let cam = self.projeto.camadas[c].clone();
        let n = cam.celulas.len();
        let atual = cam.celula_no_frame(self.frame);
        for i in 0..n {
            let a = cam.inicio_da_celula(i);
            let z = if i + 1 == n { total.max(a + 1) } else { a + cam.celulas[i].exposicao as u32 };
            if z <= f_ini || a >= f_fim {
                continue;
            }
            let r = Rect::from_min_max(pos2(x_de(a as f32) + 2.0, linha.min.y + 5.0), pos2(x_de(z as f32) - 2.0, linha.max.y - 5.0));
            let pedaco = cam.celulas[i].fundo.unwrap_or_default();
            if pedaco.visivel {
                p.rect_filled(r, 7, rgba_para_cor(pedaco.cor));
            } else {
                // quadriculado: sem fundo
                let pc = p.with_clip_rect(p.clip_rect().intersect(r));
                p.rect_filled(r, 7, Color32::from_gray(0x6D));
                let lado = 7.0;
                let (mut y, mut lin) = (r.min.y, 0);
                while y < r.max.y {
                    let mut x = r.min.x + if lin % 2 == 0 { 0.0 } else { lado };
                    while x < r.max.x {
                        pc.rect_filled(Rect::from_min_size(pos2(x, y), vec2(lado, lado)), 0, Color32::from_gray(0x8D));
                        x += lado * 2.0;
                    }
                    y += lado;
                    lin += 1;
                }
            }
            // o desenho do pedaço, repetido como miniaturas ao longo dele
            if cam.celulas[i].desenho.is_some() && pedaco.visivel {
                let (w, h) = (self.projeto.largura as f32, self.projeto.altura as f32);
                let alto = r.height();
                let largo = alto * w / h;
                let pc = p.with_clip_rect(p.clip_rect().intersect(r));
                let mut x = r.min.x;
                while x < r.max.x && x < pc.clip_rect().max.x {
                    if x + largo > pc.clip_rect().min.x {
                        self.pintar_frame(ui.ctx(), &pc, c, a, Rect::from_min_size(pos2(x, r.min.y), vec2(largo, alto)), Color32::WHITE);
                    }
                    x += largo.max(FRAME * 2.0);
                }
            }
            p.rect_stroke(r, 7, Stroke::new(1.0, Color32::from_white_alpha(50)), StrokeKind::Inside);
            if ativa && atual == Some(i) {
                p.rect_stroke(r.expand(1.0), 8, Stroke::new(2.5, DESTAQUE), StrokeKind::Outside);
            }
        }
        // divisas: puxar muda a hora da troca
        for i in 0..n.saturating_sub(1) {
            let f = cam.inicio_da_celula(i + 1);
            let x = x_de(f as f32);
            if x < linha.min.x - 20.0 || x > linha.max.x + 20.0 || linha.max.y < p.clip_rect().min.y {
                continue;
            }
            let alca = Rect::from_center_size(pos2(x, linha.center().y), vec2(40.0, ALT_LINHA));
            let resp = ui.interact(alca.intersect(p.clip_rect()), Id::unique(("divisa_fundo", i)), Sense::drag());
            if resp.dragged() {
                if let Some(px) = resp.interact_pointer_pos() {
                    let novo = ((px.x - meio + desloc) / FRAME).round().max(1.0) as u32;
                    if novo != f {
                        if self.camadas_antes.is_none() {
                            self.camadas_antes = Some(self.projeto.camadas.clone());
                        }
                        if self.projeto.mover_divisa_do_fundo(i, novo) {
                            self.mudou_estrutura(self.agora);
                        }
                    }
                }
            }
            if resp.drag_stopped() {
                self.fechar_passo_das_camadas();
            }
            let barra = Rect::from_center_size(pos2(x, linha.center().y), vec2(8.0, 24.0));
            p.rect_filled(barra.expand(2.0), 6, Color32::from_gray(0x11));
            p.rect_filled(barra, 4, Color32::WHITE);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn cabecas(&mut self, ui: &mut Ui, regua: Rect, area: Rect, y0: f32, y_audio: f32, n_pistas: usize, agora: f64) {
        let n = self.projeto.camadas.len();
        let x0 = area.min.x - CABECA;
        // canto: nova camada e painel de camadas
        let canto = Rect::from_min_max(pos2(x0, regua.min.y), pos2(area.min.x - 4.0, regua.max.y - 4.0));
        let (mais, painel) = canto.split_left_right_at_fraction(0.5);
        for (r, icone, id) in [(mais.shrink2(vec2(1.0, 0.0)), Icone::Mais, "linhas_nova"), (painel.shrink2(vec2(1.0, 0.0)), Icone::Camadas, "linhas_painel")] {
            let resp = ui.interact(r, Id::unique(id), Sense::click());
            ui.painter().rect_filled(r, 7, PAINEL_CLARO);
            icones::desenhar(ui.painter(), icones::area(r.center(), 18.0), icone, TEXTO);
            self.linhas.lugares.botoes.insert(if icone == Icone::Mais { "nova camada" } else { "painel das camadas" }, r.center());
            if resp.clicked() && icone == Icone::Camadas && self.mover.is_none() {
                self.painel_camadas = true;
            } else if resp.clicked() && !self.inbetween_em_uso() && self.mover.is_none() {
                self.perguntar_camada_ou_camera(pos2(x0, r.min.y - 4.0));
            }
            if icone == Icone::Mais {
                self.linhas.lugares.botoes.insert("mais da timeline", r.center());
            }
        }
        let p = ui.painter_at(Rect::from_min_max(pos2(x0, area.min.y), pos2(area.min.x, area.max.y)));
        let alt_cam = self.altura_da_camera();
        if alt_cam > 0.0 {
            let r = Rect::from_min_size(pos2(x0, y0 - alt_cam), vec2(CABECA - 4.0, alt_cam)).shrink2(vec2(0.0, 3.0));
            let visivel = r.intersect(p.clip_rect());
            if visivel.height() > 4.0 {
                self.cabeca_da_camera(ui, &p, r, visivel);
            }
        }
        for k in 0..n {
            let c = n - 1 - k;
            let r = Rect::from_min_size(pos2(x0, y0 + k as f32 * ALT_LINHA), vec2(CABECA - 4.0, ALT_LINHA)).shrink2(vec2(0.0, 4.0));
            let visivel = r.intersect(p.clip_rect());
            if visivel.height() <= 4.0 {
                continue;
            }
            let cam = &self.projeto.camadas[c];
            let vai = self.vai_junto(c);
            let ativa = vai.unwrap_or(c == self.camada && !self.cam.escolhida);
            // recortada por uma máscara: um pouco para dentro, com uma barra laranja
            let cortada = clipbook_nucleo::mascara_de(&self.projeto.camadas, c).is_some();
            let r = if cortada {
                p.rect_filled(Rect::from_min_max(r.left_top() + vec2(3.0, 0.0), pos2(r.min.x + 7.0, r.max.y)), 2, DESTAQUE);
                Rect::from_min_max(r.min + vec2(11.0, 0.0), r.max)
            } else {
                r
            };
            let (cor, cor_ativa, borda) = if cam.tweening() {
                (PAINEL_CLARO, Color32::from_rgb(0x40, 0x34, 0x5C), LILAS)
            } else {
                (PAINEL_CLARO, TINTA, DESTAQUE)
            };
            p.rect_filled(r, 10, if ativa { cor_ativa } else { cor });
            let sub = if cam.background { Some(self.resumo_do_fundo()) } else { self.aviso_da_camada(c) };
            if ativa {
                p.rect_stroke(r, 10, Stroke::new(1.5, borda), StrokeKind::Inside);
            }
            let marca = cam.travada || !cam.visivel;
            let cor_nome = if !cam.visivel { TEXTO_FRACO } else if ativa { SOBRE_TINTA } else if cam.tweening() { Color32::from_rgb(0xD3, 0xBC, 0xFF) } else { TEXTO };
            let g = nome_cortado(&p, &cam.nome, r.width() - 10.0, cor_nome);
            let cy = if marca || sub.is_some() { r.center().y - 8.0 } else { r.center().y };
            p.galley(pos2(r.center().x - g.size().x / 2.0, cy - g.size().y / 2.0), g, TEXTO);
            if marca {
                let mut x = if sub.is_some() { r.min.x + 10.0 } else { r.center().x - if cam.travada && !cam.visivel { 9.0 } else { 0.0 } };
                for (mostra, icone, cor) in [(cam.travada, Icone::Cadeado, DESTAQUE), (!cam.visivel, Icone::OlhoFechado, TEXTO_FRACO)] {
                    if mostra {
                        icones::desenhar(&p, icones::area(pos2(x, r.center().y + 10.0), 14.0), icone, cor);
                        x += 18.0;
                    }
                }
            }
            if let Some(t) = sub {
                let x = if marca { r.center().x + 9.0 } else { r.center().x };
                let g = nome_cortado_em(&p, &t, r.width() - if marca { 24.0 } else { 4.0 }, 10.5, TEXTO_FRACO);
                p.galley(pos2(x - g.size().x / 2.0, r.center().y + 10.0 - g.size().y / 2.0), g, TEXTO_FRACO);
            }
            if c < 4 {
                self.linhas.lugares.botoes.insert(["nome 1", "nome 2", "nome 3", "nome 4"][c], visivel.center());
            }
            if ui.interact(visivel, Id::unique(("linha_cabeca", c)), Sense::click()).clicked() {
                if vai.is_some() {
                    self.trocar_quem_vai(c);
                } else if ativa && cam_fundo(&self.projeto, c) {
                    self.cartao_fundo = true; // tocar de novo no Background: o cartão dele
                } else if ativa && !self.inbetween_em_uso() {
                    self.ficha = true; // tocar de novo: o cartão dela
                } else {
                    self.escolher_camada(c);
                }
            }
        }
        for k in 0..n_pistas {
            let r = Rect::from_min_size(pos2(x0, y_audio + k as f32 * ALT_AUDIO), vec2(CABECA - 4.0, ALT_AUDIO)).shrink2(vec2(0.0, 4.0));
            let visivel = r.intersect(p.clip_rect());
            if visivel.height() > 4.0 {
                self.cabeca_pista(ui, &p, r, visivel, k, agora);
            }
        }
    }

    pub(super) fn nova_camada_nas_linhas(&mut self) {
        if self.normais() >= super::camadas::MAX_CAMADAS {
            self.aviso_pendente = Some(tf!("Limite de {} camadas normais", super::camadas::MAX_CAMADAS));
            return;
        }
        let mut nova = 0;
        self.estrutura(self.agora, |p| nova = p.nova_camada());
        self.escolher_camada(nova);
        self.linhas.rolagem_y = 0.0;
    }

    pub(super) fn rolar_ate_a_camada(&mut self, c: usize) {
        let k = self.projeto.camadas.len() - 1 - c;
        self.linhas.rolagem_y = (k as f32 - 1.0).max(0.0) * ALT_LINHA; // o limite entra ao desenhar
    }

    /// Os frames que vão com o Mover, por cima da linha.
    fn pintar_quem_vai(&self, p: &Painter, linha: Rect, c: usize, x_de: &impl Fn(f32) -> f32) {
        let Some((a, b)) = self.frames_do_mover() else { return };
        if self.vai_junto(c) == Some(true) {
            let r = Rect::from_min_max(pos2(x_de(a as f32), linha.min.y + 2.0), pos2(x_de(b as f32 + 1.0), linha.max.y - 2.0));
            p.rect_filled(r, 6, DESTAQUE.gamma_multiply(0.25));
            p.rect_stroke(r, 6, Stroke::new(2.0, DESTAQUE), StrokeKind::Inside);
        } else {
            p.rect_filled(linha, 0, FUNDO.gamma_multiply(0.55));
        }
    }

    /// "preso em X" nos frames em que um symbol da camada está preso.
    fn presos_da_linha(&self, p: &Painter, linha: Rect, c: usize, x_de: &impl Fn(f32) -> f32) {
        let cam = &self.projeto.camadas[c];
        if !cam.tem_presos() {
            return;
        }
        let (mut f, mut trecho): (u32, Option<(u32, u64)>) = (0, None);
        for x in cam.celulas.iter().map(Some).chain([None]) {
            let pai = x.and_then(|x| x.simbolos.iter().find_map(|s| s.pai));
            if trecho.map(|t| t.1) != pai {
                if let Some((ini, id)) = trecho {
                    super::tweening::faixa_presa(p, x_de(ini as f32), x_de(f as f32), linha.max.y - 3.0, self.projeto.nome_do_sujeito(id).unwrap_or("outro"));
                }
                trecho = pai.map(|id| (f, id));
            }
            f += x.map_or(0, |x| x.exposicao as u32);
        }
    }

    pub(super) fn menu_das_linhas(&mut self, ctx: &egui::Context, agora: f64) {
        let Some(MenuBloco { camada, celula, onde, aberto_em, botao }) = self.linhas.menu else { return };
        if camada >= self.projeto.camadas.len() || celula >= self.projeto.camadas[camada].celulas.len() {
            self.linhas.menu = None;
            return;
        }
        let mut escolhida = None;
        let r = egui::Area::new(Id::unique("menu_bloco"))
            .fixed_pos(onde)
            .pivot(Align2::RIGHT_BOTTOM)
            .constrain(true)
            .order(egui::Order::Foreground)
            .fade_in(false)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.spacing_mut().button_padding = vec2(12.0, 9.0);
                    ui.set_min_width(150.0);
                    escolhida = self.itens_menu_bloco(ui, camada, celula);
                });
            })
            .response;
        let fora = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !r.rect.contains(p) && !botao.contains(p)));
        if let Some(chave) = escolhida {
            self.linhas.menu = None;
            self.acao_bloco(camada, celula, chave);
        } else if fora && agora - aberto_em > 0.2 {
            self.linhas.menu = None;
        }
    }

    // ------------------------------------------------------------ selecionar

    /// Marca os frames `de..=ate` da camada (loops entram inteiros; camada travada não entra).
    fn marcar(&mut self, camada: usize, de: u32, ate: u32) {
        if self.projeto.camadas[camada].tweening() {
            return self.marcar_no_tween(camada, de, ate, false);
        }
        let c = &self.projeto.camadas[camada];
        if c.travada {
            return;
        }
        let ate = ate.min(c.duracao().saturating_sub(1));
        for f in de..=ate {
            if let Some(i) = c.celula_no_frame(f) {
                for k in c.bloco(i) {
                    self.linhas.marcados.insert((camada, k));
                }
            }
        }
    }

    /// Frames de uma camada Tweening. `troca` = um toque desmarca o que já estava.
    fn marcar_no_tween(&mut self, c: usize, de: u32, ate: u32, troca: bool) {
        if self.projeto.camadas[c].travada {
            return;
        }
        for f in de..=ate.min(self.projeto.duracao().saturating_sub(1)) {
            if !(troca && self.linhas.marcados_tween.remove(&(c, f))) {
                self.linhas.marcados_tween.insert((c, f));
            }
        }
    }

    /// As camadas marcadas, e do primeiro ao último frame marcado.
    fn marcados_para_mover(&self) -> Option<(BTreeSet<usize>, (u32, u32))> {
        let celulas = self.linhas.marcados.iter().map(|&(c, i)| {
            let cam = &self.projeto.camadas[c];
            let ini = cam.inicio_da_celula(i);
            (c, ini, ini + cam.celulas[i].exposicao as u32 - 1)
        });
        let v: Vec<(usize, u32, u32)> = celulas.chain(self.linhas.marcados_tween.iter().map(|&(c, f)| (c, f, f))).collect();
        let (a, b) = (v.iter().map(|x| x.1).min()?, v.iter().map(|x| x.2).max()?);
        Some((v.iter().map(|x| x.0).collect(), (a, b)))
    }

    /// Células marcadas, se puderem virar um loop: mesma camada e uma do lado da outra.
    fn marcados_para_loop(&self) -> Option<(usize, usize, usize)> {
        laco_possivel(&self.projeto.camadas, &self.linhas.marcados).filter(|_| self.linhas.marcados_tween.is_empty())
    }

    /// Células marcadas, se puderem virar um symbol: mesma camada, juntas e com algo desenhado.
    fn frames_para_symbol(&self) -> Option<(usize, usize, usize)> {
        if !self.linhas.marcados_tween.is_empty() {
            return None;
        }
        let (&(c, de), &(c2, ate)) = (self.linhas.marcados.first()?, self.linhas.marcados.last()?);
        let cel = &self.projeto.camadas[c].celulas;
        let total: u32 = cel[de..=ate.max(de).min(cel.len() - 1)].iter().map(|x| x.exposicao as u32).sum();
        (c == c2 && ate - de + 1 == self.linhas.marcados.len() && total <= clipbook_nucleo::EXPOSICAO_MAX as u32 && cel[de..=ate].iter().any(|x| x.tem_conteudo())).then_some((c, de, ate))
    }

    /// O que dá para fazer com os marcados: ícone com o nome embaixo, para caberem os quatro.
    fn barra_marcados(&mut self, ui: &mut Ui, r: Rect, agora: f64) {
        ui.painter().rect_filled(r, 12, PAINEL);
        let n = self.linhas.marcados.iter().map(|&(c, i)| self.projeto.camadas[c].celulas[i].exposicao as usize).sum::<usize>() + self.linhas.marcados_tween.len();
        let x = r.min.x + 30.0;
        ui.painter().text(pos2(x, r.center().y - 8.0), Align2::CENTER_CENTER, n, FontId::proportional(17.0), TEXTO);
        ui.painter().text(pos2(x, r.center().y + 11.0), Align2::CENTER_CENTER, if n == 1 { "frame" } else { "frames" }, FontId::proportional(11.5), TEXTO_FRACO);
        let (loop_, symbol) = (self.marcados_para_loop(), self.frames_para_symbol());
        let botoes = [("Mover", Icone::Mover, DESTAQUE, true), ("Loop", Icone::Loop, ROXO, loop_.is_some()), ("Symbol", Icone::Symbols, super::simbolos::AZUL, symbol.is_some()), ("Apagar", Icone::Lixo, PAINEL_CLARO, true)];
        let (x0, vao) = (r.min.x + 62.0, 5.0);
        let l = (r.max.x - 6.0 - x0 - vao * 3.0) / 4.0;
        let mut tocou = None;
        for (k, (nome, icone, cor, pode)) in botoes.into_iter().enumerate() {
            let b = Rect::from_min_size(pos2(x0 + (l + vao) * k as f32, r.min.y + 4.0), vec2(l, r.height() - 8.0));
            let resp = ui.interact(b, Id::unique(("barra dos marcados", nome)), Sense::click());
            let tinta = if nome == "Mover" { Color32::BLACK } else if nome == "Apagar" { VERMELHO } else { Color32::WHITE };
            let forca = if pode { 1.0 } else { 0.35 };
            ui.painter().rect_filled(b, 11, cor.gamma_multiply(forca));
            icones::desenhar(ui.painter(), icones::area(pos2(b.center().x, b.min.y + 15.0), 19.0), icone, tinta.gamma_multiply(forca));
            ui.painter().text(pos2(b.center().x, b.max.y - 9.0), Align2::CENTER_CENTER, crate::idioma::tr(&nome), FontId::proportional(11.5), tinta.gamma_multiply(forca));
            self.linhas.lugares.botoes.insert(["marcados mover", "marcados loop", "frames para symbol", "marcados excluir"][k], b.center());
            if nome == "Loop" {
                self.linhas.lugares.adicionar_loop = b.center();
            }
            if resp.clicked() {
                tocou = Some(nome);
            }
        }
        match tocou {
            Some("Mover") => {
                if let Some((c, faixa)) = self.marcados_para_mover() {
                    self.comecar_a_mover(Some(c), Some(faixa));
                }
            }
            Some("Loop") => match loop_ {
                Some((c, de, ate)) => self.adicionar_loop(c, de, ate, agora),
                None => self.aviso_pendente = Some(t!("Para um loop, marque frames vizinhos da mesma camada normal.").into()),
            },
            Some("Symbol") => match symbol {
                Some(v) => self.pedir_nome_dos_frames(v),
                None => self.aviso_pendente = Some(t!("Para um symbol, marque frames vizinhos da mesma camada normal.").into()),
            },
            Some("Apagar") => self.excluir_marcados(agora),
            _ => {}
        }
    }

    fn excluir_marcados(&mut self, agora: f64) {
        let marcados = std::mem::take(&mut self.linhas.marcados);
        let do_tween = std::mem::take(&mut self.linhas.marcados_tween);
        self.estrutura(agora, |p| {
            for c in 0..p.camadas.len() {
                if let Some(t) = &mut p.camadas[c].tween {
                    // os keyframes marcados saem; sempre fica um
                    for i in (0..t.chaves.len()).rev() {
                        if t.chaves.len() > 1 && do_tween.contains(&(c, t.chaves[i].frame as u32)) {
                            t.tirar_chave(i);
                        }
                    }
                    continue;
                }
                let celulas: Vec<usize> = marcados.iter().filter(|m| m.0 == c).map(|m| m.1).collect();
                if !celulas.is_empty() {
                    p.excluir_blocos(c, &celulas);
                }
            }
        });
        self.linhas.selecionando = false;
        self.ir_para(self.frame);
    }

    fn adicionar_loop(&mut self, camada: usize, de: usize, ate: usize, agora: f64) {
        let mut ultimo = 0;
        self.estrutura(agora, |p| {
            let id = p.criar_laco(camada, de, ate);
            // um frame só: o loop é um hold, e já começa segurando mais um
            let r = p.camadas[camada].bloco(de);
            if r.len() == 1 {
                p.esticar_laco(camada, id, 2);
            }
            ultimo = p.camadas[camada].bloco(de).end - 1;
        });
        self.linhas.selecionando = false;
        self.camada = camada;
        self.ir_para(self.projeto.camadas[camada].inicio_da_celula(ultimo));
        self.aviso_pendente = Some(t!("Loop criado. Puxe a borda roxa para repetir.").into());
    }

    /// Roteiro de teste: onde cada coisa está na tela.
    pub fn lugares_teste(&self) -> Lugares {
        self.linhas.lugares.clone()
    }

    pub fn escolher_camada_teste(&mut self, c: usize) {
        self.camada = c.min(self.projeto.camadas.len() - 1);
        self.cam.fechar();
    }

    pub fn ver_camada_teste(&self) -> String {
        let c = &self.projeto.camadas[self.camada];
        let v: Vec<String> = c
            .celulas
            .iter()
            .map(|x| format!("{}{}x{}", x.desenho.map_or("-".into(), |d| d.to_string()), x.laco.map_or(String::new(), |l| format!("(L{}.{})", l.id, l.passo)), x.exposicao))
            .collect();
        format!("frame {} de {} · {}: {}", self.frame + 1, self.projeto.duracao(), c.nome, v.join(" "))
    }
}

/// Posições na tela, para o roteiro de teste tocar nos botões de verdade.
#[derive(Clone, Debug)]
pub struct Lugares {
    pub puxador: Pos2,
    pub selecionar: Pos2,
    pub dividir: Pos2,
    pub desagrupar: Pos2,
    pub adicionar_loop: Pos2,
    pub borda_direita: Pos2,
    pub inbetween: Pos2,
    pub pronto: Pos2,
    pub velocidade: Pos2,
    pub ok: Pos2,
    /// Lugares na tela dos pontos do caminho, com as alças do escolhido, e do balão aberto.
    pub pontos: Vec<Pos2>,
    pub alcas: Vec<Pos2>,
    pub balao: Rect,
    pub canto: Rect,
    /// O desenho na tela (sem giro da vista).
    pub canvas: Rect,
    /// Botões dos symbols, pelo nome.
    pub botoes: std::collections::BTreeMap<&'static str, Pos2>,
    pub cartao: Rect,
    pub camera_y: f32,
    n: usize,
    x0: f32,
    y0: f32,
    cabeca_x: f32,
}

impl Default for Lugares {
    fn default() -> Self {
        let (z, r) = (Pos2::ZERO, Rect::NOTHING);
        Self {
            puxador: z, selecionar: z, dividir: z, desagrupar: z, adicionar_loop: z, borda_direita: z, inbetween: z, pronto: z, velocidade: z, ok: z,
            pontos: Vec::new(), alcas: Vec::new(), balao: r, canto: r, canvas: r, botoes: Default::default(), cartao: r, camera_y: 0.0, n: 0, x0: 0.0, y0: 0.0, cabeca_x: 0.0,
        }
    }
}

impl Lugares {
    /// Alças da seleção: a de giro e a do canto de baixo em `alcas`, e as outras pelo nome.
    pub(super) fn guardar_alcas(&mut self, l: super::alcas::LugarDasAlcas) {
        self.botoes.insert("pivô", l.pivo);
        let nomes: [([i8; 2], &'static str); 8] = [([-1, -1], "alça ↖"), ([0, -1], "alça ↑"), ([1, -1], "alça ↗"), ([1, 0], "alça →"), ([1, 1], "alça ↘"), ([0, 1], "alça ↓"), ([-1, 1], "alça ↙"), ([-1, 0], "alça ←")];
        for (h, nome) in nomes {
            self.botoes.remove(nome);
            if let Some(a) = l.alcas.iter().find(|a| a.0 == h) {
                self.botoes.insert(nome, a.1);
            }
        }
        let canto = l.alcas.iter().find(|a| a.0 == [1, 1]).or(l.alcas.first()).map_or(l.pivo, |a| a.1);
        self.alcas = vec![l.giro, canto];
    }

    /// Pista de áudio, no frame `f`.
    pub fn audio(&self, pista: usize, f: f32) -> Pos2 {
        pos2(self.x0 + f * FRAME, self.y0 + self.n as f32 * ALT_LINHA + (pista as f32 + 0.5) * ALT_AUDIO)
    }
    pub fn frame(&self, camada: usize, f: u32) -> Pos2 {
        pos2(self.x0 + (f as f32 + 0.5) * FRAME, self.linha(camada))
    }
    /// Keyframe da câmera no frame `f`.
    pub fn chave(&self, f: u32) -> Pos2 {
        pos2(self.x0 + f as f32 * FRAME, self.camera_y)
    }
    pub fn cabeca(&self, camada: usize) -> Pos2 {
        pos2(self.cabeca_x, self.linha(camada))
    }
    fn linha(&self, camada: usize) -> f32 {
        self.y0 + (self.n.saturating_sub(1 + camada) as f32 + 0.5) * ALT_LINHA
    }
}

fn laco_possivel(camadas: &[Camada], marcados: &BTreeSet<(usize, usize)>) -> Option<(usize, usize, usize)> {
    let (&(c, de), &(c2, ate)) = (marcados.first()?, marcados.last()?);
    if c != c2 || ate - de + 1 != marcados.len() {
        return None;
    }
    // um loop que já existe, sozinho, não vira loop de novo
    let b = camadas[c].bloco(de);
    (!(camadas[c].e_laco(de) && b == (de..ate + 1))).then_some((c, de, ate))
}

fn frame_de(desloc: f32, total: u32) -> u32 {
    ((desloc / FRAME).max(0.0) as u32).min(total.saturating_sub(1))
}

fn cam_fundo(p: &Projeto, c: usize) -> bool {
    p.camadas.get(c).is_some_and(|x| x.background)
}

pub(super) fn botao_compacto(ui: &mut Ui, icone: Icone, pode: bool, ligado: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
    ui.painter().rect_filled(r, 9, if ligado { DESTAQUE } else { PAINEL_CLARO });
    icones::desenhar(ui.painter(), icones::area(r.center(), 22.0), icone, if ligado { Color32::BLACK } else if pode { TEXTO } else { DESATIVADO });
    resp
}

pub(super) fn nome_cortado(p: &Painter, nome: &str, largura: f32, cor: Color32) -> std::sync::Arc<egui::Galley> {
    nome_cortado_em(p, nome, largura, 12.5, cor)
}

fn nome_cortado_em(p: &Painter, nome: &str, largura: f32, tamanho: f32, cor: Color32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(nome.to_owned(), FontId::proportional(tamanho), cor);
    job.wrap = egui::text::TextWrapping::truncate_at_width(largura);
    p.layout_job(job)
}

#[cfg(test)]
mod testes {
    use super::*;
    use clipbook_nucleo::{Celula, Projeto};

    fn projeto() -> Projeto {
        let mut p = Projeto::novo("t", 8, 8, 12); p.garantir_background();
        p.nova_camada();
        for c in 0..2 {
            p.camadas[c].celulas = (0..5).map(|k| Celula::com(100 + k, 1)).collect();
        }
        p
    }

    #[test]
    fn loop_so_na_mesma_camada_e_lado_a_lado() {
        let mut p = projeto();
        let m = |v: &[(usize, usize)]| v.iter().copied().collect::<BTreeSet<_>>();
        assert_eq!(laco_possivel(&p.camadas, &m(&[])), None);
        assert_eq!(laco_possivel(&p.camadas, &m(&[(0, 1), (0, 2), (0, 3)])), Some((0, 1, 3)));
        assert_eq!(laco_possivel(&p.camadas, &m(&[(0, 2)])), Some((0, 2, 2)));
        assert_eq!(laco_possivel(&p.camadas, &m(&[(0, 0), (0, 4)])), None, "separados");
        assert_eq!(laco_possivel(&p.camadas, &m(&[(0, 1), (1, 1)])), None, "camadas diferentes");
        p.criar_laco(0, 1, 2);
        assert_eq!(laco_possivel(&p.camadas, &m(&[(0, 1), (0, 2)])), None, "já é um loop");
        assert_eq!(laco_possivel(&p.camadas, &m(&[(0, 1), (0, 2), (0, 3)])), Some((0, 1, 3)));
    }

    #[test]
    fn frame_embaixo_do_triangulo() {
        for f in 0..10 {
            assert_eq!(frame_de((f as f32 + 0.5) * FRAME, 10), f);
        }
        assert_eq!(frame_de(-5.0, 10), 0);
        assert_eq!(frame_de(99999.0, 10), 9);
    }
}
