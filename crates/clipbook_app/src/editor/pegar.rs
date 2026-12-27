//! Segurar um frame ou loop na timeline e levar para outro lugar (só no Animador Avançado).
//!
//! Depois de [`SEGURAR_E_PEGAR`] parado, o bloco sai do lugar, cresce um pouco e segue o dedo. Ao
//! soltar ele cobre o que estava embaixo, e o lugar de onde saiu fica vazio. Soltar fora cancela.

use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Id, LayerId, Order, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};

use super::Editor;
use crate::tema::*;

/// Tempo parado em cima de um frame até ele sair do lugar.
pub(super) const SEGURAR_E_PEGAR: f64 = 1.1;
/// Nos keyframes e nos tweenings, que são pequenos e se movem o tempo todo, é mais curto.
pub(super) const SEGURAR_NO_TWEEN: f64 = 0.4;
/// Andar mais que isto antes é rolar a timeline.
pub(super) const PARADO: f32 = 7.0;
const CRESCE: f32 = 1.28;
const ANIMACAO: f64 = 0.13;
/// Perto da borda, a timeline anda sozinha.
const BEIRA: f32 = 40.0;

/// Na tela de toque, o egui larga o toque que fica parado mais de 0,8 s (é o "toque longo" dele, usado
/// no conta-gotas). Na timeline isso soltaria o frame antes da hora; então, enquanto o dedo está nela,
/// esse limite não vale.
pub(super) fn toque_sem_limite(ctx: &egui::Context, sem: bool) {
    let limite = if sem { f64::INFINITY } else { egui::InputOptions::default().max_click_duration };
    if ctx.options(|o| o.input_options.max_click_duration) != limite {
        ctx.options_mut(|o| o.input_options.max_click_duration = limite);
    }
}

/// Quanto a fita anda sozinha com o dedo perto de uma beira da `area`, neste quadro.
pub(super) fn anda_na_beira(dedo: Option<Pos2>, area: Rect, dt: f32) -> f32 {
    let Some(p) = dedo else { return 0.0 };
    let k = if p.x > area.max.x - BEIRA { (p.x - area.max.x + BEIRA) / BEIRA } else if p.x < area.min.x + BEIRA { (p.x - area.min.x - BEIRA) / BEIRA } else { 0.0 };
    k.clamp(-1.0, 1.0) * 420.0 * dt
}

pub(super) struct BlocoNaMao {
    camada: usize,
    celula: usize,
    ini: u32,
    n: u32,
    /// Do canto do bloco até o dedo, no tamanho normal.
    pega: Vec2,
    tamanho: Vec2,
    desde: f64,
    dedo: Pos2,
    /// Camada e frame em que vai cair.
    pub alvo: Option<(usize, u32)>,
}

/// O bloco acabou de ser solto e está voltando ao tamanho normal.
pub(super) struct Pouso {
    camada: usize,
    ini: u32,
    n: u32,
    de: Rect,
    para: Option<Rect>,
    em: f64,
}

impl BlocoNaMao {
    /// Canto de cima, à esquerda, no tamanho normal.
    pub fn canto(&self) -> Pos2 {
        self.dedo - self.pega
    }
    pub fn dedo(&self) -> Pos2 {
        self.dedo
    }
    pub fn tem(&self, camada: usize, frame: u32) -> bool {
        self.camada == camada && (self.ini..self.ini + self.n).contains(&frame)
    }
    pub fn inicio(&self) -> u32 {
        self.ini
    }
    pub fn frames(&self) -> u32 {
        self.n
    }
    fn ret(&self, agora: f64) -> Rect {
        let k = 1.0 + (CRESCE - 1.0) * ((agora - self.desde) / ANIMACAO).clamp(0.0, 1.0) as f32;
        Rect::from_min_size(self.dedo - self.pega * k - vec2(0.0, 6.0 * (k - 1.0) / (CRESCE - 1.0)), self.tamanho * k)
    }
}

impl Editor {
    /// Tira do lugar o bloco do `frame`. `lugar` = onde ele está na tela.
    pub(super) fn pegar_bloco(&mut self, camada: usize, frame: u32, lugar: impl Fn(u32, u32) -> Rect, dedo: Pos2) {
        self.confirmar_selecao();
        self.soltar_simbolo();
        let Some(i) = self.projeto.camadas[camada].celula_no_frame(frame) else { return };
        if self.camada_bloqueada(camada) {
            return;
        }
        let c = &self.projeto.camadas[camada];
        let b = c.bloco(i);
        let (ini, fim) = (c.inicio_da_celula(b.start), c.inicio_da_celula(b.end));
        let r = lugar(ini, fim - ini);
        self.camada = camada;
        self.cam.fechar();
        self.linhas.fechar_menu();
        self.bloco_na_mao = Some(BlocoNaMao { camada, celula: b.start, ini, n: fim - ini, pega: dedo - r.min, tamanho: r.size(), desde: self.agora, dedo, alvo: Some((camada, ini)) });
        self.teclado.chamar_java("vibrar", "12", "");
        self.tocando = false;
        self.recompor = true;
    }

