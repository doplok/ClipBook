//! Tela do editor: barra superior, ferramentas, canvas, play e timeline.

mod audio;
mod camadas;
mod camera;
mod cor;
mod contorno;
mod deslize;
mod ficha;
mod fundo;
mod inbetween;
mod linhas;
mod alcas;
mod menu;
mod mover;
mod palco;
mod regua;
mod pegar;
mod preferencias;
mod tira;
mod selecao;
mod simbolos;
mod tweening;
mod vista;
mod voltar;

pub use audio::parece_audio;
pub use linhas::Lugares;

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;

use clipbook_arquivo as arquivo;
use clipbook_ferramentas::{preencher, Flutuante, Modo, OpcoesBalde, OpcoesPincel, OpcoesTexto, Traco};
use clipbook_nucleo::{misturar, Camada, DesenhoId, Efeito, Historico, ModoMistura, Projeto, Retangulo};
use clipbook_render::{compor_reduzido, reducao, reduzir, Cena, OpcoesOnion};
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, ColorImage, CornerRadius, Id, Pos2, Rect, Sense, Stroke,
    TextureHandle, TextureOptions, Ui, Vec2,
};

use crate::armazenamento::salvar_capa;
use crate::configuracoes::Layout;
use crate::icones::{self, Icone};
use crate::tema::*;

/// Até onde se chega perto do desenho (1 = o canvas inteiro na tela).
const ZOOM_DE_PERTO: f32 = 40.0;
/// Canvas: com zoom, cada pixel vira um quadradinho nítido (como no FlipaClip);
/// reduzido, a imagem continua suave.
const OPCOES_CANVAS: TextureOptions = TextureOptions {
    magnification: egui::TextureFilter::Nearest,
    minification: egui::TextureFilter::Linear,
    wrap_mode: egui::TextureWrapMode::ClampToEdge,
    mipmap_mode: None,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Ferramenta {
    Pincel,
    Borracha,
    Laco,
    Balde,
    Texto,
}

const FERRAMENTAS: [(Ferramenta, Icone); 5] = [
    (Ferramenta::Pincel, Icone::Pincel),
    (Ferramenta::Borracha, Icone::Borracha),
    (Ferramenta::Laco, Icone::Laco),
    (Ferramenta::Balde, Icone::Balde),
    (Ferramenta::Texto, Icone::Texto),
];

/// O que a tela do editor pede para o app fazer.
/// Avisos com um botão (seções 5, 6 e 7.2 do relatório).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AvisoAcao {
    OnionLigado,
    FundoCortado,
    Apagado,
    /// "Gravação 1 na timeline · Desfazer"
    Gravacao,
}

/// Cores do onion: vermelho antes, azul depois (o azul não confunde com o verde para quem é
/// daltônico, nem com o Sálvia).
pub const ONION_ANTES: [u8; 3] = [230, 60, 60];
pub const ONION_DEPOIS: [u8; 3] = [63, 143, 224];

pub enum Acao {
    Nada,
    Voltar,
    Exportar,
    Aviso(String),
}

struct Gesto {
    inicio: f64,
    max_dedos: usize,
    movimento: f32,
}

pub use menu::linhas_da_tela;

pub struct Editor {
    pub projeto: Projeto,
    pub dir: PathBuf,
    historico: Historico,
    frame: u32,
    camada: usize,
    ferramenta: Ferramenta,
    pincel: OpcoesPincel,
    borracha: OpcoesPincel,
    balde: OpcoesBalde,
    onion: OpcoesOnion,
    painel_aberto: bool,
    painel_onion: bool,
    painel_camadas: bool,
    traco: Option<Traco>,
    /// Hora em que o traço atual começou (a velocidade do dedo usa o tempo).
    inicio_traco: f64,
    /// Ajustes da pressão por dedo (vêm das configurações do app).
    pub pressao_dedo: clipbook_ferramentas::PressaoDedo,
    textura: Option<TextureHandle>,
    pedaco: vista::Pedaco,
    recompor: bool,
    miniaturas: HashMap<DesenhoId, (u64, TextureHandle, bool)>,
    versoes: HashMap<DesenhoId, u64>,
    zoom: f32,
    /// Rotação da tela em radianos (só a vista; o desenho não gira). `rotacao_livre` é o
    /// valor do gesto sem o "ímã" em 0/90/180/270°.
    rotacao: f32,
    rotacao_livre: f32,
    deslocamento: Vec2,
    tocando: bool,
    acumulado: f64,
    /// Quanto do frame atual já passou: no play, e com a câmera escolhida, que para em qualquer
    /// instante.
    fracao: f64,
    /// Instante embaixo do triângulo enquanto se folheia com uma camada escolhida.
    folheando: Option<f64>,
    /// "Testar" da velocidade: o play para no fim do trecho e volta para onde estava.
    so_trecho: Option<(f64, f64)>,
    cam: camera::EstadoCamera,
    tw: tweening::EstadoTween,
    /// Mexendo em vários frames de uma vez.
    mover: Option<mover::Mover>,
    /// O cartão da camada atual está aberto.
    ficha: bool,
    /// O instante, a câmera e a camada da imagem que está montada.
    montado: (f64, Option<clipbook_nucleo::Pose>, usize),
    /// Quantas vezes a imagem da cena mudou.
    montagens: u64,
    palco: palco::Palco,
    contorno: contorno::Contorno,
    sujos: BTreeSet<DesenhoId>,
    estrutura_suja: bool,
    salvar_em: Option<f64>,
    arrasto: Option<tira::ArrastoExposicao>,
    /// Animador Iniciante ou Avançado (vem das configurações do app).
    pub layout: Layout,
    linhas: linhas::Linhas,
    arrasto_laco: Option<linhas::ArrastoLaco>,
    /// Frame ou loop fora do lugar, seguindo o dedo.
    regua: regua::ReguaNaTela,
    /// Quando foi o último toque no pivô (dois devolvem ao centro).
    toque_no_pivo: f64,
    bloco_na_mao: Option<pegar::BlocoNaMao>,
    pouso: Option<pegar::Pouso>,
    inbetween: inbetween::Inbetween,
    /// Frames copiados pelo menu do Avançado.
    copiados: Option<clipbook_nucleo::FramesCopiados>,
    tela_cheia: bool,
    gesto: Option<Gesto>,
    rolar_para_atual: bool,
    historico_pendente: Option<bool>,
    /// Camadas antes de arrastar o slider de opacidade (vira um passo só no desfazer).
    camadas_antes: Option<Vec<Camada>>,
    aviso_pendente: Option<String>,
    /// "Fundo cortado · Mudar este" na tela.
    aviso_fundo_cortado: bool,
    /// Cartão Background (as opções do pedaço na agulha).
    cartao_fundo: bool,
    fechar_cartao_fundo: bool,
    /// Aviso com botão na tela e até quando.
    aviso_acao: Option<(AvisoAcao, f64)>,
    /// O último, para ele sumir devagar.
    aviso_acao_ultimo: Option<AvisoAcao>,
    // Laço / seleção / texto
    laco: Vec<[f32; 2]>,
    selecao: Option<selecao::Selecao>,
    arrasto_sel: Option<selecao::ArrastoSel>,
    area_transferencia: Option<Flutuante>,
    texto: OpcoesTexto,
    edicao_texto: Option<selecao::EdicaoTexto>,
    ultimo_texto: String,
    sujo_extra: Option<Retangulo>,
    area_canvas: Rect,
    agora: f64,
    pub teclado: crate::teclado::Teclado,
    // Áudio
    tocador: crate::tocador::Tocador,
    painel_audio: bool,
    gravador: audio::gravador::Gravador,
    audio_sel: usize,
    audio: audio::linha_do_tempo::EstadoAudio,
    tocando_antes: bool,
    /// O relógio do play é o do áudio (sem saída de som, usa o relógio da tela)
    relogio_audio: bool,
    // Cor
    seletor_cor: Option<cor::SeletorCor>,
    conta_gotas_ativo: bool,
    paleta: cor::Paleta,
    // Painel de camadas
    camada_config: Option<usize>,
    arrasto_camada: Option<(usize, f32)>,
    // Menu ⋮
    menu_aberto: bool,
    /// Hora do último toque no botão do Laço (dois toques rápidos = selecionar tudo).
    ultimo_toque_laco: Option<f64>,
    tira: tira::Tira,
    /// Dedos encostados agora (ids de toque) e o dedo que está desenhando.
    dedos: std::collections::BTreeSet<u64>,
    dedo_traco: Option<u64>,
    /// Depois de um gesto de 2+ dedos, nada desenha até todos os dedos saírem da tela
    /// (senão o dedo que fica faz um traço e "estraga" o desfazer).
    toque_bloqueado: bool,
    /// Camada criada para a imagem/texto em andamento (some se cancelar).
    camada_conteudo: Option<selecao::CamadaConteudo>,
    /// Barra rápida da esquerda: última vez que foi usada e se está escondida.
    barra_usada_em: f64,
    barra_escondida: bool,
    /// Quanto da barra já saiu (0 = à mostra, 1 = fora).
    barra_fora: f32,
    menu_pagina: menu::Pagina,
    grade: menu::Grade,
    simbolos: simbolos::Simbolos,
    // Preferências guardadas entre aberturas
    pref_arquivo: Option<PathBuf>,
    pref_salvas: preferencias::Preferencias,
    pref_salvar_em: Option<f64>,
}

impl Editor {
    pub fn new(mut projeto: Projeto, dir: PathBuf) -> Self {
        // todo projeto tem a camada Background (os de antes da 1.0 ganham a dela aqui)
        projeto.garantir_background();
        let camada = projeto.camadas.len().saturating_sub(1).max(projeto.primeira_normal().min(projeto.camadas.len() - 1));
        // cores salvas ficam na pasta de dados, ao lado de "projetos"
        let raiz = dir.parent().and_then(|p| p.parent()).map(|r| r.to_path_buf());
        let paleta = cor::Paleta::carregar(raiz.as_ref().map(|r| r.join("cores.json")));
        let pref_arquivo = raiz.as_ref().map(|r| r.join("preferencias.json"));
        let pref = preferencias::Preferencias::carregar(pref_arquivo.as_ref());
        Self {
            pref_arquivo,
            pref_salvas: pref.clone(),
            pref_salvar_em: None,
            seletor_cor: None,
            camada_config: None,
            menu_aberto: false,
            ultimo_toque_laco: None,
            tira: Default::default(),
            dedos: Default::default(),
            dedo_traco: None,
            toque_bloqueado: false,
            camada_conteudo: None,
            barra_usada_em: -1.0,
            barra_escondida: false,
            barra_fora: 0.0,
            menu_pagina: menu::Pagina::Lista,
            grade: pref.grade,
            simbolos: Default::default(),
            arrasto_camada: None,
            conta_gotas_ativo: false,
            paleta,
            projeto,
            dir,
            historico: Historico::default(),
            frame: 0,
            camada,
            ferramenta: pref.ferramenta,
            pincel: pref.pincel,
            borracha: pref.borracha,
            balde: pref.balde,
            onion: pref.onion,
            painel_aberto: false,
            painel_onion: false,
            painel_camadas: false,
            tocador: Default::default(),
            painel_audio: false,
            gravador: Default::default(),
            audio: Default::default(),
            audio_sel: 0,
            tocando_antes: false,
            relogio_audio: false,
            traco: None,
            inicio_traco: 0.0,
            pressao_dedo: Default::default(),
            textura: None,
            pedaco: Default::default(),
            recompor: true,
            miniaturas: HashMap::new(),
            versoes: HashMap::new(),
            zoom: 1.0,
            rotacao: 0.0,
            rotacao_livre: 0.0,
            deslocamento: Vec2::ZERO,
            tocando: false,
            acumulado: 0.0,
            fracao: 0.0,
            folheando: None,
            so_trecho: None,
            cam: camera::EstadoCamera::com(pref.fora_clara, pref.ima),
            tw: Default::default(),
            mover: None,
            ficha: false,
            montado: (0.0, None, 0),
            montagens: 0,
            palco: Default::default(),
            contorno: Default::default(),
            sujos: BTreeSet::new(),
            estrutura_suja: false,
            salvar_em: None,
            arrasto: None,
            layout: Layout::default(),
            linhas: Default::default(),
            arrasto_laco: None,
            regua: Default::default(),
            toque_no_pivo: f64::NEG_INFINITY,
            bloco_na_mao: None,
            pouso: None,
            inbetween: Default::default(),
            copiados: None,
            tela_cheia: false,
            gesto: None,
            rolar_para_atual: true,
            historico_pendente: None,
            camadas_antes: None,
            aviso_pendente: None,
            aviso_fundo_cortado: false,
            cartao_fundo: false,
            fechar_cartao_fundo: false,
            aviso_acao: None,
            aviso_acao_ultimo: None,
            laco: Vec::new(),
            selecao: None,
            arrasto_sel: None,
            area_transferencia: None,
            texto: pref.texto,
            edicao_texto: None,
            ultimo_texto: String::new(),
            sujo_extra: None,
            area_canvas: Rect::NOTHING,
            agora: 0.0,
            teclado: Default::default(),
        }
    }

