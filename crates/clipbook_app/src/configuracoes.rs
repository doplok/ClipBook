//! Configurações do app: o modo do editor (Simples ou Completo), o idioma, o movimento das
//! telas, a introdução e a pressão por dedo.
//! Ficam em `configuracoes.json`, na pasta de dados.

use std::path::PathBuf;

use clipbook_ferramentas::{PressaoDedo, TipoPressao};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, StrokeKind, Ui};
use serde::{Deserialize, Serialize};

use crate::icones::{self, Icone};
use crate::tema::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    /// Tira de frames; as funções de frame valem para todas as camadas.
    #[default]
    Iniciante,
    /// Timeline com uma linha por camada, loops e áudio junto.
    Avancado,
}

/// Idioma do app (relatório seção 8): o do celular, ou um escolhido.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Idioma {
    #[default]
    Automatico,
    Portugues,
    Ingles,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Configuracoes {
    pub layout: Layout,
    pub pressao_dedo: PressaoDedo,
    /// Reduzir movimento: `None` segue o Android ("Remover animações").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reduzir_movimento: Option<bool>,
    /// A introdução já foi vista.
    pub viu_introducao: bool,
    pub idioma: Idioma,
    #[serde(skip)]
    arquivo: Option<PathBuf>,
    /// O Android está com "Remover animações".
    #[serde(skip)]
    sistema_reduz: bool,
    /// Tocaram em "Ver a introdução de novo".
    #[serde(skip)]
    pub pediu_introducao: bool,
    /// O idioma do celular ("pt", "en"…), para o Automático.
    #[serde(skip)]
    idioma_celular: String,
    /// Mudaram o idioma aqui: o app avisa o Android 13+.
    #[serde(skip)]
    pub mudou_idioma: bool,
    /// Ainda não havia configurações salvas (app recém-instalado, ou de uma versão antiga).
    #[serde(skip)]
    pub primeira_vez: bool,
}

impl Configuracoes {
    pub fn carregar(arquivo: PathBuf) -> Self {
        let existia = arquivo.exists();
        let c: Self = std::fs::read(&arquivo).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Self { arquivo: Some(arquivo), primeira_vez: !existia, ..c }
    }

    /// O idioma ao abrir: no Android 13+, vale o que está na tela "Idioma do app" do celular
    /// (as duas escolhas andam juntas).
    pub fn aplicar_idioma(&mut self, sistema: Option<&crate::teclado::Sistema>) {
        self.idioma_celular = match sistema {
            Some(s) => s.idioma.clone(),
            None => std::env::var("LANG").unwrap_or_default(),
        };
        if let Some(tag) = sistema.and_then(|s| s.porapp.as_deref()) {
            let do_android = if tag.is_empty() { Idioma::Automatico } else if tag.starts_with("pt") { Idioma::Portugues } else { Idioma::Ingles };
            if do_android != self.idioma {
                self.idioma = do_android;
                self.salvar();
            }
        }
        self.reaplicar_idioma();
    }

    fn reaplicar_idioma(&self) {
        crate::idioma::definir_ingles(crate::idioma::resolver(self.idioma, &self.idioma_celular));
    }

