//! Tela de exportação: escolher formato e tamanho, progresso, compartilhar.
//!
//! A exportação roda em outra thread com o projeto emprestado do editor
//! (sem copiar os desenhos); a tela fica nesta página até terminar.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;

use clipbook_nucleo::Projeto;
use eframe::egui::{self, vec2, Color32, RichText, Ui};

use crate::icones::{self, Icone};
use crate::tema::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Formato {
    Mp4,
    Gif,
    Png,
    Clipbook,
}

impl Formato {
    pub fn extensao(self) -> &'static str {
        match self {
            Formato::Mp4 => "mp4",
            Formato::Gif => "gif",
            Formato::Png => "zip",
            Formato::Clipbook => "clipbook",
        }
    }
    pub fn mime(self) -> &'static str {
        match self {
            Formato::Mp4 => "video/mp4",
            Formato::Gif => "image/gif",
            Formato::Png => "application/zip",
            Formato::Clipbook => "application/octet-stream",
        }
    }
}

/// Mime pelo nome do arquivo (para a lista de filmes).
pub fn mime_de(caminho: &std::path::Path) -> &'static str {
    match caminho.extension().and_then(|e| e.to_str()) {
        Some("mp4") => Formato::Mp4.mime(),
        Some("gif") => Formato::Gif.mime(),
        Some("zip") => Formato::Png.mime(),
        _ => Formato::Clipbook.mime(),
    }
}

/// (rótulo, lado maior do vídeo, lado maior do GIF)
const TAMANHOS: [(&str, u32, u32); 3] = [("Pequeno", 854, 320), ("Médio", 1280, 480), ("Grande", 1920, 720)];

type Resultado = Result<(PathBuf, Option<String>), String>;

struct Tarefa {
    progresso: Arc<AtomicU32>,
    cancelar: Arc<AtomicBool>,
    fio: JoinHandle<(Projeto, Resultado)>,
}

pub struct Pronto {
    pub caminho: PathBuf,
    pub aviso: Option<String>,
    pub formato: Formato,
}

pub struct Exportacao {
    formato: Formato,
    tamanho: usize,
    tarefa: Option<Tarefa>,
    pronto: Option<Pronto>,
    erro: Option<String>,
    auto: bool,
}

pub enum AcaoExportacao {
    Nada,
    /// Voltar ao editor
    Fechar,
    /// Começar: o app empresta o projeto do editor
    Iniciar,
    /// Terminou: devolver o projeto ao editor
    Devolver(Projeto),
}

impl Default for Exportacao {
    fn default() -> Self {
        Self { formato: Formato::Mp4, tamanho: 1, tarefa: None, pronto: None, erro: None, auto: false }
    }
}

impl Exportacao {
    /// Gancho do roteiro de teste: escolhe o formato e aperta Exportar.
    pub fn iniciar_automatico(&mut self, f: Formato) {
        self.formato = f;
        self.auto = true;
    }

    /// Dá para sair desta tela agora?
    pub fn parada(&self) -> bool {
        self.tarefa.is_none()
    }

    /// Começa a exportar `p` para `destino` (sem extensão).
    pub fn iniciar(&mut self, p: Projeto, destino: PathBuf) {
        let progresso = Arc::new(AtomicU32::new(0));
        let cancelar = Arc::new(AtomicBool::new(false));
        let (formato, (_, lado_video, lado_gif)) = (self.formato, TAMANHOS[self.tamanho]);
        let (pr, ca) = (progresso.clone(), cancelar.clone());
        let fio = std::thread::spawn(move || {
            let mut prog = |v: f32| {
                pr.store((v.clamp(0.0, 1.0) * 1000.0) as u32, Ordering::Relaxed);
                !ca.load(Ordering::Relaxed)
            };
            let caminho = destino.with_extension(formato.extensao());
            let r: Result<(Vec<u8>, Option<String>), String> = match formato {
                Formato::Mp4 => {
                    let mut aac = crate::aac::codificar;
                    clipbook_video::exportar_mp4(&p, lado_video, Some(&mut aac), &mut prog).map_err(|e| e.to_string())
                }
                Formato::Gif => {
                    let aviso = (!p.audios.is_empty()).then(|| t!("GIF não tem som; use MP4 para levar o áudio.").to_string());
                    clipbook_video::exportar_gif(&p, lado_gif, &mut prog).map(|b| (b, aviso)).map_err(|e| e.to_string())
                }
                Formato::Png => clipbook_video::exportar_png(&p, lado_video, &mut prog).map(|b| (b, None)).map_err(|e| e.to_string()),
                Formato::Clipbook => clipbook_arquivo::exportar_clipbook(&p).map(|b| (b, None)).map_err(|e| e.to_string()),
            };
            let r = r.and_then(|(bytes, aviso)| {
                if let Some(d) = caminho.parent() {
                    std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
                }
                std::fs::write(&caminho, bytes).map_err(|e| e.to_string())?;
                Ok((caminho, aviso))
            });
            (p, r)
        });
        self.erro = None;
        self.pronto = None;
        self.tarefa = Some(Tarefa { progresso, cancelar, fio });
    }

