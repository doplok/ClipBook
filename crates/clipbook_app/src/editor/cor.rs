//! Barra rápida da ferramenta (tipo, tamanho, opacidade, cor) e o seletor de cor.

use std::path::PathBuf;

use eframe::egui::{self, ecolor::Hsva, pos2, vec2, Align2, Color32, CornerRadius, FontId, Id, Mesh, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui};

use super::{Acao, Editor, Ferramenta};
use crate::icones::{self, Icone};
use crate::tema::*;

/// De quem é a cor que o seletor está mudando.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlvoCor {
    /// Tinta, sombra ou brilho do symbol escolhido.
    Symbol(super::simbolos::cartoes::CorDoSimbolo),
    Pincel,
    Balde,
    Texto,
    ContornoTexto,
    /// Um pedaço do Background.
    Fundo(usize),
}

pub struct SeletorCor {
    pub alvo: AlvoCor,
    hsva: Hsva,
    /// Cor de quando o seletor abriu (toque para voltar a ela).
    anterior: [u8; 4],
}

/// Cores salvas, iguais em todos os projetos.
pub struct Paleta {
    pub cores: Vec<[u8; 4]>,
    arquivo: Option<PathBuf>,
}

const PALETA_PADRAO: [[u8; 4]; 12] = [
    [20, 20, 20, 255],
    [255, 255, 255, 255],
    [128, 128, 128, 255],
    [230, 57, 70, 255],
    [255, 122, 61, 255],
    [255, 209, 72, 255],
    [76, 175, 80, 255],
    [38, 166, 154, 255],
    [66, 133, 244, 255],
    [103, 58, 183, 255],
    [236, 64, 122, 255],
    [121, 85, 72, 255],
];

impl Paleta {
    pub fn carregar(arquivo: Option<PathBuf>) -> Self {
        let cores = arquivo
            .as_ref()
            .and_then(|a| std::fs::read(a).ok())
            .and_then(|b| serde_json::from_slice::<Vec<[u8; 4]>>(&b).ok())
            .unwrap_or_else(|| PALETA_PADRAO.to_vec());
        Self { cores, arquivo }
    }

    fn salvar(&self) {
        if let (Some(a), Ok(json)) = (&self.arquivo, serde_json::to_vec(&self.cores)) {
            let _ = std::fs::write(a, json);
        }
    }
}

/// Largura da barra rápida, no canto esquerdo do canvas.
pub const LARGURA_BARRA: f32 = 52.0;
/// Segundos sem mexer na barra rápida até ela deslizar para fora.
pub const BARRA_ESCONDE_EM: f64 = 5.0;
/// Duração da entrada e da saída da barra rápida (s), sem atrasos.
const BARRA_DURACAO: f32 = 0.3;

fn passo_barra(atual: f32, alvo: f32, passo: f32) -> f32 {
    if atual < alvo { (atual + passo).min(alvo) } else { (atual - passo).max(alvo) }
}

impl Editor {
    fn cor_do_alvo(&self, alvo: AlvoCor) -> [u8; 4] {
        match alvo {
            AlvoCor::Symbol(q) => self.cor_do_simbolo(q),
            AlvoCor::Pincel => self.pincel.cor,
            AlvoCor::Balde => self.balde.cor,
            AlvoCor::Texto => self.texto.cor,
            AlvoCor::ContornoTexto => self.texto.cor_contorno,
            AlvoCor::Fundo(i) => self.pedaco(i).cor,
        }
    }

    /// Muda a cor do alvo. Devolve se o texto precisa ser refeito.
    pub(super) fn definir_cor(&mut self, alvo: AlvoCor, cor: [u8; 4]) -> bool {
        match alvo {
            AlvoCor::Symbol(q) => self.por_cor_no_simbolo(q, cor),
            AlvoCor::Pincel => self.pincel.cor = cor,
            AlvoCor::Balde => self.balde.cor = cor,
            AlvoCor::Texto => self.texto.cor = cor,
            AlvoCor::ContornoTexto => self.texto.cor_contorno = cor,
            // o fundo é sempre opaco
            AlvoCor::Fundo(i) => self.mudar_pedaco(i, |p| (p.cor, p.visivel) = ([cor[0], cor[1], cor[2], 255], true)),
        }
        matches!(alvo, AlvoCor::Texto | AlvoCor::ContornoTexto)
    }