    // ------------------------------------------------------------ estado

    fn celula_atual(&self) -> Option<usize> {
        self.projeto.camadas[self.camada].celula_no_frame(self.frame)
    }

    fn mudou_desenho(&mut self, id: DesenhoId, agora: f64) {
        *self.versoes.entry(id).or_default() += 1;
        self.sujos.insert(id);
        self.palco.limpar();
        self.agendar_salvar(agora);
    }

    fn mudou_estrutura(&mut self, agora: f64) {
        self.palco.limpar();
        // desfazer "nova camada" pode tirar a camada em que se estava
        self.camada = self.camada.min(self.projeto.camadas.len().saturating_sub(1));
        self.linhas.estrutura_mudou();
        self.bloco_na_mao = None;
        self.esquecer_escolha();
        self.estrutura_suja = true;
        self.recompor = true;
        let d = self.projeto.duracao();
        if self.frame >= d {
            self.frame = d - 1;
        }
        self.agendar_salvar(agora);
    }

    fn agendar_salvar(&mut self, agora: f64) {
        self.salvar_em = Some(agora + 1.0);
    }

    /// Salva agora o que estiver pendente (autosave).
    pub fn salvar(&mut self) -> Option<String> {
        self.confirmar_selecao();
        self.firmar_simbolo();
        self.firmar_camera();
        self.salvar_preferencias(self.agora, true);
        if self.sujos.is_empty() && !self.estrutura_suja && self.salvar_em.is_none() {
            return None;
        }
        self.salvar_em = None;
        let r = self.sem_o_caminho(|s| {
            s.com_tudo_montado(|s| {
                let r = arquivo::salvar_pasta(&s.projeto, &s.dir, Some(&s.sujos));
                salvar_capa(&s.projeto, &s.dir);
                r
            })
        });
        self.sujos.clear();
        self.estrutura_suja = false;
        r.err().map(|e| tf!("Não foi possível salvar: {e}", e = e))
    }

    fn desfazer(&mut self, agora: f64) {
        // com a borda de um frame na mão, o histórico espera soltar
        if self.arrasto.is_some() || self.arrasto_laco.is_some() || self.bloco_na_mao.is_some() || self.simbolo_na_mao() || self.cam.na_mao() || self.tw.na_mao() || self.mover.is_some() {
            return;
        }
        self.firmar_simbolo();
        if self.desfazer_caminho() {
            return;
        }
        if self.desfazer_na_selecao() {
            return;
        }
        // Sem mais nada para voltar na seleção, desfazer = devolver os pixels ao lugar.
        if self.selecao.is_some() || !self.laco.is_empty() || self.camada_conteudo.is_some() {
            self.laco.clear();
            self.cancelar_selecao();
            return;
        }
        if let Some(r) = self.historico.desfazer(&mut self.projeto) {
            self.depois_de_historico(r, agora);
        }
    }

    fn refazer(&mut self, agora: f64) {
        if self.arrasto.is_some() || self.arrasto_laco.is_some() || self.bloco_na_mao.is_some() || self.inbetween_em_uso() || self.simbolo_na_mao() || self.cam.na_mao() || self.tw.na_mao() || self.mover.is_some() {
            return;
        }
        self.firmar_simbolo();
        self.confirmar_selecao();
        if let Some(r) = self.historico.refazer(&mut self.projeto) {
            self.depois_de_historico(r, agora);
        }
    }

    fn depois_de_historico(&mut self, e: Efeito, agora: f64) {
        for id in e.desenhos {
            self.mudou_desenho(id, agora);
        }
        if !self.projeto.simbolos.is_empty() || e.simbolos {
            self.simbolos.limpar();
        }
        if e.estrutura || e.simbolos {
            self.mudou_estrutura(agora);
        }
        self.recompor = true;
    }

    /// Desenho do frame/camada atual, pronto para ser alterado (separa a cópia de um
    /// frame repetido importado, se for o caso). `None` se o frame está vazio.
    pub(super) fn desenho_editavel(&mut self) -> Option<DesenhoId> {
        let i = self.celula_atual()?;
        let c = self.camada;
        let id = self.historico.estrutura_silenciosa(&mut self.projeto, |p| p.separar_copia(c, i));
        self.mudou_estrutura(self.agora);
        id
    }

    fn estrutura(&mut self, agora: f64, f: impl FnOnce(&mut Projeto)) {
        self.confirmar_selecao();
        self.historico.estrutura(&mut self.projeto, f);
        self.mudou_estrutura(agora);
    }

    // ------------------------------------------------------------ tela

    pub fn ui(&mut self, ui: &mut Ui) -> Acao {
        let ctx = ui.ctx().clone();
        let agora = ctx.input(|i| i.time);
        let mut acao = Acao::Nada;
        self.agora = agora;
        if !ctx.input(|i| i.pointer.any_down()) {
            pegar::toque_sem_limite(&ctx, false);
        }

        // A seleção só vive no frame/camada/ferramenta em que foi criada.
        if let Some(s) = &self.selecao {
            if s.frame != self.frame || s.camada != self.camada || self.tocando || !matches!(self.ferramenta, Ferramenta::Laco | Ferramenta::Texto) {
                self.confirmar_selecao();
            }
        }
        if !matches!(self.ferramenta, Ferramenta::Laco) {
            self.laco.clear();
        }
        self.conferir_tween();
        self.seguir_escolha();
        if self.simbolo_escolhido().is_none() && !self.cartao_esperando() {
            self.soltar_simbolo();
        }
        // a câmera pode ter sumido com um desfazer, ou outra coisa tomou o lugar dela
        if self.cam.escolhida && (!self.camera_da_cena() || self.layout != Layout::Avancado || self.inbetween_em_uso()) {
            self.largar_camera();
            self.cam.fechar();
        }
        if self.dentro_de_simbolo() {
            self.historico.podar(&self.projeto);
        }

        // Play/pausa: liga e desliga o som junto
        self.tocador.preparar(&self.projeto.audios, &self.projeto.arquivos_audio);
        if self.tocando != self.tocando_antes {
            self.tocando_antes = self.tocando;
            if self.tocando {
                let fps = self.projeto.fps.max(1) as f64;
                // começa no início do frame atual
                self.relogio_audio = self.tocador.tocar(self.frame as f64 / fps, self.projeto.duracao_segundos());
            } else {
                self.tocador.parar();
                self.relogio_audio = false;
                self.so_trecho = None;
                if self.cam.ima {
                    self.fracao = 0.0; // parar o play não deixa o próximo keyframe entre dois frames
                }
            }
        }
        if self.tocando {
            self.tocador.ajustar_fim(self.projeto.duracao_segundos());
        } else if self.tocador.descansar() {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
        self.avancar_play(&ctx);
        self.seguir_gravador(&ctx);
        if self.layout != Layout::Avancado {
            self.cancelar_inbetween();
        }
        self.avancar_previa(&ctx);
        // com texto aberto (mesmo vazio), salvar espera: salvar confirma o que está em edição
        let editando = self.traco.is_some() || self.selecao.is_some() || self.edicao_texto.is_some() || self.caminho_aberto() || self.simbolo_na_mao() || self.cam.na_mao() || self.tw.na_mao() || self.mover.is_some() || self.bloco_na_mao.is_some();
        if self.salvar_em.is_some_and(|t| agora >= t) && !editando {
            if let Some(e) = self.salvar() {
                acao = Acao::Aviso(e);
            }
        }
        if let Some(t) = self.salvar_em.filter(|&t| !editando || t > agora) {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64((t - agora).max(0.05)));
        }
        // Preferências (pincel, borracha, onion...) continuam iguais na próxima abertura.
        self.salvar_preferencias(agora, false);
        if let Some(t) = self.pref_salvar_em {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64((t - agora).max(0.05)));
        }

