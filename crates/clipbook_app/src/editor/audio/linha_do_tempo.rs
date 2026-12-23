//! Editor de áudio: régua de tempo, faixa de frames e pistas com trechos de som
//! que se arrastam (mover), se cortam pelas bordas e tocam junto com a animação.

use std::collections::HashMap;

use clipbook_audio::picos;
use clipbook_nucleo::{dividir_audio, lugar_livre, pode_dividir_audio, sobrepor, FaixaAudio, TRECHO_MIN as DURACAO_MIN};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Id, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui};

use crate::editor::{Acao, Editor};
use crate::icones::{self, Icone};
use crate::tema::*;

pub const PISTAS_MAX: usize = 4;
const CABECA: f32 = 48.0;
const ALTURA_PISTA: f32 = 50.0;
const ALTURA_REGUA: f32 = 20.0;
const ALTURA_FRAMES: f32 = 34.0;
const ALTURA_TOPO: f32 = 46.0;
const ALTURA_RODAPE: f32 = 92.0;
/// Picos guardados por segundo de áudio (o desenho da onda usa estes).
const PICOS_POR_SEGUNDO: f64 = 100.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pegada {
    Mover,
    Inicio,
    Fim,
}

pub struct ArrastoAudio {
    indice: usize,
    pegada: Pegada,
    x0: f32,
    original: FaixaAudio,
}

/// Estado da tela de áudio (zoom, rolagem, arrasto, cache das ondas).
pub struct EstadoAudio {
    /// Pixels por segundo.
    zoom: f32,
    /// Segundo que aparece na borda esquerda.
    rolagem: f64,
    arrasto: Option<ArrastoAudio>,
    antes: Option<Vec<FaixaAudio>>,
    picos: HashMap<String, (Vec<f32>, f32)>,
    pub travadas: [bool; PISTAS_MAX],
    /// Pista do "+" tocado: o próximo áudio entra nela.
    pub pista_pedida: Option<u8>,
}

impl Default for EstadoAudio {
    fn default() -> Self {
        Self { zoom: 0.0, rolagem: 0.0, arrasto: None, antes: None, picos: HashMap::new(), travadas: [false; PISTAS_MAX], pista_pedida: None }
    }
}

/// Altura que a tela de áudio quer ocupar.
pub fn altura_editor_audio(pistas: usize, tela: f32) -> f32 {
    (ALTURA_TOPO + ALTURA_REGUA + ALTURA_FRAMES + pistas as f32 * (ALTURA_PISTA + 4.0) + ALTURA_RODAPE + 12.0).min(tela * 0.55)
}

impl Editor {
    /// Quantas pistas mostrar: as usadas e mais uma vazia (para soltar trechos), mínimo 2.
    pub(crate) fn pistas_visiveis(&self) -> usize {
        let usada = self.projeto.audios.iter().map(|f| f.pista as usize + 1).max().unwrap_or(0);
        (usada + 1).clamp(2, PISTAS_MAX)
    }

