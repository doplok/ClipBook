//! Tela inicial: grade de projetos, abas Projetos/Filmes, botão + e busca.

use std::collections::HashMap;
use std::path::PathBuf;

use eframe::egui::{self, pos2, vec2, Align2, Color32, ColorImage, FontId, Id, Rect, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui};

use crate::armazenamento::{ler_capa, Armazenamento, InfoProjeto};
use crate::icones::{self, Icone};
use crate::tema::*;

pub enum AcaoGaleria {
    Nada,
    Abrir(PathBuf),
    Criar { nome: String, largura: u32, altura: u32, fps: u16 },
    Duplicar(PathBuf),
    Renomear(PathBuf, String),
    Apagar(PathBuf),
    Exportar(PathBuf),
    Aviso(String),
    Configuracoes,
}

const FORMATOS: [(&str, u32, u32); 3] = [("16:9 HD", 1280, 720), ("1:1", 1080, 1080), ("9:16", 720, 1280)];

pub struct Galeria {
    pub projetos: Vec<InfoProjeto>,
    capas: HashMap<PathBuf, Option<TextureHandle>>,
    /// Logo do ClipBook no topo (carregada na primeira vez).
    logo: Option<TextureHandle>,
    pub(crate) aba_filmes: bool,
    busca: Option<String>,
    novo: Option<(String, usize, u16)>,
    renomear: Option<(PathBuf, String)>,
    filmes: Vec<(PathBuf, u64)>,
}

impl Galeria {
    pub fn new(a: &Armazenamento) -> Self {
        Self { projetos: a.listar(), capas: HashMap::new(), logo: None, aba_filmes: false, busca: None, novo: None, renomear: None, filmes: a.filmes() }
    }

    /// O voltar do celular: fecha o que estiver por cima da lista.
    pub fn voltar(&mut self) {
        if self.novo.take().is_none() && self.renomear.take().is_none() && self.busca.take().is_none() {
            self.aba_filmes = false;
        }
    }

    pub fn recarregar(&mut self, a: &Armazenamento) {
        self.projetos = a.listar();
        self.filmes = a.filmes();
        self.capas.clear();
    }

