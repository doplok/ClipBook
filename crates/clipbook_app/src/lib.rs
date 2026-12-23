//! ClipBook — app de animação quadro a quadro.
//!
//! Este crate é a interface (egui sobre wgpu). Ele vira `libclipbook.so` no
//! Android e um executável comum no PC, para desenvolver mais rápido.

// os macros t! e tf! e a tabela dos textos (build.rs, de textos/en.tsv)
include!(concat!(env!("OUT_DIR"), "/textos.rs"));

mod idioma;
mod aac;
mod armazenamento;
mod configuracoes;
mod exportar;
mod roteiro;
mod teclado;
mod microfone;
mod tocador;
mod editor;
mod galeria;
mod icones;
mod tema;
mod movimento;
mod pecas;
mod introducao;

use std::path::PathBuf;

use clipbook_nucleo::Projeto;
use eframe::egui::{self, Align2, Color32, FontId, Id, Ui};

use armazenamento::Armazenamento;
use configuracoes::Configuracoes;
use editor::{Acao, Editor, Ferramenta};
use galeria::{AcaoGaleria, Galeria};

pub struct ClipBookApp {
    arm: Armazenamento,
    galeria: Galeria,
    config: Configuracoes,
    tela_config: bool,
    editor: Option<Editor>,
    aviso: Option<(String, f64)>,
    importar_ao_abrir: Option<Vec<u8>>,
    roteiro: Option<roteiro::Roteiro>,
    proxima_entrada: f64,
    teclado: teclado::Teclado,
    exportacao: Option<exportar::Exportacao>,
    /// Escala das animações e idioma do celular, lidos ao abrir.
    sistema: Option<teclado::Sistema>,
    /// O projeto do editor está com a exportação (thread)
    emprestado: bool,
    /// A introdução da primeira vez (ou a de novo, pelas Configurações).
    introducao: Option<introducao::Introducao>,
    /// Até quando um segundo toque no voltar sai do projeto.
    sair_ate: f64,
}

impl ClipBookApp {
    pub fn new(cc: &eframe::CreationContext<'_>, raiz: PathBuf, importar: Option<Vec<u8>>, teclado: teclado::Teclado) -> Self {
        tema::aplicar(&cc.egui_ctx);
        let mut config = Configuracoes::carregar(raiz.join("configuracoes.json"));
        let sistema = teclado.sistema();
        config.aplicar_movimento(sistema.as_ref());
        config.aplicar_idioma(sistema.as_ref());
        teclado.avisar_lingua();
        let arm = Armazenamento::new(raiz);
        let galeria = Galeria::new(&arm);
        let roteiro = roteiro::Roteiro::do_ambiente();
        // só na primeira vez: quem veio da 0.9.5 já conhece o app (tem projetos), e abrir um
        // arquivo ou rodar um roteiro de teste vai direto ao que pediu
        let mostrar = !config.viu_introducao && galeria_vazia(&arm) && importar.is_none() && roteiro.is_none();
        let introducao = mostrar.then(introducao::Introducao::new);
        if !mostrar && roteiro.is_none() {
            config.viu_a_introducao();
        }
        Self { arm, galeria, config, tela_config: false, editor: None, aviso: None, importar_ao_abrir: importar, roteiro, proxima_entrada: 0.0, teclado, exportacao: None, emprestado: false, sair_ate: 0.0, sistema, introducao }
    }

    fn avisar(&mut self, ctx: &egui::Context, texto: impl Into<String>) {
        let t = ctx.input(|i| i.time);
        self.aviso = Some((texto.into(), t + 3.5));
        ctx.request_repaint();
    }

    fn abrir(&mut self, ctx: &egui::Context, dir: PathBuf) {
        match clipbook_arquivo::carregar_pasta(&dir) {
            Ok((p, avisos)) => {
                self.editor = Some(Editor::new(p, dir));
                if !avisos.is_empty() {
                    self.avisar(ctx, avisos.join("\n"));
                }
            }
            Err(e) => self.avisar(ctx, tf!("Não foi possível abrir: {e}", e = e)),
        }
    }

