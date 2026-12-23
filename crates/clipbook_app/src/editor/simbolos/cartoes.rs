//! Cartões do symbol escolhido: Frames, Cor, Filtros e Forma.
//!
//! Ficam embaixo, sem escurecer a tela: dá para ver o symbol mudando e tocar em outro, que o
//! cartão passa para ele. Cada toque ou arrasto vira um passo do desfazer.

use clipbook_nucleo::{Cor, Filtros, Formato, Instancia, ModoSimbolo};
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Id, Rect, Sense, Stroke, StrokeKind, Ui};

use super::super::cor::{botao_amostra, AlvoCor};
use super::super::menu::{cabecalho, linha_alternar};
use super::super::tweening::BotaoDaBarra;
use super::super::Editor;
use super::{Janela, AZUL, UV};
use crate::icones::Icone;
use crate::tema::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum Cartao {
    Frames,
    Cor,
    Filtros,
    Forma,
}

/// De quem é a cor que está sendo escolhida.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CorDoSimbolo {
    Tinta,
    Sombra,
    Brilho,
}

impl Editor {
    /// Ações do symbol escolhido, no lugar das ferramentas: um ícone com o nome embaixo.
    pub(in super::super) fn barra_do_simbolo(&mut self, ui: &mut Ui, i: &Instancia) {
        let aberto = self.simbolos.cartao;
        let frames = self.projeto.simbolo(i.simbolo).map_or(1, |s| s.duracao());
        let botoes = [
            ("OK", Icone::Certo, true, false),
            ("Editar", Icone::Editar, false, false),
            ("Frames", Icone::Frames, aberto == Some(Cartao::Frames), false),
            ("Cor", Icone::Cor, aberto == Some(Cartao::Cor), !i.cor.neutra() || i.opacidade != 1.0),
            ("Filtros", Icone::Filtros, aberto == Some(Cartao::Filtros), i.filtros.algum()),
            ("Forma", Icone::Forma, aberto == Some(Cartao::Forma), i.formato.is_some()),
            ("Mais", Icone::Menu, false, false),
        ]
        .map(|(nome, icone, ligado, usado)| BotaoDaBarra { nome, icone, ligado, usado, apagado: false });
        let tocou = self.barra_de_botoes_com(ui, &botoes, true);
        let cartao = match tocou {
            Some("OK") => return self.soltar_simbolo(),
            Some("Lixeira") => {
                self.apagar_escolhido();
                return self.mostrar_apagado();
            }
            Some("Editar") => return self.abrir_escolhido(),
            Some("Mais") => {
                self.simbolos.cartao = None;
                self.simbolos.janela = Some(Janela::Mais);
                return;
            }
            Some("Frames") if frames < 2 => {
                self.aviso_pendente = Some(t!("Este symbol tem um frame só. Toque em Editar para desenhar mais.").into());
                return;
            }
            Some("Frames") => Cartao::Frames,
            Some("Cor") => Cartao::Cor,
            Some("Filtros") => Cartao::Filtros,
            Some("Forma") => Cartao::Forma,
            _ => return,
        };
        self.simbolos.cartao = (aberto != Some(cartao)).then_some(cartao);
    }

    /// A timeline andou com um cartão aberto: continua no mesmo symbol, se ele está no frame novo.
    pub(in super::super) fn seguir_escolha(&mut self) {
        let Some(e) = self.simbolos.escolha.filter(|e| self.simbolos.cartao.is_some() && e.frame != self.frame && e.camada == self.camada) else { return };
        let c = &self.projeto.camadas[self.camada];
        let Some(qual) = self.simbolos.do_cartao else { return };
        let Some(v) = c.celula_no_frame(self.frame).map(|i| &c.celulas[i].simbolos) else { return };
        let lugar = v.get(e.i).filter(|s| s.simbolo == qual).map(|_| e.i).or_else(|| v.iter().position(|s| s.simbolo == qual));
        if let Some(i) = lugar {
            self.firmar_simbolo();
            self.simbolos.escolha = Some(super::Escolha { frame: self.frame, i, ..e });
        }
    }