    pub(crate) fn editor_audio(&mut self, ui: &mut Ui, agora: f64) -> Option<Acao> {
        let mut acao = None;
        let ctx = ui.ctx().clone();
        let fps = self.projeto.fps.max(1) as f64;
        let n_pistas = self.pistas_visiveis();
        let todo = ui.available_rect_before_wrap();
        ui.allocate_rect(todo, Sense::hover());
        let fim_anim = self.projeto.duracao_segundos();

        // ---- faixas da tela
        let topo = Rect::from_min_size(todo.min, vec2(todo.width(), ALTURA_TOPO));
        let regua = Rect::from_min_max(pos2(todo.min.x + CABECA, topo.max.y), pos2(todo.max.x, topo.max.y + ALTURA_REGUA));
        let frames = Rect::from_min_max(pos2(regua.min.x, regua.max.y), pos2(todo.max.x, regua.max.y + ALTURA_FRAMES));
        let rodape = Rect::from_min_max(pos2(todo.min.x, todo.max.y - ALTURA_RODAPE), todo.max);
        let pistas = Rect::from_min_max(pos2(regua.min.x, frames.max.y + 4.0), pos2(todo.max.x, rodape.min.y - 4.0));
        let alt_pista = ((pistas.height() / n_pistas as f32) - 4.0).clamp(26.0, ALTURA_PISTA);
        let pista_rect = |k: usize| Rect::from_min_size(pos2(pistas.min.x, pistas.min.y + k as f32 * (alt_pista + 4.0)), vec2(pistas.width(), alt_pista));

        // ---- zoom (pinça ou ctrl+roda) e rolagem
        if self.audio.zoom <= 0.0 {
            // começa com cada frame largo o bastante para mostrar a miniatura
            self.audio.zoom = (30.0 * fps as f32).clamp(60.0, 900.0);
        }
        let sobre = ctx.pointer_hover_pos().is_some_and(|p| pistas.union(regua).union(frames).contains(p));
        if sobre {
            let (z, rolar) = ctx.input(|i| (i.zoom_delta(), i.smooth_scroll_delta));
            if z != 1.0 {
                let ancora = ctx.pointer_hover_pos().map(|p| p.x).unwrap_or(pistas.center().x);
                let t_ancora = self.audio.rolagem + ((ancora - pistas.min.x) / self.audio.zoom) as f64;
                self.audio.zoom = (self.audio.zoom * z).clamp(12.0, 900.0);
                self.audio.rolagem = t_ancora - ((ancora - pistas.min.x) / self.audio.zoom) as f64;
            } else if rolar.x != 0.0 || rolar.y != 0.0 {
                self.audio.rolagem -= ((rolar.x + rolar.y) / self.audio.zoom) as f64;
            }
        }
        let fim_conteudo = self.projeto.audios.iter().map(|f| f.fim()).fold(fim_anim, f64::max);
        let visivel = (pistas.width() / self.audio.zoom) as f64;
        self.audio.rolagem = self.audio.rolagem.clamp(0.0, (fim_conteudo - visivel * 0.5).max(0.0));
        // tocando: a página acompanha o cursor
        let t_cursor = self.frame as f64 / fps;
        if self.tocando && (t_cursor > self.audio.rolagem + visivel * 0.85 || t_cursor < self.audio.rolagem) {
            self.audio.rolagem = (t_cursor - visivel * 0.15).max(0.0);
        }
        let (zoom, rolagem) = (self.audio.zoom, self.audio.rolagem);
        let x_de = |t: f64| pistas.min.x + ((t - rolagem) as f32) * zoom;
        let t_de = |x: f32| rolagem + ((x - pistas.min.x) / zoom) as f64;
        let p = ui.painter().clone();
        p.rect_filled(todo, 0, FUNDO);

        // ---- topo: fechar, título, tempo, play, zoom, adicionar
        let mut x = topo.min.x + 4.0;
        let mut botao = |ui: &mut Ui, largura: f32, id: &str| {
            let r = Rect::from_min_size(pos2(x, topo.min.y + 3.0), vec2(largura, 40.0));
            x += largura + 2.0;
            (r, ui.interact(r, Id::unique(("audio_topo", id.to_string())), Sense::click()))
        };
        let (r, b) = botao(ui, 40.0, "fechar");
        cruz(&p, r.center(), 7.0, TEXTO);
        if b.clicked() {
            self.painel_audio = false;
        }
        let (r, b) = botao(ui, 40.0, "play");
        icones::desenhar(&p, r.shrink(9.0), if self.tocando { Icone::Pausa } else { Icone::Play }, DESTAQUE);
        if b.clicked() {
            self.tocando = !self.tocando;
        }
        let quadro = self.frame + 1;
        p.text(
            pos2(x + 4.0, topo.center().y),
            Align2::LEFT_CENTER,
            tf!("{}  ·  frame {quadro}", tempo_texto(t_cursor), quadro = quadro),
            FontId::monospace(13.0),
            TEXTO_FRACO,
        );
        // direita: + áudio, zoom
        let mut xd = topo.max.x - 4.0;
        let mut botao_d = |ui: &mut Ui, largura: f32, id: &str| {
            let r = Rect::from_min_max(pos2(xd - largura, topo.min.y + 3.0), pos2(xd, topo.min.y + 43.0));
            xd -= largura + 4.0;
            (r, ui.interact(r, Id::unique(("audio_topo_d", id.to_string())), Sense::click()))
        };
        let limite = self.limite_audio(true);
        let pode_add = limite.is_none();
        let (r, b) = botao_d(ui, 44.0, "add");
        p.rect_filled(r.shrink(2.0), 12, if pode_add { DESTAQUE } else { PAINEL_CLARO });
        icones::desenhar(&p, r.shrink(10.0), Icone::Mais, Color32::BLACK);
        if b.clicked() {
            self.audio.pista_pedida = None;
            if limite.is_some() {
                acao = limite.map(Acao::Aviso);
            } else {
                self.abrir_escolha_audio(None);
            }
        }
        let (r, b) = botao_d(ui, 36.0, "mais_zoom");
        lupa(&p, r.center(), true);
        if b.clicked() {
            self.audio.zoom = (self.audio.zoom * 1.5).min(900.0);
        }
        let (r, b) = botao_d(ui, 36.0, "menos_zoom");
        lupa(&p, r.center(), false);
        if b.clicked() {
            self.audio.zoom = (self.audio.zoom / 1.5).max(12.0);
        }

        // ---- régua + faixa de frames: tocar/arrastar muda o frame
        let area_tempo = regua.union(frames);
        let resp = ui.interact(area_tempo, Id::unique("audio_regua"), Sense::click_and_drag());
        if let Some(pos) = resp.interact_pointer_pos().filter(|_| resp.clicked() || resp.dragged()) {
            let total = self.projeto.duracao().max(1);
            let f = (t_de(pos.x) * fps).floor().clamp(0.0, (total - 1) as f64) as u32;
            self.ir_para(f);
        }
        let pr = p.with_clip_rect(area_tempo);
        pr.rect_filled(regua, 0, PAINEL);
        // marcas: segundos (com número) e, com zoom, cada frame
        let passo_s = [1.0, 2.0, 5.0, 10.0, 30.0, 60.0].into_iter().find(|&s| s as f32 * zoom >= 48.0).unwrap_or(60.0);
        let mut s = (rolagem / passo_s).floor() * passo_s;
        while x_de(s) < regua.max.x {
            let xs = x_de(s);
            pr.line_segment([pos2(xs, regua.max.y - 8.0), pos2(xs, regua.max.y)], Stroke::new(1.0, TEXTO_FRACO));
            pr.text(pos2(xs + 3.0, regua.center().y - 2.0), Align2::LEFT_CENTER, format!("{}s", s as i64), FontId::proportional(11.0), TEXTO_FRACO);
            s += passo_s;
        }
        let largura_frame = zoom / fps as f32;
        if largura_frame >= 5.0 {
            let mut f = (rolagem * fps).floor();
            while x_de(f / fps) < regua.max.x {
                let xf = x_de(f / fps);
                pr.line_segment([pos2(xf, regua.max.y - 3.0), pos2(xf, regua.max.y)], Stroke::new(1.0, DESATIVADO));
                f += 1.0;
            }
        }
        // faixa de frames: miniaturas das camadas visíveis
        let total = self.projeto.duracao();
        let f0 = (rolagem * fps).floor().max(0.0) as u32;
        let mut f = f0;
        while f < total && x_de(f as f64 / fps) < frames.max.x {
            let r = Rect::from_min_max(pos2(x_de(f as f64 / fps), frames.min.y + 2.0), pos2(x_de((f + 1) as f64 / fps), frames.max.y - 2.0));
            let caixa = r.shrink2(vec2(if largura_frame >= 6.0 { 1.0 } else { 0.0 }, 0.0));
            pr.rect_filled(caixa, 2, if f % 2 == 0 { PAPEL } else { Color32::from_rgb(236, 234, 228) });
            if largura_frame >= 18.0 {
                for i in 0..self.projeto.camadas.len() {
                    let c = &self.projeto.camadas[i];
                    if !c.visivel {
                        continue;
                    }
                    // mantém a proporção do desenho, centrado na casinha
                    let (w, h) = (self.projeto.largura as f32, self.projeto.altura as f32);
                    let esc = (caixa.width() / w).min(caixa.height() / h);
                    let img = Rect::from_center_size(caixa.center(), vec2(w * esc, h * esc));
                    self.pintar_frame(&ctx, &pr, i, f, img, Color32::WHITE);
                }
            }
            if f == self.frame {
                pr.rect_stroke(caixa, 2, Stroke::new(2.0, DESTAQUE), StrokeKind::Inside);
            }
            f += 1;
        }
        // fim da animação
        let xf = x_de(fim_anim);
        if xf < todo.max.x {
            let sombra = Rect::from_min_max(pos2(xf.max(pistas.min.x), frames.min.y), pos2(todo.max.x, pistas.max.y));
            p.rect_filled(sombra, 0, Color32::from_black_alpha(70));
        }

        // ---- pistas
        let arrastando = self.audio.arrasto.as_ref().map(|a| a.indice);
        let mut fundo_arrastado = false;
        let resp_fundo = ui.interact(pistas, Id::unique("audio_pistas_fundo"), Sense::click_and_drag());
        if resp_fundo.dragged() && arrastando.is_none() {
            self.audio.rolagem = (self.audio.rolagem - (resp_fundo.drag_delta().x / zoom) as f64).max(0.0);
            fundo_arrastado = true;
        }
        if resp_fundo.clicked() {
            self.audio_sel = usize::MAX;
        }
        for k in 0..n_pistas {
            let r = pista_rect(k);
            p.rect_filled(Rect::from_min_max(pos2(todo.min.x + 2.0, r.min.y), r.max), 10, PAINEL.gamma_multiply(0.7));
            // cabeça: alto-falante (silencia a pista) e cadeado
            let cab = Rect::from_min_max(pos2(todo.min.x + 2.0, r.min.y), pos2(r.min.x - 2.0, r.max.y));
            let (alto, trava) = if cab.height() >= 44.0 {
                (Rect::from_min_max(cab.min, pos2(cab.max.x, cab.center().y)), Rect::from_min_max(pos2(cab.min.x, cab.center().y), cab.max))
            } else {
                (cab, Rect::NOTHING)
            };
            let da_pista: Vec<usize> = (0..self.projeto.audios.len()).filter(|&i| self.projeto.audios[i].pista as usize == k).collect();
            let muda = !da_pista.is_empty() && da_pista.iter().all(|&i| self.projeto.audios[i].mudo);
            alto_falante(&p, alto.center(), !muda);
            if ui.interact(alto, Id::unique(("pista_som", k)), Sense::click()).clicked() && !da_pista.is_empty() {
                let novo: Vec<FaixaAudio> =
                    self.projeto.audios.iter().map(|f| if f.pista as usize == k { FaixaAudio { mudo: !muda, ..f.clone() } } else { f.clone() }).collect();
                self.mudar_audios(agora, novo);
            }
            if trava != Rect::NOTHING {
                let travada = self.audio.travadas[k];
                icones::desenhar(&p, icones::area(trava.center(), 18.0), Icone::Cadeado, if travada { DESTAQUE } else { DESATIVADO });
                if ui.interact(trava, Id::unique(("pista_trava", k)), Sense::click()).clicked() {
                    self.audio.travadas[k] = !travada;
                }
            }
        }
        let pp = p.with_clip_rect(pistas.expand2(vec2(0.0, 2.0)));
        let sel = self.audio_sel;
        for i in self.ordem_audios() {
            let f = self.projeto.audios[i].clone();
            let k = (f.pista as usize).min(PISTAS_MAX - 1);
            let rp = pista_rect(k);
            let r = Rect::from_min_max(pos2(x_de(f.inicio), rp.min.y + 2.0), pos2(x_de(f.fim()), rp.max.y - 2.0));
            if r.max.x < pistas.min.x || r.min.x > pistas.max.x {
                continue;
            }
            let selecionado = i == sel;
            let travada = self.audio.travadas[k];
            let cor = if f.mudo { DESATIVADO } else { DESTAQUE };
            pp.rect_filled(r, 8, cor.gamma_multiply(0.25));
            self.desenhar_onda(&pp, r, &f, zoom, pistas, cor);
            pp.rect_stroke(r, 8, Stroke::new(if selecionado { 2.5 } else { 1.0 }, if selecionado { TEXTO } else { cor }), StrokeKind::Inside);
            let nome_pos = pos2(r.min.x.max(pistas.min.x) + 6.0, r.min.y + 8.0);
            pp.text(nome_pos, Align2::LEFT_CENTER, &f.nome, FontId::proportional(11.0), TEXTO);
            // corpo: tocar seleciona, arrastar move (para os lados e entre pistas)
            let corpo = r.intersect(pistas);
            let rc = ui.interact(corpo, Id::unique(("trecho", i)), Sense::click_and_drag());
            if rc.clicked() || rc.drag_started() {
                self.audio_sel = i;
            }
            if !travada && rc.drag_started() {
                self.comecar_arrasto(i, Pegada::Mover, rc.interact_pointer_pos());
            }
            // alças das bordas (só no selecionado): cortar o começo/fim
            if selecionado && !travada {
                for (pegada, x_borda) in [(Pegada::Inicio, r.min.x), (Pegada::Fim, r.max.x)] {
                    let alca = Rect::from_center_size(pos2(x_borda, r.center().y), vec2(22.0, r.height() + 6.0));
                    let barra = Rect::from_center_size(pos2(x_borda, r.center().y), vec2(6.0, (r.height() - 12.0).max(8.0)));
                    pp.rect_filled(barra, 3, TEXTO);
                    let ra = ui.interact(alca, Id::unique(("alca_audio", i, pegada == Pegada::Inicio)), Sense::drag());
                    if ra.drag_started() {
                        self.comecar_arrasto(i, pegada, ra.interact_pointer_pos());
                    }
                }
            }
        }
        self.seguir_arrasto_audio(&ctx, zoom, agora, &|y| ((y - pistas.min.y) / (alt_pista + 4.0)).floor().clamp(0.0, (PISTAS_MAX - 1) as f32) as usize);
        let _ = fundo_arrastado;

        // ---- cursor (frame atual)
        let xc = x_de(t_cursor);
        if xc >= pistas.min.x && xc <= todo.max.x {
            p.line_segment([pos2(xc, regua.min.y), pos2(xc, pistas.max.y)], Stroke::new(2.0, Color32::WHITE));
            p.add(Shape::convex_polygon(vec![pos2(xc - 6.0, regua.min.y), pos2(xc + 6.0, regua.min.y), pos2(xc, regua.min.y + 8.0)], Color32::WHITE, Stroke::NONE));
        }

        // ---- rodapé: o trecho selecionado
        self.rodape_audio(ui, rodape, fps, agora);
        acao
    }