    fn importar(&mut self, ctx: &egui::Context, bytes: &[u8]) {
        match self.arm.importar(bytes) {
            Ok((dir, p, avisos)) => {
                self.galeria.recarregar(&self.arm);
                let mut msg = tf!("\"{}\" importado ({} frames).", p.nome, p.duracao());
                if !avisos.is_empty() {
                    msg.push_str("\n• ");
                    msg.push_str(&avisos.join("\n• "));
                }
                self.editor = Some(Editor::new(p, dir));
                self.avisar(ctx, msg);
            }
            Err(e) => self.avisar(ctx, tf!("Não foi possível importar: {e}", e = e)),
        }
    }

    /// Um arquivo chegou: áudio vai para o projeto aberto; o resto é importado.
    fn receber(&mut self, ctx: &egui::Context, nome: Option<String>, bytes: Vec<u8>) {
        if clipbook_arquivo::parece_imagem(&bytes) {
            match &mut self.editor {
                Some(ed) => {
                    let msg = ed.adicionar_imagem(&bytes);
                    self.avisar(ctx, msg);
                }
                None => self.avisar(ctx, t!("Abra um projeto e então adicione a imagem (menu de opções do editor).")),
            }
        } else if editor::parece_audio(&bytes) {
            match &mut self.editor {
                Some(ed) => {
                    let msg = ed.adicionar_audio(nome.as_deref().unwrap_or(t!("Áudio")), bytes);
                    self.avisar(ctx, msg);
                }
                None => self.avisar(ctx, t!("Abra um projeto e então adicione o áudio (botão de música no editor).")),
            }
        } else {
            self.importar(ctx, &bytes);
        }
    }

    /// Roteiro de teste.
    pub(crate) fn abrir_exportar_teste(&mut self, _ctx: &egui::Context) {
        self.exportacao = Some(Default::default());
    }

    pub(crate) fn fechar_exportar_teste(&mut self) {
        self.exportacao = None;
    }

    pub(crate) fn fechar_editor(&mut self, ctx: &egui::Context) {
        if let Some(mut ed) = self.editor.take() {
            if let Some(e) = ed.salvar() {
                self.avisar(ctx, e);
            }
        }
        self.galeria.recarregar(&self.arm);
    }

    /// O botão voltar do celular: um passo por toque. Na lista de projetos não faz nada.
    pub(crate) fn voltar(&mut self, ctx: &egui::Context) {
        let agora = ctx.input(|i| i.time);
        if let Some(ex) = &self.exportacao {
            if ex.parada() && !self.emprestado {
                self.exportacao = None;
            } else {
                self.avisar(ctx, t!("Exportando. Para parar, toque em Cancelar."));
            }
        } else if let Some(ed) = &mut self.editor {
            if ed.voltar_um_passo(ctx) {
                self.sair_ate = 0.0;
            } else if agora < self.sair_ate {
                self.sair_ate = 0.0;
                self.fechar_editor(ctx);
                self.aviso = None;
            } else {
                self.avisar(ctx, t!("Toque de novo para sair"));
                self.sair_ate = agora + 2.5;
                self.aviso.as_mut().unwrap().1 = self.sair_ate;
            }
        } else if self.introducao.is_some() {
            self.introducao = None;
            self.config.viu_a_introducao();
        } else if self.tela_config {
            self.tela_config = false;
        } else if egui::Popup::is_any_open(ctx) {
            egui::Popup::close_all(ctx);
        } else {
            self.galeria.voltar();
        }
        ctx.request_repaint();
    }

    fn desenhar_aviso(&mut self, ctx: &egui::Context) {
        let agora = ctx.input(|i| i.time);
        if let Some((texto, ate)) = &self.aviso {
            if agora > *ate {
                self.aviso = None;
                return;
            }
            let r = ctx.content_rect();
            // com a câmera na mão, o alto do canvas é da bolinha de girar
            let (lado, onde) = match self.editor.as_ref().and_then(|e| e.lugar_do_aviso()) {
                Some(p) => (Align2::CENTER_BOTTOM, p),
                None => (Align2::CENTER_TOP, egui::pos2(r.center().x, r.min.y + 130.0)),
            };
            egui::Area::new(Id::unique("aviso"))
                .pivot(lado)
                .fixed_pos(onde)
                .order(egui::Order::Tooltip)
                .interactable(false)
                .show(ctx, |ui| {
                    egui::Frame::NONE.fill(Color32::from_black_alpha(230)).corner_radius(12).inner_margin(12).show(ui, |ui| {
                        ui.set_max_width((r.width() - 48.0).min(420.0));
                        ui.label(egui::RichText::new(texto.as_str()).font(FontId::proportional(14.0)).color(Color32::WHITE));
                    });
                });
            ctx.request_repaint_after(std::time::Duration::from_secs_f64((*ate - agora).max(0.05)));
        }
    }
}

