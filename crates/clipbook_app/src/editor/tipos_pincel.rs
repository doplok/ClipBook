//! Os quatro tipos de pincel no editor: a janela para escolher e os ajustes de cada um.
//! `self.pincel` e `self.borracha` são os que estão na mão; os outros esperam em `self.guardados`.

use std::collections::HashMap;

use clipbook_ferramentas::{amostra, Modo, OpcoesPincel, PressaoDedo, TipoPincel, TipoPressao, TIPOS};
use eframe::egui::{self, pos2, vec2, Align2, FontId, Id, Rect, Sense, Stroke, TextureHandle, Ui};
use serde::{Deserialize, Serialize};

use super::{Editor, Ferramenta};
use crate::icones::{self, Icone};
use crate::pecas::{linha_barra, linha_chave};
use crate::tema::*;

/// Os ajustes de cada tipo, na ordem de [`TIPOS`]. O do tipo que está na mão fica aqui só de cópia velha.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Guardados {
    pincel: [OpcoesPincel; 4],
    borracha: [OpcoesPincel; 4],
}

impl Default for Guardados {
    fn default() -> Self {
        Self { pincel: TIPOS.map(|t| t.comeco(Modo::Pintar)), borracha: TIPOS.map(|t| t.comeco(Modo::Apagar)) }
    }
}

/// Riscos de exemplo já desenhados: só refaz quando algum ajuste muda.
#[derive(Default)]
pub struct Amostras(HashMap<(bool, TipoPincel, u32), (OpcoesPincel, PressaoDedo, TextureHandle)>);

fn lugar(t: TipoPincel) -> usize {
    TIPOS.iter().position(|x| *x == t).unwrap_or(0)
}

pub(super) fn icone(t: TipoPincel) -> Icone {
    match t {
        TipoPincel::Pincel => Icone::Pincel,
        TipoPincel::Lapis => Icone::Lapis,
        TipoPincel::Airbrush => Icone::Airbrush,
        TipoPincel::Texturizado => Icone::Texturizado,
    }
}

fn nome(t: TipoPincel) -> &'static str {
    match t {
        TipoPincel::Pincel => t!("Pincel"),
        TipoPincel::Lapis => t!("Lápis"),
        TipoPincel::Airbrush => t!("Airbrush"),
        TipoPincel::Texturizado => t!("Texturizado"),
    }
}

impl Editor {
    pub(super) fn modo_da_tinta(&self) -> Modo {
        if self.ferramenta == Ferramenta::Borracha { Modo::Apagar } else { Modo::Pintar }
    }

    /// O pincel ou a borracha que está na mão.
    pub(super) fn tinta(&self) -> &OpcoesPincel {
        if self.ferramenta == Ferramenta::Borracha { &self.borracha } else { &self.pincel }
    }

    pub(crate) fn tinta_mut(&mut self) -> &mut OpcoesPincel {
        if self.ferramenta == Ferramenta::Borracha { &mut self.borracha } else { &mut self.pincel }
    }

    /// Os ajustes de um tipo, esteja ele na mão ou guardado. A cor é a mesma para todos.
    fn do_tipo(&self, t: TipoPincel) -> OpcoesPincel {
        let na_mao = self.tinta();
        if na_mao.tipo == t {
            return *na_mao;
        }
        let g = if self.ferramenta == Ferramenta::Borracha { &self.guardados.borracha } else { &self.guardados.pincel };
        OpcoesPincel { tipo: t, cor: na_mao.cor, ..g[lugar(t)] }
    }

    pub(super) fn trocar_tipo(&mut self, t: TipoPincel) {
        let (antes, novo) = (*self.tinta(), self.do_tipo(t));
        let g = if self.ferramenta == Ferramenta::Borracha { &mut self.guardados.borracha } else { &mut self.guardados.pincel };
        g[lugar(antes.tipo)] = antes;
        *self.tinta_mut() = novo;
    }

