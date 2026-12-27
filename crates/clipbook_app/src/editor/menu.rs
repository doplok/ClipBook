//! Menu ⋮ do editor: folha que sobe de baixo, com uma lista de opções.
//! Algumas abrem uma página própria dentro da folha (projeto, grade, frames).

use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Id, Rect, Sense, Stroke, StrokeKind, Ui};

use super::{Acao, Editor};
use crate::tema::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Pagina {
    #[default]
    Lista,
    Projeto,
    Grade,
    Frames,
    Biblioteca,
    /// Exportar spritesheet dos symbols marcados na Biblioteca.
    Spritesheet,
}

/// Grade de apoio desenhada por cima do canvas (não sai no desenho nem na exportação).
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Grade {
    pub ativa: bool,
    /// Lado de cada quadrado, em pixels do desenho.
    pub tamanho: u32,
    pub opacidade: f32,
}

impl Default for Grade {
    fn default() -> Self {
        Self { ativa: false, tamanho: 64, opacidade: 0.35 }
    }
}

enum Item {
    Pagina(Pagina),
    Onion,
    Mover,
    Grade,
    TelaCheia,
    Imagem,
    Video,
}

impl Editor {
    pub(super) fn folha_menu(&mut self, ctx: &egui::Context, agora: f64) -> Option<Acao> {
        let tela = ctx.content_rect();
        let largura = (tela.width() - 16.0).min(440.0);
        let mut acao = None;
        let mut fechar = false;
        let mut voltar = false;
        let mut escolhido = None;
        let fundo = egui::Area::new(Id::unique("menu_fundo")).fixed_pos(tela.min).order(egui::Order::Middle).fade_in(false).show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(tela.size(), Sense::click());
            ui.painter().rect_filled(r, 0, Color32::from_black_alpha(90));
            resp
        });
        if fundo.inner.clicked() {
            fechar = true;
        }
        let pagina = self.menu_pagina;
        egui::Area::new(Id::unique("folha_menu"))
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, 0.0))
            .order(egui::Order::Foreground)
            .fade_in(false)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(PAINEL)
                    .corner_radius(CornerRadius { nw: 20, ne: 20, sw: 0, se: 0 })
                    .inner_margin(egui::Margin { left: 12, right: 12, top: 8, bottom: 14 })
                    .show(ui, |ui| {
                        ui.set_width(largura);
                        let titulo = match pagina {
                            Pagina::Lista => t!("Opções"),
                            Pagina::Projeto => t!("Projeto"),
                            Pagina::Grade => t!("Grade"),
                            Pagina::Frames => t!("Todos os frames"),
                            Pagina::Biblioteca if self.simbolos.biblioteca.para_tween => t!("Qual symbol vai nesta camada?"),
                            Pagina::Biblioteca => t!("Biblioteca"),
                            Pagina::Spritesheet => t!("Exportar spritesheet"),
                        };
                        let (v, x) = cabecalho(ui, largura, titulo, pagina != Pagina::Lista && !(pagina == Pagina::Biblioteca && self.simbolos.biblioteca.direto));
                        voltar = v;
                        fechar |= x;
                        match pagina {
                            Pagina::Lista => {
                                escolhido = self.lista_menu(ui, largura);
                                ui.add_space(10.0);
                                let exportar = egui::Button::new(egui::RichText::new(t!("Exportar vídeo, GIF ou imagens")).strong().size(17.0).color(Color32::BLACK))
                                    .fill(DESTAQUE)
                                    .corner_radius(14)
                                    .min_size(vec2(largura, 50.0));
                                if super::simbolos::largo(ui, exportar).clicked() {
                                    acao = Some(Acao::Exportar);
                                    fechar = true;
                                }
                            }
                            Pagina::Projeto => self.pagina_projeto(ui, largura, agora),
                            Pagina::Grade => {
                                let g = &mut self.grade;
                                ui.spacing_mut().slider_width = (largura - 170.0).max(90.0);
                                linha_alternar(ui, largura, t!("Mostrar grade"), &mut g.ativa);
                                ui.add(egui::Slider::new(&mut g.tamanho, 8..=400).suffix(t!(" px")).text(t!("Quadrado")));
                                ui.add(egui::Slider::new(&mut g.opacidade, 0.1..=1.0).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)).text(t!("Opacidade")));
                                ui.label(egui::RichText::new(t!("A grade só aparece aqui no editor; não vai para o desenho nem para o vídeo.")).small().color(TEXTO_FRACO));
                            }
                            Pagina::Biblioteca => fechar |= self.pagina_biblioteca(ui, largura, tela.height() * 0.42),
                            Pagina::Spritesheet => fechar |= self.pagina_spritesheet(ui, largura, tela.height() * 0.62),
                            Pagina::Frames => {
                                if let Some(f) = self.pagina_frames(ui, largura, tela.height() * 0.6) {
                                    self.ir_para(f);
                                    fechar = true;
                                }
                            }
                        }
                    });
            });

        match escolhido {
            Some(Item::Pagina(p)) => {
                self.menu_pagina = p;
                self.simbolos.biblioteca = Default::default();
            }
            Some(Item::Onion) => {
                self.painel_onion = true;
                fechar = true;
            }
            Some(Item::Mover) => {
                fechar = true;
                self.comecar_a_mover(None, None);
            }
            Some(Item::Grade) => self.menu_pagina = Pagina::Grade,
            Some(Item::TelaCheia) => {
                self.tela_cheia = true;
                self.tocando = true;
                fechar = true;
            }
            Some(Item::Imagem) => {
                fechar = true;
                if !self.teclado.chamar_java("pedirArquivo", "image/*", "") {
                    acao = Some(Acao::Aviso(t!("Arraste uma imagem (PNG ou JPG) para a janela do ClipBook.").into()));
                }
            }
            Some(Item::Video) => acao = Some(Acao::Aviso(t!("Adicionar vídeo chega numa próxima versão").into())),
            None => {}
        }
        if voltar {
            // da spritesheet volta para a Biblioteca, com os marcados
            self.menu_pagina = if self.menu_pagina == Pagina::Spritesheet { Pagina::Biblioteca } else { Pagina::Lista };
        }
        if fechar {
            self.menu_aberto = false;
            self.menu_pagina = Pagina::Lista;
            self.teclado.fechar();
        }
        acao
    }

    fn lista_menu(&mut self, ui: &mut Ui, largura: f32) -> Option<Item> {
        let mut item = None;
        ui.spacing_mut().item_spacing.y = 2.0;
        if linha(ui, largura, t!("Projeto"), t!("nome, velocidade, tamanho"), Direita::Seta).clicked() {
            item = Some(Item::Pagina(Pagina::Projeto));
        }
        if linha(ui, largura, t!("Ver todos os frames"), t!("toque em um para ir até ele"), Direita::Seta).clicked() {
            item = Some(Item::Pagina(Pagina::Frames));
        }
        if linha(ui, largura, t!("Mover a cena toda"), t!("arrastar, girar ou aumentar todos os frames de uma vez"), Direita::Nada).clicked() {
            item = Some(Item::Mover);
        }
        let n = self.projeto.simbolos.len();
        let sub = match n {
            0 => t!("os symbols do projeto").into(),
            1 => t!("1 symbol").into(),
            _ => tf!("{n} symbols", n = n),
        };
        if linha(ui, largura, t!("Biblioteca"), &sub, Direita::Seta).clicked() {
            item = Some(Item::Pagina(Pagina::Biblioteca));
        }
        separador(ui, largura);
        let onion = self.onion.ativo;
        let r = linha(ui, largura, t!("Onion skin"), t!("desenhos de antes e depois, transparentes"), Direita::Alternar(onion));
        if r.clicked_on_switch {
            self.alternar_onion();
        } else if r.clicked() {
            item = Some(Item::Onion);
        }
        let grade = self.grade.ativa;
        let r = linha(ui, largura, t!("Grade"), t!("quadriculado de apoio"), Direita::Alternar(grade));
        if r.clicked_on_switch {
            self.grade.ativa = !grade;
        } else if r.clicked() {
            item = Some(Item::Grade);
        }
        if self.layout == crate::configuracoes::Layout::Avancado {
            let r = linha_com_icone(ui, largura, crate::icones::Icone::Eixo, t!("Trava de eixo"), t!("arrastar só para os lados, ou só para cima e para baixo"), Direita::Alternar(self.eixo.ligado));
            if r.clicked_on_switch || r.clicked() {
                self.trocar_eixo();
            }
        }
        separador(ui, largura);
        if linha(ui, largura, t!("Adicionar imagem"), t!("PNG ou JPG, vira uma seleção para posicionar"), Direita::Nada).clicked() {
            item = Some(Item::Imagem);
        }
        if linha(ui, largura, t!("Adicionar vídeo"), t!("em breve"), Direita::Nada).clicked() {
            item = Some(Item::Video);
        }
        if linha(ui, largura, t!("Tela cheia"), t!("esconde os botões e toca a animação"), Direita::Nada).clicked() {
            item = Some(Item::TelaCheia);
        }
        item
    }

    fn pagina_projeto(&mut self, ui: &mut Ui, largura: f32, agora: f64) {
        ui.spacing_mut().slider_width = (largura - 150.0).max(90.0);
        ui.label(egui::RichText::new(t!("Nome")).color(TEXTO_FRACO));
        let mut nome = self.projeto.nome.clone();
        if self.teclado.campo(ui, Id::unique("nome_projeto"), &mut nome, t!("Nome do projeto"), false, false) && !nome.trim().is_empty() {
            self.projeto.nome = nome;
            self.mudou_estrutura(agora);
        }
        ui.add_space(4.0);
        ui.label(egui::RichText::new(crate::idioma::escolher("Velocidade", "Speed")).color(TEXTO_FRACO));
        let mut fps = self.projeto.fps;
        if ui.add(egui::Slider::new(&mut fps, 1..=30).suffix(t!(" fps"))).changed() {
            self.projeto.fps = fps;
            self.mudou_estrutura(agora);
        }
        ui.add_space(4.0);
        ui.label(egui::RichText::new(t!("Animar a camada atual em")).color(TEXTO_FRACO));
        ui.horizontal(|ui| {
            for n in 1..=3u16 {
                let dica = match n {
                    1 => t!("cada frame um desenho"),
                    2 => t!("cada desenho dura 2 frames"),
                    _ => t!("cada desenho dura 3 frames"),
                };
                if ui.button(format!("{n}s")).on_hover_text(crate::idioma::tr(&dica)).clicked() {
                    let c = self.camada;
                    self.estrutura(agora, |p| p.animar_em(c, n));
                }
            }
        });
        ui.add_space(4.0);
        let seg = self.projeto.duracao_segundos();
        ui.label(
            egui::RichText::new(tf!("{} × {} px  ·  {} frames  ·  {:.1} s  ·  {} camadas",
                self.projeto.largura,
                self.projeto.altura,
                self.projeto.duracao(),
                seg,
                self.projeto.camadas.len()
            ))
            .small()
            .color(TEXTO_FRACO),
        );
    }

    /// Grade com todos os frames (camadas visíveis empilhadas). Devolve o frame tocado.
    fn pagina_frames(&mut self, ui: &mut Ui, largura: f32, altura_max: f32) -> Option<u32> {
        let ctx = ui.ctx().clone();
        let mut ir = None;
        let total = self.projeto.duracao();
        let colunas = ((largura / 120.0).floor() as usize).clamp(2, 5);
        let lado_w = (largura - (colunas as f32 - 1.0) * 6.0) / colunas as f32;
        let (w, h) = (self.projeto.largura as f32, self.projeto.altura as f32);
        let lado_h = lado_w * h / w;
        egui::ScrollArea::vertical().max_height(altura_max).auto_shrink([false, true]).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for linha0 in (0..total).step_by(colunas) {
                ui.horizontal(|ui| {
                    for f in linha0..(linha0 + colunas as u32).min(total) {
                        let (r, resp) = ui.allocate_exact_size(vec2(lado_w, lado_h + 18.0), Sense::click());
                        let img = Rect::from_min_size(r.min, vec2(lado_w, lado_h));
                        if !ui.is_rect_visible(r) {
                            continue;
                        }
                        let p = ui.painter().clone();
                        p.rect_filled(img, 4, PAPEL);
                        for i in 0..self.projeto.camadas.len() {
                            let c = &self.projeto.camadas[i];
                            if !c.visivel {
                                continue;
                            }
                            let op = c.opacidade;
                            self.pintar_frame(&ctx, &p, i, f, img, Color32::from_white_alpha((op * 255.0) as u8));
                        }
                        let atual = f == self.frame;
                        p.rect_stroke(img, 4, Stroke::new(if atual { 3.0 } else { 1.0 }, if atual { DESTAQUE } else { Color32::from_gray(90) }), StrokeKind::Outside);
                        p.text(pos2(img.center().x, img.max.y + 9.0), Align2::CENTER_CENTER, format!("{}", f + 1), FontId::proportional(12.0), if atual { DESTAQUE } else { TEXTO_FRACO });
                        if resp.clicked() {
                            ir = Some(f);
                        }
                    }
                });
            }
        });
        ir
    }

    /// Grade de apoio por cima do canvas.
    /// Grade por cima do canvas (`para_tela` já aplica zoom, posição e rotação).
    pub(super) fn desenhar_grade(&self, p: &egui::Painter, escala: f32, para_tela: &impl Fn([f32; 2]) -> egui::Pos2) {
        let g = self.grade;
        if !g.ativa || g.tamanho == 0 {
            return;
        }
        if g.tamanho as f32 * escala < 4.0 {
            return;
        }
        let st = Stroke::new(1.0, Color32::from_rgba_unmultiplied(40, 120, 255, (g.opacidade * 255.0) as u8));
        let passo = g.tamanho as f32;
        let p = &if self.pela_camera() { p.with_clip_rect(p.clip_rect().intersect(self.moldura_da_tela())) } else { p.clone() };
        // com a câmera, a grade vai até onde a tela alcança, nas mesmas linhas do canvas
        let (a, b) = if self.camera_da_cena() {
            let v = self.vista();
            let t = p.clip_rect();
            let q = [t.left_top(), t.right_top(), t.right_bottom(), t.left_bottom()].map(|c| v.cena(c));
            let r = egui::Rect::from_points(&q);
            (r.min, r.max)
        } else {
            (pos2(0.0, 0.0), pos2(self.projeto.largura as f32, self.projeto.altura as f32))
        };
        for k in (a.x / passo).floor() as i32 + 1..(b.x / passo).ceil() as i32 {
            let x = k as f32 * passo;
            p.line_segment([para_tela([x, a.y]), para_tela([x, b.y])], st);
        }
        for k in (a.y / passo).floor() as i32 + 1..(b.y / passo).ceil() as i32 {
            let y = k as f32 * passo;
            p.line_segment([para_tela([a.x, y]), para_tela([b.x, y])], st);
        }
    }
}