impl eframe::App for ClipBookApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if let Some(mut r) = self.roteiro.take() {
            r.passo(self, &ctx);
            self.roteiro = Some(r);
        }

        // nada se mexe enquanto se desenha ou dá play
        movimento::congelar(self.editor.as_ref().is_some_and(|e| e.trabalhando()));
        let voltou = |e: &egui::Event| matches!(e, egui::Event::Key { key: egui::Key::BrowserBack, pressed: true, repeat: false, .. });
        if ctx.input(|i| i.events.iter().any(voltou)) {
            self.voltar(&ctx);
        }

        // Arquivo passado ao abrir (linha de comando ou "abrir com" no Android)
        if let Some(bytes) = self.importar_ao_abrir.take() {
            self.importar(&ctx, &bytes);
        }
        // Pasta de entrada: no Android a MainActivity copia para cá o arquivo
        // aberto com "Abrir com ClipBook" / "Compartilhar".
        let agora = ctx.input(|i| i.time);
        if agora >= self.proxima_entrada {
            self.proxima_entrada = agora + 1.0;
            for (nome, bytes) in self.arm.tirar_entrada() {
                self.receber(&ctx, nome, bytes);
            }
        }
        #[cfg(target_os = "android")]
        ctx.request_repaint_after(std::time::Duration::from_secs(1));
        // Arrastar e soltar .fc / .clipbook / áudio (desktop)
        let soltos = ctx.input(|i| i.raw.dropped_files.clone());
        for f in soltos {
            let nome = f.path().file_name().map(|n| n.to_string_lossy().to_string());
            match f.bytes() {
                Ok(b) => self.receber(&ctx, nome, b),
                Err(e) => self.avisar(&ctx, tf!("Não foi possível ler o arquivo: {e}", e = e)),
            }
        }

        if let Some(mut ex) = self.exportacao.take() {
            let mut manter = true;
            let proj = self.editor.as_ref().filter(|_| !self.emprestado).map(|e| &e.projeto);
            match ex.ui(ui, proj, &self.teclado) {
                exportar::AcaoExportacao::Nada => {}
                exportar::AcaoExportacao::Iniciar => {
                    let mut erro_salvar = None;
                    if let Some(ed) = &mut self.editor {
                        erro_salvar = ed.salvar();
                        let destino = self.arm.caminho_exportado(&ed.projeto.nome);
                        let p = std::mem::replace(&mut ed.projeto, Projeto::novo("", 2, 2, 12));
                        self.emprestado = true;
                        ex.iniciar(p, destino);
                    }
                    if let Some(e) = erro_salvar {
                        self.avisar(&ctx, e);
                    }
                }
                exportar::AcaoExportacao::Devolver(p) => {
                    if let Some(ed) = &mut self.editor {
                        ed.projeto = p;
                    }
                    self.emprestado = false;
                    self.galeria.recarregar(&self.arm);
                }
                exportar::AcaoExportacao::Fechar => {
                    manter = false;
                    if self.emprestado {
                        // A thread caiu levando o projeto: reabre do disco (estava salvo).
                        self.emprestado = false;
                        if let Some(dir) = self.editor.take().map(|e| e.dir) {
                            self.abrir(&ctx, dir);
                        }
                    }
                }
            }
            if manter {
                self.exportacao = Some(ex);
            }
            self.desenhar_aviso(&ctx);
            return;
        }

        if let Some(ed) = &mut self.editor {
            ed.teclado = self.teclado.clone();
            ed.layout = self.config.layout;
            ed.pressao_dedo = self.config.pressao_dedo;
            match ed.ui(ui) {
                Acao::Nada => {}
                Acao::Voltar => self.fechar_editor(&ctx),
                Acao::Exportar => self.exportacao = Some(Default::default()),
                Acao::Aviso(t) if t.is_empty() => self.aviso = None, // tira o que estava
                Acao::Aviso(t) => self.avisar(&ctx, t),
            }
        } else if let Some(intro) = &mut self.introducao {
            if intro.ui(ui) {
                // Pular também conta como visto
                self.introducao = None;
                self.tela_config = false;
                self.config.viu_a_introducao();
            }
        } else if self.tela_config {
            if self.config.tela(ui) {
                self.tela_config = false;
            }
            if std::mem::take(&mut self.config.mudou_idioma) {
                self.teclado.avisar_lingua();
                self.teclado.chamar_java("aplicarIdioma", self.config.etiqueta_idioma(), "");
            }
            if std::mem::take(&mut self.config.pediu_introducao) {
                self.introducao = Some(introducao::Introducao::new());
            }
        } else {
            match self.galeria.ui(ui, &self.arm, &self.teclado) {
                AcaoGaleria::Nada => {}
                AcaoGaleria::Abrir(dir) => self.abrir(&ctx, dir),
                AcaoGaleria::Criar { nome, largura, altura, fps } => {
                    let nome = if nome.is_empty() { t!("Sem título").to_string() } else { nome };
                    let p = Projeto::novo(nome, largura, altura, fps);
                    match self.arm.criar(&p) {
                        Ok(dir) => {
                            self.editor = Some(Editor::new(p, dir));
                            self.galeria.recarregar(&self.arm);
                        }
                        Err(e) => self.avisar(&ctx, tf!("Erro ao criar: {e}", e = e)),
                    }
                }
                AcaoGaleria::Duplicar(dir) => {
                    if let Err(e) = self.arm.duplicar(&dir) {
                        self.avisar(&ctx, tf!("Erro ao duplicar: {e}", e = e));
                    }
                    self.galeria.recarregar(&self.arm);
                }
                AcaoGaleria::Renomear(dir, nome) => {
                    if let Err(e) = self.arm.renomear(&dir, &nome) {
                        self.avisar(&ctx, tf!("Erro ao renomear: {e}", e = e));
                    }
                    self.galeria.recarregar(&self.arm);
                }
                AcaoGaleria::Apagar(dir) => {
                    match self.arm.apagar(&dir) {
                        Ok(()) => self.avisar(&ctx, t!("Projeto movido para a lixeira (30 dias).")),
                        Err(e) => self.avisar(&ctx, tf!("Erro ao apagar: {e}", e = e)),
                    }
                    self.galeria.recarregar(&self.arm);
                }
                AcaoGaleria::Exportar(dir) => {
                    let r = clipbook_arquivo::carregar_pasta(&dir).map_err(|e| e.to_string()).and_then(|(p, _)| self.arm.exportar_clipbook(&p).map_err(|e| e.to_string()));
                    match r {
                        Ok(c) => self.avisar(&ctx, tf!("Salvo em {}", c.display())),
                        Err(e) => self.avisar(&ctx, tf!("Erro ao exportar: {e}", e = e)),
                    }
                }
                AcaoGaleria::Aviso(t) => self.avisar(&ctx, t),
                AcaoGaleria::Configuracoes => self.tela_config = true,
            }
        }
        self.desenhar_aviso(&ctx);
        if self.roteiro.is_some() {
            roteiro::Roteiro::anotar_textos(&ctx);
        }
    }

    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        if let Some(r) = &mut self.roteiro {
            r.injetar(raw);
        }
        soltar_o_cancelado(&mut raw.events);
    }

    fn on_exit(&mut self) {
        if let Some(ed) = &mut self.editor {
            let _ = ed.salvar();
        }
    }
}