    pub(super) fn abrir_seletor_cor(&mut self, alvo: AlvoCor) {
        let c = self.cor_do_alvo(alvo);
        self.seletor_cor = Some(SeletorCor { alvo, hsva: Hsva::from(rgba_para_cor(c)), anterior: c });
        self.conta_gotas_ativo = false;
    }

    /// Cor pega com o conta-gotas enquanto o seletor está aberto.
    pub(super) fn cor_do_conta_gotas(&mut self, cor: [u8; 4]) {
        if let Some(s) = &mut self.seletor_cor {
            s.hsva = Hsva::from(rgba_para_cor(cor));
            let alvo = s.alvo;
            if self.definir_cor(alvo, cor) {
                self.refazer_texto();
            }
        }
        self.conta_gotas_ativo = false;
    }

    pub(super) fn refazer_texto(&mut self) {
        if let Some(ed) = &self.edicao_texto {
            let (texto, centro) = (ed.texto.clone(), ed.centro);
            self.atualizar_texto(&texto, centro);
        } else if self.selecao.as_ref().is_some_and(|s| s.texto.is_some()) && self.ferramenta == Ferramenta::Texto {
            let texto = self.ultimo_texto.clone();
            self.atualizar_texto(&texto, [0.0, 0.0]);
        }
    }

    /// Bolinha com a cor atual; tocar abre o seletor.
    pub(super) fn botao_cor(&mut self, ui: &mut Ui, alvo: AlvoCor, lado: f32) {
        if botao_amostra(ui, self.cor_do_alvo(alvo), lado).clicked() {
            self.abrir_seletor_cor(alvo);
        }
    }

    // ------------------------------------------------------------ barra rápida

    /// Para o roteiro de teste: esconde ou traz a barra sem esperar os 5 s.
    pub(crate) fn mostrar_barra_teste(&mut self, mostrar: bool) {
        self.barra_escondida = !mostrar;
        self.barra_usada_em = -1.0;
    }

