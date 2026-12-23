//! Transições da 1.0 (a "Suave", relatório seção 3).
//!
//! Três regras:
//! 1. o app nunca espera a transição: tudo continua tocável no meio dela, e mudar de ideia no
//!    meio faz voltar de onde está;
//! 2. nada se mexe enquanto se desenha ou dá play ([`congelar`]);
//! 3. "Reduzir movimento" desliga tudo ([`definir_velocidade`] com 0).
//!
//! Os tempos são os da prévia: 110, 210 e 280 ms vezes a velocidade (Suave = 1,6). Fechar usa o
//! tempo de um degrau abaixo, para ser mais rápido que abrir.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use eframe::egui::{self, emath::TSTransform, pos2, vec2, Align2, Color32, CornerRadius, FontId, Id, LayerId, Pos2, Rect, Sense, Stroke, Ui};

use crate::tema::*;

/// Velocidade da Suave.
pub const SUAVE: f32 = 1.6;

static VELOCIDADE: AtomicU32 = AtomicU32::new(0x3FCC_CCCD); // 1.6f32
static CONGELADO: AtomicBool = AtomicBool::new(false);

/// 0 desliga as transições (Reduzir movimento).
pub fn definir_velocidade(v: f32) {
    VELOCIDADE.store(v.max(0.0).to_bits(), Ordering::Relaxed);
}

pub fn velocidade() -> f32 {
    f32::from_bits(VELOCIDADE.load(Ordering::Relaxed))
}

/// Desenhando ou tocando: tudo vai direto ao fim.
pub fn congelar(sim: bool) {
    CONGELADO.store(sim, Ordering::Relaxed);
}

fn ligado() -> bool {
    velocidade() > 0.0 && !CONGELADO.load(Ordering::Relaxed)
}

/// Resposta de um toque (cor de botão, bolinha).
pub fn d1() -> f32 {
    0.110 * velocidade()
}
/// Barras, balões, a troca de ferramenta.
pub fn d2() -> f32 {
    0.210 * velocidade()
}
/// Cartões e linhas que abrem espaço.
pub fn d3() -> f32 {
    0.280 * velocidade()
}

/// A curva da prévia, `cubic-bezier(.2,.85,.25,1)`: sai rápido e assenta devagar, sem quique.
pub fn curva(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    // resolve x(s) = t pelo método de Newton e devolve y(s)
    let (x1, y1, x2, y2) = (0.2f32, 0.85f32, 0.25f32, 1.0f32);
    let bez = |s: f32, a: f32, b: f32| 3.0 * (1.0 - s) * (1.0 - s) * s * a + 3.0 * (1.0 - s) * s * s * b + s * s * s;
    let der = |s: f32, a: f32, b: f32| 3.0 * (1.0 - s) * (1.0 - s) * a + 6.0 * (1.0 - s) * s * (b - a) + 3.0 * s * s * (1.0 - b);
    let mut s = t;
    for _ in 0..6 {
        let d = der(s, x1, x2);
        if d.abs() < 1e-5 {
            break;
        }
        s = (s - (bez(s, x1, x2) - t) / d).clamp(0.0, 1.0);
    }
    bez(s, y1, y2)
}

#[derive(Clone, Copy)]
struct Anim {
    de: f32,
    para: f32,
    inicio: f64,
    dur: f32,
}

/// Valor que anda até `alvo` em `dur` segundos, pela [`curva`]. Mudar o alvo no meio parte de
/// onde está (nunca espera).
pub fn animar(ctx: &egui::Context, id: Id, alvo: f32, dur: f32) -> f32 {
    let agora = ctx.input(|i| i.time);
    let a = ctx.data_mut(|d| d.get_temp::<Anim>(id));
    let Some(mut a) = a.filter(|_| ligado() && dur > 0.0) else {
        ctx.data_mut(|d| d.insert_temp(id, Anim { de: alvo, para: alvo, inicio: agora, dur }));
        return alvo;
    };
    let t = ((agora - a.inicio) as f32 / a.dur.max(1e-3)).clamp(0.0, 1.0);
    let atual = a.de + (a.para - a.de) * curva(t);
    if (alvo - a.para).abs() > f32::EPSILON {
        a = Anim { de: atual, para: alvo, inicio: agora, dur };
        ctx.data_mut(|d| d.insert_temp(id, a));
        ctx.request_repaint();
        return atual;
    }
    if t < 1.0 {
        ctx.request_repaint();
    }
    atual
}

/// Como [`animar`], mas abrir (1) usa `d3` e fechar (0) usa `d2`.
pub fn abrir_fechar(ctx: &egui::Context, id: Id, aberto: bool) -> f32 {
    animar(ctx, id, if aberto { 1.0 } else { 0.0 }, if aberto { d3() } else { d2() })
}