/// Quando o sistema toma o dedo para si (o gesto de voltar, a cortina de avisos), o toque é
/// cancelado. Para o egui, o ponteiro só sumiu e continua apertado; aqui ele também é solto.
fn soltar_o_cancelado(eventos: &mut Vec<egui::Event>) {
    let mut k = 0;
    let mut onde = None;
    while k < eventos.len() {
        match &eventos[k] {
            egui::Event::Touch { phase: egui::TouchPhase::Cancel, pos, .. } => onde = Some(*pos),
            egui::Event::PointerGone => {
                if let Some(pos) = onde.take() {
                    // ir longe e voltar faz com que soltar não conte como um toque em nada
                    let longe = pos + egui::vec2(1e4, 0.0);
                    let solta = egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() };
                    eventos.splice(k..k, [egui::Event::PointerMoved(longe), egui::Event::PointerMoved(pos), solta]);
                    k += 3;
                }
            }
            _ => {}
        }
        k += 1;
    }
}

#[cfg(test)]
mod testes_do_toque {
    use eframe::egui::{self, pos2, Event};

    #[test]
    fn toque_cancelado_solta_o_dedo() {
        let toque = |phase| Event::Touch { device_id: egui::TouchDeviceId(0), id: egui::TouchId(0), phase, pos: pos2(5.0, 5.0), force: None };
        let aperta = Event::PointerButton { pos: pos2(5.0, 5.0), button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() };
        let ctx = egui::Context::default();
        let mut quadro = |mut events: Vec<Event>| {
            super::soltar_o_cancelado(&mut events);
            let mut clicou = false;
            ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| {
                clicou = ui.interact(egui::Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(50.0, 50.0)), egui::Id::unique("b"), egui::Sense::click()).clicked();
            })
            .textures_delta
            .clear();
            (ctx.input(|i| i.pointer.any_down()), clicou)
        };
        quadro(vec![]);
        assert_eq!(quadro(vec![toque(egui::TouchPhase::Start), aperta.clone()]), (true, false));
        assert_eq!(quadro(vec![toque(egui::TouchPhase::Cancel), Event::PointerGone]), (false, false));
        // o toque comum continua valendo
        let solta = Event::PointerButton { pos: pos2(5.0, 5.0), button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() };
        quadro(vec![toque(egui::TouchPhase::Start), aperta]);
        assert_eq!(quadro(vec![toque(egui::TouchPhase::End), solta, Event::PointerGone]), (false, true));
    }
}

