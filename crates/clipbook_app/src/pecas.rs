//! Controles da 1.0, iguais aos da prévia: chavinha, botões em segmentos (com o bloco Sálvia
//! que desliza), barra com o número ao lado e botões largos.

use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Id, Rect, Response, Sense, Stroke, Ui};

use crate::movimento;
use crate::tema::*;

/// Chavinha de ligar. Devolve `true` se mudou.
pub fn chave(ui: &mut Ui, id: Id, ligado: &mut bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(52.0, 32.0), Sense::click());
    if resp.clicked() {
        *ligado = !*ligado;
    }
    let t = movimento::animar(ui.ctx(), id.with("chave"), if *ligado { 1.0 } else { 0.0 }, movimento::d2());
    let fundo = lerp_cor(Color32::from_gray(0x55), DESTAQUE, t);
    ui.painter().rect_filled(r, 16, fundo);
    let c = pos2(r.min.x + 16.0 + 20.0 * t, r.center().y);
    ui.painter().circle_filled(c, 13.0, Color32::WHITE);
    resp.clicked()
}

/// "Nome        [chave]" numa linha, com uma explicação pequena embaixo (opcional).
pub fn linha_chave(ui: &mut Ui, largura: f32, nome: &str, explica: &str, ligado: &mut bool) -> bool {
    let mut mudou = false;
    ui.allocate_ui_with_layout(vec2(largura, 44.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_width(largura);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.set_width(largura - 64.0);
            if explica.is_empty() {
                ui.add_space(12.0); // sozinho, o nome fica na altura da chave
            }
            ui.label(egui::RichText::new(crate::idioma::tr(&nome)).size(15.5).color(TEXTO));
            if !explica.is_empty() {
                ui.label(egui::RichText::new(crate::idioma::tr(&explica)).size(12.0).color(TEXTO_FRACO));
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            mudou = chave(ui, ui.scope_id().with(nome), ligado);
        });
    });
    mudou
}

/// Botões lado a lado; o escolhido ganha o bloco que desliza. Devolve `true` se mudou.
pub fn segmentos(ui: &mut Ui, id: Id, largura: f32, opcoes: &[&str], escolhido: &mut usize) -> bool {
    let (r, _) = ui.allocate_exact_size(vec2(largura, 46.0), Sense::hover());
    ui.painter().rect_filled(r, 13, Color32::from_black_alpha(64));
    let n = opcoes.len().max(1) as f32;
    let w = (r.width() - 6.0) / n;
    let x = movimento::animar(ui.ctx(), id.with("bloco"), *escolhido as f32, movimento::d2());
    let bloco = Rect::from_min_size(pos2(r.min.x + 3.0 + w * x, r.min.y + 3.0), vec2(w, r.height() - 6.0));
    ui.painter().rect_filled(bloco, 10, TINTA);
    let mut mudou = false;
    for (i, nome) in opcoes.iter().enumerate() {
        let b = Rect::from_min_size(pos2(r.min.x + 3.0 + w * i as f32, r.min.y + 3.0), vec2(w, r.height() - 6.0));
        let resp = ui.interact(b, id.with(i), Sense::click());
        let cor = if i == *escolhido { SOBRE_TINTA } else { TEXTO_FRACO };
        ui.painter().text(b.center(), Align2::CENTER_CENTER, crate::idioma::tr(&*nome), FontId::proportional(13.5), cor);
        if resp.clicked() && i != *escolhido {
            *escolhido = i;
            mudou = true;
        }
    }
    mudou
}

