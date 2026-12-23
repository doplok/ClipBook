//! Cores e medidas do ClipBook (tema escuro, uma cor de destaque).

use eframe::egui::{self, Color32, CornerRadius, Stroke, Visuals};

/// Mesa: o fundo de tudo, quase preto (como no ToonSquid).
pub const FUNDO: Color32 = Color32::from_rgb(0x14, 0x14, 0x14);
/// Barras e cartões.
pub const PAINEL: Color32 = Color32::from_rgb(0x1F, 0x1F, 0x1F);
/// Botões e linhas por cima dos painéis.
pub const PAINEL_CLARO: Color32 = Color32::from_rgb(0x2A, 0x2A, 0x2A);
/// Um degrau acima (trilhos, caixas dentro dos cartões).
pub const PAINEL_MAIS: Color32 = Color32::from_rgb(0x36, 0x36, 0x36);
/// Linhas finas de separação.
pub const RISCO: Color32 = Color32::from_rgb(0x33, 0x33, 0x33);
pub const TEXTO: Color32 = Color32::from_rgb(0xF1, 0xF1, 0xEF);
pub const TEXTO_FRACO: Color32 = Color32::from_rgb(0xA9, 0xAB, 0xA7);
pub const DESATIVADO: Color32 = Color32::from_rgb(0x6A, 0x6C, 0x68);
/// Sálvia: a cor do ClipBook 1.0.
pub const DESTAQUE: Color32 = Color32::from_rgb(0x8F, 0xB9, 0x96);
/// Texto sobre o Sálvia.
pub const SOBRE_DESTAQUE: Color32 = Color32::from_rgb(0x14, 0x20, 0x18);
/// Bloco suave da ferramenta escolhida, e o texto dele.
pub const TINTA: Color32 = Color32::from_rgb(0x38, 0x44, 0x3B);
pub const SOBRE_TINTA: Color32 = Color32::from_rgb(0xE3, 0xF0, 0xE4);
/// Câmera (âmbar: o verde-água de antes confundia com o Sálvia).
pub const AMBAR: Color32 = Color32::from_rgb(0xF2, 0xB3, 0x5E);
/// Camadas Tweening.
pub const LILAS: Color32 = Color32::from_rgb(0xB4, 0x8C, 0xFF);
/// Só para apagar.
pub const VERMELHO: Color32 = Color32::from_rgb(0xFF, 0x81, 0x77);
pub const PAPEL: Color32 = Color32::from_rgb(250, 249, 245);

/// Loop na timeline do Animador Avançado.
pub const ROXO: Color32 = Color32::from_rgb(0x7F, 0x62, 0xE8);

/// Área mínima de toque (dp).
pub const TOQUE: f32 = 48.0;
/// Altura da faixa da timeline (play + miniaturas).
pub const ALTURA_TIMELINE: f32 = 96.0;
/// Largura de uma miniatura com exposição 1 e o quanto cada frame a mais soma.
pub const MINI_LARGURA: f32 = 72.0;
pub const MINI_POR_FRAME: f32 = 14.0;
pub const MINI_ALTURA: f32 = 48.0;
/// A miniatura para de crescer depois desta exposição (o "x12" continua mostrando o valor).
pub const MINI_MAX_FRAMES: u16 = 8;

pub fn aplicar(ctx: &egui::Context) {
    let mut v = Visuals::dark();
    v.panel_fill = FUNDO;
    v.window_fill = PAINEL;
    v.extreme_bg_color = PAINEL_CLARO;
    v.selection.bg_fill = DESTAQUE;
    v.selection.stroke = Stroke::new(1.0, SOBRE_DESTAQUE);
    v.hyperlink_color = DESTAQUE;
    v.window_corner_radius = CornerRadius::same(16);
    v.override_text_color = Some(TEXTO);
    // Trilho dos sliders visível sobre os painéis, com a parte preenchida em Sálvia.
    v.widgets.inactive.bg_fill = Color32::from_gray(0x4A);
    v.widgets.inactive.weak_bg_fill = PAINEL_MAIS;
    v.widgets.hovered.weak_bg_fill = Color32::from_gray(0x40);
    v.widgets.active.weak_bg_fill = TINTA;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, RISCO);
    v.faint_bg_color = PAINEL_CLARO;
    v.slider_trailing_fill = true;
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(12.0, 8.0);
        s.spacing.interact_size.y = 36.0;
        s.spacing.slider_width = 200.0;
        s.spacing.slider_rail_height = 6.0;
        for (estilo, tamanho) in [
            (egui::TextStyle::Body, 16.0),
            (egui::TextStyle::Button, 16.0),
            (egui::TextStyle::Heading, 22.0),
            (egui::TextStyle::Small, 12.0),
        ] {
            if let Some(f) = s.text_styles.get_mut(&estilo) {
                f.size = tamanho;
            }
        }
    });
}

pub fn rgba_para_cor(c: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}