    /// Trecho de áudio sendo movido ou cortado.
    fn seguir_arrasto_audio(&mut self, ctx: &egui::Context, zoom: f32, agora: f64, pista_em: &dyn Fn(f32) -> usize) {
        let fps = self.projeto.fps.max(1) as f64;
        let encaixar = |t: f64| (t * fps).round() / fps;
        // arrasto em andamento
        let ponteiro = ctx.pointer_interact_pos();
        let solto = !ctx.input(|i| i.pointer.any_down());
        if let Some(a) = &self.audio.arrasto {
            if let Some(pos) = ponteiro {
                let dt = ((pos.x - a.x0) / zoom) as f64;
                let o = &a.original;
                let total_som = self.tocador.som(&o.arquivo).map(|s| s.duracao()).unwrap_or(o.corte + o.duracao);
                let mut n = o.clone();
                match a.pegada {
                    Pegada::Mover => {
                        n.inicio = encaixar(o.inicio + dt).max(0.0);
                        let k = pista_em(pos.y);
                        if !self.audio.travadas[k] {
                            n.pista = k as u8;
                        }
                    }
                    Pegada::Inicio => {
                        let s = encaixar(o.inicio + dt).clamp((o.inicio - o.corte).max(0.0), o.fim() - DURACAO_MIN);
                        n.corte = (o.corte + (s - o.inicio)).max(0.0);
                        n.inicio = s;
                        n.duracao = o.fim() - s;
                    }
                    Pegada::Fim => {
                        let e = encaixar(o.fim() + dt).clamp(o.inicio + DURACAO_MIN, o.inicio + (total_som - o.corte));
                        n.duracao = e - o.inicio;
                    }
                }
                let i = a.indice;
                if i < self.projeto.audios.len() && self.projeto.audios[i] != n {
                    self.projeto.audios[i] = n;
                }
            }
            if solto {
                self.terminar_arrasto(agora);
            }
        }
    }