    /// Cartão aberto num frame em que o symbol não aparece: volta quando ele voltar.
    pub(in super::super) fn cartao_esperando(&self) -> bool {
        if self.tween_escolhida() {
            return self.simbolos.cartao.is_some() && !self.tocando;
        }
        let e = self.simbolos.escolha.filter(|e| e.frame != self.frame && e.camada == self.camada);
        self.simbolos.cartao.is_some() && e.is_some() && self.ferramenta == crate::Ferramenta::Laco && !self.tocando
    }

    pub(in super::super) fn cartoes_do_simbolo(&mut self, ctx: &egui::Context) {
        if self.simbolos.cartao.is_none() {
            return;
        }
        if (self.simbolos.escolha.is_none() && !self.tween_escolhida()) || self.selecao.is_some() || self.dentro_de_outra_coisa() {
            self.simbolos.cartao = None;
            return;
        }
        // num frame sem ele, o cartão espera; com a cor aberta, dá lugar a ela
        let Some((_, k, i)) = self.simbolo_escolhido().filter(|_| self.seletor_cor.is_none() && !self.conta_gotas_ativo) else { return };
        self.simbolos.do_cartao = Some(i.simbolo);
        let mut novo = i.clone();
        let cartao = self.simbolos.cartao.unwrap();
        let fechar = match cartao {
            Cartao::Frames => self.cartao_frames(ctx, k, &i),
            Cartao::Cor => self.cartao_cor(ctx, &mut novo),
            Cartao::Filtros => self.cartao_filtros(ctx, &mut novo),
            Cartao::Forma => self.cartao_forma(ctx, &mut novo),
        };
        if novo != i {
            self.mudar_simbolo(|i| *i = novo);
        }
        if fechar {
            self.simbolos.cartao = None;
        }
        // cada toque ou arrasto é um passo do desfazer
        if self.simbolos.pega.is_none() && !ctx.input(|i| i.pointer.any_down()) {
            self.firmar_simbolo();
        }
    }

    fn dentro_de_outra_coisa(&self) -> bool {
        self.cam.escolhida || self.inbetween_em_uso() || self.tocando || self.simbolos.janela.is_some()
    }

    // ------------------------------------------------------------ Frames