/// Uma janela (Area) que acabou de aparecer cresce a partir de `de` (um balão) ou sobe de baixo.
/// Chamar logo depois de mostrar a Area, todo quadro.
pub fn surgir(ctx: &egui::Context, camada: LayerId, ret: Rect, de: Surgir) {
    let nr = ctx.cumulative_frame_nr();
    let id = Id::unique(("surgir", camada.id));
    let agora = ctx.input(|i| i.time);
    let (inicio, visto) = ctx.data_mut(|d| d.get_temp::<(f64, u64)>(id)).unwrap_or((agora, 0));
    // sumiu por um quadro ou mais: começa de novo
    let inicio = if visto + 1 < nr { agora } else { inicio };
    ctx.data_mut(|d| d.insert_temp(id, (inicio, nr)));
    let dur = match de {
        Surgir::DeBaixo => d3(),
        Surgir::DoPonto(_) => d2(),
    };
    let t = if ligado() && dur > 0.0 { curva(((agora - inicio) as f32 / dur).clamp(0.0, 1.0)) } else { 1.0 };
    if t < 1.0 {
        ctx.request_repaint();
    }
    let tr = match de {
        Surgir::DeBaixo => TSTransform::from_translation(vec2(0.0, (1.0 - t) * (ret.height() + 24.0))),
        Surgir::DoPonto(p) => {
            // .55 → 1, crescendo a partir do botão tocado
            let k = 0.55 + 0.45 * t;
            TSTransform::new((p.to_vec2()) * (1.0 - k), k)
        }
    };
    ctx.set_transform_layer(camada, tr);
}

#[derive(Clone, Copy, Debug)]
pub enum Surgir {
    DeBaixo,
    DoPonto(Pos2),
}

// ------------------------------------------------------------ cartão (folha que sobe de baixo)

pub struct Folha {
    /// Tocou no X, puxou para baixo ou tocou fora.
    pub fechar: bool,
}

/// Cartão embaixo, como na prévia: véu atrás, puxador com título e X, segue o dedo e fecha
/// puxando para baixo. Chamar todo quadro com `aberto`; ele continua aparecendo enquanto fecha.
/// O conteúdo recebe a largura útil.
pub fn folha(ctx: &egui::Context, nome: &str, aberto: bool, titulo: &str, conteudo: impl FnOnce(&mut Ui, f32)) -> Folha {
    let id = Id::unique(("folha", nome.to_owned()));
    let mut fechar = false;
    let puxado = ctx.data_mut(|d| d.get_temp::<f32>(id.with("puxado"))).unwrap_or(0.0);
    let t = abrir_fechar(ctx, id, aberto);
    if t <= 0.001 && !aberto {
        ctx.data_mut(|d| d.insert_temp(id.with("puxado"), 0.0f32));
        return Folha { fechar: false };
    }
    let _ = puxado;
    let tela = ctx.content_rect();
    let largura = (tela.width() - 0.0).min(440.0);
    // véu: toque fora fecha
    let veu = egui::Area::new(id.with("veu")).fixed_pos(tela.min).order(egui::Order::Middle).fade_in(false).show(ctx, |ui| {
        let (r, resp) = ui.allocate_exact_size(tela.size(), Sense::click());
        ui.painter().rect_filled(r, 0, Color32::from_black_alpha((90.0 * t) as u8));
        resp
    });
    if veu.inner.clicked() && aberto {
        fechar = true;
    }
    let resp = egui::Area::new(id.with("cartao"))
        .anchor(Align2::CENTER_BOTTOM, vec2(0.0, 0.0))
        .order(egui::Order::Foreground)
        .fade_in(false)
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(PAINEL_CLARO)
                .corner_radius(CornerRadius { nw: 22, ne: 22, sw: 0, se: 0 })
                .inner_margin(egui::Margin { left: 14, right: 14, top: 0, bottom: 14 })
                .show(ui, |ui| {
                    ui.set_width(largura - 28.0);
                    // puxador: título, X e a barrinha
                    let (topo, pega) = ui.allocate_exact_size(vec2(largura - 28.0, 50.0), Sense::click_and_drag());
                    let p = ui.painter();
                    p.rect_filled(Rect::from_center_size(pos2(topo.center().x, topo.min.y + 8.0), vec2(42.0, 4.0)), 2, Color32::from_gray(0x66));
                    p.text(pos2(topo.min.x + 2.0, topo.center().y + 4.0), Align2::LEFT_CENTER, crate::idioma::tr(&titulo), FontId::proportional(17.0), TEXTO);
                    let x = Rect::from_center_size(pos2(topo.max.x - 18.0, topo.center().y + 4.0), vec2(44.0, 42.0));
                    let rx = ui.interact(x, id.with("x"), Sense::click());
                    let (c, d) = (x.center(), 7.0);
                    let st = Stroke::new(2.0, TEXTO);
                    ui.painter().line_segment([c - vec2(d, d), c + vec2(d, d)], st);
                    ui.painter().line_segment([c + vec2(-d, d), c + vec2(d, -d)], st);
                    if rx.clicked() {
                        fechar = true;
                    }
                    if pega.dragged() {
                        let novo = (puxado + pega.drag_delta().y).max(0.0);
                        ctx.data_mut(|d| d.insert_temp(id.with("puxado"), novo));
                    }
                    if pega.drag_stopped() {
                        // soltou longe ou rápido: fecha; senão volta
                        let vel = ctx.input(|i| i.pointer.velocity().y);
                        if puxado > 90.0 || vel > 600.0 {
                            fechar = true;
                        } else {
                            ctx.data_mut(|d| d.insert_temp(id.with("puxado"), 0.0f32));
                        }
                    }
                    ui.spacing_mut().item_spacing.y = 9.0;
                    conteudo(ui, largura - 28.0);
                })
        });
    let r = resp.response.rect;
    // fechando, sai de onde o dedo deixou
    let puxado = ctx.data_mut(|d| d.get_temp::<f32>(id.with("puxado"))).unwrap_or(0.0);
    ctx.set_transform_layer(resp.response.layer_id, TSTransform::from_translation(vec2(0.0, (1.0 - t) * (r.height() + 30.0) + puxado)));
    Folha { fechar }
}