    /// As pistas de áudio dentro da timeline do Avançado. `true` = tocou no "+".
    #[allow(clippy::too_many_arguments)]
    pub(in crate::editor) fn pistas_na_timeline(&mut self, ui: &mut Ui, area: Rect, y0: f32, alt: f32, n_pistas: usize, zoom: f32, x_zero: f32, agora: f64) -> bool {
        let ctx = ui.ctx().clone();
        let p = ui.painter_at(area);
        let x_de = |t: f64| x_zero + t as f32 * zoom;
        let linha = |k: usize| Rect::from_min_size(pos2(area.min.x, y0 + k as f32 * alt), vec2(area.width(), alt)).shrink2(vec2(0.0, 4.0));
        let mut pedir = None;
        for k in 0..n_pistas {
            let r = linha(k);
            p.rect_filled(r, 8, PAINEL.gamma_multiply(0.75));
            // pista vazia: "+" sempre à vista
            if !self.projeto.audios.iter().any(|f| f.pista as usize == k) {
                let b = Rect::from_min_size(r.min + vec2(4.0, 0.0), vec2(44.0, r.height()));
                let visivel = b.intersect(area);
                icones::desenhar(&p, icones::area(b.center(), 20.0), Icone::Mais, TEXTO);
                if visivel.height() > 4.0 && ui.interact(visivel, Id::unique(("pista_mais", k)), Sense::click()).clicked() {
                    pedir = Some(k as u8);
                }
            }
        }
        for i in self.ordem_audios() {
            let f = self.projeto.audios[i].clone();
            let k = (f.pista as usize).min(PISTAS_MAX - 1);
            let rp = linha(k);
            let r = Rect::from_min_max(pos2(x_de(f.inicio), rp.min.y), pos2(x_de(f.fim()), rp.max.y));
            let corpo = r.intersect(area);
            if corpo.width() <= 0.0 || corpo.height() <= 4.0 {
                continue;
            }
            let escolhido = i == self.audio_sel;
            let travada = self.audio.travadas[k];
            let cor = if f.mudo { DESATIVADO } else { DESTAQUE };
            p.rect_filled(r, 8, cor.gamma_multiply(0.25));
            self.desenhar_onda(&p, r, &f, zoom, area, cor);
            p.rect_stroke(r, 8, Stroke::new(if escolhido { 2.5 } else { 1.0 }, if escolhido { TEXTO } else { cor }), StrokeKind::Inside);
            p.text(pos2(r.min.x.max(area.min.x) + 8.0, r.min.y + 8.0), Align2::LEFT_CENTER, &f.nome, FontId::proportional(11.0), TEXTO);
            // o trecho só se move depois de escolhido; antes, arrastar folheia a timeline
            let sentido = if escolhido && !travada { Sense::click_and_drag() } else { Sense::click() };
            let rc = ui.interact(corpo, Id::unique(("trecho_linha", i)), sentido);
            if rc.clicked() {
                self.audio_sel = if escolhido { usize::MAX } else { i };
            }
            if !escolhido || travada {
                continue;
            }
            let dedo = ctx.input(|i| i.pointer.press_origin());
            if rc.drag_started() {
                self.comecar_arrasto(i, Pegada::Mover, dedo);
            }
            for (pegada, x) in [(Pegada::Inicio, r.min.x), (Pegada::Fim, r.max.x)] {
                let alca = Rect::from_center_size(pos2(x, r.center().y), vec2(24.0, r.height())).intersect(area);
                if alca.width() <= 0.0 || alca.height() <= 0.0 {
                    continue;
                }
                p.rect_filled(Rect::from_center_size(pos2(x, r.center().y), vec2(6.0, (r.height() - 10.0).max(8.0))), 3, TEXTO);
                if ui.interact(alca, Id::unique(("alca_trecho_linha", i, pegada == Pegada::Inicio)), Sense::drag()).drag_started() {
                    self.comecar_arrasto(i, pegada, dedo);
                }
            }
        }
        self.seguir_arrasto_audio(&ctx, zoom, agora, &|y| ((y - y0) / alt).floor().clamp(0.0, (n_pistas - 1) as f32) as usize);
        // pista com áudio: o "+" fica parado na beira direita
        for k in 0..n_pistas {
            if !self.projeto.audios.iter().any(|f| f.pista as usize == k) || self.audio.arrasto.is_some() {
                continue;
            }
            let r = linha(k);
            let b = Rect::from_min_max(pos2(r.max.x - 36.0, r.min.y), r.max);
            let visivel = b.intersect(area);
            p.rect_filled(b, 8, PAINEL_CLARO);
            p.rect_stroke(b, 8, Stroke::new(2.0, FUNDO), StrokeKind::Outside);
            icones::desenhar(&p, icones::area(b.center(), 20.0), Icone::Mais, TEXTO);
            if visivel.height() > 4.0 && ui.interact(visivel, Id::unique(("pista_mais", k)), Sense::click()).clicked() {
                pedir = Some(k as u8);
            }
        }
        let Some(k) = pedir else { return false };
        self.aviso_pendente = match self.limite_audio(true) {
            None if self.audio.travadas[k as usize] => Some(t!("Esta camada de áudio está travada.").into()),
            a => a,
        };
        self.audio.pista_pedida = Some(k);
        self.aviso_pendente.is_none()
    }