    pub fn ui(&mut self, ui: &mut Ui, p: Option<&Projeto>, teclado: &crate::teclado::Teclado) -> AcaoExportacao {
        let mut acao = AcaoExportacao::Nada;
        if std::mem::take(&mut self.auto) {
            return AcaoExportacao::Iniciar;
        }
        // Terminou?
        if self.tarefa.as_ref().is_some_and(|t| t.fio.is_finished()) {
            let t = self.tarefa.take().unwrap();
            match t.fio.join() {
                Ok((proj, r)) => {
                    match r {
                        Ok((caminho, aviso)) => self.pronto = Some(Pronto { caminho, aviso, formato: self.formato }),
                        Err(e) if e == "cancelado" => {}
                        Err(e) => self.erro = Some(e),
                    }
                    acao = AcaoExportacao::Devolver(proj);
                }
                Err(_) => {
                    self.erro = Some(t!("a exportação falhou de forma inesperada; o projeto foi recarregado do disco").into());
                    acao = AcaoExportacao::Fechar;
                }
            }
        }

        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(FUNDO).inner_margin(egui::Margin::same(16))).show(ui, |ui| {
            ui.horizontal(|ui| {
                let pode_voltar = self.tarefa.is_none();
                if icones::botao(ui, Icone::Voltar, TOQUE, TEXTO, pode_voltar).clicked() && pode_voltar {
                    acao = AcaoExportacao::Fechar;
                }
                ui.label(RichText::new(t!("Exportar")).size(20.0).color(TEXTO));
            });
            ui.add_space(12.0);

            if let Some(t) = &self.tarefa {
                let v = t.progresso.load(Ordering::Relaxed) as f32 / 1000.0;
                ui.add_space(60.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(tf!("Exportando {}…", if self.formato == Formato::Png { "PNG".into() } else { self.formato.extensao().to_uppercase() })).size(18.0).color(TEXTO));
                    ui.add_space(12.0);
                    ui.add(egui::ProgressBar::new(v).show_percentage().desired_width(ui.available_width().min(360.0)).fill(DESTAQUE));
                    ui.add_space(16.0);
                    if ui.add(egui::Button::new(t!("Cancelar")).min_size(vec2(140.0, 44.0))).clicked() {
                        t.cancelar.store(true, Ordering::Relaxed);
                    }
                });
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
                return;
            }