/// "Nome  ───o───  35%": a barra da prévia. `mostrar` escreve o número.
pub fn linha_barra(ui: &mut Ui, largura: f32, nome: &str, valor: &mut f32, faixa: std::ops::RangeInclusive<f32>, passo: f32, mostrar: impl Fn(f32) -> String) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(largura, 42.0), Sense::click_and_drag());
    let (a, z) = (*faixa.start(), *faixa.end());
    let trilho = Rect::from_min_max(pos2(r.min.x + 118.0, r.center().y - 2.5), pos2(r.max.x - 54.0, r.center().y + 2.5));
    if let Some(m) = resp.interact_pointer_pos().filter(|_| resp.dragged() || resp.clicked()) {
        let t = ((m.x - trilho.min.x) / trilho.width()).clamp(0.0, 1.0);
        let v = a + (z - a) * t;
        *valor = if passo > 0.0 { ((v - a) / passo).round() * passo + a } else { v }.clamp(a, z);
    }
    let t = ((*valor - a) / (z - a)).clamp(0.0, 1.0);
    let p = ui.painter();
    p.text(pos2(r.min.x, r.center().y), Align2::LEFT_CENTER, crate::idioma::tr(&nome), FontId::proportional(15.0), TEXTO);
    p.rect_filled(trilho, 3, Color32::from_gray(0x5A));
    p.rect_filled(Rect::from_min_max(trilho.min, pos2(trilho.min.x + trilho.width() * t, trilho.max.y)), 3, DESTAQUE);
    p.circle_filled(pos2(trilho.min.x + trilho.width() * t, trilho.center().y), 11.0, Color32::from_rgb(0xF4, 0xF4, 0xF2));
    p.text(pos2(r.max.x, r.center().y), Align2::RIGHT_CENTER, mostrar(*valor), FontId::proportional(15.0), TEXTO);
    resp
}

/// Botão largo da prévia (`.lg`): `principal` em Sálvia, `perigo` com o texto vermelho.
pub fn botao_largo(ui: &mut Ui, largura: f32, texto: &str, principal: bool, perigo: bool, ativo: bool) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(largura, 50.0), if ativo { Sense::click() } else { Sense::hover() });
    let fundo = if principal { DESTAQUE } else { PAINEL_MAIS };
    let k = if resp.is_pointer_button_down_on() { 0.85 } else { 1.0 };
    ui.painter().rect_filled(r, 14, fundo.gamma_multiply(if ativo { k } else { 0.5 }));
    let cor = if !ativo { DESATIVADO } else if principal { SOBRE_DESTAQUE } else if perigo { VERMELHO } else { TEXTO };
    ui.painter().text(r.center(), Align2::CENTER_CENTER, crate::idioma::tr(&texto), FontId::proportional(15.5), cor);
    resp
}

/// Bolinhas de cor da prévia (`.cores`): a escolhida ganha o anel Sálvia. Devolve a tocada.
pub fn bolinhas_de_cor(ui: &mut Ui, largura: f32, cores: &[[u8; 4]], atual: [u8; 4]) -> Option<[u8; 4]> {
    let n = cores.len().max(1);
    let (r, _) = ui.allocate_exact_size(vec2(largura, 44.0), Sense::hover());
    let passo = r.width() / n as f32;
    let mut tocada = None;
    for (i, c) in cores.iter().enumerate() {
        let centro = pos2(r.min.x + passo * (i as f32 + 0.5), r.center().y);
        let b = Rect::from_center_size(centro, vec2(passo.min(44.0), 44.0));
        let resp = ui.interact(b, ui.scope_id().with(("bolinha", i)), Sense::click());
        if *c == atual {
            ui.painter().circle_stroke(centro, 21.0, Stroke::new(2.5, DESTAQUE));
        }
        ui.painter().circle_filled(centro, 17.0, rgba_para_cor(*c));
        ui.painter().circle_stroke(centro, 17.0, Stroke::new(1.5, Color32::from_white_alpha(80)));
        if resp.clicked() {
            tocada = Some(*c);
        }
    }
    tocada
}

pub fn lerp_cor(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()), m(a.a(), b.a()))
}

/// Frase pequena e cinza (`.frase`).
pub fn frase(ui: &mut Ui, texto: &str) {
    ui.label(egui::RichText::new(crate::idioma::tr(&texto)).size(13.0).color(TEXTO_FRACO));
}

// ------------------------------------------------------------ barra com a lixeira fixa

/// O que foi tocado na [`barra_de_acoes`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToqueBarra {
    Ok,
    Cancelar,
    Botao(usize),
    Lixeira,
}