    /// Barra vertical no canto do canvas com o essencial da ferramenta.
    pub(super) fn barra_rapida(&mut self, ctx: &egui::Context) -> Option<Acao> {
        if !matches!(self.ferramenta, Ferramenta::Pincel | Ferramenta::Borracha | Ferramenta::Balde) {
            return None;
        }
        let mut acao = None;
        let area = self.area_canvas;
        let agora = ctx.input(|i| i.time);
        if self.barra_usada_em < 0.0 {
            self.barra_usada_em = agora; // abriu agora: conta a partir daqui
        }
        // Esconde depois de BARRA_ESCONDE_EM s sem uso (deslizando para a esquerda);
        // a setinha ">" traz de volta.
        if !self.barra_escondida && agora - self.barra_usada_em > BARRA_ESCONDE_EM {
            self.barra_escondida = true;
        }
        if !self.barra_escondida {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64((self.barra_usada_em + BARRA_ESCONDE_EM - agora).max(0.05)));
        }
        // Anda no máximo 1/30 s por quadro: se o aparelho atrasar, demora mais, mas não pula.
        let alvo = if self.barra_escondida { 1.0 } else { 0.0 };
        if self.barra_fora != alvo {
            let passo = ctx.input(|i| i.stable_dt).min(1.0 / 30.0) / BARRA_DURACAO;
            self.barra_fora = passo_barra(self.barra_fora, alvo, passo);
            ctx.request_repaint();
        }
        let fora = self.barra_fora * self.barra_fora * (3.0 - 2.0 * self.barra_fora);
        if fora > 0.0 {
            // setinha que traz a barra de volta (aparece enquanto ela sai)
            let r = Rect::from_min_size(pos2(area.min.x, area.center().y - 32.0), vec2(26.0, 64.0));
            let resp = egui::Area::new(Id::unique("barra_rapida_seta"))
                .fixed_pos(r.min)
                .order(egui::Order::Middle)
                .fade_in(false)
                .show(ctx, |ui| {
                    let (r, resp) = ui.allocate_exact_size(r.size(), Sense::click());
                    let p = ui.painter();
                    let a = fora;
                    p.rect_filled(r, egui::CornerRadius { nw: 0, sw: 0, ne: 14, se: 14 }, PAINEL.gamma_multiply(0.96 * a));
                    let c = r.center();
                    let cor = TEXTO.gamma_multiply(a);
                    p.line_segment([c + vec2(-4.0, -9.0), c + vec2(4.0, 0.0)], Stroke::new(3.0, cor));
                    p.line_segment([c + vec2(4.0, 0.0), c + vec2(-4.0, 9.0)], Stroke::new(3.0, cor));
                    resp
                })
                .inner;
            if resp.clicked() {
                self.barra_escondida = false;
                self.barra_usada_em = agora;
            }
            if fora >= 1.0 {
                return None;
            }
        }
        let desloca = -(LARGURA_BARRA + 14.0) * fora;
        let usou = egui::Area::new(Id::unique("barra_rapida"))
            .fixed_pos(pos2(area.min.x + 6.0 + desloca, area.min.y + 8.0))
            .constrain(false) // sem isto o egui segura a barra na borda e ela não sai da tela
            .order(egui::Order::Middle)
            .fade_in(false)
            .show(ctx, |ui| {
                egui::Frame::NONE.fill(PAINEL.gamma_multiply(0.96)).corner_radius(26).inner_margin(egui::Margin::symmetric(0, 8)).show(ui, |ui| {
                    ui.set_width(LARGURA_BARRA);
                    ui.spacing_mut().item_spacing.y = 6.0;
                    ui.vertical_centered(|ui| {
                        // Tipo de pincel: ainda só um (os outros vêm depois).
                        if self.ferramenta != Ferramenta::Balde {
                            let icone = if self.ferramenta == Ferramenta::Borracha { Icone::Borracha } else { Icone::Pincel };
                            let r = icones::botao(ui, icone, 44.0, TEXTO, true);
                            let seta = r.rect.right_bottom() - vec2(9.0, 9.0);
                            ui.painter().add(Shape::convex_polygon(vec![seta + vec2(4.0, -4.0), seta + vec2(4.0, 4.0), seta + vec2(-4.0, 4.0)], TEXTO_FRACO, Stroke::NONE));
                            if r.clicked() {
                                acao = Some(Acao::Aviso(t!("Novos tipos de pincel chegam em breve").into()));
                            }
                            let altura = ((area.height() - 220.0) / 2.0).clamp(70.0, 150.0);
                            let o = if self.ferramenta == Ferramenta::Borracha { &mut self.borracha } else { &mut self.pincel };
                            let max = if self.ferramenta == Ferramenta::Borracha { 150.0 } else { 100.0 };
                            slider_vertical(ui, &mut o.tamanho, 1.0, max, altura, Medidor::Tamanho);
                            slider_vertical(ui, &mut o.opacidade, 0.05, 1.0, altura, Medidor::Opacidade);
                        }
                        match self.ferramenta {
                            Ferramenta::Pincel => self.botao_cor(ui, AlvoCor::Pincel, 44.0),
                            Ferramenta::Balde => self.botao_cor(ui, AlvoCor::Balde, 44.0),
                            _ => {}
                        }
                    });
                });
                ui.ctx().input(|i| i.pointer.any_down() || i.pointer.any_released())
                    && ui.ctx().pointer_interact_pos().is_some_and(|p| ui.min_rect().contains(p))
            })
            .inner;
        if usou || self.seletor_cor.is_some() {
            self.barra_usada_em = agora;
        }
        acao
    }

    // ------------------------------------------------------------ seletor de cor

    pub(super) fn janela_seletor_cor(&mut self, ctx: &egui::Context) {
        if self.conta_gotas_ativo {
            // Escondido enquanto o dedo escolhe a cor no desenho.
            let area = self.area_canvas;
            egui::Area::new(Id::unique("aviso_conta_gotas"))
                .pivot(Align2::CENTER_TOP)
                .fixed_pos(pos2(area.center().x, area.min.y + 8.0))
                .order(egui::Order::Foreground)
            .fade_in(false)
                .show(ctx, |ui| {
                    egui::Frame::NONE.fill(DESTAQUE).corner_radius(14).inner_margin(egui::Margin::symmetric(14, 8)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(t!("Toque no desenho para pegar a cor")).color(Color32::BLACK));
                            if ui.button(t!("Cancelar")).clicked() {
                                self.conta_gotas_ativo = false;
                            }
                        });
                    });
                });
            return;
        }
        let Some(s) = &mut self.seletor_cor else { return };
        let tela = ctx.content_rect();
        let largura = (tela.width() - 24.0).min(380.0);
        let mut fechar = false;
        let mut voltar = false;
        let mut pegar = false;
        let mut mudou = false;
        let mut salvar_atual = false;
        let mut apagar: Option<usize> = None;
        let mut escolhida: Option<[u8; 4]> = None;
        let paleta = &self.paleta.cores;
        egui::Area::new(Id::unique("seletor_cor"))
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -8.0))
            .order(egui::Order::Foreground)
            .fade_in(false)
            .show(ctx, |ui| {
                egui::Frame::NONE.fill(PAINEL).corner_radius(18).inner_margin(14).show(ui, |ui| {
                    ui.set_width(largura);
                    ui.spacing_mut().item_spacing.y = 10.0;
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(t!("Cor")).size(18.0).strong());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(egui::Button::new(egui::RichText::new(t!("Pronto")).strong()).fill(DESTAQUE)).clicked() {
                                fechar = true;
                            }
                        });
                    });
                    let altura_sv = (tela.height() * 0.26).clamp(120.0, 220.0);
                    mudou |= quadrado_sv(ui, &mut s.hsva, vec2(largura, altura_sv));
                    mudou |= barra_matiz(ui, &mut s.hsva, vec2(largura, 26.0));
                    mudou |= barra_alfa(ui, &mut s.hsva, vec2(largura, 26.0));
                    ui.horizontal(|ui| {
                        // anterior | atual (toque no anterior para voltar)
                        let (r, resp) = ui.allocate_exact_size(vec2(96.0, 40.0), Sense::click());
                        let p = ui.painter();
                        xadrez(p, r, 8.0);
                        let (esq, dir) = r.split_left_right_at_fraction(0.5);
                        p.rect_filled(esq, CornerRadius { nw: 10, sw: 10, ne: 0, se: 0 }, rgba_para_cor(s.anterior));
                        p.rect_filled(dir, CornerRadius { nw: 0, sw: 0, ne: 10, se: 10 }, hsva_para_cor(s.hsva));
                        p.rect_stroke(r, 10, Stroke::new(1.0, PAINEL_CLARO), StrokeKind::Outside);
                        if resp.clicked() && resp.interact_pointer_pos().is_some_and(|q| esq.contains(q)) {
                            voltar = true;
                        }
                        let pct = (s.hsva.a * 100.0).round();
                        let [r8, g8, b8, _] = s.hsva.to_srgba_unmultiplied();
                        ui.label(egui::RichText::new(format!("#{r8:02X}{g8:02X}{b8:02X}  {pct}%")).color(TEXTO_FRACO).monospace());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if desenhar_conta_gotas(ui).on_hover_text(t!("Pegar cor do desenho")).clicked() {
                                pegar = true;
                            }
                        });
                    });
                    ui.label(egui::RichText::new(t!("Cores salvas (toque e segure para tirar)")).small().color(TEXTO_FRACO));
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                        for (i, &c) in paleta.iter().enumerate() {
                            let (r, resp) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
                            amostra(ui.painter(), r.center(), 15.0, c);
                            if resp.long_touched() || resp.secondary_clicked() {
                                apagar = Some(i);
                            } else if resp.clicked() {
                                escolhida = Some(c);
                            }
                        }
                        let (r, resp) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
                        let p = ui.painter();
                        p.circle_stroke(r.center(), 15.0, Stroke::new(1.5, TEXTO_FRACO));
                        icones::desenhar(p, icones::area(r.center(), 20.0), Icone::Mais, TEXTO);
                        if resp.on_hover_text(t!("Salvar a cor atual")).clicked() {
                            salvar_atual = true;
                        }
                    });
                });
            });
        if let Some(c) = escolhida {
            s.hsva = Hsva::from(rgba_para_cor(c));
            mudou = true;
        }
        if voltar {
            s.hsva = Hsva::from(rgba_para_cor(s.anterior));
            mudou = true;
        }
        let (alvo, atual) = (s.alvo, s.hsva.to_srgba_unmultiplied());
        if salvar_atual && !self.paleta.cores.contains(&atual) {
            self.paleta.cores.push(atual);
            self.paleta.salvar();
        }
        if let Some(i) = apagar {
            self.paleta.cores.remove(i);
            self.paleta.salvar();
        }
        if mudou && self.definir_cor(alvo, atual) {
            self.refazer_texto();
        }
        if pegar {
            self.conta_gotas_ativo = true;
        }
        if fechar {
            if matches!(self.seletor_cor.as_ref().map(|s| s.alvo), Some(AlvoCor::Fundo(_))) {
                self.fechar_passo_das_camadas();
            }
            self.seletor_cor = None;
        }
    }
}