    fn cartao_frames(&mut self, ctx: &egui::Context, k: usize, i: &Instancia) -> bool {
        let n = self.projeto.simbolo(i.simbolo).map_or(1, |s| s.duracao());
        let agora = self.quadro_agora(i);
        let (mut escolheu, mut andar, mut avancar) = (None, 0, self.simbolos.avancar_ao_escolher);
        let (frame, total) = (self.frame, self.projeto.duracao());
        let fechar = cartao(ctx, "cartao_frames", |ui, largura| {
            let x = cabecalho(ui, largura, "Frames", false).1;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let l = (largura - 8.0 * 2.0 - 150.0) / 2.0;
                for (seta, d, nome) in [("‹", -1i32, "frames ‹"), ("", 0, ""), ("›", 1, "frames ›")] {
                    if d == 0 {
                        let (r, _) = ui.allocate_exact_size(vec2(150.0, 38.0), Sense::hover());
                        ui.painter().text(r.center(), Align2::CENTER_CENTER, tf!("Frame {} de {total}", frame + 1, total = total), FontId::proportional(15.0), TEXTO);
                        continue;
                    }
                    let pode = if d < 0 { frame > 0 } else { frame + 1 < total };
                    let (r, resp) = ui.allocate_exact_size(vec2(l, 38.0), if pode { Sense::click() } else { Sense::hover() });
                    ui.painter().rect_filled(r, 11, if pode { PAINEL_CLARO } else { PAINEL_CLARO.gamma_multiply(0.5) });
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, seta, FontId::proportional(22.0), if pode { TEXTO } else { DESATIVADO });
                    self.linhas.lugares.botoes.insert(nome, r.center());
                    if resp.clicked() {
                        andar = d;
                    }
                }
            });
            const VAO: f32 = 6.0;
            let colunas = 5;
            let l = (largura - VAO * (colunas - 1) as f32) / colunas as f32;
            egui::ScrollArea::vertical().id_salt("frames_de_dentro").max_height(l * 2.4).auto_shrink([false, true]).show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(VAO, VAO);
                let todos: Vec<u32> = (0..n).collect();
                for fila in todos.chunks(colunas) {
                    ui.horizontal(|ui| {
                        for &q in fila {
                            let (r, resp) = ui.allocate_exact_size(vec2(l, l), Sense::click());
                            if q < 8 {
                                self.linhas.lugares.botoes.insert(["dentro 1", "dentro 2", "dentro 3", "dentro 4", "dentro 5", "dentro 6", "dentro 7", "dentro 8"][q as usize], r.center());
                            }
                            if resp.clicked() {
                                escolheu = Some(q);
                            }
                            if !ui.is_rect_visible(r) {
                                continue;
                            }
                            let t = self.mini_do_simbolo(ctx, i.simbolo, q);
                            let p = ui.painter();
                            p.rect_filled(r, 10, PAPEL);
                            p.image(t.id(), r.shrink(3.0), UV, Color32::WHITE);
                            let este = q == agora;
                            let selo = Rect::from_min_size(r.min + vec2(4.0, 4.0), vec2(if q < 9 { 17.0 } else { 23.0 }, 16.0));
                            p.rect_filled(selo, 6, if este { DESTAQUE } else { Color32::from_black_alpha(150) });
                            p.text(selo.center(), Align2::CENTER_CENTER, q + 1, FontId::proportional(11.5), if este { Color32::BLACK } else { Color32::WHITE });
                            if este {
                                p.rect_stroke(r, 10, Stroke::new(3.0, DESTAQUE), StrokeKind::Inside);
                            }
                        }
                    });
                }
            });
            linha_alternar(ui, largura, t!("Avançar ao escolher"), &mut avancar);
            ui.add(egui::Label::new(egui::RichText::new(t!("O que você tocar vale deste frame até a próxima escolha.")).size(13.0).color(TEXTO_FRACO)).selectable(false));
            x
        });
        self.simbolos.avancar_ao_escolher = avancar;
        if let Some(q) = escolheu {
            let (c, f) = (self.camada, self.frame);
            // já é o que aparece, e parado: só avança
            if !(i.modo == ModoSimbolo::Parado && q == agora) {
                self.firmar_simbolo();
                if self.tween_escolhida() {
                    let t = self.instante();
                    if !self.camada_bloqueada(c) {
                        self.estrutura(self.agora, |p| p.mexer_no_frame(c, t, |v| (v[0].modo, v[0].ini) = (ModoSimbolo::Parado, q as i32)));
                    }
                } else if !self.camada_bloqueada(c) {
                    self.estrutura(self.agora, |p| p.escolher_quadro(c, f, k, q));
                }
                self.recompor = true;
            }
            // com a estrutura mudada, a escolha volta para o mesmo symbol
            if !self.tween_escolhida() {
                self.simbolos.escolha = Some(super::Escolha { frame: f, camada: c, i: k });
            }
            self.simbolos.cartao = Some(Cartao::Frames);
            if avancar && f + 1 < self.projeto.duracao() {
                andar = 1;
            }
        }
        if andar != 0 {
            self.ir_para((self.frame as i32 + andar).max(0) as u32);
            self.rolar_para_atual = true;
        }
        fechar
    }

    // ------------------------------------------------------------ Cor

    fn cartao_cor(&mut self, ctx: &egui::Context, novo: &mut Instancia) -> bool {
        let (mut abrir, mut canais) = (false, self.simbolos.por_canal);
        // entre keyframes, sumir aos poucos vai até o zero
        let menor = if self.tween_escolhida() { 0.0 } else { 0.05 };
        let fechar = cartao(ctx, "cartao_cor", |ui, largura| {
            let (zerar, x) = cabecalho_com_botao(ui, largura, "Cor", t!("Zerar"), !novo.cor.neutra() || novo.opacidade != 1.0);
            let largura = largura - 10.0; // a barra de rolagem
            if zerar {
                (novo.cor, novo.opacidade) = (Cor::default(), 1.0);
            }
            rolavel(ctx, ui, |ui| {
                let c = &mut novo.cor;
                barra(ui, largura, t!("Brilho"), &mut c.brilho, -1.0..=1.0, 100.0, "%", 0.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    barra(ui, largura - 42.0, t!("Tinta"), &mut c.forca, 0.0..=1.0, 100.0, "%", 0.0);
                    let [r, g, b] = c.tinta;
                    let a = botao_amostra(ui, [r, g, b, 255], 36.0);
                    self.linhas.lugares.botoes.insert("cor da tinta", a.rect.center());
                    abrir = a.clicked();
                });
                barra(ui, largura, t!("Saturação"), &mut c.saturacao, 0.0..=2.0, 100.0, "%", 1.0);
                barra(ui, largura, t!("Opacidade"), &mut novo.opacidade, menor..=1.0, 100.0, "%", 1.0);
                linha_alternar(ui, largura, t!("Cor por canal"), &mut canais);
                if canais {
                    let c = &mut novo.cor;
                    for (k, nome) in [t!("Vermelho"), t!("Verde"), t!("Azul")].into_iter().enumerate() {
                        barra(ui, largura, nome, &mut c.canais[k], -1.0..=1.0, 100.0, "%", 1.0);
                        barra(ui, largura, t!("   somar"), &mut c.soma[k], -255.0..=255.0, 1.0, "", 0.0);
                    }
                }
            });
            x
        });
        self.simbolos.por_canal = canais;
        if abrir {
            self.abrir_seletor_cor(AlvoCor::Symbol(CorDoSimbolo::Tinta));
        }
        fechar
    }

    // ------------------------------------------------------------ Filtros

    fn cartao_filtros(&mut self, ctx: &egui::Context, novo: &mut Instancia) -> bool {
        let copiados = self.simbolos.filtros_copiados;
        let (mut abrir, mut copiar) = (None, false);
        let fechar = cartao(ctx, "cartao_filtros", |ui, largura| {
            let (zerar, x) = cabecalho_com_botao(ui, largura, t!("Filtros"), t!("Zerar"), !novo.filtros.padrao());
            let largura = largura - 10.0; // a barra de rolagem
            if zerar {
                novo.filtros = Filtros::default();
            }
            rolavel(ctx, ui, |ui| {
                let f = &mut novo.filtros;
                let mut cor = |ui: &mut Ui, c: [u8; 3], qual: CorDoSimbolo, nome: &'static str| {
                    let a = botao_amostra(ui, [c[0], c[1], c[2], 255], 36.0);
                    self.linhas.lugares.botoes.insert(nome, a.rect.center());
                    if a.clicked() {
                        abrir = Some(qual);
                    }
                };
                linha_alternar(ui, largura, t!("Sombra"), &mut f.sombra.ligada);
                if f.sombra.ligada {
                    let s = &mut f.sombra;
                    barra(ui, largura, t!("Distância"), &mut s.distancia, 0.0..=100.0, 1.0, "", 26.0);
                    barra(ui, largura, t!("Ângulo"), &mut s.angulo, 0.0..=360.0, 1.0, "°", 45.0);
                    barra(ui, largura, t!("Suavidade"), &mut s.suavidade, 0.0..=40.0, 1.0, "", 10.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        barra(ui, largura - 42.0, t!("Força"), &mut s.forca, 0.0..=1.0, 100.0, "%", 0.5);
                        cor(ui, s.cor, CorDoSimbolo::Sombra, "cor da sombra");
                    });
                    linha_alternar(ui, largura, t!("Só a sombra"), &mut s.so_ela);
                }
                linha_alternar(ui, largura, t!("Desfoque"), &mut f.desfoque.ligado);
                if f.desfoque.ligado {
                    barra(ui, largura, t!("Tamanho"), &mut f.desfoque.tamanho, 0.0..=40.0, 1.0, "", 6.0);
                }
                linha_alternar(ui, largura, t!("Brilho em volta"), &mut f.brilho.ligado);
                if f.brilho.ligado {
                    let b = &mut f.brilho;
                    ui.push_id("brilho", |ui| barra(ui, largura, t!("Tamanho"), &mut b.tamanho, 2.0..=50.0, 1.0, "", 14.0));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.push_id("brilho força", |ui| barra(ui, largura - 42.0, t!("Força"), &mut b.forca, 0.2..=4.0, 100.0, "%", 1.6));
                        cor(ui, b.cor, CorDoSimbolo::Brilho, "cor do brilho");
                    });
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let l = (largura - 8.0) / 2.0;
                    for (nome, pode) in [("Copiar filtros", f.algum()), (t!("Colar filtros"), copiados.is_some())] {
                        let b = egui::Button::new(egui::RichText::new(crate::idioma::tr(&nome)).size(15.0)).min_size(vec2(l, 42.0)).corner_radius(12).fill(PAINEL_CLARO);
                        let r = ui.add_enabled(pode, b);
                        self.linhas.lugares.botoes.insert(nome, r.rect.center());
                        if r.clicked() && nome == "Copiar filtros" {
                            copiar = true;
                        } else if r.clicked() {
                            *f = copiados.unwrap_or_default();
                        }
                    }
                });
            });
            x
        });
        if copiar {
            self.simbolos.filtros_copiados = Some(novo.filtros);
            self.aviso_pendente = Some(t!("Filtros copiados. Toque em outro symbol e em Colar filtros.").into());
        }
        if let Some(c) = abrir {
            self.abrir_seletor_cor(AlvoCor::Symbol(c));
        }
        fechar
    }

    /// Cor de uma parte do symbol escolhido, para o seletor de cor.
    pub(in super::super) fn cor_do_simbolo(&self, qual: CorDoSimbolo) -> [u8; 4] {
        let Some((.., i)) = self.simbolo_escolhido() else { return [0, 0, 0, 255] };
        let [r, g, b] = match qual {
            CorDoSimbolo::Tinta => i.cor.tinta,
            CorDoSimbolo::Sombra => i.filtros.sombra.cor,
            CorDoSimbolo::Brilho => i.filtros.brilho.cor,
        };
        [r, g, b, 255]
    }

    pub(in super::super) fn por_cor_no_simbolo(&mut self, qual: CorDoSimbolo, [r, g, b, _]: [u8; 4]) {
        self.mudar_simbolo(|i| match qual {
            CorDoSimbolo::Tinta => {
                i.cor.tinta = [r, g, b];
                if i.cor.forca == 0.0 {
                    i.cor.forca = 1.0; // escolher a cor já mostra ela
                }
            }
            CorDoSimbolo::Sombra => i.filtros.sombra.cor = [r, g, b],
            CorDoSimbolo::Brilho => i.filtros.brilho.cor = [r, g, b],
        });
    }

    // ------------------------------------------------------------ Forma

    fn cartao_forma(&mut self, ctx: &egui::Context, novo: &mut Instancia) -> bool {
        let caixa = self.caixa_do_simbolo(novo.simbolo);
        let persp = matches!(novo.formato, Some(Formato::Perspectiva { .. }));
        let malha = matches!(novo.formato, Some(Formato::Malha { .. }));
        cartao(ctx, "cartao_forma", |ui, largura| {
            let x = cabecalho(ui, largura, t!("Forma"), false).1;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let l = (largura - 16.0) / 3.0;
                for (nome, ligado) in [("Normal", novo.formato.is_none()), ("Perspectiva", persp), ("Deformar", malha)] {
                    let tinta = if ligado { Color32::BLACK } else { TEXTO };
                    let r = ui.add(egui::Button::new(egui::RichText::new(crate::idioma::tr(&nome)).size(15.0).color(tinta)).min_size(vec2(l, 44.0)).corner_radius(12).fill(if ligado { DESTAQUE } else { PAINEL_CLARO }));
                    self.linhas.lugares.botoes.insert(nome, r.rect.center());
                    if r.clicked() && !ligado {
                        novo.formato = match nome {
                            "Perspectiva" => Some(Formato::perspectiva(&novo.formato, caixa)),
                            "Deformar" => Some(Formato::malha(&novo.formato, caixa)),
                            _ => None,
                        };
                    }
                }
            });
            let frase = match novo.formato {
                Some(Formato::Perspectiva { .. }) => t!("Puxe os 4 cantos."),
                Some(Formato::Malha { .. }) => t!("Puxe os pontos da grade."),
                _ => t!("Escolha um modo para puxar os cantos ou a grade."),
            };
            ui.add(egui::Label::new(egui::RichText::new(crate::idioma::tr(&frase)).size(13.5).color(TEXTO_FRACO)).selectable(false));
            x
        })
    }
}