    /// Cabeça de uma pista na timeline do Avançado: nome e alto-falante (tocar silencia).
    pub(in crate::editor) fn cabeca_pista(&mut self, ui: &mut Ui, p: &egui::Painter, r: Rect, visivel: Rect, k: usize, agora: f64) {
        let da_pista = self.projeto.audios.iter().filter(|f| f.pista as usize == k).count();
        let muda = da_pista > 0 && self.projeto.audios.iter().filter(|f| f.pista as usize == k).all(|f| f.mudo);
        p.rect_filled(r, 9, PAINEL_CLARO);
        p.text(pos2(r.min.x + 8.0, r.center().y), Align2::LEFT_CENTER, tf!("Áudio {}", k + 1), FontId::proportional(12.5), if muda { TEXTO_FRACO } else { TEXTO });
        if da_pista == 0 {
            return;
        }
        alto_falante(p, pos2(r.max.x - 13.0, r.center().y), !muda);
        if ui.interact(visivel, Id::unique(("pista_linha_som", k)), Sense::click()).clicked() {
            let novo = self.projeto.audios.iter().map(|f| if f.pista as usize == k { FaixaAudio { mudo: !muda, ..f.clone() } } else { f.clone() }).collect();
            self.mudar_audios(agora, novo);
        }
    }