    /// A etiqueta para o Android: "" segue o celular.
    pub fn etiqueta_idioma(&self) -> &'static str {
        match self.idioma {
            Idioma::Automatico => "",
            Idioma::Portugues => "pt-BR",
            Idioma::Ingles => "en",
        }
    }

    /// Aplica a velocidade das transições: a Suave, ou nenhuma.
    pub fn aplicar_movimento(&mut self, sistema: Option<&crate::teclado::Sistema>) {
        self.sistema_reduz = sistema.is_some_and(|s| s.escala_animacoes == 0.0);
        self.reaplicar_movimento();
    }

    fn reaplicar_movimento(&self) {
        crate::movimento::definir_velocidade(if self.reduz() { 0.0 } else { crate::movimento::SUAVE });
    }

    fn reduz(&self) -> bool {
        self.reduzir_movimento.unwrap_or(self.sistema_reduz)
    }

    /// Marca a introdução como vista.
    pub fn viu_a_introducao(&mut self) {
        if !self.viu_introducao {
            self.viu_introducao = true;
            self.salvar();
        }
    }

    pub fn definir_layout(&mut self, layout: Layout) {
        self.layout = layout;
        self.salvar();
    }

    fn salvar(&self) {
        if let (Some(a), Ok(json)) = (&self.arquivo, serde_json::to_vec_pretty(self)) {
            if let Err(e) = std::fs::write(a, json) {
                log::warn!("não consegui salvar as configurações: {e}");
            }
        }
    }

    /// Tela de configurações. Devolve `true` para voltar.
    pub fn tela(&mut self, ui: &mut Ui) -> bool {
        let mut voltar = false;
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(FUNDO).inner_margin(egui::Margin::symmetric(14, 6))).show(ui, |ui| {
            ui.horizontal(|ui| {
                voltar = icones::botao(ui, Icone::Voltar, TOQUE, TEXTO, true).clicked();
                ui.label(egui::RichText::new(t!("Configurações")).size(22.0).strong());
            });
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.add_space(6.0);
                titulo(ui, t!("Modo do editor"));
                let opcoes = [
                    (Layout::Iniciante, t!("Modo Simples"), t!("Simples e direto: uma tira de frames. Duplicar, segurar e apagar valem para todas as camadas juntas.")),
                    (Layout::Avancado, t!("Modo Completo"), t!("Puxe a tira para cima e cada camada ganha a sua linha, com Loop, Tweening e o áudio embaixo.")),
                ];
                for (layout, titulo, texto) in opcoes {
                    if cartao(ui, titulo, texto, layout, self.layout == layout) {
                        self.definir_layout(layout);
                    }
                    ui.add_space(8.0);
                }
                ui.label(egui::RichText::new(t!("Você pode trocar quando quiser: seus projetos abrem nos dois, sem mudar nada na animação.")).small().color(TEXTO_FRACO));
                ui.add_space(18.0);
                self.parte_geral(ui);
                ui.add_space(18.0);
                self.parte_pressao(ui);
                ui.add_space(24.0);
            });
        });
        voltar
    }

    /// Idioma, movimento das telas e a introdução.
    fn parte_geral(&mut self, ui: &mut Ui) {
        let largura = ui.available_width().min(520.0);
        titulo(ui, t!("Idioma"));
        let mut k = self.idioma as usize;
        if crate::pecas::segmentos(ui, egui::Id::unique("cfg_idioma"), largura, &[t!("Automático"), t!("Português"), t!("English")], &mut k) {
            self.idioma = [Idioma::Automatico, Idioma::Portugues, Idioma::Ingles][k];
            self.reaplicar_idioma();
            self.mudou_idioma = true;
            self.salvar();
            ui.ctx().request_repaint();
        }
        ui.label(egui::RichText::new(t!("Automático segue o idioma do celular. Em outro idioma, o app abre em inglês. Os nomes dos seus projetos e camadas nunca mudam.")).small().color(TEXTO_FRACO));
        ui.add_space(14.0);
        titulo(ui, t!("Telas"));
        egui::Frame::NONE.fill(PAINEL).corner_radius(16).inner_margin(egui::Margin::symmetric(14, 6)).show(ui, |ui| {
            let w = largura - 28.0;
            ui.set_width(w);
            let mut reduz = self.reduz();
            let explica = if self.reduzir_movimento.is_none() { t!("segue o Android (Remover animações)") } else { t!("cartões e balões aparecem sem deslizar") };
            if crate::pecas::linha_chave(ui, w, t!("Reduzir movimento"), explica, &mut reduz) {
                // igual ao do Android volta a seguir o Android
                self.reduzir_movimento = (reduz != self.sistema_reduz).then_some(reduz);
                self.reaplicar_movimento();
                self.salvar();
            }
        });
        ui.add_space(10.0);
        if crate::pecas::botao_largo(ui, largura, t!("Ver a introdução de novo"), false, false, true).clicked() {
            self.pediu_introducao = true;
        }
    }

    /// Ajustes da pressão por dedo. Ligar e desligar fica no menu do pincel.
    fn parte_pressao(&mut self, ui: &mut Ui) {
        let largura = ui.available_width().min(520.0);
        let antes = self.pressao_dedo;
        let o = &mut self.pressao_dedo;
        ui.allocate_ui(vec2(largura, 40.0), |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(t!("Pressão por dedo")).size(17.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add_enabled(*o != PressaoDedo::default(), egui::Button::new(t!("Redefinir"))).clicked() {
                        *o = PressaoDedo::default();
                    }
                });
            });
        });
        ui.add_space(4.0);
        egui::Frame::NONE.fill(PAINEL).corner_radius(16).inner_margin(14).show(ui, |ui| {
            let w = largura - 28.0;
            ui.set_width(w);
            ui.spacing_mut().item_spacing.y = 10.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for (tipo, nome) in [(TipoPressao::RapidoAfina, t!("Rápido afina")), (TipoPressao::RapidoEngrossa, t!("Rápido engrossa"))] {
                    let sel = o.tipo == tipo;
                    let b = egui::Button::new(egui::RichText::new(crate::idioma::tr(&nome)).color(TEXTO)).fill(if sel { DESTAQUE } else { PAINEL_CLARO });
                    if ui.add_sized(vec2((w - 8.0) / 2.0, 44.0), b).clicked() {
                        o.tipo = tipo;
                    }
                }
            });
            exemplo_pressao(ui, w, *o);
            ui.spacing_mut().slider_width = (w - 160.0).max(90.0);
            ui.add(egui::Slider::new(&mut o.intensidade, 0..=90).suffix("%").text(t!("Intensidade")));
            ui.add(egui::Slider::new(&mut o.ponta, 0..=200).text(t!("Ponta final")));
        });
        ui.add_space(4.0);
        ui.label(egui::RichText::new(t!("Para usar, ligue \"Pressão por dedo\" no menu do pincel (toque de novo no pincel já escolhido). A caneta usa a própria pressão.")).small().color(TEXTO_FRACO));
        if self.pressao_dedo != antes {
            self.salvar();
        }
    }
}