    /// Segue o dedo. Devolve quanto a timeline deve andar sozinha (x, y); `None` = soltou agora.
    pub(super) fn seguir_bloco(&mut self, ctx: &egui::Context, area: Rect) -> Option<Vec2> {
        let b = self.bloco_na_mao.as_mut()?;
        let (embaixo, pos, dt) = ctx.input(|i| (i.pointer.any_down(), i.pointer.latest_pos(), i.stable_dt.clamp(0.001, 0.05)));
        if !embaixo {
            return None;
        }
        if let Some(p) = pos {
            b.dedo = p;
        }
        ctx.request_repaint();
        let beira = |v: f32, a: f32, z: f32, perto: f32| if v > z - perto { 1.0 } else if v < a + perto { -1.0 } else { 0.0 };
        let dentro = b.dedo.y > area.min.y - 30.0 && b.dedo.y < area.max.y + 30.0;
        if !dentro {
            return Some(Vec2::ZERO);
        }
        Some(vec2(beira(b.dedo.x, area.min.x, area.max.x, BEIRA) * 420.0, beira(b.dedo.y, area.min.y, area.max.y, 14.0) * 160.0) * dt)
    }

    /// O dedo saiu da tela. `lugar` = onde um bloco fica na tela (camada, frame, tamanho).
    pub(super) fn soltar_bloco(&mut self, lugar: impl Fn(usize, u32, u32) -> Option<Rect>) {
        let Some(b) = self.bloco_na_mao.take() else { return };
        self.recompor = true;
        let (camada, ini) = b.alvo.unwrap_or((b.camada, b.ini));
        let pouso = Pouso { camada, ini, n: b.n, de: b.ret(self.agora), para: lugar(camada, ini, b.n), em: self.agora };
        if (camada, ini) != (b.camada, b.ini) {
            if self.camada_bloqueada(camada) {
                return;
            }
            self.estrutura(self.agora, |p| {
                p.mover_bloco(b.camada, b.celula, camada, ini);
            });
            self.camada = camada;
            self.ir_para(ini);
        }
        self.pouso = Some(pouso);
    }

    /// Marca tracejada de onde o bloco vai cair.
    pub(super) fn marcar_alvo(&self, p: &Painter, r: Rect) {
        p.rect_filled(r, 8, DESTAQUE.gamma_multiply(0.16));
        let q = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
        for w in q.windows(2) {
            p.extend(Shape::dashed_line(&[w[0], w[1]], Stroke::new(2.0, DESTAQUE), 6.0, 4.0));
        }
    }

    /// O bloco embaixo do dedo, maior e com sombra; ou voltando ao lugar.
    pub(super) fn desenhar_bloco_na_mao(&mut self, ctx: &egui::Context) {
        let p = ctx.layer_painter(LayerId::new(Order::Foreground, Id::unique("bloco_na_mao")));
        if let Some(b) = &self.bloco_na_mao {
            let (camada, ini, n, r, solto) = (b.camada, b.ini, b.n, b.ret(self.agora), b.alvo.is_none());
            self.pintar_bloco(ctx, &p, camada, ini, n, r, if solto { 0.6 } else { 1.0 }, 1.0);
            return;
        }
        let Some(Pouso { camada, ini, n, de, para: Some(para), em }) = self.pouso else {
            self.pouso = None;
            return;
        };
        let t = ((self.agora - em) / ANIMACAO) as f32;
        if t >= 1.0 || camada >= self.projeto.camadas.len() {
            self.pouso = None;
            return;
        }
        let k = 1.0 - (1.0 - t) * (1.0 - t);
        let r = Rect::from_min_max(de.min + (para.min - de.min) * k, de.max + (para.max - de.max) * k);
        self.pintar_bloco(ctx, &p, camada, ini, n, r, 1.0, 1.0 - k);
        ctx.request_repaint();
    }

    #[allow(clippy::too_many_arguments)]
    fn pintar_bloco(&mut self, ctx: &egui::Context, p: &Painter, camada: usize, ini: u32, n: u32, r: Rect, forca: f32, sombra: f32) {
        for k in 1..=5 {
            let d = k as f32 * 2.4;
            p.rect_filled(r.translate(vec2(0.0, 6.0 * sombra)).expand(d), 10.0 + d, Color32::from_black_alpha((26.0 * sombra) as u8));
        }
        let c = &self.projeto.camadas[camada];
        let laco = c.celula_no_frame(ini).is_some_and(|i| c.e_laco(i));
        if laco {
            p.rect_filled(r.expand(3.0), 10, ROXO.gamma_multiply(forca));
        }
        let l = r.width() / n as f32;
        let tela = ctx.content_rect();
        for k in 0..n {
            let q = Rect::from_min_max(pos2(r.min.x + l * k as f32 + 2.0, r.min.y), pos2(r.min.x + l * (k + 1) as f32 - 2.0, r.max.y));
            if q.max.x < tela.min.x || q.min.x > tela.max.x {
                continue;
            }
            p.rect_filled(q, 7, PAPEL.gamma_multiply(forca));
            let (w, h) = (self.projeto.largura as f32, self.projeto.altura as f32);
            let esc = (q.width() / w).min(q.height() / h);
            self.pintar_frame(ctx, p, camada, ini + k, Rect::from_center_size(q.center(), vec2(w * esc, h * esc)), Color32::WHITE.gamma_multiply(forca));
            p.rect_stroke(q, 7, Stroke::new(2.0, DESTAQUE.gamma_multiply(forca)), StrokeKind::Inside);
        }
        if laco {
            p.text(r.left_top() + vec2(8.0, 2.0), Align2::LEFT_BOTTOM, tf!("Loop · {n} frames", n = n), FontId::proportional(12.0), TEXTO);
        }
    }
}