/// Pasta de dados no desktop: `$XDG_DATA_HOME/clipbook` ou `~/.local/share/clipbook`.
#[cfg(not(target_os = "android"))]
pub fn pasta_dados_desktop() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("clipbook")
}

#[cfg(not(target_os = "android"))]
pub fn executar_desktop(importar: Option<Vec<u8>>) -> eframe::Result {
    // no roteiro a janela tem o tamanho da tela do celular
    let testando = std::env::var_os("CLIPBOOK_ROTEIRO").is_some();
    let janela = egui::ViewportBuilder::default();
    let janela = if testando { janela.with_max_inner_size([382.0, 820.0]).with_resizable(false) } else { janela };
    let opcoes = eframe::NativeOptions {
        viewport: janela
            .with_title("ClipBook")
            .with_inner_size(if testando { [382.0, 820.0] } else { [412.0, 880.0] })
            .with_min_inner_size([320.0, 560.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };
    let raiz = pasta_dados_desktop();
    eframe::run_native("ClipBook", opcoes, Box::new(move |cc| Ok(Box::new(ClipBookApp::new(cc, raiz, importar, teclado::Teclado::default())))))
}

/// Ponto de entrada no Android (GameActivity chama esta função).
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    android_logger::init_once(android_logger::Config::default().with_max_level(log::LevelFilter::Info).with_tag("ClipBook"));
    let raiz = app.internal_data_path().unwrap_or_else(|| PathBuf::from("/data/local/tmp")).join("clipbook");
    let teclado = teclado::Teclado::android(app.clone());
    let opcoes = eframe::NativeOptions { android_app: Some(app), ..Default::default() };
    if let Err(e) = eframe::run_native("ClipBook", opcoes, Box::new(move |cc| Ok(Box::new(ClipBookApp::new(cc, raiz, None, teclado))))) {
        log::error!("ClipBook terminou com erro: {e}");
    }
}

/// Nenhum projeto salvo: o app acabou de ser instalado.
fn galeria_vazia(arm: &Armazenamento) -> bool {
    arm.listar().is_empty()
}