// ------------------------------------------------------------ peças

pub(super) fn cabecalho(ui: &mut Ui, largura: f32, titulo: &str, com_voltar: bool) -> (bool, bool) {
    let (topo, _) = ui.allocate_exact_size(vec2(largura, 46.0), Sense::hover());
    let p = ui.painter().clone();
    p.rect_filled(Rect::from_center_size(pos2(topo.center().x, topo.min.y + 4.0), vec2(40.0, 4.0)), 2, PAINEL_CLARO);
    let cy = topo.center().y + 4.0;
    let mut voltar = false;
    let mut x_txt = topo.min.x + 4.0;
    if com_voltar {
        let b = Rect::from_center_size(pos2(topo.min.x + 20.0, cy), vec2(40.0, 40.0));
        voltar = ui.interact(b, Id::unique("menu_voltar"), Sense::click()).clicked();
        let c = b.center();
        let st = Stroke::new(2.2, TEXTO);
        p.line_segment([c + vec2(4.0, -7.0), c + vec2(-3.0, 0.0)], st);
        p.line_segment([c + vec2(-3.0, 0.0), c + vec2(4.0, 7.0)], st);
        x_txt += 40.0;
    }
    p.text(pos2(x_txt, cy), Align2::LEFT_CENTER, crate::idioma::tr(&titulo), FontId::proportional(19.0), TEXTO);
    let x = Rect::from_center_size(pos2(topo.max.x - 20.0, cy), vec2(40.0, 40.0));
    let fechar = ui.interact(x, Id::unique("menu_fechar"), Sense::click()).clicked();
    let (c, d) = (x.center(), 7.0);
    let st = Stroke::new(2.0, TEXTO);
    p.line_segment([c - vec2(d, d), c + vec2(d, d)], st);
    p.line_segment([c + vec2(-d, d), c + vec2(d, -d)], st);
    (voltar, fechar)
}