    fn amostra_do_pincel(&mut self, ctx: &egui::Context, o: &OpcoesPincel, tam: egui::Vec2) -> TextureHandle {
        let modo = self.modo_da_tinta();
        let cfg = self.pressao_dedo;
        // a tinta é sempre escura: uma cor clara sumiria no papel
        let o = OpcoesPincel { cor: [43, 45, 52, 255], ..*o };
        let k = ctx.pixels_per_point().clamp(1.0, 3.0);
        let (w, h) = ((tam.x * k) as u32, (tam.y * k) as u32);
        let chave = (modo == Modo::Apagar, o.tipo, w);
        if let Some((oo, c, t)) = self.amostras.0.get(&chave) {
            if *oo == o && *c == cfg {
                return t.clone();
            }
        }
        let px = amostra(&o, modo, cfg, w, h, [DESTAQUE.r(), DESTAQUE.g(), DESTAQUE.b(), 255]);
        let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &px);
        let t = ctx.load_texture("amostra_pincel", img, egui::TextureOptions::LINEAR);
        self.amostras.0.insert(chave, (o, cfg, t.clone()));
        t
    }

    fn pintar_amostra(&mut self, ui: &Ui, r: Rect, o: &OpcoesPincel) {
        let t = self.amostra_do_pincel(ui.ctx(), o, r.size());
        ui.painter().rect_filled(r, 9, PAPEL);
        egui::Image::new(&t).corner_radius(9).paint_at(ui, r);
    }

    /// Os quatro, ao lado da barra rápida. Tocar no que já está escolhido abre os ajustes.
    pub(super) fn janela_tipos(&mut self, ctx: &egui::Context) {
        let area = self.area_canvas;
        let x = area.min.x + 6.0 + super::cor::LARGURA_BARRA + 8.0;
        let largura = (area.max.x - x - 24.0).min(262.0);
        let titulo = if self.ferramenta == Ferramenta::Borracha { t!("Borracha") } else { t!("Pincel") };
        egui::Area::new(Id::unique("janela_tipos")).fixed_pos(pos2(x, area.min.y + 8.0)).order(egui::Order::Foreground).fade_in(false).show(ctx, |ui| {
            egui::Frame::NONE.fill(PAINEL).stroke(Stroke::new(1.0, RISCO)).corner_radius(18).inner_margin(8).show(ui, |ui| {
                ui.set_width(largura);
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(titulo).size(16.0).strong());
                });
                for t in TIPOS {
                    let (r, resp) = ui.allocate_exact_size(vec2(largura, 58.0), Sense::click());
                    super::menu::marcar_lugar(ui, marca(t), r.center());
                    let escolhido = self.tinta().tipo == t;
                    if escolhido || resp.is_pointer_button_down_on() {
                        ui.painter().rect_filled(r, 13, if escolhido { TINTA } else { PAINEL_CLARO });
                    }
                    if escolhido {
                        ui.painter().rect_stroke(r, 13, Stroke::new(2.0, DESTAQUE), egui::StrokeKind::Inside);
                    }
                    let cor = if escolhido { SOBRE_TINTA } else { TEXTO };
                    ui.painter().text(pos2(r.min.x + 10.0, r.center().y), Align2::LEFT_CENTER, nome(t), FontId::proportional(14.0), cor);
                    let caixa = Rect::from_min_max(pos2(r.min.x + 88.0, r.min.y + 7.0), pos2(r.max.x - 42.0, r.max.y - 7.0));
                    let o = self.do_tipo(t);
                    self.pintar_amostra(ui, caixa, &o);
                    if escolhido {
                        icones::desenhar(ui.painter(), icones::area(pos2(r.max.x - 21.0, r.center().y), 22.0), Icone::Ajustes, cor);
                    }
                    if resp.clicked() {
                        if escolhido {
                            (self.tipos_abertos, self.painel_aberto) = (false, true);
                        } else {
                            self.trocar_tipo(t);
                        }
                    }
                }
            });
        });
    }

    /// Os ajustes do pincel (ou da borracha) que está na mão.
    pub(super) fn painel_da_tinta(&mut self, ui: &mut Ui, largura: f32) {
        let modo = self.modo_da_tinta();
        let mut o = *self.tinta();
        let tipo = o.tipo;
        ui.spacing_mut().item_spacing.y = 3.0;
        ui.horizontal(|ui| {
            ui.set_height(38.0);
            let titulo = if modo == Modo::Apagar { format!("{} · {}", t!("Borracha"), nome(tipo)) } else { nome(tipo).to_string() };
            ui.label(egui::RichText::new(titulo).size(16.0).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let comeco = OpcoesPincel { cor: o.cor, ..tipo.comeco(modo) };
                let b = egui::Button::new(t!("Redefinir")).min_size(vec2(76.0, 36.0)).corner_radius(10);
                if ui.add_enabled(o != comeco, b).clicked() {
                    o = comeco;
                }
            });
        });
        let (r, _) = ui.allocate_exact_size(vec2(largura, 58.0), Sense::hover());
        self.pintar_amostra(ui, r, &o);
        let cento = |v: f32| format!("{:.0}%", v * 100.0);
        // em escala curva, como na barra rápida: mais precisão nos finos
        let maior = tipo.maior(modo);
        let mut t = ((o.tamanho - 1.0) / (maior - 1.0)).clamp(0.0, 1.0).sqrt();
        if linha_barra(ui, largura, t!("Tamanho"), &mut t, 0.0..=1.0, 0.0, |t| format!("{:.0}", 1.0 + (maior - 1.0) * t * t)).mexeu() {
            o.tamanho = 1.0 + (maior - 1.0) * t * t;
        }
        linha_barra(ui, largura, if modo == Modo::Apagar { t!("Força") } else { t!("Opacidade") }, &mut o.opacidade, 0.05..=1.0, 0.01, cento);
        match tipo {
            TipoPincel::Pincel => {
                ui.add_enabled_ui(!o.borda_dura, |ui| linha_barra(ui, largura, t!("Dureza"), &mut o.dureza, 0.0..=1.0, 0.01, cento));
            }
            TipoPincel::Lapis => drop(linha_barra(ui, largura, t!("Grão"), &mut o.especial, 0.0..=1.0, 0.01, cento)),
            TipoPincel::Airbrush => drop(linha_barra(ui, largura, t!("Fluxo"), &mut o.especial, 0.05..=1.0, 0.01, cento)),
            TipoPincel::Texturizado => drop(linha_barra(ui, largura, t!("Textura"), &mut o.especial, 0.0..=1.0, 0.01, cento)),
        }
        let mut e = o.estabilizador as f32;
        linha_barra(ui, largura, t!("Estabilizador"), &mut e, 0.0..=10.0, 1.0, |v| format!("{v:.0}"));
        o.estabilizador = e as u8;
        let engrossa = self.pressao_dedo.tipo == TipoPressao::RapidoEngrossa;
        let dica = match (tipo, engrossa) {
            (TipoPincel::Airbrush, _) => t!("Devagar solta mais tinta. Parado, vai enchendo."),
            (TipoPincel::Lapis, false) => t!("Rápido sai claro, devagar sai escuro."),
            (TipoPincel::Lapis, true) => t!("Rápido sai escuro, devagar sai claro."),
            (TipoPincel::Texturizado, false) => t!("Rápido fica mais fino e seco."),
            (TipoPincel::Pincel, false) => t!("Rápido afina, devagar engrossa."),
            _ => t!("Rápido engrossa, devagar afina."),
        };
        linha_chave(ui, largura, t!("Pressão por dedo"), dica, &mut o.pressao_dedo);
        if o.pressao_dedo {
            let mut f = o.forca_dedo.unwrap_or(self.pressao_dedo.intensidade) as f32;
            let antes = f;
            linha_barra(ui, largura, t!("Pressão"), &mut f, 0.0..=90.0, 1.0, |v| format!("{v:.0}%"));
            if f != antes {
                o.forca_dedo = Some(f as u8);
            }
        }
        if tipo == TipoPincel::Pincel {
            linha_chave(ui, largura, t!("Borda dura"), t!("pixels secos, estilo pixel art"), &mut o.borda_dura);
        }
        linha_chave(ui, largura, t!("Pressão da caneta"), "", &mut o.pressao_no_tamanho);
        if modo == Modo::Pintar && !segurar_enche(&o) {
            ui.label(egui::RichText::new(t!("Toque e segure no desenho para pegar a cor.")).small().color(TEXTO_FRACO));
        }
        *self.tinta_mut() = o;
    }
}