        // Atalhos de teclado (desktop)
        ctx.input_mut(|i| {
            if i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z) {
                self.historico_pendente = Some(true);
            } else if i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::Z)
                || i.consume_key(egui::Modifiers::COMMAND, egui::Key::Y)
            {
                self.historico_pendente = Some(false);
            }
        });

        let mut cartao_gravador = None;
        if !self.tela_cheia {
            egui::Panel::top("barra_superior")
                .exact_size(54.0)
                .frame(egui::Frame::NONE.fill(PAINEL).inner_margin(egui::Margin::symmetric(6, 3)))
                .show(ui, |ui| {
                    if let Some(a) = self.barra_superior(ui, agora) {
                        acao = a;
                    }
                });
            egui::Panel::top("ferramentas")
                .exact_size(62.0)
                .frame(egui::Frame::NONE.fill(PAINEL).inner_margin(egui::Margin::symmetric(6, 5)))
                .show(ui, |ui| {
                    if let Some(a) = self.barra_ferramentas(ui) {
                        acao = a;
                    }
                });
            if self.gravador.aberto() {
                // o gravador fica no lugar da timeline: o desenho continua inteiro à vista
                let r = egui::Panel::bottom("gravador")
                    .exact_size(self.gravador.altura)
                    .frame(egui::Frame::NONE.fill(PAINEL).inner_margin(egui::Margin { left: 14, right: 14, top: 4, bottom: 8 }))
                    .show(ui, |ui| self.cartao_gravador(ui));
                cartao_gravador = Some(r.response.rect);
            } else if self.layout == Layout::Avancado {
                self.painel_audio = false;
                let altura = self.altura_linhas(ctx.content_rect().height());
                egui::Panel::bottom("timeline")
                    .exact_size(altura)
                    .frame(egui::Frame::NONE.fill(PAINEL).inner_margin(egui::Margin { left: 8, right: 8, top: 0, bottom: 4 }))
                    .show(ui, |ui| {
                        if let Some(a) = self.timeline_avancada(ui, agora) {
                            acao = a;
                        }
                    });
            } else if self.painel_audio {
                // Editor de áudio no lugar da timeline (o canvas continua em cima).
                let altura = audio::linha_do_tempo::altura_editor_audio(self.pistas_visiveis(), ctx.content_rect().height());
                egui::Panel::bottom("editor_audio")
                    .exact_size(altura)
                    .frame(egui::Frame::NONE.fill(PAINEL).inner_margin(egui::Margin::symmetric(4, 2)))
                    .show(ui, |ui| {
                        if let Some(a) = self.editor_audio(ui, agora) {
                            acao = a;
                        }
                    });
            } else {
                egui::Panel::bottom("timeline")
                    .exact_size(ALTURA_TIMELINE + 40.0)
                    .frame(egui::Frame::NONE.fill(PAINEL).inner_margin(egui::Margin::symmetric(8, 4)))
                    .show(ui, |ui| self.timeline(ui, agora));
            }
        }
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(FUNDO)).show(ui, |ui| {
            if let Some(a) = self.canvas(ui, agora) {
                acao = a;
            }
        });
        if self.tela_cheia {
            let r = ctx.content_rect();
            egui::Area::new(Id::unique("sair_tela_cheia")).fixed_pos(r.min + vec2(8.0, 8.0)).show(&ctx, |ui| {
                if icones::botao(ui, Icone::Voltar, TOQUE, TEXTO, true).clicked() {
                    self.tela_cheia = false;
                }
            });
        }
        if self.painel_aberto && !self.tela_cheia {
            self.painel_opcoes(&ctx);
        }
        if !self.tela_cheia && !self.painel_aberto {
            self.barrinha_da_regua(&ctx);
        }
        if !self.tela_cheia && self.dentro_de_simbolo() {
            self.onde_estou(&ctx);
        }
        let desenhando = !self.tela_cheia && !self.tocando && !self.agulha_livre() && !self.inbetween_em_uso() && self.mover.is_none();
        if desenhando && matches!(self.ferramenta, Ferramenta::Laco | Ferramenta::Texto) && self.edicao_texto.is_none() && self.selecao.is_none() && self.simbolo_escolhido().is_none() {
            if let Some(a) = self.dica_selecao(&ctx) {
                acao = Acao::Aviso(a);
            }
        }
        let ferramenta_de_tinta = ferramenta_pinta(self.ferramenta);
        if desenhando && ferramenta_de_tinta && self.seletor_cor.is_none() && !self.painel_camadas && !self.menu_aberto {
            if let Some(a) = self.barra_rapida(&ctx) {
                acao = a;
            }
        }
        if desenhando && self.seletor_cor.is_none() && !self.painel_camadas && !self.menu_aberto {
            self.aba_dos_simbolos(&ctx);
        }
        if self.edicao_texto.is_some() {
            self.painel_texto(&ctx);
        }
        self.janelas_inbetween(&ctx);
        self.janelas_da_camera(&ctx);
        self.janelas_do_tween(&ctx);
        self.janela_da_camada(&ctx);
        self.acompanhar_mover(&ctx);
        if self.seletor_cor.is_some() && !self.tela_cheia {
            self.janela_seletor_cor(&ctx);
        }
        // no quadro em que a pergunta fecha, a folha ainda espera (as duas têm o mesmo X)
        let pergunta = self.pergunta_de_simbolo_aberta();
        self.janelas_dos_simbolos(&ctx);
        self.cartoes_do_simbolo(&ctx);
        self.janela_trazer(&ctx);
        self.pergunta_de_apagar(&ctx);
        self.perguntas_das_pastas(&ctx);
        if self.menu_aberto && !self.tela_cheia && !pergunta {
            if let Some(a) = self.folha_menu(&ctx, agora) {
                acao = a;
            }
        }
        if self.selecao.is_some() || !self.laco.is_empty() {
            // anima o tracejado da seleção
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
        }
        if let Some(r) = cartao_gravador {
            self.veu_do_gravador(&ctx, r);
        }
        self.janela_onion(&ctx);
        self.janela_do_fundo(&ctx);
        self.avisos_com_botao(&ctx);
        // o cartão continua aparecendo enquanto fecha
        self.janela_camadas(&ctx, agora);

        if let Some(desfazer) = self.historico_pendente.take() {
            if desfazer { self.desfazer(agora) } else { self.refazer(agora) }
        }
        if let Some(a) = self.aviso_pendente.take() {
            acao = Acao::Aviso(a);
        }
        acao
    }

    fn avancar_play(&mut self, ctx: &egui::Context) {
        if !self.tocando {
            return;
        }
        if self.relogio_audio {
            if let Some(t) = self.tocador.tempo() {
                let f = t * self.projeto.fps.max(1) as f64 + 1e-6;
                self.fracao = f.fract();
                let f = (f as u32) % self.projeto.duracao();
                if self.acabou_o_trecho(f) {
                    return;
                }
                if f != self.frame {
                    self.frame = f;
                    self.recompor = true;
                    self.rolar_para_atual = true;
                }
                ctx.request_repaint();
                return;
            }
        }
        let dt = ctx.input(|i| i.stable_dt).min(0.1) as f64;
        self.acumulado += dt;
        let passo = 1.0 / self.projeto.fps.max(1) as f64;
        let mut mudou = false;
        while self.acumulado >= passo {
            self.acumulado -= passo;
            let f = (self.frame + 1) % self.projeto.duracao();
            self.fracao = 0.0;
            if self.acabou_o_trecho(f) {
                return;
            }
            self.frame = f;
            mudou = true;
        }
        self.fracao = self.acumulado / passo;
        if self.acabou_o_trecho(self.frame) {
            return;
        }
        if mudou {
            self.recompor = true;
            self.rolar_para_atual = true;
        }
        ctx.request_repaint();
    }

    /// Voltar, Régua, Copiar, Colar, Desfazer, Refazer, Ajustar, Compartilhar e Menu: os nove na
    /// largura da tela. Dentro de um symbol, os dois últimos não aparecem.
    fn barra_superior(&mut self, ui: &mut Ui, agora: f64) -> Option<Acao> {
        let mut acao = None;
        let dentro = self.dentro_de_simbolo();
        let livre = !self.inbetween_em_uso() && self.mover.is_none();
        // Ajustar à tela: volta o canvas inteiro, centralizado, na área de desenho.
        let (z, r, d) = self.vista_ajustada();
        let ajustado = (self.zoom / z - 1.0).abs() < 1e-3 && (self.deslocamento - d).length() < 0.5 && (self.rotacao - r).abs() < 1e-3 && !self.cam.visor;
        let desfaz = if livre { self.historico.pode_desfazer() || self.selecao.is_some() } else { self.mover.is_none() && self.caminho_tem_passos() };
        let desenhando = livre && !self.agulha_livre();
        let regua = if self.regua.ligada { DESTAQUE } else { TEXTO };
        let botoes = [
            ("voltar", Icone::Voltar, TEXTO, true, t!("Voltar")),
            ("régua", Icone::Regua, regua, desenhando, t!("Régua")),
            ("copiar seleção", Icone::Copiar, TEXTO, desenhando && self.pode_copiar(), "Copiar"),
            ("colar seleção", Icone::Colar, TEXTO, desenhando && self.pode_colar(), "Colar"),
            ("desfazer", Icone::Desfazer, TEXTO, desfaz, t!("Desfazer")),
            ("refazer", Icone::Refazer, TEXTO, livre && self.historico.pode_refazer(), t!("Refazer")),
            ("ajustar", Icone::TelaCheia, TEXTO, !ajustado, t!("Ajustar à tela")),
            ("compartilhar", Icone::Compartilhar, DESTAQUE, livre, t!("Exportar")),
            ("menu de cima", Icone::Menu, TEXTO, livre, t!("Opções")),
        ];
        let mut tocou = None;
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), TOQUE), Sense::hover());
        let lado = area.width() / botoes.len() as f32;
        for (k, (nome, icone, cor, ativo, dica)) in botoes.into_iter().enumerate() {
            if dentro && k > 6 {
                break;
            }
            let r = Rect::from_min_size(pos2(area.min.x + lado * k as f32, area.min.y), vec2(lado, TOQUE));
            if ui.rect_contains_pointer(r) && ativo && ui.input(|i| i.pointer.any_down()) {
                ui.painter().rect_filled(r.shrink2(vec2(2.0, 2.0)), 12, PAINEL_CLARO);
            }
            let resp = ui.interact(r, Id::unique(("barra de cima", k)), if ativo { Sense::click() } else { Sense::hover() }).on_hover_text(crate::idioma::tr(&dica));
            let cor = if !ativo { TEXTO.gamma_multiply(0.32) } else if resp.is_pointer_button_down_on() { TEXTO_FRACO } else { cor };
            icones::desenhar(ui.painter(), icones::area(r.center(), 25.0), icone, cor);
            self.linhas.lugares.botoes.insert(nome, r.center());
            if resp.clicked() {
                tocou = Some(nome);
            }
        }
        match tocou {
            Some("voltar") if self.mover.is_some() => self.cancelar_mover(),
            Some("voltar") if self.inbetween_em_uso() => self.cancelar_inbetween(),
            Some("voltar") => {
                if !self.terminar_simbolo() {
                    acao = Some(Acao::Voltar);
                }
            }
            Some("régua") => self.tocar_na_regua(),
            Some("copiar seleção") => self.copiar_selecao(),
            Some("colar seleção") => self.colar(),
            Some("desfazer") => self.desfazer(agora),
            Some("refazer") => self.refazer(agora),
            Some("ajustar") => self.ajustar_a_tela(),
            Some("compartilhar") => {
                self.confirmar_selecao();
                acao = Some(Acao::Exportar);
            }
            Some("menu de cima") => {
                self.confirmar_selecao();
                (self.menu_aberto, self.menu_pagina) = (true, menu::Pagina::Lista);
            }
            _ => {}
        }
        acao
    }

    fn barra_ferramentas(&mut self, ui: &mut Ui) -> Option<Acao> {
        if self.mover.is_some() {
            self.barra_do_mover(ui);
            return None;
        }
        if self.inbetween_em_uso() {
            self.barra_caminho(ui);
            return None;
        }
        if self.cam.escolhida {
            self.barra_da_camera(ui);
            return None;
        }
        if self.tw.prendendo {
            self.barra_prendendo(ui);
            return None;
        }
        if self.tween_escolhida() {
            self.barra_do_tween(ui);
            return None;
        }
        // Com uma seleção ativa, a barra mostra as ações dela (fora do canvas).
        if self.selecao.is_some() && matches!(self.ferramenta, Ferramenta::Laco | Ferramenta::Texto) && !self.tocando {
            return self.acoes_selecao(ui).map(Acao::Aviso);
        }
        if let Some((_, _, i)) = self.simbolo_escolhido() {
            self.barra_do_simbolo(ui, &i);
            return None;
        }
        let acao = None;
        let (mut r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::hover());
        if self.dentro_de_simbolo() {
            // OK: terminou de editar o symbol. Desenhando para uma camada Tweening, é o Animar; e,
            // enquanto não há nada desenhado, Usar symbol (relatório 4.1)
            let tween = self.desenhando_para_tween();
            let vazio = tween && self.selecao.is_none() && self.projeto.desenhos_vazios(&self.projeto.camadas);
            let texto = if vazio { "Usar symbol" } else if tween { t!("Animar") } else { "OK" };
            let l = if tween { 96.0 } else { 62.0 };
            let ok = Rect::from_min_max(pos2(r.max.x - l, r.min.y + 4.0), pos2(r.max.x, r.max.y - 4.0));
            r.max.x -= l + 10.0;
            let resp = ui.interact(ok, Id::unique("ok_simbolo"), Sense::click());
            ui.painter().rect_filled(ok, 22, if vazio { PAINEL_CLARO } else { DESTAQUE });
            ui.painter().text(ok.center(), Align2::CENTER_CENTER, crate::idioma::tr(texto), egui::FontId::proportional(if tween { 14.5 } else { 16.0 }), if vazio { TEXTO } else { SOBRE_DESTAQUE });
            self.linhas.lugares.botoes.insert("ok symbol", ok.center());
            if resp.clicked() && vazio {
                self.usar_symbol_no_tween();
                return None;
            }
            if resp.clicked() {
                self.terminar_simbolo();
                return None;
            }
        }
        // pílula da prévia: botões de 60 × 48 e o bloco Sálvia suave que desliza até a escolhida
        let n = FERRAMENTAS.len() as f32;
        let largura = (r.width() - 6.0).min(60.0 * n) + 6.0;
        let pilula = Rect::from_center_size(r.center(), vec2(largura, 54.0));
        ui.painter().rect_filled(pilula, CornerRadius::same(16), PAINEL_CLARO);
        let slot = (largura - 6.0) / n;
        let escolhida = FERRAMENTAS.iter().position(|(f, _)| *f == self.ferramenta).unwrap_or(0) as f32;
        let x = crate::movimento::animar(ui.ctx(), Id::unique("bloco_ferramenta"), escolhida, crate::movimento::d2());
        let bloco = Rect::from_min_size(pos2(pilula.min.x + 3.0 + slot * x, pilula.min.y + 3.0), vec2(slot, 48.0));
        ui.painter().rect_filled(bloco, CornerRadius::same(13), TINTA);
        for (i, (f, icone)) in FERRAMENTAS.into_iter().enumerate() {
            let sr = Rect::from_min_size(pos2(pilula.min.x + 3.0 + slot * i as f32, pilula.min.y + 3.0), vec2(slot, 48.0));
            let resp = ui.interact(sr, Id::unique(("ferramenta", i)), Sense::click());
            let ativa = self.ferramenta == f;
            let cor = if ativa { SOBRE_TINTA } else if resp.is_pointer_button_down_on() { TEXTO } else { TEXTO_FRACO };
            icones::desenhar(ui.painter(), icones::area(sr.center(), 26.0), icone, cor);
            if resp.clicked() {
                let agora = ui.input(|i| i.time);
                // Laço: dois toques rápidos = selecionar tudo do frame
                let duplo = f == Ferramenta::Laco && self.ultimo_toque_laco.is_some_and(|t| agora - t < 0.4);
                self.ultimo_toque_laco = (f == Ferramenta::Laco && !duplo).then_some(agora);
                if duplo {
                    self.painel_aberto = false;
                    self.ferramenta = Ferramenta::Laco;
                    if let Some(a) = self.selecionar_tudo() {
                        self.aviso_pendente = Some(a);
                    }
                } else if ativa {
                    self.painel_aberto = !self.painel_aberto;
                } else {
                    self.confirmar_selecao();
                    self.ferramenta = f;
                    self.painel_aberto = false;
                }
            }
        }
        acao
    }

    fn painel_opcoes(&mut self, ctx: &egui::Context) {
        let tela = ctx.content_rect();
        let topo = tela.min.y + 56.0 + 64.0;
        // à direita da barra rápida (que tem cor, tamanho e opacidade), sem cobri-la
        let x = (tela.min.x + 6.0 + cor::LARGURA_BARRA + 8.0).max(tela.center().x - 160.0);
        let largura = (tela.max.x - x - 8.0 - 32.0).min(288.0);
        egui::Area::new(Id::unique("painel_opcoes"))
            .fixed_pos(pos2(x, topo))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::NONE.fill(PAINEL).corner_radius(16).inner_margin(16).show(ui, |ui| {
                    ui.set_width(largura);
                    ui.spacing_mut().slider_width = (largura - 120.0).max(80.0);
                    match self.ferramenta {
                        Ferramenta::Pincel => {
                            let o = &mut self.pincel;
                            ui.add_enabled(!o.borda_dura, egui::Slider::new(&mut o.dureza, 0.0..=1.0).text(t!("Dureza")));
                            ui.add(egui::Slider::new(&mut o.estabilizador, 0..=10).text(t!("Estabilizador")))
                                .on_hover_text(t!("0 = desligado. Mais alto: o traço segue o dedo com atraso e fica mais liso."));
                            ui.checkbox(&mut o.borda_dura, t!("Borda dura (pixels secos, estilo pixel art)"));
                            ui.checkbox(&mut o.pressao_dedo, t!("Pressão por dedo"))
                                .on_hover_text(t!("A velocidade do dedo muda a espessura e o fim do traço afina. Os ajustes ficam nas Configurações do app."));
                            ui.checkbox(&mut o.pressao_no_tamanho, t!("Pressão da caneta muda o tamanho"));
                            ui.label(egui::RichText::new(t!("Toque e segure no desenho para pegar a cor.")).small().color(TEXTO_FRACO));
                        }
                        Ferramenta::Borracha => {
                            let o = &mut self.borracha;
                            ui.add_enabled(!o.borda_dura, egui::Slider::new(&mut o.dureza, 0.0..=1.0).text(t!("Dureza")));
                            ui.add(egui::Slider::new(&mut o.opacidade, 0.05..=1.0).text(t!("Força")));
                            ui.add(egui::Slider::new(&mut o.estabilizador, 0..=10).text(t!("Estabilizador")));
                            ui.checkbox(&mut o.borda_dura, t!("Borda dura (apaga pixels inteiros)"));
                        }
                        Ferramenta::Balde => {
                            ui.horizontal(|ui| {
                                ui.label(t!("Cor"));
                                self.botao_cor(ui, cor::AlvoCor::Balde, 36.0);
                            });
                            let o = &mut self.balde;
                            ui.add(egui::Slider::new(&mut o.tolerancia, 0..=100).text(t!("Tolerância")));
                            ui.add(egui::Slider::new(&mut o.fechar_lacunas, 0..=10).text(t!("Fechar lacunas (px)")));
                        }
                        Ferramenta::Laco => self.painel_opcoes_laco(ui),
                        Ferramenta::Texto => self.painel_opcoes_texto(ui),
                    }
                });
            });
    }

    /// Cartão do Onion skin (relatório seção 5): embaixo, sem tampar o desenho.
    fn janela_onion(&mut self, ctx: &egui::Context) {
        let antes = self.onion;
        let o = &mut self.onion;
        let folha = crate::movimento::folha(ctx, "onion", self.painel_onion, t!("Onion skin"), |ui, largura| {
            crate::pecas::linha_chave(ui, largura, t!("Ligado"), "", &mut o.ativo);
            let mut n = o.antes as f32;
            crate::pecas::linha_barra(ui, largura, t!("Antes"), &mut n, 0.0..=5.0, 1.0, |v| format!("{v:.0}"));
            o.antes = n as u8;
            let mut n = o.depois as f32;
            crate::pecas::linha_barra(ui, largura, t!("Depois"), &mut n, 0.0..=5.0, 1.0, |v| format!("{v:.0}"));
            o.depois = n as u8;
            crate::pecas::linha_barra(ui, largura, t!("Opacidade"), &mut o.opacidade, 0.05..=0.8, 0.05, |v| format!("{:.0}%", v * 100.0));
            let mut cores = usize::from(o.cor_antes.is_none());
            if crate::pecas::segmentos(ui, Id::unique("onion_cores"), largura, &[t!("Colorido"), t!("Cores originais")], &mut cores) {
                o.cor_antes = (cores == 0).then_some(ONION_ANTES);
                o.cor_depois = (cores == 0).then_some(ONION_DEPOIS);
            }
            if cores == 0 {
                // as duas cores, para ninguém precisar adivinhar
                let (r, _) = ui.allocate_exact_size(vec2(largura, 20.0), Sense::hover());
                let p = ui.painter();
                for (k, (nome, c)) in [(t!("antes"), ONION_ANTES), (t!("depois"), ONION_DEPOIS)].into_iter().enumerate() {
                    let x = r.min.x + 4.0 + k as f32 * 110.0;
                    p.circle_filled(pos2(x + 6.0, r.center().y), 6.0, Color32::from_rgb(c[0], c[1], c[2]));
                    p.text(pos2(x + 18.0, r.center().y), Align2::LEFT_CENTER, nome, egui::FontId::proportional(13.0), TEXTO_FRACO);
                }
            }
            let mut todas = !o.so_ativa;
            crate::pecas::linha_chave(ui, largura, t!("Todas as camadas"), t!("desligado, só a camada escolhida"), &mut todas);
            o.so_ativa = !todas;
            crate::pecas::linha_chave(ui, largura, t!("Emendar o fim no começo"), t!("no primeiro frame, mostra os últimos (ciclos)"), &mut o.emendar);
        });
        if folha.fechar {
            self.painel_onion = false;
        }
        if self.onion != antes {
            self.recompor = true;
        }
    }

    /// Depois de apagar com a lixeira: "Apagado · Desfazer" por 5 segundos.
    pub(super) fn mostrar_apagado(&mut self) {
        self.aviso_acao = Some((AvisoAcao::Apagado, self.agora + 5.0));
    }

    /// Liga ou desliga o onion; ao ligar, "Onion skin ligado · Ajustar" por alguns segundos.
    fn alternar_onion(&mut self) {
        self.onion.ativo = !self.onion.ativo;
        self.recompor = true;
        self.aviso_acao = self.onion.ativo.then_some((AvisoAcao::OnionLigado, self.agora + 4.0));
    }

    /// Os avisos com botão: "Onion skin ligado · Ajustar", "Fundo cortado · Mudar este",
    /// "Apagado · Desfazer".
    fn avisos_com_botao(&mut self, ctx: &egui::Context) {
        let agora = self.agora;
        if self.aviso_fundo_cortado {
            self.aviso_fundo_cortado = false;
            self.aviso_acao = Some((AvisoAcao::FundoCortado, agora + 5.0));
        }
        let cartao = self.painel_camadas || self.cartao_fundo || self.painel_onion || self.seletor_cor.is_some() || self.menu_aberto;
        let atual = self.aviso_acao.filter(|a| a.1 > agora && !self.trabalhando() && !cartao);
        if self.aviso_acao.is_some() && atual.is_none() {
            self.aviso_acao = None;
        }
        if let Some((_, ate)) = atual {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64((ate - agora).max(0.05)));
        }
        let qual = atual.map(|a| a.0).or(self.aviso_acao_ultimo);
        if atual.is_some() {
            self.aviso_acao_ultimo = atual.map(|a| a.0);
        }
        let Some(qual) = qual else { return };
        let (texto, botao) = match qual {
            AvisoAcao::OnionLigado => (t!("Onion skin ligado").to_string(), t!("Ajustar")),
            AvisoAcao::FundoCortado => (t!("Fundo cortado").to_string(), t!("Mudar este")),
            AvisoAcao::Apagado => (t!("Apagado").to_string(), t!("Desfazer")),
            AvisoAcao::Gravacao => (tf!("{nome} na timeline", nome = self.gravador.ultimo_nome), t!("Desfazer")),
        };
        if crate::movimento::aviso_com_botao(ctx, "editor", self.area_canvas, &texto, botao, atual.is_some()) {
            self.aviso_acao = None;
            match qual {
                AvisoAcao::OnionLigado => self.painel_onion = true,
                AvisoAcao::FundoCortado => {
                    if let Some(b) = self.projeto.background() {
                        self.escolher_camada(b);
                        (self.painel_camadas, self.camada_config) = (true, Some(b));
                    }
                }
                AvisoAcao::Apagado | AvisoAcao::Gravacao => self.desfazer(agora),
            }
        }
    }

    // ------------------------------------------------------------ canvas

    /// Lugar de um ponto da camada atual na tela.
    fn canvas_para_tela(&self, c: [f32; 2]) -> Pos2 {
        self.vista_da_camada(self.camada).tela(c)
    }

    fn atualizar_textura(&mut self, ctx: &egui::Context) {
        self.atualizar_onion_de_fora();
        if self.preparar_palco(ctx) {
            return;
        }
        let onion = (!self.tocando && !self.tira.em_movimento() && !self.linhas.em_movimento() && !self.caminho_aberto()).then_some(self.onion);
        let pedaco = self.pedaco_preciso(ctx);
        if pedaco != self.pedaco {
            (self.pedaco, self.recompor) = (pedaco, true);
        }
        // com Tweening, máscaras ou camadas que andam menos, a imagem depende do instante também
        let agora = (self.instante_na_tela(), self.camera_da_cena().then(|| self.pose_agora()), self.camada);
        if agora != self.montado {
            self.recompor |= self.projeto.camadas.iter().any(|c| c.tweening() || c.mascara.is_some() || !c.distancia.normal());
            self.montado = agora;
        }
        let imagem = |r: &Retangulo, px: &[u8]| ColorImage::from_rgba_unmultiplied([r.largura() as usize, r.altura() as usize], px);
        if self.recompor || self.textura.is_none() {
            // fora de tudo: um pixel só, para a textura existir
            let r = if pedaco.ret.vazio() { Retangulo::novo(pedaco.ret.x0, pedaco.ret.y0, pedaco.ret.x0 + 1, pedaco.ret.y0 + 1) } else { pedaco.ret };
            let img = imagem(&r, &self.compor(&r, onion));
            match &mut self.textura {
                Some(t) => t.set(img, pedaco.opcoes()),
                None => self.textura = Some(ctx.load_texture("canvas", img, pedaco.opcoes())),
            }
            self.recompor = false;
            self.montagens += 1;
            if let Some(t) = &mut self.traco {
                t.tirar_sujo();
            }
            self.sujo_extra = None;
        } else {
            let do_traco = self.traco.as_mut().map(|t| t.tirar_sujo()).unwrap_or_default();
            let sujo = do_traco.uniao(&self.sujo_extra.take().unwrap_or_default());
            let sujo = self.ret_na_cena(self.camada, sujo);
            if sujo.vazio() {
                return;
            }
            let r = pedaco.sujo(&sujo);
            if r.vazio() {
                return;
            }
            self.montagens += 1;
            let img = imagem(&r, &self.compor(&r, onion));
            if let Some(t) = &mut self.textura {
                t.set_partial([(r.x0 - pedaco.ret.x0) as usize, (r.y0 - pedaco.ret.y0) as usize], img, pedaco.opcoes());
            }
        }
    }

    /// `r` nos pixels da textura.
    fn compor(&self, r: &Retangulo, onion: Option<OpcoesOnion>) -> Vec<u8> {
        self.com_cena(onion, |cena| compor_reduzido(cena, r, self.pedaco.n))
    }

    /// A cena como está agora, com o traço e o que está sendo levado.
    fn com_cena<T>(&self, onion: Option<OpcoesOnion>, f: impl FnOnce(&Cena) -> T) -> T {
        let traco = self.traco.as_ref();
        let flut = self.flutuante_visivel();
        let previa_fn = move |x: i32, y: i32, base: [u8; 4]| {
            let mut px = traco.map(|t| t.aplicado(base, x, y)).unwrap_or(base);
            if let Some(f) = flut {
                let cima = f.amostrar(x, y);
                if cima[3] > 0 {
                    misturar(&mut px, cima, 1.0);
                }
            }
            px
        };
        let tem_previa = traco.is_some() || flut.is_some();
        let fantasmas = self.fantasmas();
        let muda = traco.map(|t| t.alcance()).unwrap_or_default().uniao(&flut.map(|f| f.ret_destino(&self.projeto.area())).unwrap_or_default());
        let levadas = self.levadas_agora();
        let cena = Cena {
            projeto: &self.projeto,
            frame: self.frame,
            instante: self.instante_na_tela(),
            exato: !self.tocando,
            camera: self.camera_da_cena().then(|| self.pose_agora()),
            so: None,
            levadas: levadas.as_ref().map(|(v, m)| (v.as_slice(), *m)),
            fantasma: (!self.tocando && self.mover.is_none()).then_some(self.camada),
            camada_ativa: self.camada,
            onion,
            fundo: true,
            previa: match &fantasmas {
                Some((c, _, f)) => Some((*c, f as clipbook_render::Previa)),
                None => tem_previa.then_some((self.camada, &previa_fn as clipbook_render::Previa)),
            },
            previa_em: Some(fantasmas.as_ref().map_or(muda, |f| f.1)),
            so_previa: fantasmas.is_some(),
            cache: Some(&self.simbolos.cache),
            imagem_de_fundo: self.fundo_do_simbolo(onion.is_some()),
        };
        f(&cena)
    }

    fn canvas(&mut self, ui: &mut Ui, agora: f64) -> Option<Acao> {
        let mut acao = None;
        let ctx = ui.ctx().clone();
        let area = ui.max_rect();
        self.area_canvas = area;
        if !self.cam.arrumou {
            self.cam.arrumou = true;
            if self.camera_da_cena() {
                self.ajustar_a_tela();
            }
        }
        let resp = ui.interact(area, Id::unique("canvas"), Sense::click_and_drag());
        // Segurar parado só serve ao conta-gotas do pincel e do balde. No resto, parar um pouco com o
        // dedo numa alça, no pivô ou na câmera não pode soltar o que ele pegou.
        let puxa = self.inbetween_em_uso() || self.agulha_livre() || self.mover.is_some() || matches!(self.ferramenta, Ferramenta::Laco | Ferramenta::Texto);
        if puxa && resp.is_pointer_button_down_on() {
            pegar::toque_sem_limite(&ctx, true);
        }
        // encostar no desenho segura a timeline: nada pode mudar de frame embaixo do dedo
        if resp.is_pointer_button_down_on() && (self.tira.em_movimento() || self.linhas.andando()) {
            self.tira.desliza.parar();
            self.linhas.parar();
            self.folheando = None;
            self.recompor = true;
        }
        if resp.clicked() || resp.drag_started() {
            self.painel_aberto = false;
        }

        // --- Dedos na tela (Android). Com 2 ou mais, é gesto: o traço começado some.
        let mut dedo_novo = None;
        let mut tomado = false; // o sistema ficou com o dedo (gesto de voltar): nada do que ele fez vale
        ctx.input(|i| {
            for e in &i.events {
                if let egui::Event::Touch { id, phase, .. } = e {
                    match phase {
                        egui::TouchPhase::Start => {
                            self.dedos.insert(id.0);
                            dedo_novo = Some(id.0);
                        }
                        egui::TouchPhase::End | egui::TouchPhase::Cancel => {
                            self.dedos.remove(&id.0);
                            tomado |= *phase == egui::TouchPhase::Cancel;
                        }
                        egui::TouchPhase::Move => {}
                    }
                }
            }
        });
        if (self.dedos.len() >= 2 || tomado) && !self.toque_bloqueado {
            self.toque_bloqueado = true;
            if self.traco.take().is_some() {
                self.recompor = true;
            }
            self.laco.clear();
            self.arrasto_sel = None;
            self.largar_simbolo();
            self.largar_camera();
            self.largar_regua();
            self.largar_mover();
        }

        // --- Gestos de dois/três dedos: navegar; toque rápido = desfazer/refazer
        let multi = ctx.multi_touch();
        // com a câmera, há muito mais cena para ver de longe
        let limites = (if self.projeto.camera_ligada().is_some() { 0.02 } else { 0.3 }, ZOOM_DE_PERTO);
        if let Some(m) = multi {
            if m.num_touches >= 2 {
                if let Some(t) = self.traco.take() {
                    drop(t); // descarta o traço começado pelo primeiro dedo
                    self.recompor = true;
                }
                self.laco.clear();
                self.arrasto_sel = None;
                self.largar_simbolo();
                if self.cam.escolhida && self.cam.visor {
                    self.camera_com_dois_dedos(m.center_pos, m.translation_delta, m.zoom_delta, m.rotation_delta);
                } else if !self.pela_camera() {
                    let zoom_novo = (self.zoom * m.zoom_delta).clamp(limites.0, limites.1);
                    let fator = zoom_novo / self.zoom;
                    // girar com dois dedos; perto de 0/90/180/270° "gruda" no ângulo reto
                    self.rotacao_livre = normalizar_angulo(self.rotacao_livre + m.rotation_delta);
                    let rot_nova = ima_rotacao(self.rotacao_livre);
                    let giro = rot_nova - self.rotacao;
                    // o ponto entre os dedos fica parado: gira e escala o centro em volta dele
                    let centro = area.center() + self.deslocamento;
                    let v = girar(centro - m.center_pos, giro) * fator;
                    self.deslocamento = m.center_pos + v + m.translation_delta - area.center();
                    self.zoom = zoom_novo;
                    self.rotacao = rot_nova;
                }
                let g = self.gesto.get_or_insert(Gesto { inicio: agora, max_dedos: 0, movimento: 0.0 });
                g.max_dedos = g.max_dedos.max(m.num_touches);
                g.movimento += m.translation_delta.length() + (m.zoom_delta - 1.0).abs() * 200.0 + m.rotation_delta.abs() * 100.0;
            }
        } else if let Some(g) = self.gesto.take() {
            if agora - g.inicio < 0.35 && g.movimento < 12.0 {
                self.largar_camera();
                if g.max_dedos == 2 {
                    self.desfazer(agora);
                } else if g.max_dedos >= 3 {
                    self.refazer(agora);
                }
            }
        }
        // Roda do mouse / pinça do touchpad (desktop)
        if resp.hovered() && multi.is_none() {
            let (zoom, rolar) = ctx.input(|i| (i.zoom_delta(), i.smooth_scroll_delta));
            if self.cam.escolhida && self.cam.visor {
                if zoom != 1.0 || rolar != Vec2::ZERO {
                    self.camera_com_dois_dedos(area.center(), rolar, zoom, 0.0);
                }
            } else if !self.pela_camera() {
                if zoom != 1.0 {
                    self.zoom = (self.zoom * zoom).clamp(limites.0, limites.1);
                }
                self.deslocamento += rolar;
            }
        }

        // os dedos e as alças trabalham nos pontos da camada, mesmo quando ela anda menos que a cena
        let da_cena = self.vista();
        let na_cena = move |p: Pos2| da_cena.cena(p);
        let vista = self.vista_da_camada(self.camada);
        let escala = vista.escala_da_camada();
        let para_canvas = move |p: Pos2| vista.cena(p);
        let para_tela = move |c: [f32; 2]| vista.tela(c);
        let navegando = self.gesto.is_some() || self.toque_bloqueado;
        if self.dedos.is_empty() && multi.is_none() {
            self.toque_bloqueado = false;
        }
        if self.traco.is_none() {
            self.dedo_traco = dedo_novo.or_else(|| self.dedos.first().copied());
        }

        // --- Ferramentas
        if self.inbetween_em_uso() {
            self.usar_caminho(&ctx, &resp, navegando, &para_canvas, &para_tela);
        } else if self.cam.escolhida {
            if !navegando && !self.tocando {
                self.usar_camera(&ctx, &resp, &da_cena);
            }
        } else if self.mover.is_some() {
            if !navegando && !self.tocando {
                self.usar_mover(&ctx, &resp, &na_cena, &move |c: [f32; 2]| da_cena.tela(c));
            }
        } else if self.tween_escolhida() && !self.conta_gotas_ativo {
            if !navegando && !self.tocando {
                self.usar_tween(&ctx, &resp, &para_canvas, &para_tela);
            }
        } else if !navegando && !self.tocando {
            let camada_travada = self.projeto.camadas[self.camada].travada;
            let conta_gotas_pedido = (resp.long_touched() || resp.secondary_clicked()) && self.selecao.is_none() && self.laco.is_empty();
            if self.conta_gotas_ativo {
                // conta-gotas do seletor de cor: o toque só escolhe a cor
                if resp.clicked() || resp.drag_stopped() {
                    if let Some(pos) = resp.interact_pointer_pos() {
                        let c = na_cena(pos);
                        if let Some(cor) = self.cor_no_ponto(c) {
                            self.cor_do_conta_gotas(cor);
                        }
                    }
                }
            } else if conta_gotas_pedido && matches!(self.ferramenta, Ferramenta::Pincel | Ferramenta::Balde) {
                if let Some(pos) = resp.interact_pointer_pos() {
                    let c = na_cena(pos);
                    if let Some(cor) = self.cor_no_ponto(c) {
                        self.pincel.cor = cor;
                        self.balde.cor = cor;
                        self.traco = None;
                        self.recompor = true;
                        acao = Some(Acao::Aviso(t!("Cor copiada").into()));
                    }
                }
            } else if camada_travada && self.ferramenta == Ferramenta::Laco {
                // as outras camadas continuam com os symbols à mão
                self.usar_simbolo(&ctx, &resp, &para_canvas, &para_tela);
            } else if camada_travada && (resp.drag_started() || resp.clicked()) && self.ferramenta != Ferramenta::Laco {
                acao = Some(Acao::Aviso(t!("Esta camada está travada").into()));
            } else if !camada_travada {
                if ferramenta_pinta(self.ferramenta) && (resp.clicked() || resp.drag_started()) {
                    if let Some(m) = ctx.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos()) {
                        self.dica_de_simbolo(para_canvas(m));
                    }
                }
                match self.ferramenta {
                    Ferramenta::Pincel | Ferramenta::Borracha => {
                        if self.traco.is_some() || !self.usar_regua(&ctx, &resp, &para_canvas, 1.0 / escala as f64) {
                            self.usar_pincel(&ctx, &resp, para_canvas, agora);
                        }
                    }
                    Ferramenta::Balde => {
                        if resp.clicked() {
                            if let Some(pos) = resp.interact_pointer_pos() {
                                let c = para_canvas(pos);
                                self.usar_balde(c, agora);
                            }
                        }
                    }
                    Ferramenta::Laco | Ferramenta::Texto => {
                        if let Some(a) = self.usar_selecao(&ctx, &resp, &para_canvas, &para_tela) {
                            acao = Some(Acao::Aviso(a));
                        }
                    }
                }
            }
        }

        if self.cam.na_mao() && multi.is_none() && self.dedos.is_empty() && !ctx.input(|i| i.pointer.any_down()) {
            self.firmar_camera();
        }
        // a câmera pode ter andado neste quadro
        let vista = self.vista();
        let para_tela = move |c: [f32; 2]| vista.tela(c);
        let da_camada = self.vista_da_camada(self.camada);
        let na_camada = move |c: [f32; 2]| da_camada.tela(c);
        self.atualizar_textura(&ctx);
        let p = ui.painter_at(area);
        let (w, h) = (self.projeto.largura as f32, self.projeto.altura as f32);
        let cantos = [para_tela([0.0, 0.0]), para_tela([w, 0.0]), para_tela([w, h]), para_tela([0.0, h])];
        if self.pela_camera() {
            let r = self.moldura_da_tela();
            Self::sombra_do_quadro(&p, [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()]);
            self.pintar_cena(&p.with_clip_rect(p.clip_rect().intersect(r)), &vista);
        } else {
            if self.projeto.camera_ligada().is_none() {
                Self::sombra_do_quadro(&p, cantos);
            }
            self.pintar_cena(&p, &vista);
        }
        self.desenhar_camera(&p, &vista);
        self.desenhar_mascara(&p, &para_tela);
        self.desenhar_grade(&p, vista.escala, &para_tela);
        // Cursor do pincel (desktop)
        self.desenhar_caminho(&p, &na_camada);
        if let (Some(pos), true) = (resp.hover_pos(), !self.agulha_livre() && self.mover.is_none() && !self.inbetween_em_uso() && matches!(self.ferramenta, Ferramenta::Pincel | Ferramenta::Borracha)) {
            let t = if self.ferramenta == Ferramenta::Pincel { self.pincel.tamanho } else { self.borracha.tamanho };
            p.circle_stroke(pos, (t * escala / 2.0).max(2.0), Stroke::new(1.0, Color32::from_gray(120)));
        }
        self.desenhar_regua(&p, &na_camada, 1.0 / escala as f64);
        self.desenhar_selecao(&p, &na_camada, agora);
        self.desenhar_tween(&p, &na_camada);
        self.desenhar_simbolo(&p, &na_camada);
        self.desenhar_mover(&p, &para_tela);
        self.linhas.lugares.canvas = Rect::from_min_max(cantos[0], cantos[2]);
        acao
    }

    /// O instante que aparece. Folheando com uma camada normal, os symbols de Tweening andam lisos.
    fn instante_na_tela(&self) -> f64 {
        self.folheando.filter(|_| !self.tocando && !self.agulha_livre()).map_or_else(|| self.instante(), |t| t.clamp(0.0, self.projeto.duracao() as f64 - 1.0))
    }

    /// A cor que está na tela, num ponto da cena.
    fn cor_no_ponto(&self, c: Pos2) -> Option<[u8; 4]> {
        let (x, y) = (c.x.floor() as i32, c.y.floor() as i32);
        if !self.projeto.area().contem(x, y) {
            return None;
        }
        let cena = Cena { instante: self.instante(), camera: self.camera_da_cena().then(|| self.pose_agora()), cache: Some(&self.simbolos.cache), ..Cena::simples(&self.projeto, self.frame) };
        compor_reduzido(&cena, &Retangulo::novo(x, y, x + 1, y + 1), 0).try_into().ok()
    }

    fn usar_pincel(&mut self, ctx: &egui::Context, resp: &egui::Response, para_canvas: impl Fn(Pos2) -> Pos2, agora: f64) {
        let (modo, opcoes) = match self.ferramenta {
            Ferramenta::Borracha => (Modo::Apagar, self.borracha),
            _ => (Modo::Pintar, self.pincel),
        };
        // Pontos que chegaram neste quadro (traço mais liso que só a posição final).
        // No celular, só os do dedo que começou o traço (outro dedo não pode virar uma
        // linha ligando os dois). No PC, o mouse. Só a caneta informa pressão.
        let (pontos, pressao) = ctx.input(|i| {
            let mut pts = Vec::new();
            let mut pressao = None;
            let toque = i.events.iter().any(|e| matches!(e, egui::Event::Touch { .. }));
            for e in &i.events {
                match e {
                    egui::Event::PointerMoved(p) if !toque => pts.push(*p),
                    egui::Event::Touch { id, pos, force, .. } if self.dedo_traco.is_none_or(|d| d == id.0) => {
                        pressao = force.or(pressao);
                        pts.push(*pos);
                    }
                    _ => {}
                }
            }
            if pts.is_empty() {
                pts.extend(i.pointer.interact_pos());
            }
            (pts, pressao)
        });
        // Num engasgo, o toque inteiro chega num quadro só e vale onde o dedo terminou: puxar a
        // linha do tempo viraria um risco. O que conta é onde ele encostou.
        let mut na_regua = None;
        let encostou_aqui = ctx.input(|i| i.pointer.press_origin()).is_none_or(|p| resp.rect.contains(p));
        if self.traco.is_none() && encostou_aqui && (resp.drag_started() || (resp.is_pointer_button_down_on() && !resp.dragged())) {
            // quantos pixels do canvas vale um ponto da tela
            let px = (para_canvas(pos2(0.0, 0.0)) - para_canvas(pos2(1000.0, 0.0))).length() / 1000.0;
            let origem = ctx.input(|i| i.pointer.press_origin()).or(pontos.first().copied()).map(&para_canvas);
            na_regua = origem.and_then(|o| self.comecar_na_regua([o.x as f64, o.y as f64], px as f64));
            // a régua já é lisa: estabilizar arredondaria os cantos
            let opcoes = if na_regua.is_some() { OpcoesPincel { estabilizador: 0, ..opcoes } } else { opcoes };
            let mut t = Traco::novo(self.projeto.area(), modo, opcoes);
            if modo == Modo::Pintar && opcoes.pressao_dedo && pressao.is_none() {
                t = t.com_dedo(self.pressao_dedo, 1.0 / px.max(1e-4));
            }
            self.traco = Some(t);
            self.inicio_traco = agora;
        }
        let terminou = resp.drag_stopped() || resp.clicked() || (self.traco.is_some() && !resp.is_pointer_button_down_on() && !resp.dragged());
        // O traço só existe se começou no canvas, então todo ponto deste quadro é dele,
        // inclusive quando o dedo encosta, anda e solta dentro de um quadro só (risco rápido).
        if self.traco.is_some() {
            let pontos: Vec<_> = pontos.into_iter().map(|p| para_canvas(p)).map(|c| (c.x, c.y)).collect();
            let mut pontos = self.pela_regua(pontos);
            if let Some(p) = na_regua {
                pontos.insert(0, (p[0] as f32, p[1] as f32));
            }
            let t = self.traco.as_mut().unwrap();
            if t.usa_dedo() {
                t.quadro_dedo(&pontos, ((agora - self.inicio_traco) * 1000.0) as f32, terminou);
                if t.ponta_viva() {
                    ctx.request_repaint(); // dedo parado: a ponta vai enchendo
                }
            } else {
                for (x, y) in pontos {
                    t.ponto(x, y, pressao.unwrap_or(1.0));
                }
            }
        }
        if terminou {
            if let Some(mut t) = self.traco.take() {
                let c = self.camada;
                let sem_desenho = self.celula_atual().is_none_or(|i| self.projeto.camadas[c].celulas[i].desenho.is_none());
                // fora do papel nada muda (senão o frame de um symbol ganharia um desenho vazio)
                if !t.terminar() || (sem_desenho && t.modo == Modo::Apagar) {
                    self.recompor = true;
                    return;
                }
                let frame = self.frame;
                self.historico.abrir_grupo();
                let (_, id) = self.historico.estrutura(&mut self.projeto, |p| p.preparar_para_desenhar(c, frame));
                self.mudou_estrutura(agora);
                let d = self.projeto.desenhos.get_mut(&id).unwrap();
                let antes = d.clone();
                if t.finalizar(d).is_some() && self.historico.pixels(id, &antes, d) {
                    self.mudou_desenho(id, agora);
                }
                self.historico.fechar_grupo();
                self.recompor = true;
            }
        }
    }

    fn usar_balde(&mut self, c: Pos2, agora: f64) {
        let (x, y) = (c.x.floor() as i32, c.y.floor() as i32);
        let ca = self.camada;
        let frame = self.frame;
        if !self.projeto.area().contem(x, y) {
            return;
        }
        let Some(regiao) = self.regiao_do_balde(x, y) else {
            self.aviso_pendente = Some(t!("Aqui o balde não tem onde parar. Toque dentro da câmera ou de um desenho.").into());
            return;
        };
        self.historico.abrir_grupo();
        let (_, id) = self.historico.estrutura(&mut self.projeto, |p| p.preparar_para_desenhar(ca, frame));
        self.mudou_estrutura(agora);
        let referencia = self.projeto.desenhos[&id].clone();
        let d = self.projeto.desenhos.get_mut(&id).unwrap();
        if preencher(d, &referencia, &regiao, x, y, &self.balde).is_some() && self.historico.pixels(id, &referencia, d) {
            self.mudou_desenho(id, agora);
            self.recompor = true;
        }
        self.historico.fechar_grupo();
    }

    /// Até onde o balde pode ir: o canvas, a câmera e o que já está desenhado na camada.
    fn regiao_do_balde(&self, x: i32, y: i32) -> Option<Retangulo> {
        let p = &self.projeto;
        let mut r = p.canvas();
        if p.camera_ligada().is_some() {
            r = r.uniao(&self.pose_agora().caixa(p.tamanho()));
            if let Some(i) = self.celula_atual() {
                if let Some(c) = p.camadas[self.camada].celulas[i].imagem().and_then(|(id, d)| Some(p.desenhos.get(&id)?.caixa()?.mover(d))) {
                    r = r.uniao(&c);
                }
            }
            r = r.cortar(&p.area());
        }
        // uma cena enorme: só em volta do toque, para caber na memória
        let perto = |r: &Retangulo| r.cortar(&Retangulo::novo(x - 3000, y - 3000, x + 3000, y + 3000));
        let r = if r.pixels() > 36_000_000 { perto(&r) } else { r };
        r.contem(x, y).then_some(r)
    }

    // ------------------------------------------------------------ timeline

    fn timeline(&mut self, ui: &mut Ui, agora: f64) {
        let _ = ui.ctx();
        // Fileira de play
        ui.horizontal(|ui| {
            ui.set_height(40.0);
            ui.spacing_mut().item_spacing.x = 0.0;
            let largura = ui.available_width();
            let lado = 40.0;
            let cor = if self.projeto.audios.is_empty() { TEXTO } else { DESTAQUE };
            let livre = self.mover.is_none();
            if icones::botao(ui, Icone::Musica, lado, cor, livre && !self.dentro_de_simbolo()).on_hover_text(t!("Áudio")).clicked() {
                if self.layout == Layout::Avancado {
                    self.abrir_linhas(true); // o áudio fica junto com as camadas
                } else if self.projeto.audios.is_empty() {
                    // sem áudio ainda: direto para gravar ou escolher um arquivo
                    self.painel_audio = true;
                    self.abrir_escolha_audio(None);
                } else {
                    self.painel_audio = !self.painel_audio;
                }
            }
            let avancado = self.layout == Layout::Avancado;
            ui.add_space((largura / 2.0 - lado * 2.5 - lado - if avancado { 20.0 } else { 0.0 }).max(0.0));
            if icones::botao(ui, Icone::Inicio, lado, TEXTO, true).clicked() {
                self.ir_para(0);
            }
            let play = if self.tocando { Icone::Pausa } else { Icone::Play };
            if icones::botao(ui, play, lado, TEXTO, true).clicked() {
                self.tocando = !self.tocando;
                self.acumulado = 0.0;
                self.recompor = true;
            }
            if icones::botao(ui, Icone::Fim, lado, TEXTO, true).clicked() {
                let d = self.projeto.duracao();
                self.ir_para(d - 1);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if avancado && livre && !self.tween_escolhida() {
                    self.botao_do_menu(ui);
                }
                if icones::botao(ui, Icone::Camadas, lado, TEXTO, livre).clicked() {
                    self.painel_camadas = !self.painel_camadas;
                }
                let cor = if self.onion.ativo { DESTAQUE } else { TEXTO };
                let r = icones::botao(ui, Icone::Onion, lado, cor, true).on_hover_text(t!("Onion skin (segure para ajustar)"));
                if r.clicked() {
                    self.alternar_onion();
                }
                if r.long_touched() || r.secondary_clicked() {
                    self.painel_onion = true;
                }
                ui.label(
                    egui::RichText::new(format!("{} / {}", self.frame + 1, self.projeto.duracao())).color(TEXTO_FRACO).size(13.0),
                );
            });
        });

        // Tira de frames (folhear com o triângulo fixo no meio)
        let camada = self.camada;
        let atual = self.celula_atual();
        let (menu_acao, novo_frame) = self.tira_frames(ui, agora);
        self.rolar_para_atual = false;
        let limites = |ed: &Self, i: usize| {
            let c = &ed.projeto.camadas[camada];
            let ini = c.inicio_da_celula(i);
            (ini, ini + c.celulas[i].exposicao as u32)
        };

        if self.layout == Layout::Avancado {
            // só na camada atual
            if novo_frame {
                if self.projeto.camadas[camada].travada {
                    self.aviso_pendente = Some(tf!("A camada {} está travada", self.projeto.camadas[camada].nome));
                    return;
                }
                let i = atual.map_or(self.projeto.camadas[camada].celulas.len(), |a| self.projeto.camadas[camada].bloco(a).end);
                self.estrutura(agora, |p| p.camadas[camada].celulas.insert(i, clipbook_nucleo::Celula::vazia(1)));
                self.ir_para(self.projeto.camadas[camada].inicio_da_celula(i));
            }
            let ctx = ui.ctx().clone();
            self.menu_das_linhas(&ctx, agora);
            return;
        }

        // Iniciante: as funções de frame valem para todas as camadas
        if novo_frame {
            let f = atual.map_or(self.frame + 1, |i| limites(self, i).1);
            self.estrutura(agora, |p| p.inserir_vazio_em_todas(f));
            self.ir_para(f);
        }
        if let Some((i, chave)) = menu_acao {
            self.acao_frame(camada, i, chave);
        }
    }

    /// Ações do menu do frame no Iniciante, em todas as camadas.
    fn acao_frame(&mut self, camada: usize, i: usize, chave: &str) {
        let agora = self.agora;
        let c = &self.projeto.camadas[camada];
        let exp = c.celulas[i].exposicao;
        let (ini, fim) = (c.inicio_da_celula(i), c.inicio_da_celula(i) + exp as u32);
        let (mut ir, mut aviso) = (None, None);
        self.estrutura(agora, |p| match chave {
            "mais" => drop(p.exposicao_em_todas(camada, i, exp.saturating_add(1))),
            "menos" => aviso = p.exposicao_em_todas(camada, i, exp.saturating_sub(1)).err().map(|n| tira::texto_sem_encurtar(&n)),
            "duplicar" => {
                p.duplicar_em_todas(ini, fim);
                ir = Some(fim);
            }
            "vincular" => {
                p.vincular_em_todas(fim - 1);
                ir = Some(fim);
            }
            "antes" => {
                p.inserir_vazio_em_todas(ini);
                ir = Some(ini);
            }
            "depois" => {
                p.inserir_vazio_em_todas(fim);
                ir = Some(fim);
            }
            "apagar" => aviso = p.apagar_em_todas(ini, fim).err().map(|n| tf!("A camada {n} está travada", n = n)),
            _ => {}
        });
        if let Some(f) = ir {
            self.ir_para(f);
        }
        if aviso.is_some() {
            self.aviso_pendente = aviso;
        }
    }

    /// Usado pelo roteiro de teste.
    pub fn desfazer_agora(&mut self) {
        let agora = self.agora;
        self.desfazer(agora);
    }

    pub fn refazer_agora(&mut self) {
        let agora = self.agora;
        self.refazer(agora);
    }

    pub fn usar_ferramenta(&mut self, f: Ferramenta) {
        self.confirmar_selecao();
        self.cam.fechar();
        self.ferramenta = f;
    }

    /// Usado pelo roteiro de teste: escreve um texto como se fosse digitado.
    pub fn escrever_texto(&mut self, texto: &str, centro: [f32; 2]) {
        self.ferramenta = Ferramenta::Texto;
        self.abrir_camada_conteudo(t!("Texto"));
        self.edicao_texto = Some(selecao::EdicaoTexto { texto: texto.into(), centro, focar: false });
        self.atualizar_texto(texto, centro);
    }

    /// Roteiro: 1 = perspectiva com o topo apertado, 2 = malha com o meio puxado, 0 = volta ao normal.
    pub fn deformar_teste(&mut self, modo: u8) {
        self.mexer_selecao(|f| {
            f.restaurar();
            let c = f.cantos();
            match modo {
                1 => {
                    f.iniciar_perspectiva();
                    let meio = (c[0][0] + c[1][0]) / 2.0;
                    f.mover_ponto(0, [meio - (meio - c[0][0]) * 0.3, c[0][1] + 20.0]);
                    f.mover_ponto(1, [meio + (c[1][0] - meio) * 0.3, c[1][1] + 20.0]);
                }
                2 => {
                    f.iniciar_malha(4);
                    let p = f.pontos_controle();
                    for i in [5, 6, 9, 10] {
                        f.mover_ponto(i, [p[i][0] + 60.0, p[i][1] - 40.0]);
                    }
                }
                _ => {}
            }
        });
    }

    pub fn abrir_menu_teste(&mut self, pagina: Option<&str>) {
        self.menu_aberto = pagina.is_some();
        self.menu_pagina = match pagina {
            Some("grade") => menu::Pagina::Grade,
            Some("frames") => menu::Pagina::Frames,
            Some("projeto") => menu::Pagina::Projeto,
            Some("biblioteca") => menu::Pagina::Biblioteca,
            _ => menu::Pagina::Lista,
        };
        if pagina == Some("grade") {
            self.grade.ativa = true;
        }
    }

    /// Imagem (PNG/JPG) vira uma seleção no frame atual, para posicionar e confirmar.
    pub fn adicionar_imagem(&mut self, bytes: &[u8]) -> String {
        self.cancelar_inbetween();
        self.cam.fechar();
        let d = match arquivo::imagem_decodificar(bytes) {
            Ok(d) => d,
            Err(e) => return tf!("Não consegui abrir a imagem: {e}", e = e),
        };
        // a imagem vai para uma camada só dela
        let limite = self.abrir_camada_conteudo(t!("Imagem"));
        if self.projeto.camadas[self.camada].travada {
            return t!("Esta camada está travada").into();
        }
        self.ferramenta = Ferramenta::Laco;
        self.painel_aberto = false;
        let (w, h) = (d.largura, d.altura);
        let mut f = Flutuante::novo(d.px(), w, h, 0.0, 0.0);
        let pose = self.pose_agora();
        f.centro = [pose.c[0] as f32, pose.c[1] as f32];
        // grande demais: começa reduzida para caber no canvas (ou na câmera)
        let caber = (self.projeto.largura as f32 / w as f32).min(self.projeto.altura as f32 / h as f32) / pose.z as f32;
        if caber < 1.0 {
            f.escala = [caber; 2];
        }
        self.nova_selecao(f, Retangulo::default(), None);
        self.recompor = true;
        limite.unwrap_or_else(|| t!("Imagem numa camada nova. Arraste para posicionar e toque em OK.").into())
    }

    pub fn ligar_onion_teste(&mut self) {
        (self.onion.ativo, self.recompor) = (!self.onion.ativo, true);
    }

    pub fn abrir_opcoes_camada_teste(&mut self) {
        self.camada_config = Some(self.camada);
    }

    pub fn abrir_seletor_cor_teste(&mut self, abrir: bool) {
        if abrir {
            self.abrir_seletor_cor(cor::AlvoCor::Pincel);
        } else {
            self.seletor_cor = None;
        }
    }

    /// Botão das setas: o canvas (ou a câmera) fica reto e no meio. Só a vista muda.
    pub fn ajustar_a_tela(&mut self) {
        self.cam.visor = false;
        (self.zoom, self.rotacao, self.deslocamento) = self.vista_ajustada();
        self.rotacao_livre = self.rotacao;
    }

    /// Roteiro de teste: gira a vista (graus), como o gesto de dois dedos.
    pub fn girar_teste(&mut self, graus: f32) {
        self.rotacao_livre = graus.to_radians();
        self.rotacao = ima_rotacao(self.rotacao_livre);
    }

    pub fn abrir_painel_pincel(&mut self) {
        self.ferramenta = Ferramenta::Pincel;
        self.painel_aberto = true;
    }

    /// Roteiro de teste: cria uma camada por cima, com pincel laranja grosso.
    pub fn refazer_tudo_teste(&mut self) {
        self.mudou_estrutura(self.agora);
        self.simbolos.limpar();
        self.ir_para(0);
    }

    pub fn nova_camada_teste(&mut self) {
        let agora = self.agora;
        let mut nova = 0;
        self.estrutura(agora, |p| nova = p.nova_camada());
        self.camada = nova;
        self.ferramenta = Ferramenta::Pincel;
        self.pincel.cor = [255, 122, 61, 255];
        self.pincel.tamanho = 40.0;
    }

    /// Roteiro de teste: muda o modo da camada atual (passa pelo desfazer, como no painel).
    pub fn definir_modo_teste(&mut self, modo: ModoMistura) {
        let (agora, c) = (self.agora, self.camada);
        self.estrutura(agora, |p| p.camadas[c].modo = modo);
    }

    /// Desenhando ou tocando: as transições ficam paradas.
    pub fn trabalhando(&self) -> bool {
        self.traco.is_some() || self.tocando
    }

    pub fn abrir_fundo_teste(&mut self, aberto: bool) {
        self.cartao_fundo = aberto;
    }

    pub fn cortar_fundo_teste(&mut self, frame: u32) {
        self.ir_para(frame);
        self.cortar_fundo_na_agulha();
    }

    pub fn fechar_painel_teste(&mut self) {
        self.painel_aberto = false;
    }

    /// Roteiro: + → Tweening, já desenhando (ou sai dele, com o que foi desenhado).
    pub fn tweening_teste(&mut self, entrar: bool) {
        if entrar {
            self.layout = crate::configuracoes::Layout::Avancado;
            self.escolher_camada(self.projeto.camadas.len() - 1);
            self.pedir_tweening();
            // um risco no lugar, para o Animar aparecer
            let (c, f) = (self.camada, self.frame);
            let (_, id) = self.historico.estrutura(&mut self.projeto, |p| p.preparar_para_desenhar(c, f));
            let d = self.projeto.desenhos.get_mut(&id).unwrap();
            for y in 300..360 {
                for x in 500..620 {
                    d.por(x, y, [242, 179, 94, 255]);
                }
            }
            self.mudou_desenho(id, self.agora);
        } else {
            self.animar_com_nome(None);
        }
    }

    pub fn sair_de_dentro_teste(&mut self) {
        while self.sair_do_simbolo() {}
    }

    /// Roteiro: o cartão do nome, depois do Animar.
    pub fn nome_do_animado_teste(&mut self) {
        self.terminar_simbolo();
    }

    /// Roteiro: dentro do symbol de uma Tweening que anda, com o onion ligado, e o zoom dado.
    pub fn dentro_com_onion_teste(&mut self, zoom: f32) {
        if !self.dentro_de_simbolo() {
            let f = self.frame;
            self.ir_para(f + 2);
            self.mudar_simbolo(|i| i.p[0] += 500.0);
            self.firmar_simbolo();
            self.ir_para(f + 1);
            self.onion.ativo = true;
            self.abrir_escolhido();
        }
        if zoom > 1.0 {
            // a ponta do risco no meio da tela
            self.zoom = zoom.min(ZOOM_DE_PERTO);
            let m = self.vista().tela([500.0, 300.0]) - self.area_canvas.center();
            self.deslocamento -= m;
        }
    }

    /// Roteiro: um rosto parado na cena, com uma boca que é um Clipe. `dentro` = editando o rosto,
    /// com o Mais da boca aberto; senão, a cena no frame `f`.
    pub fn clipe_teste(&mut self, dentro: bool, f: u32) {
        self.sair_de_dentro_teste();
        if !self.projeto.simbolos.iter().any(|s| s.nome == "rosto") {
            let bola = |p: &Projeto, r: [f64; 2], cor: [u8; 4]| {
                let mut d = p.desenho_vazio();
                let c = [p.largura as i32 / 2, p.altura as i32 / 2 + if r[0] < 200.0 { 90 } else { 0 }];
                for y in -(r[1] as i32)..=r[1] as i32 {
                    for x in -(r[0] as i32)..=r[0] as i32 {
                        if (x as f64 / r[0]).powi(2) + (y as f64 / r[1]).powi(2) <= 1.0 {
                            d.por(c[0] + x, c[1] + y, cor);
                        }
                    }
                }
                d
            };
            let celulas = [12.0, 45.0, 80.0].map(|a| {
                let d = bola(&self.projeto, [110.0, a], [120, 20, 40, 255]);
                clipbook_nucleo::Celula::com(self.projeto.adicionar_desenho(d), 1)
            });
            let mut boca = self.projeto.camada_de_um_frame(clipbook_nucleo::Celula::vazia(1));
            boca[0].celulas = celulas.to_vec();
            let boca = self.projeto.adicionar_simbolo("boca aberta", boca);
            let cara = bola(&self.projeto, [300.0, 300.0], [250, 205, 120, 255]);
            let cara = self.projeto.adicionar_desenho(cara);
            let i = clipbook_nucleo::Instancia { modo: clipbook_nucleo::ModoSimbolo::Clipe, parar: true, ..clipbook_nucleo::Instancia::nova(boca, self.projeto.centro_do_simbolo(boca)) };
            let rosto = self.projeto.camada_de_um_frame(clipbook_nucleo::Celula { simbolos: vec![i], ..clipbook_nucleo::Celula::com(cara, 1) });
            let rosto = self.projeto.adicionar_simbolo("rosto", rosto);
            let c = self.projeto.nova_camada();
            let i = clipbook_nucleo::Instancia { modo: clipbook_nucleo::ModoSimbolo::Parado, ..clipbook_nucleo::Instancia::nova(rosto, self.projeto.centro_do_simbolo(rosto)) };
            self.projeto.camadas[c].celulas = vec![clipbook_nucleo::Celula { simbolos: vec![i], ..clipbook_nucleo::Celula::vazia(6) }];
            self.mudou_estrutura(self.agora);
            self.camada = c;
        }
        self.ir_para(f);
        self.recompor = true;
        if dentro {
            self.escolher_simbolo(0);
            self.abrir_escolhido();
            self.escolher_simbolo(0);
            self.abrir_mais_teste();
        }
    }

    /// Roteiro: a Biblioteca marcando todos os symbols, ou a página da spritesheet.
    pub fn biblioteca_marcando_teste(&mut self, spritesheet: bool) {
        if self.projeto.simbolos.is_empty() {
            let c = self.projeto.camadas.iter().position(|c| !c.background && !c.tweening()).unwrap_or(0);
            let mut camada = self.projeto.camadas[c].clone();
            camada.nome = t!("Camada 1").into();
            self.projeto.adicionar_simbolo("bicho idle", vec![camada.clone()]);
            camada.celulas.truncate(2);
            self.projeto.adicionar_simbolo("bicho up", vec![camada]);
        }
        let todos: Vec<u64> = self.projeto.simbolos.iter().map(|s| s.id).collect();
        self.abrir_menu_teste(None);
        (self.menu_aberto, self.menu_pagina) = (true, menu::Pagina::Biblioteca);
        self.simbolos.biblioteca = Default::default();
        self.simbolos.biblioteca.marca = Some(todos.clone());
        if spritesheet {
            self.simbolos.folha = simbolos::folha_sprites::EstadoFolha::para(todos);
            self.menu_pagina = menu::Pagina::Spritesheet;
        }
    }

    pub fn abrir_onion_teste(&mut self, aberto: bool) {
        self.painel_onion = aberto;
    }

    pub fn abrir_linhas_teste(&mut self) {
        self.layout = crate::configuracoes::Layout::Avancado;
        self.abrir_linhas(true);
    }

    pub fn abrir_painel_camadas(&mut self, aberto: bool) {
        self.painel_camadas = aberto;
    }

    pub fn modo_atual(&self) -> ModoMistura {
        self.projeto.camadas[self.camada].modo
    }

    pub fn ir_para(&mut self, frame: u32) {
        self.confirmar_selecao();
        self.firmar_camera();
        self.frame = frame.min(self.projeto.duracao() - 1);
        (self.fracao, self.folheando) = (0.0, None);
        self.tocando = false;
        self.traco = None;
        self.recompor = true;
        self.rolar_para_atual = true;
        // um peteleco em andamento não pode levar embora o frame escolhido
        self.tira.desliza.parar();
        self.linhas.parar();
    }

    /// Miniatura do desenho dentro de `r`, com o deslocamento dele.
    fn pintar_miniatura(&mut self, ctx: &egui::Context, p: &egui::Painter, (id, desloc): (DesenhoId, [i32; 2]), r: Rect, tinta: Color32) {
        let (tex, solta) = self.miniatura(ctx, id);
        // a que mostra o desenho de fora do canvas já está centrada nele
        let d = if solta { Vec2::ZERO } else { vec2(desloc[0] as f32 * r.width() / self.projeto.largura as f32, desloc[1] as f32 * r.height() / self.projeto.altura as f32) };
        p.with_clip_rect(p.clip_rect().intersect(r)).image(tex.id(), r.translate(d), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), tinta);
    }

    /// O desenho no canvas; se ele está todo do lado de fora, uma janela em volta dele (`true`).
    fn miniatura(&mut self, ctx: &egui::Context, id: DesenhoId) -> (TextureHandle, bool) {
        let versao = self.versoes.get(&id).copied().unwrap_or(0);
        if let Some((v, t, solta)) = self.miniaturas.get(&id) {
            if *v == versao {
                return (t.clone(), *solta);
            }
        }
        let d = &self.projeto.desenhos[&id];
        let (w, h) = (144u32, (144 * d.altura / d.largura.max(1)).max(1));
        let canvas = d.ret_total();
        let caixa = d.caixa().filter(|c| self.projeto.camera_ligada().is_some() && c.cortar(&canvas).vazio());
        let janela = caixa.map_or(canvas, |c| {
            let k = (c.largura() as f32 / d.largura as f32).max(c.altura() as f32 / d.altura as f32) * 1.1;
            let (jw, jh) = ((d.largura as f32 * k) as i32 + 1, (d.altura as f32 * k) as i32 + 1);
            let (x, y) = ((c.x0 + c.x1 - jw) / 2, (c.y0 + c.y1 - jh) / 2);
            Retangulo::novo(x, y, x + jw, y + jh)
        });
        let n = reducao(janela.largura() as f64 / (w * 2) as f64);
        let r = janela.reduzido(n);
        let px = reduzir(&d.copiar_reduzido(&r, n), r.largura(), r.altura(), w, h);
        let img = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &px);
        let t = ctx.load_texture(format!("mini{id}"), img, TextureOptions::LINEAR);
        self.miniaturas.insert(id, (versao, t.clone(), caixa.is_some()));
        (t, caixa.is_some())
    }
}