            if let Some(pr) = &self.pronto {
                let tam = std::fs::metadata(&pr.caminho).map(|m| m.len()).unwrap_or(0);
                let nome = pr.caminho.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                ui.add_space(30.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(t!("Pronto!")).size(22.0).color(DESTAQUE));
                    ui.label(RichText::new(format!("{nome} ({})", tamanho_legivel(tam))).color(TEXTO));
                    if let Some(a) = &pr.aviso {
                        ui.label(RichText::new(crate::idioma::tr(&a)).color(TEXTO_FRACO).size(13.0));
                    }
                    ui.add_space(18.0);
                    let caminho = pr.caminho.to_string_lossy().to_string();
                    if teclado.virtual_ativo() {
                        if ui.add(egui::Button::new(RichText::new(t!("Compartilhar")).size(16.0)).min_size(vec2(220.0, 48.0)).fill(DESTAQUE)).clicked() {
                            teclado.chamar_java("compartilhar", &caminho, pr.formato.mime());
                        }
                        if pr.formato != Formato::Clipbook
                            && ui.add(egui::Button::new(RichText::new(t!("Salvar na galeria")).size(16.0)).min_size(vec2(220.0, 48.0))).clicked()
                        {
                            teclado.chamar_java("salvarNaGaleria", &caminho, pr.formato.mime());
                        }
                    } else {
                        ui.label(RichText::new(tf!("Salvo em {caminho}", caminho = caminho)).color(TEXTO_FRACO).size(12.0));
                    }
                    if ui.add(egui::Button::new(RichText::new(t!("Voltar ao editor")).size(16.0)).min_size(vec2(220.0, 48.0))).clicked() {
                        acao = AcaoExportacao::Fechar;
                    }
                });
                return;
            }

            if let Some(e) = &self.erro {
                ui.colored_label(VERMELHO, tf!("Não foi possível exportar: {e}", e = e));
                ui.add_space(8.0);
            }
            ui.label(RichText::new(t!("Formato")).color(TEXTO_FRACO));
            for (f, titulo, desc) in [
                (Formato::Mp4, t!("Vídeo (MP4)"), t!("Com som. Para WhatsApp, YouTube, TikTok…")),
                (Formato::Gif, t!("GIF animado"), t!("Sem som, em loop. Arquivo pequeno.")),
                (Formato::Png, t!("Imagens PNG"), t!("Uma imagem por frame, com o fundo transparente.")),
                (Formato::Clipbook, t!("Projeto (.clipbook)"), t!("Para continuar editando em outro aparelho.")),
            ] {
                let sel = self.formato == f;
                let r = egui::Frame::NONE
                    .fill(if sel { PAINEL_CLARO } else { PAINEL })
                    .stroke(egui::Stroke::new(if sel { 2.0 } else { 1.0 }, if sel { DESTAQUE } else { DESATIVADO }))
                    .corner_radius(10)
                    .inner_margin(12)
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(RichText::new(crate::idioma::tr(&titulo)).size(16.0).color(TEXTO));
                        ui.label(RichText::new(crate::idioma::tr(&desc)).size(12.0).color(TEXTO_FRACO));
                    });
                if ui.interact(r.response.rect, ui.scope_id().with(titulo), egui::Sense::click()).clicked() {
                    self.formato = f;
                }
                ui.add_space(6.0);
            }
            if self.formato != Formato::Clipbook {
                ui.add_space(8.0);
                ui.label(RichText::new(t!("Tamanho")).color(TEXTO_FRACO));
                ui.horizontal(|ui| {
                    for (i, (rotulo, lv, lg)) in TAMANHOS.iter().enumerate() {
                        let lado = if self.formato == Formato::Gif { *lg } else { *lv };
                        let (w, h) = p.map(|p| clipbook_video::tamanho_saida(p, lado)).unwrap_or((lado, lado));
                        if ui.selectable_label(self.tamanho == i, format!("{}\n{w}×{h}", crate::idioma::tr(rotulo))).clicked() {
                            self.tamanho = i;
                        }
                    }
                });
            }
            if let Some(p) = p {
                ui.add_space(8.0);
                let som = if p.audios.is_empty() { t!("sem áudio").to_string() } else { tf!("{} áudio(s)", p.audios.len()) };
                // a câmera lisa e as camadas Tweening deixam o vídeo com mais quadros que o projeto
                let fps = clipbook_video::fps_do_video(p, self.formato == Formato::Gif);
                let lisa = if fps != p.fps as u32 && self.formato != Formato::Clipbook { tf!(" (movimentos a {fps})", fps = fps) } else { String::new() };
                ui.label(RichText::new(tf!("{} frames · {} fps{lisa} · {:.1} s · {som}", p.duracao(), p.fps, p.duracao_segundos(), lisa = lisa, som = som)).size(13.0).color(TEXTO_FRACO));
            }
            ui.add_space(16.0);
            if ui.add(egui::Button::new(RichText::new(t!("Exportar")).size(17.0).color(Color32::WHITE)).fill(DESTAQUE).min_size(vec2(ui.available_width(), 50.0))).clicked() {
                acao = AcaoExportacao::Iniciar;
            }
        });
        acao
    }
}

pub fn tamanho_legivel(b: u64) -> String {
    if b >= 1024 * 1024 { format!("{:.1} MB", b as f64 / 1048576.0) } else { format!("{} KB", (b / 1024).max(1)) }
}