// ------------------------------------------------------------ peças desenhadas

/// Bolinha de cor clicável.
pub(super) fn botao_amostra(ui: &mut Ui, cor: [u8; 4], lado: f32) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(lado, lado), Sense::click());
    amostra(ui.painter(), r.center(), lado * 0.4, cor);
    resp
}

fn hsva_para_cor(h: Hsva) -> Color32 {
    let [r, g, b, a] = h.to_srgba_unmultiplied();
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

fn amostra(p: &egui::Painter, c: Pos2, raio: f32, cor: [u8; 4]) {
    let r = Rect::from_center_size(c, vec2(raio * 2.0, raio * 2.0));
    if cor[3] < 255 {
        p.circle_filled(c, raio, Color32::WHITE);
        let meia = Rect::from_min_max(r.min, pos2(c.x, c.y));
        p.rect_filled(meia.intersect(r), 0, Color32::from_gray(190));
        p.rect_filled(Rect::from_min_max(pos2(c.x, c.y), r.max), 0, Color32::from_gray(190));
    }
    p.circle_filled(c, raio, rgba_para_cor(cor));
    p.circle_stroke(c, raio, Stroke::new(2.0, TEXTO));
}

fn xadrez(p: &egui::Painter, r: Rect, lado: f32) {
    p.rect_filled(r, 10, Color32::from_gray(230));
    let (nx, ny) = ((r.width() / lado).ceil() as i32, (r.height() / lado).ceil() as i32);
    for j in 0..ny {
        for i in 0..nx {
            if (i + j) % 2 == 0 {
                let q = Rect::from_min_size(r.min + vec2(i as f32 * lado, j as f32 * lado), vec2(lado, lado)).intersect(r);
                p.rect_filled(q, 0, Color32::from_gray(180));
            }
        }
    }
}

fn arrastar_em(ui: &mut Ui, tam: egui::Vec2) -> (Rect, egui::Response, Option<Pos2>) {
    let (r, resp) = ui.allocate_exact_size(tam, Sense::click_and_drag());
    let pos = (resp.dragged() || resp.clicked() || resp.is_pointer_button_down_on()).then(|| resp.interact_pointer_pos()).flatten();
    (r, resp, pos)
}

/// Quadrado de saturação (→) e brilho (↑).
fn quadrado_sv(ui: &mut Ui, h: &mut Hsva, tam: egui::Vec2) -> bool {
    let (r, _, pos) = arrastar_em(ui, tam);
    let mut mudou = false;
    if let Some(q) = pos {
        h.s = ((q.x - r.min.x) / r.width()).clamp(0.0, 1.0);
        h.v = 1.0 - ((q.y - r.min.y) / r.height()).clamp(0.0, 1.0);
        if h.a == 0.0 {
            h.a = 1.0;
        }
        mudou = true;
    }
    let n = 24;
    let mut m = Mesh::default();
    for j in 0..=n {
        for i in 0..=n {
            let (s, v) = (i as f32 / n as f32, 1.0 - j as f32 / n as f32);
            let c = Hsva::new(h.h, s, v, 1.0);
            m.colored_vertex(pos2(r.min.x + r.width() * i as f32 / n as f32, r.min.y + r.height() * j as f32 / n as f32), hsva_para_cor(c));
        }
    }
    let w = n + 1;
    for j in 0..n {
        for i in 0..n {
            let a = (j * w + i) as u32;
            m.add_triangle(a, a + 1, a + w as u32);
            m.add_triangle(a + 1, a + w as u32 + 1, a + w as u32);
        }
    }
    let p = ui.painter();
    p.add(Shape::mesh(m));
    let alvo = pos2(r.min.x + h.s * r.width(), r.min.y + (1.0 - h.v) * r.height());
    p.circle_stroke(alvo, 9.0, Stroke::new(3.0, Color32::BLACK));
    p.circle_stroke(alvo, 9.0, Stroke::new(1.5, Color32::WHITE));
    mudou
}

fn barra_matiz(ui: &mut Ui, h: &mut Hsva, tam: egui::Vec2) -> bool {
    let (r, _, pos) = arrastar_em(ui, tam);
    let mut mudou = false;
    if let Some(q) = pos {
        h.h = ((q.x - r.min.x) / r.width()).clamp(0.0, 0.9999);
        if h.s < 0.05 {
            h.s = 1.0;
        }
        if h.v < 0.05 {
            h.v = 1.0;
        }
        mudou = true;
    }
    let n = 36;
    let mut m = Mesh::default();
    for i in 0..=n {
        let t = i as f32 / n as f32;
        let c = hsva_para_cor(Hsva::new(t, 1.0, 1.0, 1.0));
        let x = r.min.x + r.width() * t;
        m.colored_vertex(pos2(x, r.min.y), c);
        m.colored_vertex(pos2(x, r.max.y), c);
    }
    for i in 0..n as u32 {
        m.add_triangle(2 * i, 2 * i + 1, 2 * i + 2);
        m.add_triangle(2 * i + 1, 2 * i + 3, 2 * i + 2);
    }
    ui.painter().add(Shape::mesh(m));
    indicador(ui.painter(), r, h.h);
    mudou
}

fn barra_alfa(ui: &mut Ui, h: &mut Hsva, tam: egui::Vec2) -> bool {
    let (r, _, pos) = arrastar_em(ui, tam);
    let mut mudou = false;
    if let Some(q) = pos {
        h.a = ((q.x - r.min.x) / r.width()).clamp(0.0, 1.0);
        mudou = true;
    }
    let p = ui.painter();
    xadrez(p, r, 8.0);
    let mut m = Mesh::default();
    let opaca = hsva_para_cor(Hsva::new(h.h, h.s, h.v, 1.0));
    m.colored_vertex(r.left_top(), Color32::TRANSPARENT);
    m.colored_vertex(r.left_bottom(), Color32::TRANSPARENT);
    m.colored_vertex(r.right_top(), opaca);
    m.colored_vertex(r.right_bottom(), opaca);
    m.add_triangle(0, 1, 2);
    m.add_triangle(1, 3, 2);
    p.add(Shape::mesh(m));
    indicador(p, r, h.a);
    mudou
}

fn indicador(p: &egui::Painter, r: Rect, t: f32) {
    let x = r.min.x + r.width() * t;
    let q = Rect::from_center_size(pos2(x, r.center().y), vec2(8.0, r.height() + 6.0));
    p.rect_stroke(q, 4, Stroke::new(3.0, Color32::BLACK), StrokeKind::Middle);
    p.rect_stroke(q, 4, Stroke::new(1.5, Color32::WHITE), StrokeKind::Middle);
}

fn desenhar_conta_gotas(ui: &mut Ui) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::click());
    let p = ui.painter();
    p.circle_filled(r.center(), 20.0, PAINEL_CLARO);
    // pipeta: corpo inclinado + bulbo
    let c = r.center();
    let st = Stroke::new(2.4, TEXTO);
    p.line_segment([c + vec2(-8.0, 8.0), c + vec2(3.0, -3.0)], st);
    p.line_segment([c + vec2(-8.0, 8.0), c + vec2(-10.0, 10.0)], st);
    p.circle_filled(c + vec2(6.0, -6.0), 4.5, TEXTO);
    p.line_segment([c + vec2(0.0, -6.0), c + vec2(6.0, 0.0)], st);
    resp
}