// ------------------------------------------------------------ aviso com botão

/// "Apagado · Desfazer": barra escura embaixo da área de desenho, por alguns segundos. Devolve
/// se tocou no botão. `ate` é o instante em que some.
pub fn aviso_com_botao(ctx: &egui::Context, nome: &str, area: Rect, texto: &str, botao: &str, mostrar: bool) -> bool {
    let id = Id::unique(("aviso_botao", nome.to_owned()));
    let t = animar(ctx, id, if mostrar { 1.0 } else { 0.0 }, d2());
    if t <= 0.001 {
        return false;
    }
    let ret = Rect::from_min_max(pos2(area.min.x + 10.0, area.max.y - 60.0), pos2(area.max.x - 10.0, area.max.y - 10.0));
    let mut tocou = false;
    let resp = egui::Area::new(id.with("area")).fixed_pos(ret.min).order(egui::Order::Foreground).fade_in(false).show(ctx, |ui| {
        ui.set_opacity(t);
        let (r, _) = ui.allocate_exact_size(ret.size(), Sense::hover());
        ui.painter().rect_filled(r, 15, Color32::from_black_alpha(235));
        ui.painter().text(pos2(r.min.x + 16.0, r.center().y), Align2::LEFT_CENTER, crate::idioma::tr(&texto), FontId::proportional(15.0), TEXTO);
        let largura = 24.0 + botao.chars().count() as f32 * 9.0;
        let b = Rect::from_min_max(pos2(r.max.x - 6.0 - largura, r.min.y + 4.0), pos2(r.max.x - 6.0, r.max.y - 4.0));
        let rb = ui.interact(b, id.with("botao"), if mostrar { Sense::click() } else { Sense::hover() });
        ui.painter().text(b.center(), Align2::CENTER_CENTER, crate::idioma::tr(&botao), FontId::proportional(15.5), DESTAQUE);
        tocou = rb.clicked();
    });
    ctx.set_transform_layer(resp.response.layer_id, TSTransform::from_translation(vec2(0.0, (1.0 - t) * 16.0)));
    tocou
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn curva_sai_rapido_e_assenta() {
        assert!((curva(0.0)).abs() < 1e-4 && (curva(1.0) - 1.0).abs() < 1e-4);
        assert!(curva(0.25) > 0.5, "sai rápido: {}", curva(0.25));
        let mut ant = 0.0;
        for k in 1..=20 {
            let v = curva(k as f32 / 20.0);
            assert!(v >= ant - 1e-4 && v <= 1.0 + 1e-4, "sem quique");
            ant = v;
        }
    }

    #[test]
    fn mudar_de_ideia_no_meio_parte_de_onde_esta() {
        definir_velocidade(SUAVE);
        let ctx = egui::Context::default();
        let id = Id::unique("teste");
        let mut quadro = |t: f64, alvo: f32| {
            let mut v = 0.0;
            let entrada = egui::RawInput { time: Some(t), ..Default::default() };
            let mut saida = ctx.run_ui(entrada, |ui| v = animar(ui.ctx(), id, alvo, 0.3));
            saida.textures_delta.clear();
            v
        };
        assert_eq!(quadro(0.0, 0.0), 0.0);
        let meio = quadro(0.1, 1.0);
        assert_eq!(meio, 0.0, "começa de onde estava");
        let andou = quadro(0.2, 1.0);
        assert!(andou > 0.3 && andou < 1.0, "{andou}");
        // volta antes de terminar: sem pulo
        let volta = quadro(0.21, 0.0);
        assert!((volta - andou).abs() < 0.08, "{volta} {andou}");
        assert_eq!(quadro(1.0, 0.0), 0.0);
        // sem movimento: direto ao alvo
        definir_velocidade(0.0);
        assert_eq!(quadro(1.01, 1.0), 1.0);
        definir_velocidade(SUAVE);
    }
}