enum Direita {
    Nada,
    Seta,
    Alternar(bool),
}

struct RespostaLinha {
    lugar: Rect,
    clicou: bool,
    clicked_on_switch: bool,
}

impl RespostaLinha {
    fn clicked(&self) -> bool {
        self.clicou
    }
}

fn linha(ui: &mut Ui, largura: f32, titulo: &str, sub: &str, direita: Direita) -> RespostaLinha {
    linha_a_partir(ui, largura, 10.0, titulo, sub, direita)
}

fn linha_com_icone(ui: &mut Ui, largura: f32, icone: crate::icones::Icone, titulo: &'static str, sub: &str, direita: Direita) -> RespostaLinha {
    let r = linha_a_partir(ui, largura, 44.0, titulo, sub, direita);
    let c = r.lugar;
    marcar_lugar(ui, titulo, pos2(c.max.x - 32.0, c.center().y));
    crate::icones::desenhar(ui.painter(), crate::icones::area(pos2(c.min.x + 23.0, c.center().y), 24.0), icone, DESTAQUE);
    r
}

fn linha_a_partir(ui: &mut Ui, largura: f32, x: f32, titulo: &str, sub: &str, direita: Direita) -> RespostaLinha {
    let (r, resp) = ui.allocate_exact_size(vec2(largura, 56.0), Sense::click());
    let p = ui.painter().clone();
    if titulo == "Mover a cena toda" {
        marcar_lugar(ui, "Mover a cena toda", r.center());
    }
    if resp.is_pointer_button_down_on() || resp.hovered() {
        p.rect_filled(r, 12, PAINEL_CLARO.gamma_multiply(0.6));
    }
    p.text(pos2(r.min.x + x, r.center().y - 9.0), Align2::LEFT_CENTER, crate::idioma::tr(&titulo), FontId::proportional(16.5), TEXTO);
    p.text(pos2(r.min.x + x, r.center().y + 11.0), Align2::LEFT_CENTER, crate::idioma::tr(&sub), FontId::proportional(12.5), TEXTO_FRACO);
    let mut no_botao = false;
    match direita {
        Direita::Nada => {}
        Direita::Seta => {
            let c = pos2(r.max.x - 18.0, r.center().y);
            let st = Stroke::new(2.2, TEXTO_FRACO);
            p.line_segment([c + vec2(-3.0, -6.0), c + vec2(3.0, 0.0)], st);
            p.line_segment([c + vec2(3.0, 0.0), c + vec2(-3.0, 6.0)], st);
        }
        Direita::Alternar(ligado) => {
            // chave liga/desliga; o resto da linha abre as opções
            let chave = Rect::from_center_size(pos2(r.max.x - 32.0, r.center().y), vec2(48.0, 28.0));
            let area_toque = chave.expand2(vec2(8.0, 14.0));
            no_botao = resp.clicked() && resp.interact_pointer_pos().is_some_and(|q| area_toque.contains(q));
            p.rect_filled(chave, 14, if ligado { DESTAQUE } else { Color32::from_gray(0x5C) });
            let bx = if ligado { chave.max.x - 14.0 } else { chave.min.x + 14.0 };
            p.circle_filled(pos2(bx, chave.center().y), 11.0, Color32::WHITE);
            // separadorzinho entre "abrir" e a chave
            p.line_segment([pos2(chave.min.x - 14.0, r.min.y + 14.0), pos2(chave.min.x - 14.0, r.max.y - 14.0)], Stroke::new(1.0, PAINEL_CLARO));
        }
    }
    RespostaLinha { clicou: resp.clicked() && !no_botao, clicked_on_switch: no_botao, lugar: r }
}