#[derive(Clone, Copy)]
enum Medidor {
    Tamanho,
    Opacidade,
}

/// Slider vertical gordinho com o valor escrito em cima.
fn slider_vertical(ui: &mut Ui, valor: &mut f32, min: f32, max: f32, altura: f32, medidor: Medidor) {
    let (r, resp) = ui.allocate_exact_size(vec2(LARGURA_BARRA, altura + 22.0), Sense::drag());
    let trilho = Rect::from_center_size(pos2(r.center().x, r.max.y - altura / 2.0), vec2(12.0, altura - 8.0));
    // Tamanho anda em escala curva: mais precisão nos pincéis finos.
    let para_t = |v: f32| match medidor {
        Medidor::Tamanho => ((v - min) / (max - min)).clamp(0.0, 1.0).sqrt(),
        Medidor::Opacidade => ((v - min) / (max - min)).clamp(0.0, 1.0),
    };
    let de_t = |t: f32| match medidor {
        Medidor::Tamanho => min + (max - min) * t * t,
        Medidor::Opacidade => min + (max - min) * t,
    };
    if resp.dragged() {
        // arrasto relativo: o dedo não pula o valor ao encostar
        let t = (para_t(*valor) - resp.drag_delta().y / trilho.height()).clamp(0.0, 1.0);
        *valor = de_t(t);
    }
    let p = ui.painter();
    p.rect_filled(trilho, 6, Color32::from_gray(0x5C));
    let t = para_t(*valor);
    let y = trilho.max.y - t * trilho.height();
    p.rect_filled(Rect::from_min_max(pos2(trilho.min.x, y), trilho.max), 6, DESTAQUE);
    match medidor {
        Medidor::Tamanho => {
            let raio = (2.0 + t * 12.0).min(14.0);
            p.circle_filled(pos2(trilho.center().x, y), raio, TEXTO);
        }
        Medidor::Opacidade => {
            p.circle_filled(pos2(trilho.center().x, y), 10.0, TEXTO);
            p.circle_filled(pos2(trilho.center().x, y), 6.0, DESTAQUE.gamma_multiply(t.max(0.1)));
        }
    }
    let texto = match medidor {
        Medidor::Tamanho => format!("{:.0}", valor),
        Medidor::Opacidade => format!("{:.0}%", *valor * 100.0),
    };
    let cor = if resp.dragged() { DESTAQUE } else { TEXTO_FRACO };
    p.text(pos2(r.center().x, r.min.y + 9.0), Align2::CENTER_CENTER, texto, FontId::proportional(12.0), cor);
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Posição da barra na tela, quadro a quadro (60 por segundo), até a animação acabar.
    fn posicoes(ed: &mut Editor, ctx: &egui::Context, tempo: &mut f64) -> Vec<f32> {
        let mut xs = Vec::new();
        for _ in 0..60 {
            *tempo += 1.0 / 60.0;
            let entrada = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(382.0, 850.0))),
                time: Some(*tempo),
                ..Default::default()
            };
            let antes = ed.barra_fora;
            let mut saida = ctx.run_ui(entrada, |ui| {
                ed.ui(ui);
            });
            saida.textures_delta.clear(); // aqui ninguém desenha de verdade
            if ed.barra_fora != antes && ed.barra_fora < 1.0 {
                xs.push(ctx.memory(|m| m.area_rect(Id::unique("barra_rapida"))).unwrap().min.x);
            }
        }
        xs
    }

    #[test]
    fn barra_rapida_desliza_para_fora_da_tela_e_volta() {
        let pasta = std::env::temp_dir().join(format!("clipbook_barra_{}", std::process::id()));
        let mut ed = Editor::new(clipbook_nucleo::Projeto::novo("t", 64, 48, 12), pasta.clone());
        let ctx = egui::Context::default();
        let mut tempo = 0.0;
        assert!(posicoes(&mut ed, &ctx, &mut tempo).is_empty(), "parada enquanto está em uso");

        ed.barra_escondida = true;
        let sai = posicoes(&mut ed, &ctx, &mut tempo);
        ed.barra_escondida = false;
        ed.barra_usada_em = tempo;
        let volta = posicoes(&mut ed, &ctx, &mut tempo);
        let _ = std::fs::remove_dir_all(&pasta);
        println!("sai   {sai:?}\nvolta {volta:?}");

        assert!(sai.len() >= 15 && volta.len() >= 15, "0,3 s a 60 quadros por segundo");
        assert!(sai.windows(2).all(|x| x[1] < x[0]), "anda para a esquerda em todo quadro");
        assert!(volta.windows(2).all(|x| x[1] > x[0]), "anda para a direita em todo quadro");
        assert!(*sai.last().unwrap() < -LARGURA_BARRA && volta[0] < -LARGURA_BARRA, "some só depois de sair inteira");
        assert_eq!(*volta.last().unwrap(), 6.0);
        assert!(sai.windows(2).all(|x| x[0] - x[1] < 9.0), "sem pulos");
    }
}
