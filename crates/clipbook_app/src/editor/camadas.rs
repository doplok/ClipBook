//! Painel de camadas: folha que sobe de baixo, com miniatura, arrastar para reordenar
//! e as opções de cada camada (nome, opacidade, mistura) atrás da setinha.

use clipbook_nucleo::{ModoMistura, Mudanca};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Id, Rect, Sense, Stroke, StrokeKind, Ui};

use super::Editor;
use crate::icones::{self, Icone};
use crate::tema::*;

const ALTURA_LINHA: f32 = 64.0;
pub(super) const MAX_CAMADAS: usize = 10;

enum Mudar {
    Visivel(usize),
    Travada(usize),
    Modo(usize, ModoMistura),
    Mover(usize, usize),
    Apagar(usize),
    Nova,
}

impl Editor {
    pub(super) fn janela_camadas(&mut self, ctx: &egui::Context, agora: f64) {
        let tela = ctx.content_rect();
        let n = self.projeto.camadas.len();
        let mut fechar = false;
        let mut mudar = None;
        let mut selecionar = None;
        let mut config = self.camada_config;
        let mut opacidade = None;
        let mut nome_novo = None;
        let mut soltou_slider = false;
        let aberto = self.painel_camadas;
        let folha = crate::movimento::folha(ctx, "camadas", aberto, t!("Camadas"), |ui, largura| {
                        let largura = largura.min(440.0);
                        let max_lista = (tela.height() * 0.6 - 120.0).max(ALTURA_LINHA * 2.0);
                        egui::ScrollArea::vertical().max_height(max_lista).auto_shrink([false, true]).show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            let mut linhas = Vec::with_capacity(n);
                            for i in (0..n).rev() {
                                let (r, resp) = ui.allocate_exact_size(vec2(largura, ALTURA_LINHA), Sense::click());
                                linhas.push((i, r));
                                if resp.clicked() {
                                    selecionar = Some(i);
                                }
                                self.linha_camada(ui, i, r, &mut mudar, &mut config);
                                if config == Some(i) {
                                    self.opcoes_camada(ui, i, largura, &mut opacidade, &mut soltou_slider, &mut nome_novo, &mut mudar);
                                }
                            }
                            // arrastar pelo puxador: linha laranja onde a camada vai cair
                            if let Some((de, y)) = self.arrasto_camada {
                                let base = self.projeto.primeira_normal();
                                let alvo = linhas
                                    .iter()
                                    .filter(|l| l.0 >= base)
                                    .min_by(|a, b| (a.1.center().y - y).abs().total_cmp(&(b.1.center().y - y).abs()))
                                    .map(|l| l.0)
                                    .unwrap_or(de);
                                if let Some(&(_, r)) = linhas.iter().find(|l| l.0 == alvo) {
                                    let yl = if alvo > de { r.min.y - 2.0 } else { r.max.y + 2.0 };
                                    if alvo != de {
                                        ui.painter().line_segment([pos2(r.min.x, yl), pos2(r.max.x, yl)], Stroke::new(3.0, DESTAQUE));
                                    }
                                }
                                let solto = !ui.input(|i| i.pointer.any_down());
                                if solto {
                                    if alvo != de {
                                        mudar = Some(Mudar::Mover(de, alvo));
                                    }
                                    self.arrasto_camada = None;
                                }
                            }
                        });
                        ui.add_space(8.0);
                        let pode = self.normais() < MAX_CAMADAS;
                        let botao = egui::Button::new(egui::RichText::new(if pode { t!("+  Nova camada") } else { t!("Limite de 10 camadas normais") }).strong().size(16.0).color(if pode { SOBRE_DESTAQUE } else { TEXTO_FRACO }))
                            .fill(if pode { DESTAQUE } else { PAINEL_MAIS })
                            .corner_radius(14)
                            .min_size(vec2(largura, 46.0));
                        if ui.add_enabled(pode, botao).clicked() {
                            mudar = Some(Mudar::Nova);
                        }
        });
        fechar |= folha.fechar;
        if !aberto {
            return;
        }

        if let Some(i) = selecionar {
            self.escolher_camada(i);
            self.rolar_para_atual = true;
            self.recompor = true;
        }
        if let Some(m) = mudar {
            // mover/apagar mudam os índices: fecha as opções abertas
            let m_aviso = Some(matches!(m, Mudar::Mover(..) | Mudar::Apagar(_)));
            let id_ativa = self.projeto.camadas[self.camada].id;
            let mut nova = None;
            self.estrutura(agora, |p| match m {
                Mudar::Visivel(i) => p.camadas[i].visivel = !p.camadas[i].visivel,
                Mudar::Travada(i) => p.camadas[i].travada = !p.camadas[i].travada,
                Mudar::Modo(i, modo) => p.camadas[i].modo = modo,
                // o Background fica sempre embaixo e não sai
                Mudar::Mover(de, para) if !p.camadas[de].background && para >= p.primeira_normal() => {
                    let c = p.camadas.remove(de);
                    p.camadas.insert(para, c);
                }
                Mudar::Mover(..) => {}
                Mudar::Apagar(i) if !p.camadas[i].background => {
                    p.apagar_camada(i);
                }
                Mudar::Apagar(_) => {}
                Mudar::Nova => nova = Some(p.nova_camada()),
            });
            if matches!(m_aviso, Some(true)) {
                config = None;
            }
            config = config.filter(|&c| c < self.projeto.camadas.len());
            self.camada = nova
                .or_else(|| self.projeto.camadas.iter().position(|c| c.id == id_ativa))
                .unwrap_or(self.camada)
                .min(self.projeto.camadas.len() - 1);
            self.recompor = true;
        }
        // Opacidade e nome: um arrasto/edição inteiro vira um passo só no desfazer.
        if opacidade.is_some() || nome_novo.is_some() {
            if self.camadas_antes.is_none() {
                self.camadas_antes = Some(self.projeto.camadas.clone());
            }
            if let Some((i, op)) = opacidade {
                self.projeto.camadas[i].opacidade = op;
            }
            if let Some((i, nome)) = nome_novo {
                self.projeto.camadas[i].nome = nome;
            }
            self.mudou_estrutura(agora);
        }
        let fechou_config = config != self.camada_config;
        if soltou_slider || fechar || fechou_config {
            if let Some(antes) = self.camadas_antes.take() {
                if antes != self.projeto.camadas {
                    self.historico.registrar(Mudanca::Estrutura { antes, depois: self.projeto.camadas.clone() });
                }
            }
        }
        self.camada_config = config;
        if fechar {
            self.painel_camadas = false;
            self.camada_config = None;
            self.arrasto_camada = None;
            self.teclado.fechar();
        }
    }

    fn linha_camada(&mut self, ui: &mut Ui, i: usize, r: Rect, mudar: &mut Option<Mudar>, config: &mut Option<usize>) {
        let ctx = ui.ctx().clone();
        let ativa = i == self.camada;
        let arrastando = self.arrasto_camada.is_some_and(|(de, _)| de == i);
        let p = ui.painter().clone();
        let fundo = if ativa { DESTAQUE.gamma_multiply(0.28) } else { PAINEL_CLARO.gamma_multiply(0.55) };
        p.rect_filled(r, 12, fundo);
        if ativa {
            p.rect_stroke(r, 12, Stroke::new(2.0, DESTAQUE), StrokeKind::Inside);
        }
        // puxador (três tracinhos); o Background não muda de lugar
        let alca = Rect::from_min_size(r.min, vec2(36.0, r.height()));
        let fixa = self.projeto.camadas[i].background;
        let resp = ui.interact(alca, Id::unique(("alca_camada", i)), if fixa { Sense::hover() } else { Sense::drag() });
        for k in (-1..=1).filter(|_| !fixa) {
            let y = alca.center().y + k as f32 * 6.0;
            p.line_segment([pos2(alca.center().x - 8.0, y), pos2(alca.center().x + 8.0, y)], Stroke::new(2.0, if arrastando { DESTAQUE } else { TEXTO_FRACO }));
        }
        if resp.drag_started() {
            self.arrasto_camada = Some((i, r.center().y));
        }
        if resp.dragged() {
            if let Some(pos) = resp.interact_pointer_pos() {
                self.arrasto_camada = Some((i, pos.y));
            }
        }
        // miniatura do frame atual, sobre papel
        let (w, h) = (self.projeto.largura as f32, self.projeto.altura as f32);
        let caixa = Rect::from_min_size(pos2(alca.max.x, r.min.y + 8.0), vec2(72.0, r.height() - 16.0));
        let esc = (caixa.width() / w).min(caixa.height() / h);
        let img = Rect::from_center_size(caixa.center(), vec2(w * esc, h * esc));
        p.rect_filled(img, 3, PAPEL);
        let tint = if self.projeto.camadas[i].visivel { Color32::WHITE } else { Color32::from_white_alpha(80) };
        self.pintar_frame(&ctx, &p, i, self.frame, img, tint);
        p.rect_stroke(img, 3, Stroke::new(1.0, Color32::from_gray(90)), StrokeKind::Outside);
        let c = &self.projeto.camadas[i];
        // nome, modo e opacidade
        let x_txt = caixa.max.x + 10.0;
        let cor_nome = if c.visivel { TEXTO } else { TEXTO_FRACO };
        p.text(pos2(x_txt, r.center().y - 9.0), Align2::LEFT_CENTER, &c.nome, FontId::proportional(16.0), cor_nome);
        let tipo = if c.background { t!("Fundo  ·  ") } else if c.tweening() { t!("Tweening  ·  ") } else if c.mascara.is_some() { t!("máscara  ·  ") } else { "" };
        let info = if c.modo.e_normal() { format!("{:.0}%", c.opacidade * 100.0) } else { format!("{:.0}%  ·  {}", c.opacidade * 100.0, crate::idioma::tr(c.modo.nome())) };
        p.text(pos2(x_txt, r.center().y + 11.0), Align2::LEFT_CENTER, format!("{tipo}{info}"), FontId::proportional(12.5), TEXTO_FRACO);
        // botões da direita: olho, cadeado, setinha
        let mut x = r.max.x - 4.0;
        let mut botao = |nome: &str, desenhar: &dyn Fn(&egui::Painter, Rect)| {
            let b = Rect::from_min_max(pos2(x - 42.0, r.min.y), pos2(x, r.max.y));
            x -= 42.0;
            desenhar(&p, b);
            ui.interact(b, Id::unique((nome, i)), Sense::click()).clicked()
        };
        let aberta = *config == Some(i);
        if botao("config_camada", &|p, b| {
            let c = b.center();
            let st = Stroke::new(2.2, if aberta { DESTAQUE } else { TEXTO });
            if aberta {
                p.line_segment([c + vec2(-6.0, -3.0), c + vec2(0.0, 3.0)], st);
                p.line_segment([c + vec2(0.0, 3.0), c + vec2(6.0, -3.0)], st);
            } else {
                p.line_segment([c + vec2(-3.0, -6.0), c + vec2(3.0, 0.0)], st);
                p.line_segment([c + vec2(3.0, 0.0), c + vec2(-3.0, 6.0)], st);
            }
        }) {
            *config = if aberta { None } else { Some(i) };
        }
        let travada = c.travada;
        if botao("trava_camada", &|p, b| icones::desenhar(p, icones::area(b.center(), 26.0), Icone::Cadeado, if travada { DESTAQUE } else { DESATIVADO })) {
            *mudar = Some(Mudar::Travada(i));
        }
        let olho = if c.visivel { Icone::Olho } else { Icone::OlhoFechado };
        let visivel = c.visivel;
        if botao("olho_camada", &|p, b| icones::desenhar(p, icones::area(b.center(), 26.0), olho, if visivel { TEXTO } else { DESATIVADO })) {
            *mudar = Some(Mudar::Visivel(i));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn opcoes_camada(
        &mut self,
        ui: &mut Ui,
        i: usize,
        largura: f32,
        opacidade: &mut Option<(usize, f32)>,
        soltou: &mut bool,
        nome_novo: &mut Option<(usize, String)>,
        mudar: &mut Option<Mudar>,
    ) {
        if self.projeto.camadas[i].background {
            self.opcoes_do_background(ui, largura);
            return;
        }
        // sempre sobra uma camada normal para desenhar
        let pode_apagar = self.normais() > 1 || self.projeto.camadas[i].tweening();
        let mut abrir_ficha = false;
        let mut transformar = false;
        let pode_transformar = self.normais() > 1 && !self.projeto.camadas[i].tweening() && self.projeto.camadas[i].mascara.is_none();
        egui::Frame::NONE.fill(FUNDO).corner_radius(12).inner_margin(10).show(ui, |ui| {
            ui.set_width(largura - 20.0);
            ui.spacing_mut().slider_width = (largura - 170.0).max(90.0);
            let c = &self.projeto.camadas[i];
            let mut nome = c.nome.clone();
            if self.teclado.campo(ui, Id::unique(("nome_camada", i)), &mut nome, t!("Nome da camada"), false, false) && !nome.is_empty() {
                *nome_novo = Some((i, nome));
            }
            let c = &self.projeto.camadas[i];
            let mut op = c.opacidade;
            let r = ui.add(egui::Slider::new(&mut op, 0.0..=1.0).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)).text(t!("Opacidade")));
            if r.changed() {
                *opacidade = Some((i, op));
            }
            *soltou = !r.dragged();
            let mut modo = c.modo;
            ui.horizontal_wrapped(|ui| {
                ui.label(t!("Mesclagem:"));
                for m in ModoMistura::TODOS {
                    ui.selectable_value(&mut modo, m, crate::idioma::tr(m.nome()));
                }
            });
            ui.label(egui::RichText::new(crate::idioma::tr(modo.dica())).small().color(TEXTO_FRACO));
            if modo != c.modo {
                *mudar = Some(Mudar::Modo(i, modo));
            }
            if self.layout == crate::configuracoes::Layout::Avancado && ui.button(t!("Máscara, Profundidade e Fixa na tela")).clicked() {
                abrir_ficha = true;
            }
            if self.layout == crate::configuracoes::Layout::Avancado && pode_transformar && ui.button(t!("Transformar em Tweening")).on_hover_text(t!("A camada inteira vira um symbol que você move com keyframes")).clicked() {
                transformar = true;
            }
            if ui.add_enabled(pode_apagar, egui::Button::new(egui::RichText::new(t!("Apagar camada")).color(VERMELHO))).clicked() {
                *mudar = Some(Mudar::Apagar(i));
            }
        });
        if transformar {
            self.painel_camadas = false;
            self.transformar_em_tweening(i);
        }
        if abrir_ficha {
            self.escolher_camada(i);
            (self.ficha, self.painel_camadas) = (true, false);
        }
    }
}