type LugaresDaTela = std::collections::BTreeMap<&'static str, eframe::egui::Pos2>;

/// Guarda onde uma linha ficou, para o roteiro de teste tocar nela.
pub(super) fn marcar_lugar(ui: &Ui, nome: &'static str, p: eframe::egui::Pos2) {
    ui.ctx().data_mut(|d| {
        d.get_temp_mut_or_default::<LugaresDaTela>(eframe::egui::Id::NULL).insert(nome, p);
    });
}

pub fn linhas_da_tela(ctx: &eframe::egui::Context) -> LugaresDaTela {
    ctx.data(|d| d.get_temp(eframe::egui::Id::NULL)).unwrap_or_default()
}

pub(super) fn linha_alternar(ui: &mut Ui, largura: f32, titulo: &'static str, valor: &mut bool) {
    let (r, resp) = ui.allocate_exact_size(vec2(largura, 44.0), Sense::click());
    marcar_lugar(ui, titulo, pos2(r.max.x - 30.0, r.center().y));
    let p = ui.painter();
    p.text(pos2(r.min.x + 4.0, r.center().y), Align2::LEFT_CENTER, crate::idioma::tr(&titulo), FontId::proportional(16.0), TEXTO);
    let chave = Rect::from_center_size(pos2(r.max.x - 30.0, r.center().y), vec2(48.0, 28.0));
    p.rect_filled(chave, 14, if *valor { DESTAQUE } else { Color32::from_gray(0x5C) });
    let bx = if *valor { chave.max.x - 14.0 } else { chave.min.x + 14.0 };
    p.circle_filled(pos2(bx, chave.center().y), 11.0, Color32::WHITE);
    if resp.clicked() {
        *valor = !*valor;
    }
}

fn separador(ui: &mut Ui, largura: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(largura, 9.0), Sense::hover());
    ui.painter().line_segment([pos2(r.min.x + 10.0, r.center().y), pos2(r.max.x - 10.0, r.center().y)], Stroke::new(1.0, PAINEL_CLARO));
}