/// Folha de baixo que não escurece nem prende a tela. `true` = fechar.
fn cartao(ctx: &egui::Context, id: &str, conteudo: impl FnOnce(&mut Ui, f32) -> bool) -> bool {
    let tela = ctx.content_rect();
    let largura = (tela.width() - 24.0).min(440.0);
    egui::Area::new(Id::unique(id.to_owned()))
        .anchor(Align2::CENTER_BOTTOM, vec2(0.0, 0.0))
        .order(egui::Order::Foreground)
        .fade_in(false)
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(PAINEL)
                .corner_radius(CornerRadius { nw: 20, ne: 20, sw: 0, se: 0 })
                .inner_margin(egui::Margin { left: 12, right: 12, top: 8, bottom: 14 })
                .stroke(Stroke::new(1.0, PAINEL_CLARO))
                .show(ui, |ui| {
                    ui.set_width(largura);
                    ui.spacing_mut().item_spacing.y = 5.0;
                    conteudo(ui, largura)
                })
                .inner
        })
        .inner
}

/// O cartão não passa da metade de baixo da tela: o resto rola.
fn rolavel(ctx: &egui::Context, ui: &mut Ui, conteudo: impl FnOnce(&mut Ui)) {
    egui::ScrollArea::vertical().max_height((ctx.content_rect().height() * 0.36).max(150.0)).auto_shrink([false, true]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        conteudo(ui);
    });
}