    fn comecar_arrasto(&mut self, i: usize, pegada: Pegada, pos: Option<Pos2>) {
        let Some(pos) = pos else { return };
        self.audio.antes = Some(self.projeto.audios.clone());
        self.audio.arrasto = Some(ArrastoAudio { indice: i, pegada, x0: pos.x, original: self.projeto.audios[i].clone() });
    }

    /// Fim do arrasto: o movimento inteiro vira um passo só no desfazer.
    fn terminar_arrasto(&mut self, agora: f64) {
        let mexido = self.audio.arrasto.take().map(|a| a.indice);
        if let Some(antes) = self.audio.antes.take() {
            let mut depois = std::mem::replace(&mut self.projeto.audios, antes);
            if let Some(i) = mexido.filter(|&i| i < depois.len() && depois != self.projeto.audios) {
                let novo = sobrepor(&mut depois, i);
                if self.audio_sel == i {
                    self.audio_sel = novo;
                }
            }
            self.mudar_audios(agora, depois);
        }
    }

    /// Ordem de desenho: o escolhido por último, por cima dos outros.
    fn ordem_audios(&self) -> Vec<usize> {
        let n = self.projeto.audios.len();
        (0..n).filter(|&i| i != self.audio_sel).chain((self.audio_sel < n).then_some(self.audio_sel)).collect()
    }