fn ferramenta_pinta(f: Ferramenta) -> bool {
    matches!(f, Ferramenta::Pincel | Ferramenta::Borracha | Ferramenta::Balde)
}

/// Gira um vetor de tela por `a` radianos.
fn girar(v: Vec2, a: f32) -> Vec2 {
    let (s, c) = a.sin_cos();
    vec2(v.x * c - v.y * s, v.x * s + v.y * c)
}

/// Ângulo em (-π, π].
fn normalizar_angulo(a: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    let a = a.rem_euclid(tau);
    if a > std::f32::consts::PI { a - tau } else { a }
}

/// "Ímã" da rotação: a menos de 8° de 0/90/180/270°, fica exatamente no ângulo reto.
fn ima_rotacao(a: f32) -> f32 {
    let reto = std::f32::consts::FRAC_PI_2;
    let alvo = (a / reto).round() * reto;
    if (a - alvo).abs() < 8f32.to_radians() { normalizar_angulo(alvo) } else { a }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn editor(dir: &std::path::Path) -> Editor {
        let pasta = dir.join("projetos").join("p");
        std::fs::create_dir_all(&pasta).unwrap();
        Editor::new(Projeto::novo("t", 64, 48, 12), pasta)
    }

    fn png(w: u32, h: u32) -> Vec<u8> {
        let d = clipbook_nucleo::Desenho::de_px(w, h, &[200, 30, 30, 255].repeat((w * h) as usize));
        arquivo::png_codificar(&d).unwrap()
    }

    #[test]
    fn imagem_vai_para_camada_nova_e_um_desfazer_tira_tudo() {
        let tmp = std::env::temp_dir().join(format!("cb_img_{}", std::process::id()));
        let mut ed = editor(&tmp);
        assert_eq!(ed.projeto.camadas.len(), 2, "o Background e a Camada 1");
        ed.adicionar_imagem(&png(10, 10));
        assert_eq!(ed.projeto.camadas.len(), 3);
        assert_eq!(ed.camada, 2);
        assert_eq!(ed.projeto.camadas[2].nome, "Imagem");
        ed.confirmar_selecao();
        assert!(ed.projeto.camadas[2].celulas.iter().any(|c| c.desenho.is_some()));
        assert!(ed.projeto.camadas[1].celulas.iter().all(|c| c.desenho.is_none()), "a camada de baixo ficou intacta");
        ed.desfazer(0.0);
        assert_eq!(ed.projeto.camadas.len(), 2, "um desfazer remove a imagem e a camada");
        // cancelar: a camada criada some
        ed.adicionar_imagem(&png(10, 10));
        assert_eq!(ed.projeto.camadas.len(), 3);
        ed.cancelar_selecao();
        assert_eq!(ed.projeto.camadas.len(), 2);
        assert_eq!(ed.camada, 1);
        let _ = std::fs::remove_dir_all(tmp);
    }

    #[test]
    fn o_tamanho_do_texto_no_canvas_e_o_do_painel_sao_um_so() {
        let tmp = std::env::temp_dir().join(format!("cb_txt_{}", std::process::id()));
        let mut ed = editor(&tmp);
        ed.texto.tamanho = 40.0;
        ed.escrever_texto("Oi", [30.0, 20.0]);
        let largura = |ed: &Editor| { let c = ed.selecao.as_ref().unwrap().flut.cantos(); c[1][0] - c[0][0] };
        let pequeno = largura(&ed);
        // puxar a alça do canvas muda o painel
        let m = ed.selecao.as_ref().unwrap().flut.moldura();
        ed.puxar_tamanho_do_texto(80.0, &m, m.v);
        assert_eq!(ed.texto.tamanho, 80.0);
        let puxado = largura(&ed);
        ed.refazer_texto();
        assert_eq!(ed.selecao.as_ref().unwrap().flut.escala, [1.0; 2], "letras refeitas no tamanho certo");
        assert!((largura(&ed) - puxado).abs() < puxado * 0.1, "soltar não muda o tamanho na tela");
        // e mudar o painel muda o canvas, sem somar com o que já foi puxado
        ed.texto.tamanho = 40.0;
        ed.refazer_texto();
        assert_eq!(largura(&ed), pequeno);
        // deformado, o painel também muda o tamanho
        ed.mexer_selecao(|f| f.iniciar_perspectiva());
        ed.texto.tamanho = 80.0;
        ed.refazer_texto();
        assert!((largura(&ed) - pequeno * 2.0).abs() < 0.01);
        ed.cancelar_selecao();
        let _ = std::fs::remove_dir_all(tmp);
    }

    /// 3 camadas de 4 frames, cada frame com um desenho próprio.
    fn editor_cheio(nome: &str) -> (Editor, std::path::PathBuf) {
        let tmp = std::env::temp_dir().join(format!("cb_{nome}_{}", std::process::id()));
        let mut ed = editor(&tmp);
        ed.projeto.nova_camada();
        ed.projeto.nova_camada();
        for c in 1..4 {
            ed.projeto.camadas[c].celulas = vec![clipbook_nucleo::Celula::vazia(1); 4];
            for i in 0..4 {
                let id = ed.projeto.garantir_desenho(c, i);
                ed.projeto.desenhos.get_mut(&id).unwrap().por(0, 0, [((c - 1) * 10 + i) as u8, 0, 0, 255]);
            }
        }
        ed.projeto.camadas[3].nome = "Corpo".into();
        ed.ir_para(1);
        (ed, tmp)
    }

    fn duracoes(ed: &Editor) -> Vec<u32> {
        ed.projeto.camadas.iter().filter(|c| !c.background).map(|c| c.duracao()).collect()
    }

    #[test]
    fn iniciante_mexe_em_todas_e_o_cadeado_segura() {
        let (mut ed, tmp) = editor_cheio("inic");
        let antes = ed.projeto.camadas.clone();
        for (chave, esperado) in [("mais", 5), ("duplicar", 5), ("vincular", 5), ("antes", 5), ("depois", 5), ("apagar", 3)] {
            ed.ir_para(1);
            ed.acao_frame(1, 1, chave);
            assert_eq!(duracoes(&ed), [esperado; 3], "{chave}");
            ed.desfazer(0.0);
            assert_eq!(ed.projeto.camadas, antes, "{chave}: um desfazer volta tudo");
            assert!(!ed.historico.pode_desfazer());
        }
        ed.projeto.camadas[3].travada = true;
        let antes = ed.projeto.camadas.clone();
        ed.acao_frame(1, 1, "apagar");
        assert_eq!(ed.aviso_pendente.take().as_deref(), Some("A camada Corpo está travada"));
        assert_eq!(ed.projeto.camadas, antes, "nada foi apagado em nenhuma camada");
        assert!(!ed.historico.pode_desfazer());
        ed.acao_frame(1, 1, "duplicar");
        assert_eq!(duracoes(&ed), [5; 3], "a travada acompanha no tempo");
        let _ = std::fs::remove_dir_all(tmp);
    }

    #[test]
    fn avancado_mexe_so_na_camada_do_frame() {
        let (mut ed, tmp) = editor_cheio("avan");
        ed.layout = Layout::Avancado;
        ed.acao_bloco(2, 1, "duplicar");
        assert_eq!(duracoes(&ed), [4, 5, 4]);
        ed.acao_bloco(2, 0, "excluir");
        assert_eq!(duracoes(&ed), [4, 4, 4]);
        ed.acao_bloco(1, 2, "limpar");
        assert_eq!(duracoes(&ed), [4, 4, 4], "limpar não move nada");
        assert!(ed.projeto.camadas[1].celulas[2].desenho.is_none());
        ed.acao_bloco(1, 0, "copiar");
        ed.aviso_pendente = None;
        ed.acao_bloco(1, 2, "colar");
        let d = ed.projeto.camadas[1].celulas[2].desenho.unwrap();
        assert_eq!(ed.projeto.desenhos[&d].pixel(0, 0), [0, 0, 0, 255]);
        // travada: nada muda, nem o tempo
        ed.projeto.camadas[3].travada = true;
        let antes = ed.projeto.camadas.clone();
        for chave in ["colar", "duplicar", "limpar", "excluir"] {
            ed.acao_bloco(3, 1, chave);
            assert_eq!(ed.aviso_pendente.take().as_deref(), Some("A camada Corpo está travada"), "{chave}");
            assert_eq!(ed.projeto.camadas, antes, "{chave}");
        }
        let _ = std::fs::remove_dir_all(tmp);
    }

    #[test]
    fn desenhar_numa_volta_do_loop_muda_todas() {
        let (mut ed, tmp) = editor_cheio("laco");
        ed.layout = Layout::Avancado;
        ed.camada = 1;
        ed.estrutura(0.0, |p| {
            let id = p.criar_laco(1, 0, 1);
            p.esticar_laco(1, id, 6);
        });
        ed.ir_para(3); // segunda volta, passo 2
        let id = ed.desenho_editavel().unwrap();
        ed.projeto.desenhos.get_mut(&id).unwrap().por(0, 0, [99, 0, 0, 255]);
        let tons: Vec<u8> = ed.projeto.camadas[1].celulas.iter().map(|c| ed.projeto.desenhos[&c.desenho.unwrap()].pixel(0, 0)[0]).collect();
        assert_eq!(tons, [0, 99, 0, 99, 0, 99, 2, 3]);
        // cortar no triângulo: as partes ficam independentes
        ed.ir_para(3);
        ed.dividir_atual();
        assert_eq!(duracoes(&ed), [8, 4, 4]);
        let id = ed.desenho_editavel().unwrap();
        ed.projeto.desenhos.get_mut(&id).unwrap().por(0, 0, [77, 0, 0, 255]);
        let tons: Vec<u8> = ed.projeto.camadas[1].celulas.iter().map(|c| ed.projeto.desenhos[&c.desenho.unwrap()].pixel(0, 0)[0]).collect();
        assert_eq!(tons, [0, 99, 0, 77, 0, 77, 2, 3]);
        let _ = std::fs::remove_dir_all(tmp);
    }

    #[test]
    fn texto_vazio_nao_deixa_camada_e_limite_usa_a_atual() {
        let tmp = std::env::temp_dir().join(format!("cb_txt_{}", std::process::id()));
        let mut ed = editor(&tmp);
        ed.abrir_camada_conteudo("Texto");
        ed.edicao_texto = Some(selecao::EdicaoTexto { texto: String::new(), centro: [10.0, 10.0], focar: false });
        assert_eq!(ed.projeto.camadas.len(), 3);
        ed.usar_ferramenta(Ferramenta::Pincel);
        assert_eq!(ed.projeto.camadas.len(), 2, "texto sem nada escrito não deixa camada vazia");
        assert!(!ed.historico.pode_desfazer());
        while ed.projeto.camadas.len() < camadas::MAX_CAMADAS + 1 {
            ed.projeto.nova_camada();
        }
        let aviso = ed.adicionar_imagem(&png(4, 4));
        assert!(aviso.contains("Limite"), "{aviso}");
        assert_eq!(ed.projeto.camadas.len(), camadas::MAX_CAMADAS + 1, "o Background não conta no limite");
        let _ = std::fs::remove_dir_all(tmp);
    }

    #[test]
    fn rotacao_gruda_nos_angulos_retos() {
        let g = |x: f32| x.to_radians();
        assert_eq!(ima_rotacao(g(5.0)), 0.0);
        assert!((ima_rotacao(g(86.0)) - g(90.0)).abs() < 1e-6);
        assert!((ima_rotacao(g(30.0)) - g(30.0)).abs() < 1e-6);
        assert!((ima_rotacao(g(-176.0)).abs() - g(180.0)).abs() < 1e-6);
        let v = girar(vec2(1.0, 0.0), g(90.0));
        assert!((v - vec2(0.0, 1.0)).length() < 1e-6);
    }

    #[test]
    fn preferencias_voltam_na_proxima_abertura() {
        let tmp = std::env::temp_dir().join(format!("cb_pref_{}", std::process::id()));
        let mut ed = editor(&tmp);
        assert_eq!(ed.pincel.estabilizador, 0);
        assert_eq!(ed.pincel.dureza, 1.0);
        ed.pincel.estabilizador = 5;
        ed.borracha.estabilizador = 3;
        ed.onion.ativo = !ed.onion.ativo;
        ed.salvar_preferencias(0.0, true);
        let ed2 = editor(&tmp);
        assert_eq!(ed2.pincel.estabilizador, 5);
        assert_eq!(ed2.borracha.estabilizador, 3);
        assert_eq!(ed2.onion.ativo, ed.onion.ativo);
        let _ = std::fs::remove_dir_all(tmp);
    }
}