fn titulo(ui: &mut Ui, texto: &str) {
    ui.label(egui::RichText::new(crate::idioma::tr(&texto)).size(17.0));
    ui.add_space(4.0);
}

/// Um risco rápido desenhado pelo mesmo motor do pincel, para ver os ajustes na hora.
fn exemplo_pressao(ui: &mut Ui, largura: f32, cfg: PressaoDedo) {
    let (r, _) = ui.allocate_exact_size(vec2(largura, 64.0), Sense::hover());
    let p = ui.painter().with_clip_rect(r);
    p.rect_filled(r, 10, PAPEL);
    for (x, y, l) in clipbook_ferramentas::risco_exemplo(cfg, largura - 40.0) {
        p.circle_filled(pos2(r.min.x + 20.0 + x, r.center().y + y), 9.0 * l, Color32::from_gray(20));
    }
}

fn cartao(ui: &mut Ui, titulo: &str, texto: &str, layout: Layout, escolhido: bool) -> bool {
    let largura = ui.available_width().min(520.0);
    let corpo = ui.painter().layout(texto.to_owned(), FontId::proportional(14.0), TEXTO_FRACO, largura - 28.0);
    let altura = 118.0 + 34.0 + corpo.size().y + 16.0;
    let (r, resp) = ui.allocate_exact_size(vec2(largura, altura), Sense::click());
    let p = ui.painter();
    p.rect_filled(r, 16, if escolhido { DESTAQUE.gamma_multiply(0.22) } else { PAINEL });
    p.rect_stroke(r, 16, Stroke::new(if escolhido { 2.5 } else { 1.0 }, if escolhido { DESTAQUE } else { PAINEL_CLARO }), StrokeKind::Inside);
    desenho_layout(p, Rect::from_min_size(r.min + vec2(14.0, 14.0), vec2(largura - 28.0, 96.0)), layout);
    let cy = r.min.y + 118.0 + 14.0;
    p.circle_stroke(pos2(r.min.x + 24.0, cy), 9.0, Stroke::new(2.0, if escolhido { DESTAQUE } else { TEXTO_FRACO }));
    if escolhido {
        p.circle_filled(pos2(r.min.x + 24.0, cy), 5.0, DESTAQUE);
    }
    p.text(pos2(r.min.x + 42.0, cy), Align2::LEFT_CENTER, crate::idioma::tr(&titulo), FontId::proportional(18.0), TEXTO);
    p.galley(pos2(r.min.x + 14.0, cy + 20.0), corpo, TEXTO_FRACO);
    resp.clicked()
}