    /// O áudio escolhido pode ser cortado no começo do frame do triângulo?
    pub(in crate::editor) fn pode_dividir_audio(&self) -> bool {
        let t = self.frame as f64 / self.projeto.fps.max(1) as f64;
        let v = &self.projeto.audios;
        v.get(self.audio_sel).is_some_and(|f| !self.audio.travadas[(f.pista as usize).min(PISTAS_MAX - 1)]) && pode_dividir_audio(v, self.audio_sel, t)
    }

    pub(in crate::editor) fn dividir_audio_escolhido(&mut self) {
        if !self.pode_dividir_audio() {
            let limite = self.limite_audio(false);
            self.aviso_pendente = limite.or(Some(t!("Para dividir, deixe o triângulo no meio do áudio escolhido.").into()));
            return;
        }
        let mut lista = self.projeto.audios.clone();
        dividir_audio(&mut lista, self.audio_sel, self.frame as f64 / self.projeto.fps.max(1) as f64);
        self.audio_sel += 1; // o pedaço que começa no triângulo
        self.mudar_audios(self.agora, lista);
    }

    pub(in crate::editor) fn mudar_audios(&mut self, agora: f64, novo: Vec<FaixaAudio>) {
        if novo != self.projeto.audios {
            self.historico.audios(&mut self.projeto, |p| p.audios = novo);
            self.estrutura_suja = true;
            self.agendar_salvar(agora);
        }
    }

    pub(in crate::editor) fn rodape_audio(&mut self, ui: &mut Ui, r: Rect, fps: f64, agora: f64) {
        let mut filho = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(vec2(8.0, 4.0))));
        let ui = &mut filho;
        ui.painter().line_segment([pos2(r.min.x, r.min.y), pos2(r.max.x, r.min.y)], Stroke::new(1.0, PAINEL_CLARO));
        let sel = self.audio_sel;
        let Some(f) = self.projeto.audios.get(sel).cloned() else {
            ui.add_space(8.0);
            let texto = if self.projeto.audios.is_empty() {
                t!("Toque no + para adicionar um áudio (mp3, m4a, wav, ogg, flac).")
            } else {
                t!("Toque num trecho para escolher. Arraste para mover; puxe as bordas para cortar. Pinça ou lupas mudam o zoom.")
            };
            ui.label(egui::RichText::new(crate::idioma::tr(&texto)).small().color(TEXTO_FRACO));
            return;
        };
        let mut novo = f.clone();
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            // linha 1: nome e volume
            ui.spacing_mut().slider_width = (r.width() * 0.32).clamp(70.0, 180.0);
            let largura_nome = (r.width() - ui.spacing().slider_width - 90.0).max(60.0);
            ui.add_sized([largura_nome, 22.0], egui::Label::new(egui::RichText::new(&f.nome).strong()).truncate());
            let mut vol = (f.volume * 100.0).round() as i32;
            if ui.add(egui::Slider::new(&mut vol, 0..=200).suffix("%")).on_hover_text(t!("Volume")).changed() {
                novo.volume = vol as f32 / 100.0;
            }
        });
        if let Some(e) = self.tocador.falhas.get(&f.arquivo) {
            ui.colored_label(VERMELHO, tf!("Não toca: {e}", e = e));
        }
        ui.horizontal(|ui| {
            // linha 2: ações
            let travada = self.audio.travadas[(f.pista as usize).min(PISTAS_MAX - 1)];
            if ui.add_enabled(!travada, egui::Button::new(t!("Começar aqui"))).on_hover_text(t!("Começar no frame atual")).clicked() {
                novo.inicio = self.frame as f64 / fps;
            }
            let limite = self.limite_audio(false);
            if ui.add_enabled(!travada && limite.is_none(), egui::Button::new(t!("Duplicar"))).clicked() {
                // colada no fim, para a música emendar; se ali já houver outro, no próximo espaço
                let mut c = f.clone();
                c.inicio = lugar_livre(&self.projeto.audios, f.pista, f.fim(), f.duracao, fps as u32);
                let mut lista = self.projeto.audios.clone();
                lista.push(c);
                self.audio_sel = lista.len() - 1;
                self.mudar_audios(agora, lista);
                return;
            }
            if ui.add_enabled(!travada, egui::Button::new(egui::RichText::new(t!("Apagar")).color(VERMELHO))).clicked() {
                let mut lista = self.projeto.audios.clone();
                lista.remove(sel);
                self.audio_sel = usize::MAX;
                self.mudar_audios(agora, lista);
            }
        });
        if novo != f && sel < self.projeto.audios.len() {
            let mut lista = self.projeto.audios.clone();
            let moveu = novo.inicio != f.inicio;
            lista[sel] = novo;
            if moveu {
                self.audio_sel = sobrepor(&mut lista, sel);
            }
            self.mudar_audios(agora, lista);
        }
    }

    fn desenhar_onda(&mut self, p: &egui::Painter, r: Rect, f: &FaixaAudio, zoom: f32, visivel: Rect, cor: Color32) {
        if !self.audio.picos.contains_key(&f.arquivo) {
            let Some(som) = self.tocador.som(&f.arquivo) else {
                p.text(r.center(), Align2::CENTER_CENTER, t!("carregando…"), FontId::proportional(11.0), TEXTO_FRACO);
                p.ctx().request_repaint_after(std::time::Duration::from_millis(200));
                return;
            };
            let n = (som.duracao() * PICOS_POR_SEGUNDO).ceil().max(1.0) as usize;
            let pk = picos(&som, 0.0, som.duracao(), n);
            // Escala pela parte "normal" do som (95% dos picos), não pelo estalo mais alto:
            // gravações de celular costumam ser baixas com alguns picos, e ficariam retas.
            let mut ordenados = pk.clone();
            ordenados.sort_by(f32::total_cmp);
            let maior = ordenados.get(ordenados.len() * 95 / 100).copied().unwrap_or(0.0).max(0.02);
            self.audio.picos.insert(f.arquivo.clone(), (pk, maior));
        }
        let (pk, maior) = &self.audio.picos[&f.arquivo];
        let meio = r.center().y + 4.0;
        let alt = (r.height() - 16.0).max(4.0);
        let x0 = r.min.x.max(visivel.min.x);
        let x1 = r.max.x.min(visivel.max.x);
        let mut x = x0;
        while x < x1 {
            // trecho do arquivo coberto por estes 3 px
            let t_a = f.corte + ((x - r.min.x) / zoom) as f64;
            let t_b = f.corte + ((x + 3.0 - r.min.x) / zoom) as f64;
            let (ia, ib) = ((t_a * PICOS_POR_SEGUNDO) as usize, ((t_b * PICOS_POR_SEGUNDO).ceil() as usize).max((t_a * PICOS_POR_SEGUNDO) as usize + 1));
            let v = (pk.get(ia..ib.min(pk.len())).map(|s| s.iter().copied().fold(0.0f32, f32::max)).unwrap_or(0.0) / maior).min(1.0);
            let h = (v * alt).max(1.0);
            p.line_segment([pos2(x + 1.0, meio - h / 2.0), pos2(x + 1.0, meio + h / 2.0)], Stroke::new(2.0, cor));
            x += 3.0;
        }
    }
}