    pub fn ui(&mut self, ui: &mut Ui, a: &Armazenamento, teclado: &crate::teclado::Teclado) -> AcaoGaleria {
        let ctx = ui.ctx().clone();
        let mut acao = AcaoGaleria::Nada;

        egui::Panel::top("galeria_topo_logo").exact_size(166.0).frame(egui::Frame::NONE.fill(FUNDO).inner_margin(egui::Margin::symmetric(12, 6))).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.set_height(106.0);
                if icones::botao(ui, Icone::Hamburguer, TOQUE, TEXTO, true).clicked() {
                    acao = AcaoGaleria::Configuracoes;
                }
                let r = ui.available_rect_before_wrap();
                let centro = pos2(ui.ctx().content_rect().center().x, r.center().y);
                match self.logo(&ctx) {
                    Some(t) => {
                        // a logo desenhada à mão, centralizada, com a altura da faixa
                        let [lw, lh] = t.resolution();
                        let alt = 106.0f32.min(r.height());
                        let tam = vec2(lw as f32 * alt / lh as f32, alt);
                        let img = Rect::from_center_size(centro, tam);
                        ui.painter().image(t.id(), img, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                    }
                    None => {
                        ui.painter().text(centro, Align2::CENTER_CENTER, t!("ClipBook"), FontId::proportional(26.0), TEXTO);
                    }
                }
            });
            ui.horizontal(|ui| {
                for (i, nome) in [t!("Projetos"), t!("Exportados")].iter().enumerate() {
                    let ativa = self.aba_filmes == (i == 1);
                    let cor = if ativa { TEXTO } else { TEXTO_FRACO };
                    let resp = ui.add(egui::Label::new(egui::RichText::new(crate::idioma::tr(&*nome)).size(19.0).strong().color(cor)).sense(Sense::click()));
                    if ativa {
                        let r = resp.rect;
                        ui.painter().rect_filled(Rect::from_min_size(pos2(r.min.x, r.max.y + 4.0), vec2(r.width(), 3.0)), 2, DESTAQUE);
                    }
                    if resp.clicked() {
                        self.aba_filmes = i == 1;
                    }
                    ui.add_space(14.0);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let r = icones::botao(ui, Icone::Menu, 40.0, TEXTO_FRACO, true);
                    egui::Popup::menu(&r).show(|ui| {
                        ui.set_min_width(240.0);
                        if ui.button(t!("Importar .fc ou .clipbook")).clicked() {
                            acao = AcaoGaleria::Aviso(crate::idioma::tr(TEXTO_IMPORTAR).into());
                        }
                        if ui.button(t!("Atualizar lista")).clicked() {
                            self.recarregar(a);
                        }
                    });
                });
            });
        });

        egui::Panel::bottom("galeria_baixo").exact_size(76.0).frame(egui::Frame::NONE.fill(FUNDO)).show(ui, |ui| {
            let r = ui.max_rect();
            let inicio = Rect::from_center_size(pos2(r.min.x + r.width() * 0.17, r.center().y), vec2(80.0, 64.0));
            let buscar = Rect::from_center_size(pos2(r.min.x + r.width() * 0.83, r.center().y), vec2(80.0, 64.0));
            let p = ui.painter();
            icones::desenhar(p, icones::area(inicio.center() - vec2(0.0, 10.0), 30.0), Icone::Casa, DESTAQUE);
            p.text(inicio.center() + vec2(0.0, 18.0), Align2::CENTER_CENTER, t!("INÍCIO"), FontId::proportional(12.0), DESTAQUE);
            icones::desenhar(p, icones::area(buscar.center() - vec2(0.0, 10.0), 30.0), Icone::Buscar, TEXTO);
            p.text(buscar.center() + vec2(0.0, 18.0), Align2::CENTER_CENTER, t!("BUSCAR"), FontId::proportional(12.0), TEXTO);
            if ui.interact(buscar, Id::unique("buscar"), Sense::click()).clicked() {
                self.busca = if self.busca.is_some() { None } else { Some(String::new()) };
                teclado.fechar();
            }
            let mais = Rect::from_center_size(r.center(), vec2(60.0, 60.0));
            let rm = ui.interact(mais, Id::unique("fab"), Sense::click());
            let cor = if rm.is_pointer_button_down_on() { Color32::from_rgb(0x74, 0x9C, 0x7B) } else { DESTAQUE };
            ui.painter().circle_filled(mais.center(), 30.0, cor);
            icones::desenhar(ui.painter(), icones::area(mais.center(), 34.0), Icone::Mais, Color32::WHITE);
            if rm.clicked() {
                self.novo = Some((tf!("Projeto {}", self.projetos.len() + 1), 0, 12));
            }
        });

        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(FUNDO).inner_margin(egui::Margin::symmetric(14, 6))).show(ui, |ui| {
            if let Some(b) = &mut self.busca {
                teclado.campo(ui, Id::unique("campo_busca"), b, t!("Buscar por nome"), false, false);
            }
            if self.aba_filmes {
                if self.filmes.is_empty() {
                    ui.add_space(40.0);
                    ui.vertical_centered(|ui| {
                        ui.label(egui::RichText::new(t!("Nenhum filme exportado ainda.")).color(TEXTO_FRACO));
                        ui.label(egui::RichText::new(t!("No editor, toque em Compartilhar para exportar MP4 ou GIF.")).small().color(TEXTO_FRACO));
                    });
                    return;
                }
                let mut apagar = None;
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for (caminho, tam) in &self.filmes {
                        let nome = caminho.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        let mime = crate::exportar::mime_de(caminho);
                        egui::Frame::NONE.fill(PAINEL).corner_radius(10).inner_margin(10).show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.label(egui::RichText::new(&nome).color(TEXTO));
                            ui.label(egui::RichText::new(crate::exportar::tamanho_legivel(*tam)).size(12.0).color(TEXTO_FRACO));
                            ui.horizontal(|ui| {
                                let c = caminho.to_string_lossy().to_string();
                                if teclado.virtual_ativo() {
                                    if ui.button(t!("Compartilhar")).clicked() {
                                        teclado.chamar_java("compartilhar", &c, mime);
                                    }
                                    if ui.button(t!("Salvar na galeria")).clicked() {
                                        teclado.chamar_java("salvarNaGaleria", &c, mime);
                                    }
                                } else {
                                    ui.label(egui::RichText::new(&c).size(11.0).color(TEXTO_FRACO));
                                }
                                if ui.button(t!("Apagar")).clicked() {
                                    apagar = Some(caminho.clone());
                                }
                            });
                        });
                        ui.add_space(6.0);
                    }
                });
                if let Some(c) = apagar {
                    let _ = std::fs::remove_file(&c);
                    self.filmes = a.filmes();
                }
                return;
            }
            let filtro = self.busca.clone().unwrap_or_default().to_lowercase();
            let lista: Vec<InfoProjeto> = self.projetos.iter().filter(|p| p.nome.to_lowercase().contains(&filtro)).cloned().collect();
            if lista.is_empty() {
                ui.add_space(60.0);
                ui.vertical_centered(|ui| {
                    ui.label(egui::RichText::new(t!("Toque em + para criar sua primeira animação")).color(TEXTO_FRACO));
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(crate::idioma::tr(TEXTO_IMPORTAR)).small().color(TEXTO_FRACO));
                });
                return;
            }
            egui::ScrollArea::vertical().show(ui, |ui| {
                let largura = (ui.available_width() - 14.0) / 2.0;
                let altura_capa = largura * 0.62;
                for par in lista.chunks(2) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 14.0;
                        for info in par {
                            let (r, resp) = ui.allocate_exact_size(vec2(largura, altura_capa + 52.0), Sense::click());
                            let capa = Rect::from_min_size(r.min, vec2(largura, altura_capa));
                            let p = ui.painter();
                            p.rect_filled(capa, 18, PAPEL);
                            if let Some(t) = self.capa(&ctx, &info.dir) {
                                let [tw, th] = t.resolution();
                                let esc = (capa.width() / tw as f32).min(capa.height() / th as f32);
                                let img = Rect::from_center_size(capa.center(), vec2(tw as f32 * esc, th as f32 * esc));
                                // cantos arredondados como o cartão (a capa não passa da borda)
                                let raio = (18.0 - (img.min.x - capa.min.x).min(img.min.y - capa.min.y).max(0.0)).max(0.0);
                                egui::Image::from_texture(&t).corner_radius(raio as u8).paint_at(ui, img);
                            }
                            p.rect_stroke(capa, 18, Stroke::new(1.0, Color32::from_gray(70)), StrokeKind::Inside);
                            let selo = tf!("{} · {} fps", info.duracao_texto(), info.fps);
                            let g = p.layout_no_wrap(selo, FontId::proportional(13.0), Color32::WHITE);
                            let sr = Rect::from_min_size(capa.right_bottom() - g.size() - vec2(22.0, 16.0), g.size() + vec2(14.0, 6.0));
                            p.rect_filled(sr, 10, Color32::from_black_alpha(180));
                            p.galley(sr.min + vec2(7.0, 3.0), g, Color32::WHITE);
                            p.text(pos2(capa.center().x, capa.max.y + 22.0), Align2::CENTER_CENTER, &info.nome, FontId::proportional(16.0), TEXTO);
                            if resp.clicked() {
                                acao = AcaoGaleria::Abrir(info.dir.clone());
                            }
                            resp.context_menu(|ui| {
                                ui.set_min_width(200.0);
                                if ui.button(t!("Renomear")).clicked() {
                                    self.renomear = Some((info.dir.clone(), info.nome.clone()));
                                    ui.close();
                                }
                                if ui.button(t!("Duplicar")).clicked() {
                                    acao = AcaoGaleria::Duplicar(info.dir.clone());
                                    ui.close();
                                }
                                if ui.button(t!("Compartilhar .clipbook")).clicked() {
                                    acao = AcaoGaleria::Exportar(info.dir.clone());
                                    ui.close();
                                }
                                if ui.button(t!("Apagar (fica 30 dias na lixeira)")).clicked() {
                                    acao = AcaoGaleria::Apagar(info.dir.clone());
                                    ui.close();
                                }
                            });
                        }
                    });
                    ui.add_space(10.0);
                }
            });
        });

        // Folha de "novo projeto"
        if let Some((nome, formato, fps)) = &mut self.novo {
            let mut fechar = false;
            let r = egui::Modal::new(Id::unique("novo_projeto")).show(&ctx, |ui| {
                ui.set_width(300.0);
                ui.heading(t!("Novo projeto"));
                teclado.campo(ui, Id::unique("campo_nome_novo"), nome, t!("Nome"), false, false);
                ui.horizontal(|ui| {
                    for (i, (rot, _, _)) in FORMATOS.iter().enumerate() {
                        ui.selectable_value(formato, i, *rot);
                    }
                });
                ui.add(egui::Slider::new(fps, 6..=30).text("fps"));
                ui.label(egui::RichText::new(crate::idioma::tr(TEXTO_IMPORTAR)).small().color(TEXTO_FRACO));
                ui.horizontal(|ui| {
                    if ui.button(t!("Cancelar")).clicked() {
                        fechar = true;
                    }
                    if ui.add(egui::Button::new(egui::RichText::new(t!("Criar")).strong()).fill(DESTAQUE)).clicked() {
                        let (_, w, h) = FORMATOS[*formato];
                        acao = AcaoGaleria::Criar { nome: nome.trim().to_string(), largura: w, altura: h, fps: *fps };
                        fechar = true;
                    }
                });
            });
            if fechar || r.should_close() {
                self.novo = None;
                teclado.fechar();
            }
        }
        if let Some((dir, nome)) = &mut self.renomear {
            let mut fechar = false;
            egui::Modal::new(Id::unique("renomear")).show(&ctx, |ui| {
                ui.heading(t!("Renomear"));
                teclado.campo(ui, Id::unique("campo_renomear"), nome, t!("Nome"), false, false);
                ui.horizontal(|ui| {
                    if ui.button(t!("Cancelar")).clicked() {
                        fechar = true;
                    }
                    if ui.button(t!("Salvar")).clicked() && !nome.trim().is_empty() {
                        acao = AcaoGaleria::Renomear(dir.clone(), nome.clone());
                        fechar = true;
                    }
                });
            });
            if fechar {
                self.renomear = None;
                teclado.fechar();
            }
        }
        acao
    }

    fn logo(&mut self, ctx: &egui::Context) -> Option<TextureHandle> {
        if self.logo.is_none() {
            self.logo = banner(ctx);
        }
        self.logo.clone()
    }

    fn capa(&mut self, ctx: &egui::Context, dir: &PathBuf) -> Option<TextureHandle> {
        self.capas
            .entry(dir.clone())
            .or_insert_with(|| {
                ler_capa(dir).map(|d| {
                    let img = ColorImage::from_rgba_unmultiplied([d.largura as usize, d.altura as usize], &d.px());
                    ctx.load_texture(format!("capa{}", dir.display()), img, TextureOptions::LINEAR)
                })
            })
            .clone()
    }
}

#[cfg(target_os = "android")]
pub const TEXTO_IMPORTAR: &str = "Para importar do FlipaClip, toque no arquivo .fc no seu gerenciador de arquivos e escolha ClipBook.";
#[cfg(not(target_os = "android"))]
pub const TEXTO_IMPORTAR: &str = "Para importar do FlipaClip, arraste um arquivo .fc (ou .clipbook) para esta janela.";

/// O banner da 1.0: "ClipBook" num papel de caderno, sem o fundo preto (arte/1.0).
pub(crate) fn banner(ctx: &egui::Context) -> Option<TextureHandle> {
    let d = clipbook_arquivo::imagem_decodificar(include_bytes!("../assets/banner_clipbook.png")).ok()?;
    let img = ColorImage::from_rgba_unmultiplied([d.largura as usize, d.altura as usize], &d.px());
    let opcoes = TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..TextureOptions::LINEAR };
    Some(ctx.load_texture("banner_clipbook", img, opcoes))
}