/// Barra do Laço, do texto e do symbol (relatório seção 6): OK e Cancelar numa ponta, a
/// lixeira vermelha fixa na outra, e os outros botões rolam no meio. `botoes`: (nome, ligado).
pub fn barra_de_acoes(ui: &mut Ui, id: Id, botoes: &[(&str, bool)], ok_cancelar: bool, lixeira: bool) -> Option<ToqueBarra> {
    let todo = ui.available_rect_before_wrap();
    let alto = 48.0;
    let y = todo.center().y;
    let mut toque = None;
    let mut x0 = todo.min.x;
    if ok_cancelar {
        let ok = Rect::from_min_size(pos2(x0, y - alto / 2.0), vec2(54.0, alto));
        let r = ui.interact(ok, id.with("ok"), Sense::click());
        ui.painter().rect_filled(ok, 14, DESTAQUE.gamma_multiply(if r.is_pointer_button_down_on() { 0.85 } else { 1.0 }));
        ui.painter().text(ok.center(), Align2::CENTER_CENTER, t!("OK"), FontId::proportional(15.0), SOBRE_DESTAQUE);
        if r.clicked() {
            toque = Some(ToqueBarra::Ok);
        }
        let ca = Rect::from_min_size(pos2(ok.max.x + 5.0, y - alto / 2.0), vec2(48.0, alto));
        let r = ui.interact(ca, id.with("cancelar"), Sense::click());
        if r.is_pointer_button_down_on() {
            ui.painter().rect_filled(ca, 14, PAINEL_CLARO);
        }
        crate::icones::desenhar(ui.painter(), crate::icones::area(ca.center() - vec2(0.0, 6.0), 18.0), crate::icones::Icone::Voltar, TEXTO_FRACO);
        ui.painter().text(ca.center() + vec2(0.0, 12.0), Align2::CENTER_CENTER, t!("Cancelar"), FontId::proportional(10.0), TEXTO_FRACO);
        if r.clicked() {
            toque = Some(ToqueBarra::Cancelar);
        }
        x0 = ca.max.x + 6.0;
    }
    let mut x1 = todo.max.x;
    if lixeira {
        let lx = Rect::from_min_size(pos2(x1 - 50.0, y - alto / 2.0), vec2(50.0, alto));
        let r = ui.interact(lx, id.with("lixeira"), Sense::click());
        let fundo = Color32::from_rgb(0x4A, 0x28, 0x25);
        ui.painter().rect_filled(lx, 14, if r.is_pointer_button_down_on() { fundo.gamma_multiply(1.3) } else { fundo });
        crate::icones::desenhar(ui.painter(), crate::icones::area(lx.center(), 24.0), crate::icones::Icone::Lixo, VERMELHO);
        if r.clicked() {
            toque = Some(ToqueBarra::Lixeira);
        }
        x1 = lx.max.x - 50.0 - 6.0;
    }
    // o meio rola sozinho; a borda direita some num degradê
    let meio = Rect::from_min_max(pos2(x0, todo.min.y), pos2(x1, todo.max.y));
    let mut filho = ui.new_child(egui::UiBuilder::new().max_rect(meio).layout(egui::Layout::left_to_right(egui::Align::Center)));
    egui::ScrollArea::horizontal().id_salt(id.with("rola")).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(&mut filho, |ui| {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            for (i, (nome, ligado)) in botoes.iter().enumerate() {
                let g = ui.painter().layout_no_wrap(crate::idioma::tr(nome).to_string(), FontId::proportional(14.0), TEXTO);
                let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 24.0, 44.0), Sense::click());
                let fundo = if *ligado { DESTAQUE } else { PAINEL_CLARO };
                ui.painter().rect_filled(r, 12, if resp.is_pointer_button_down_on() { fundo.gamma_multiply(0.85) } else { fundo });
                ui.painter().text(r.center(), Align2::CENTER_CENTER, crate::idioma::tr(&*nome), FontId::proportional(14.0), if *ligado { SOBRE_DESTAQUE } else { TEXTO });
                if resp.clicked() {
                    toque = Some(ToqueBarra::Botao(i));
                }
            }
            ui.add_space(20.0);
        });
    });
    // degradê no fim do que rola
    let fim = Rect::from_min_max(pos2(meio.max.x - 22.0, meio.min.y), meio.max);
    let mut malha = egui::Mesh::default();
    let (a, b) = (PAINEL.gamma_multiply(0.0), PAINEL);
    malha.colored_vertex(fim.left_top(), a);
    malha.colored_vertex(fim.right_top(), b);
    malha.colored_vertex(fim.right_bottom(), b);
    malha.colored_vertex(fim.left_bottom(), a);
    malha.add_triangle(0, 1, 2);
    malha.add_triangle(0, 2, 3);
    ui.painter().add(egui::Shape::mesh(malha));
    ui.allocate_rect(todo, Sense::hover());
    toque
}