/// Desenho pequeno de como a timeline fica.
fn desenho_layout(p: &egui::Painter, r: Rect, layout: Layout) {
    p.rect_filled(r, 10, FUNDO);
    let quadro = |x: f32, y: f32, w: f32, h: f32, cor: Color32| p.rect_filled(Rect::from_min_size(pos2(x, y), vec2(w, h)), 4, cor);
    let w = 34.0;
    match layout {
        Layout::Iniciante => {
            let n = ((r.width() - 20.0) / (w + 6.0)) as usize;
            let x0 = r.center().x - n as f32 * (w + 6.0) / 2.0;
            for k in 0..n {
                let b = Rect::from_min_size(pos2(x0 + k as f32 * (w + 6.0), r.center().y - 15.0), vec2(w, 26.0));
                p.rect_filled(b, 5, PAPEL);
                if k == n / 2 {
                    p.rect_stroke(b, 5, Stroke::new(2.5, DESTAQUE), StrokeKind::Outside);
                }
            }
        }
        Layout::Avancado => {
            let n = ((r.width() - 60.0) / (w + 4.0)) as usize;
            for (linha, y) in [r.min.y + 10.0, r.min.y + 38.0, r.min.y + 66.0].into_iter().enumerate() {
                quadro(r.min.x + 8.0, y, 36.0, 20.0, PAINEL_CLARO);
                let x0 = r.min.x + 52.0;
                if linha == 2 {
                    quadro(x0, y, n as f32 * (w + 4.0) - 4.0, 20.0, DESTAQUE.gamma_multiply(0.35));
                    for k in 0..(n * 7) {
                        let h = 3.0 + ((k * 37 % 11) as f32) * 0.6;
                        let x = x0 + 4.0 + k as f32 * 5.2;
                        p.line_segment([pos2(x, y + 10.0 - h), pos2(x, y + 10.0 + h)], Stroke::new(1.5, DESTAQUE));
                    }
                    continue;
                }
                if linha == 0 {
                    quadro(x0 - 3.0, y - 3.0, n as f32 * (w + 4.0) + 2.0, 26.0, ROXO);
                }
                for k in 0..n {
                    quadro(x0 + k as f32 * (w + 4.0), y, w, 20.0, PAPEL);
                }
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn layout_volta_na_proxima_abertura() {
        let arq = std::env::temp_dir().join(format!("cb_cfg_{}.json", std::process::id()));
        let mut c = Configuracoes::carregar(arq.clone());
        assert_eq!(c.layout, Layout::Iniciante, "quem atualiza continua como estava");
        c.definir_layout(Layout::Avancado);
        assert_eq!(Configuracoes::carregar(arq.clone()).layout, Layout::Avancado);
        let _ = std::fs::remove_file(arq);
    }

    #[test]
    fn pressao_por_dedo_volta_e_arquivo_antigo_abre_no_principal() {
        let arq = std::env::temp_dir().join(format!("cb_cfg_p_{}.json", std::process::id()));
        std::fs::write(&arq, r#"{"layout":"avancado"}"#).unwrap();
        let mut c = Configuracoes::carregar(arq.clone());
        assert_eq!(c.layout, Layout::Avancado);
        assert_eq!(c.pressao_dedo, PressaoDedo { tipo: TipoPressao::RapidoAfina, intensidade: 50, ponta: 100 });
        c.pressao_dedo = PressaoDedo { tipo: TipoPressao::RapidoEngrossa, intensidade: 70, ponta: 20 };
        c.salvar();
        let lido = Configuracoes::carregar(arq.clone());
        assert_eq!((lido.layout, lido.pressao_dedo), (Layout::Avancado, c.pressao_dedo));
        let _ = std::fs::remove_file(arq);
    }
}