pub(in crate::editor) fn tempo_texto(t: f64) -> String {
    let cs = (t * 100.0).round() as i64;
    format!("{:02}:{:02}.{:02}", cs / 6000, (cs / 100) % 60, cs % 100)
}

/// Com a câmera, que para em qualquer instante.
pub(in crate::editor) fn tempo_em_milissegundos(t: f64) -> String {
    let ms = (t * 1000.0).round() as i64;
    format!("{:02}:{:02}.{:03}", ms / 60_000, (ms / 1000) % 60, ms % 1000)
}

fn cruz(p: &egui::Painter, c: Pos2, d: f32, cor: Color32) {
    let st = Stroke::new(2.0, cor);
    p.line_segment([c - vec2(d, d), c + vec2(d, d)], st);
    p.line_segment([c + vec2(-d, d), c + vec2(d, -d)], st);
}

fn lupa(p: &egui::Painter, c: Pos2, mais: bool) {
    let st = Stroke::new(1.8, TEXTO);
    let o = c + vec2(-2.0, -2.0);
    p.circle_stroke(o, 7.0, st);
    p.line_segment([o + vec2(5.0, 5.0), o + vec2(10.0, 10.0)], Stroke::new(2.4, TEXTO));
    p.line_segment([o - vec2(3.5, 0.0), o + vec2(3.5, 0.0)], st);
    if mais {
        p.line_segment([o - vec2(0.0, 3.5), o + vec2(0.0, 3.5)], st);
    }
}

/// Alto-falante desenhado (com ondas quando ligado, com um X quando mudo).
fn alto_falante(p: &egui::Painter, c: Pos2, ligado: bool) {
    let cor = if ligado { TEXTO } else { DESATIVADO };
    let corpo = vec![c + vec2(-8.0, -3.0), c + vec2(-4.0, -3.0), c + vec2(1.0, -8.0), c + vec2(1.0, 8.0), c + vec2(-4.0, 3.0), c + vec2(-8.0, 3.0)];
    p.add(Shape::convex_polygon(corpo, cor, Stroke::NONE));
    if ligado {
        let st = Stroke::new(1.6, cor);
        for raio in [5.0f32, 9.0] {
            let pts: Vec<Pos2> = (-3..=3).map(|k| {
                let a = k as f32 * 0.22;
                c + vec2(1.0 + raio * a.cos(), raio * a.sin())
            }).collect();
            p.add(Shape::line(pts, st));
        }
    } else {
        let st = Stroke::new(1.8, VERMELHO);
        p.line_segment([c + vec2(4.0, -4.0), c + vec2(10.0, 4.0)], st);
        p.line_segment([c + vec2(4.0, 4.0), c + vec2(10.0, -4.0)], st);
    }
}