/// Título, um botão de texto e o X. Devolve (tocou no botão, fechar).
fn cabecalho_com_botao(ui: &mut Ui, largura: f32, titulo: &str, botao: &str, pode: bool) -> (bool, bool) {
    let y = ui.cursor().min.y;
    let x = cabecalho(ui, largura, titulo, false).1;
    let r = Rect::from_min_size(pos2(ui.max_rect().min.x + largura - 128.0, y + 10.0), vec2(74.0, 34.0));
    let resp = ui.interact(r, ui.scope_id().with(("cabecalho", botao)), if pode { Sense::click() } else { Sense::hover() });
    ui.painter().rect_filled(r, 11, PAINEL_CLARO.gamma_multiply(if pode { 1.0 } else { 0.5 }));
    ui.painter().text(r.center(), Align2::CENTER_CENTER, crate::idioma::tr(&botao), FontId::proportional(14.5), if pode { TEXTO } else { DESATIVADO });
    (resp.clicked(), x)
}

/// "Nome  ───o───  50%". `vezes` e `unidade` são só de como o número aparece; perto de `normal`
/// a barrinha gruda nele.
#[allow(clippy::too_many_arguments)]
pub(in super::super) fn barra(ui: &mut Ui, largura: f32, nome: &'static str, v: &mut f64, faixa: std::ops::RangeInclusive<f64>, vezes: f64, unidade: &str, normal: f64) {
    let (a, z) = (*faixa.start(), *faixa.end());
    let (r, resp) = ui.allocate_exact_size(vec2(largura, 38.0), Sense::click_and_drag());
    let trilho = Rect::from_min_max(pos2(r.min.x + 86.0, r.center().y - 2.5), pos2(r.max.x - 58.0, r.center().y + 2.5));
    super::super::menu::marcar_lugar(ui, nome, pos2(trilho.min.x + trilho.width() * ((*v - a) / (z - a)) as f32, r.center().y));
    if let Some(m) = resp.interact_pointer_pos().filter(|_| resp.dragged() || resp.clicked()) {
        let t = ((m.x - trilho.min.x) / trilho.width()).clamp(0.0, 1.0) as f64;
        let mut n = a + (z - a) * t;
        if (n - normal).abs() < (z - a) * 0.02 {
            n = normal;
        }
        *v = ((n * vezes).round() / vezes).clamp(a, z);
    }
    let p = ui.painter();
    p.text(pos2(r.min.x + 2.0, r.center().y), Align2::LEFT_CENTER, crate::idioma::tr(&nome), FontId::proportional(14.5), TEXTO);
    p.rect_filled(trilho, 3, FUNDO);
    let em = |v: f64| trilho.min.x + trilho.width() * ((v - a) / (z - a)).clamp(0.0, 1.0) as f32;
    // a parte pintada sai do zero, quando ele está no meio
    let (zero, x) = (em(if a < 0.0 { 0.0 } else { a }), em(*v));
    p.rect_filled(Rect::from_min_max(pos2(zero.min(x), trilho.min.y), pos2(zero.max(x), trilho.max.y)), 3, DESTAQUE);
    p.circle(pos2(x, trilho.center().y), 9.0, Color32::WHITE, Stroke::new(2.0, if resp.dragged() { DESTAQUE } else { AZUL }));
    p.text(pos2(r.max.x - 2.0, r.center().y), Align2::RIGHT_CENTER, format!("{:.0}{unidade}", *v * vezes).replace('-', "−"), FontId::proportional(14.0), TEXTO_FRACO);
}