/// No airbrush com pressão, o dedo parado solta tinta: segurar não pega a cor.
pub(super) fn segurar_enche(o: &OpcoesPincel) -> bool {
    o.tipo == TipoPincel::Airbrush && o.pressao_dedo
}

trait PeloDedo {
    fn mexeu(&self) -> bool;
}

impl PeloDedo for egui::Response {
    fn mexeu(&self) -> bool {
        self.dragged() || self.clicked()
    }
}

fn marca(t: TipoPincel) -> &'static str {
    ["tipo pincel", "tipo lápis", "tipo airbrush", "tipo texturizado"][lugar(t)]
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::editor::preferencias::Preferencias;

    #[test]
    fn cada_tipo_guarda_os_seus_ajustes() {
        let tmp = std::env::temp_dir().join(format!("cb_tipos_{}", std::process::id()));
        let mut ed = crate::editor::testes::editor(&tmp);
        ed.ferramenta = Ferramenta::Pincel;
        ed.pincel.tamanho = 17.0;
        ed.trocar_tipo(TipoPincel::Lapis);
        assert_eq!(ed.pincel, OpcoesPincel { cor: ed.pincel.cor, ..TipoPincel::Lapis.comeco(Modo::Pintar) });
        (ed.pincel.tamanho, ed.pincel.pressao_dedo) = (33.0, false);
        ed.pincel.cor = [1, 2, 3, 255];
        ed.trocar_tipo(TipoPincel::Pincel);
        assert_eq!((ed.pincel.tamanho, ed.pincel.cor), (17.0, [1, 2, 3, 255]), "a cor é uma só");
        // a borracha tem os dela
        ed.ferramenta = Ferramenta::Borracha;
        ed.trocar_tipo(TipoPincel::Lapis);
        assert_eq!(ed.borracha.tamanho, 30.0);
        ed.borracha.tamanho = 90.0;
        ed.salvar_preferencias(0.0, true);
        // e tudo volta na próxima abertura
        let mut ed = crate::editor::testes::editor(&tmp);
        assert_eq!((ed.borracha.tipo, ed.borracha.tamanho), (TipoPincel::Lapis, 90.0));
        ed.ferramenta = Ferramenta::Pincel;
        ed.trocar_tipo(TipoPincel::Lapis);
        assert_eq!((ed.pincel.tamanho, ed.pincel.pressao_dedo), (33.0, false));
        let _ = std::fs::remove_dir_all(tmp);
    }

    #[test]
    fn preferencias_da_1_0_1_abrem_no_pincel_de_sempre() {
        let p: Preferencias = serde_json::from_str(r#"{"pincel":{"tamanho":22.0,"pressao_dedo":true},"borracha":{"tamanho":40.0}}"#).unwrap();
        assert_eq!((p.pincel.tipo, p.pincel.tamanho, p.pincel.forca_dedo), (TipoPincel::Pincel, 22.0, None));
        assert_eq!((p.borracha.tipo, p.borracha.tamanho), (TipoPincel::Pincel, 40.0));
        assert_eq!(p.guardados, Guardados::default());
    }
}
