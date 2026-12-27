//! Tira de frames da timeline, para folhear como um flipbook.
//!
//! O triângulo fica parado no meio e os frames deslizam por baixo dele: o frame
//! que passa pelo triângulo aparece no canvas (e toca um pedacinho do áudio).
//! Ao soltar com um peteleco a tira continua e vai freando; quando para, gruda
//! no frame mais próximo. Tocar num frame leva-o até o triângulo. Segurar abre o
//! menu do frame no Iniciante; no Avançado, tira o frame do lugar (ver [`super::pegar`]).

use clipbook_nucleo::{Instantaneo, Mudanca};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Id, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui};

use super::deslize::Deslize;
use super::pegar::{toque_sem_limite, PARADO, SEGURAR_E_PEGAR};
use super::Editor;
use crate::configuracoes::Layout;
use crate::icones::{self, Icone};
use crate::tema::*;

/// Tempo segurando um frame até abrir o menu.
pub(super) const SEGURAR_MENU: f64 = 0.5;
const ESPACO: f32 = 6.0;
const ALTURA_ONDA: f32 = 16.0;
/// Tracinhos da forma de onda por frame.
const PARTES_ONDA: usize = 6;

/// Ações do menu do frame.
pub(super) const ACOES_FRAME: [(&str, &str); 7] = [
    ("Exposição +1", "mais"),
    ("Exposição −1", "menos"),
    ("Duplicar (cópia)", "duplicar"),
    ("Repetir o mesmo desenho", "vincular"),
    ("Inserir vazio antes", "antes"),
    ("Inserir vazio depois", "depois"),
    ("Apagar", "apagar"),
];

impl Tira {
    /// A tira está deslizando (dedo ou peteleco): o canvas fica sem onion, mais leve.
    pub fn em_movimento(&self) -> bool {
        self.desliza.em_movimento()
    }
}

#[derive(Default)]
pub(super) struct Tira {
    pub(super) desliza: Deslize,
    iniciada: bool,
    /// O toque atual já abriu o menu (não vale como toque simples ao soltar).
    segurou: bool,
    /// O toque já virou deslizar ou puxar: segurar não vale mais.
    decidido: bool,
    /// Menu aberto: célula e onde desenhar.
    pub menu: Option<(usize, Pos2)>,
    menu_aberto_em: f64,
    /// Forma de onda: (faixas, fps, frames) que gerou os picos, e os picos.
    picos: Option<((Vec<clipbook_nucleo::FaixaAudio>, u32, u32), Vec<f32>, f32)>,
}

/// Alça de exposição sendo arrastada (Iniciante).
pub(super) struct ArrastoExposicao {
    celula: usize,
    orig: u16,
    nova: u16,
    acc: f32,
    base: Instantaneo,
    /// Camada que não deixou encurtar.
    barrada: Option<String>,
}

pub(super) fn texto_sem_encurtar(camada: &str) -> String {
    tf!("Não dá para encurtar: a camada {camada} tem um desenho que só aparece nesse frame.", camada = camada)
}

/// Um pedaço da tira: uma célula (ou um frame além do fim da camada).
#[derive(Clone, Copy)]
struct Bloco {
    x0: f32,
    largura: f32,
    inicio: u32,
    exp: u32,
    /// Índice da célula na camada; `None` = frame que a camada ainda não tem.
    celula: Option<usize>,
}

fn largura_celula(exp: u16) -> f32 {
    MINI_LARGURA + (exp.min(MINI_MAX_FRAMES) as f32 - 1.0) * MINI_POR_FRAME
}

fn pos_do_frame(blocos: &[Bloco], f: u32) -> f32 {
    for b in blocos {
        if f < b.inicio + b.exp {
            let k = f.saturating_sub(b.inicio) as f32;
            return b.x0 + b.largura * (k + 0.5) / b.exp as f32;
        }
    }
    blocos.last().map(|b| b.x0 + b.largura / 2.0).unwrap_or(0.0)
}

fn frame_na_pos(blocos: &[Bloco], x: f32) -> u32 {
    let Some(primeiro) = blocos.first() else { return 0 };
    if x < primeiro.x0 {
        return 0;
    }
    for b in blocos {
        if x < b.x0 + b.largura + ESPACO {
            let k = (((x - b.x0) / b.largura).clamp(0.0, 0.999) * b.exp as f32) as u32;
            return b.inicio + k.min(b.exp - 1);
        }
    }
    let b = blocos.last().unwrap();
    b.inicio + b.exp - 1
}

/// Onde o frame `f` começa. Depois do fim, como se houvesse mais frames.
fn borda_do_frame(blocos: &[Bloco], f: u32) -> f32 {
    if let Some(b) = blocos.iter().find(|b| f < b.inicio + b.exp) {
        return b.x0 + b.largura * (f - b.inicio) as f32 / b.exp as f32;
    }
    blocos.last().map_or(0.0, |b| b.x0 + b.largura + ESPACO + (f - b.inicio - b.exp) as f32 * (MINI_LARGURA + ESPACO))
}

/// O instante embaixo da posição `x`: no meio de cada frame, o número dele; entre dois, no meio.
fn instante_na_pos(blocos: &[Bloco], x: f32) -> f64 {
    let f = frame_na_pos(blocos, x);
    let c = pos_do_frame(blocos, f);
    let ultimo = blocos.last().map_or(0, |b| b.inicio + b.exp - 1);
    let vizinho = if x >= c { (f + 1).min(ultimo) } else { f.saturating_sub(1) };
    let d = pos_do_frame(blocos, vizinho) - c;
    let k = if d == 0.0 { 0.0 } else { ((x - c) / d).clamp(0.0, 1.0) as f64 };
    f as f64 + (vizinho as f64 - f as f64) * k
}

fn lugar_na_tela(blocos: &[Bloco], f: u32, n: u32, dx: f32, y: f32) -> Rect {
    let (a, b) = (borda_do_frame(blocos, f), borda_do_frame(blocos, f + n) - ESPACO);
    Rect::from_min_max(pos2(a + dx, y), pos2(b.max(a + 20.0) + dx, y + MINI_ALTURA))
}

impl Editor {
    /// Posição da tira para o instante atual ficar embaixo do triângulo.
    fn lugar_na_tira(&self, blocos: &[Bloco]) -> f32 {
        if !self.agulha_livre() {
            return pos_do_frame(blocos, self.frame);
        }
        let (a, b) = (borda_do_frame(blocos, self.frame), borda_do_frame(blocos, self.frame + 1));
        a + (b - a) * self.fracao as f32
    }

    /// A tira andou: mostra o que está embaixo do triângulo.
    fn folhear_na_tira(&mut self, blocos: &[Bloco]) -> u32 {
        let x = self.tira.desliza.desloc;
        let f = frame_na_pos(blocos, x);
        if self.agulha_livre() {
            let (a, b) = (borda_do_frame(blocos, f), borda_do_frame(blocos, f + 1));
            let t = self.com_ima(f as f64 + ((x - a) / (b - a).max(1.0)).clamp(0.0, 0.999) as f64).min(self.ultimo_instante());
            self.folhear_para(t as u32, true);
            self.fracao = t.fract();
        } else {
            self.folhear_para(f, true);
            self.folheando = Some(instante_na_pos(blocos, x));
        }
        f
    }

    fn blocos_da_tira(&self) -> Vec<Bloco> {
        let camada = &self.projeto.camadas[self.camada];
        let mut v = Vec::with_capacity(camada.celulas.len());
        let (mut x, mut inicio) = (0.0, 0u32);
        for (i, c) in camada.celulas.iter().enumerate() {
            let largura = largura_celula(c.exposicao);
            v.push(Bloco { x0: x, largura, inicio, exp: c.exposicao as u32, celula: Some(i) });
            x += largura + ESPACO;
            inicio += c.exposicao as u32;
        }
        // frames de outras camadas que passam do fim desta
        while inicio < self.projeto.duracao() {
            v.push(Bloco { x0: x, largura: MINI_LARGURA, inicio, exp: 1, celula: None });
            x += MINI_LARGURA + ESPACO;
            inicio += 1;
        }
        v
    }

    /// Mostra o frame `f` vindo da tira (sem mexer na posição da tira) e toca o som dele.
    pub(super) fn folhear_para(&mut self, f: u32, com_som: bool) {
        if f == self.frame {
            return;
        }
        let (v1, v2) = (self.tira.desliza.vel, *self.linhas.vel());
        self.ir_para(f);
        (self.tira.desliza.vel, *self.linhas.vel()) = (v1, v2);
        if com_som && !self.projeto.audios.is_empty() {
            let fps = self.projeto.fps.max(1) as f64;
            self.tocador.tocar_trecho(f as f64 / fps, (1.0 / fps).max(0.07));
        }
    }

    /// Desenha a tira e cuida dos gestos. Devolve (ação do menu, pediu frame novo).
    pub(super) fn tira_frames(&mut self, ui: &mut Ui, agora: f64) -> (Option<(usize, &'static str)>, bool) {
        let ctx = ui.ctx().clone();
        let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.1);
        let anda = self.seguir_arrasto_laco(&ctx, ui.available_rect_before_wrap(), agora);
        let bloco = self.bloco_na_mao.is_some();
        let levando = self.seguir_bloco(&ctx, ui.available_rect_before_wrap());
        self.tira.desliza.desloc += anda + levando.map_or(0.0, |v| v.x);
        let blocos = self.blocos_da_tira();
        let fim_conteudo = blocos.last().map(|b| b.x0 + b.largura).unwrap_or(0.0);
        let mut novo_frame = false;
        let mut menu_acao = None;

        let altura_tira = MINI_ALTURA + 8.0;
        let (area, resp) = ui.allocate_exact_size(vec2(ui.available_width(), altura_tira + 10.0 + ALTURA_ONDA), Sense::click_and_drag());
        let tira = Rect::from_min_size(area.min, vec2(area.width(), altura_tira));
        let meio = tira.center().x;
        let na_tela = |x: f32, desloc: f32| meio + x - desloc;

        let alvo_atual = self.lugar_na_tira(&blocos);
        if !self.tira.iniciada {
            self.tira.desliza.desloc = alvo_atual;
            self.tira.iniciada = true;
        }

        // --- Gestos
        let avancado = self.layout == Layout::Avancado;
        // numa camada Tweening, todos os frames têm a mesma largura: a faixa dela, com as bolinhas
        let tween = self.projeto.camadas[self.camada].tweening();
        let livre = !tween && self.mover.is_none();
        let (origem, dedo) = ctx.input(|i| (i.pointer.press_origin(), i.pointer.latest_pos()));
        let d = origem.zip(dedo).map_or(vec2(0.0, 0.0), |(o, p)| p - o);
        let apertada = resp.is_pointer_button_down_on() || resp.dragged();
        if !apertada && !resp.drag_stopped() {
            self.tira.decidido = false;
        }
        if (resp.dragged() || resp.drag_stopped()) && !self.tira.decidido && !self.tira.segurou && !bloco && d.length() >= PARADO && self.arrasto_laco.is_none() {
            self.tira.decidido = true;
            if avancado && d.y < 0.0 && d.y.abs() > d.x.abs() {
                // puxar a tira para cima abre a timeline por camadas
                self.comecar_a_puxar(origem.map_or(area.min.y, |p| p.y));
            } else {
                self.tira.desliza.comecar(agora, origem.map(|p| p.x).unwrap_or(meio));
            }
        }
        // (o dedo pode encostar, andar e soltar em poucos quadros: o movimento conta
        // mesmo no quadro em que soltou)
        if self.tira.desliza.arrastando && (resp.dragged() || resp.drag_stopped()) {
            let x = ctx.input(|i| i.pointer.latest_pos()).map(|p| p.x);
            self.tira.desliza.mover(agora, x, -MINI_LARGURA * 0.5, fim_conteudo + MINI_LARGURA * 0.5);
            self.folhear_na_tira(&blocos);
        }
        if resp.drag_stopped() && self.tira.desliza.arrastando {
            self.tira.desliza.soltar(dt);
            self.recompor = true; // o onion volta
        }
        // Segurar num frame, parado: menu no Iniciante, sai do lugar no Avançado
        let espera = if avancado { SEGURAR_E_PEGAR } else { SEGURAR_MENU };
        if apertada && !self.tira.decidido && !self.tira.segurou && self.arrasto_laco.is_none() {
            let inicio = ctx.input(|i| i.pointer.press_start_time()).unwrap_or(agora);
            if agora - inicio >= espera {
                if let Some(p) = origem.filter(|_| avancado) {
                    let x = p.x - meio + self.tira.desliza.desloc;
                    if tira.contains(p) && x >= 0.0 && x < fim_conteudo && self.mover.is_none() && !self.agulha_livre() && !self.inbetween_em_uso() {
                        self.tira.desliza.parar();
                        let (desloc, blocos) = (self.tira.desliza.desloc, &blocos);
                        self.pegar_bloco(self.camada, frame_na_pos(blocos, x), |ini, n| lugar_na_tela(blocos, ini, n, meio - desloc, tira.min.y + 4.0), dedo.unwrap_or(p));
                    }
                } else if let Some(p) = origem.filter(|_| livre) {
                    let f = frame_na_pos(&blocos, p.x - meio + self.tira.desliza.desloc);
                    if let Some(b) = blocos.iter().find(|b| f >= b.inicio && f < b.inicio + b.exp) {
                        if let Some(c) = b.celula {
                            self.tira.menu = Some((c, pos2(na_tela(b.x0, self.tira.desliza.desloc), tira.min.y)));
                            self.tira.menu_aberto_em = agora;
                        }
                    }
                }
                self.tira.segurou = true;
            } else {
                toque_sem_limite(&ctx, avancado);
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(espera - (agora - inicio) + 0.01));
            }
        }
        if let Some(b) = &mut self.bloco_na_mao {
            // cai no frame com a borda mais perto da borda do bloco
            let (x, d) = (b.canto().x - meio + self.tira.desliza.desloc, b.dedo());
            let perto = (0..=self.projeto.duracao() + 3).min_by(|&f, &g| (borda_do_frame(&blocos, f) - x).abs().total_cmp(&(borda_do_frame(&blocos, g) - x).abs())).unwrap_or(0);
            b.alvo = (d.y > tira.min.y - 24.0 && d.y < area.max.y + 12.0).then_some((self.camada, perto));
            if levando.is_none() && bloco {
                let desloc = self.tira.desliza.desloc;
                self.soltar_bloco(|_, f, n| Some(lugar_na_tela(&blocos, f, n, meio - desloc, tira.min.y + 4.0)));
            }
        }
        if resp.clicked() && !self.tira.segurou {
            if let Some(p) = resp.interact_pointer_pos() {
                let x = p.x - meio + self.tira.desliza.desloc;
                if x > fim_conteudo + ESPACO && x < fim_conteudo + ESPACO + MINI_LARGURA && livre {
                    novo_frame = true;
                } else if self.tween_escolhida() {
                    let desloc = self.tira.desliza.desloc;
                    self.tocar_na_faixa(self.camada, p, &|f| na_tela(f * (MINI_LARGURA + ESPACO), desloc), false);
                    self.tira.desliza.vel = 0.0;
                    self.tira.desliza.alvo = Some(self.lugar_na_tira(&blocos));
                } else if x >= -ESPACO && x <= fim_conteudo + ESPACO {
                    // toque num frame: ele vai até o triângulo
                    let f = frame_na_pos(&blocos, x);
                    self.ir_para(f);
                    self.tira.desliza.vel = 0.0;
                    self.tira.desliza.alvo = Some(pos_do_frame(&blocos, f));
                }
            }
        }
        if !resp.is_pointer_button_down_on() && !resp.clicked() {
            self.tira.segurou = false;
        }

        // --- Movimento sozinho: peteleco com freio, ímã, seguir o play
        if !self.tira.desliza.arrastando && self.arrasto_laco.is_none() && self.bloco_na_mao.is_none() {
            if self.tira.desliza.vel != 0.0 {
                let parou = self.tira.desliza.frear(dt, 0.0, fim_conteudo);
                self.folhear_na_tira(&blocos);
                if parou {
                    self.recompor = true; // o onion volta
                    self.tira.desliza.alvo = Some(self.lugar_na_tira(&blocos));
                }
            } else if self.tira.desliza.alvo.is_none() && (self.tira.desliza.desloc - alvo_atual).abs() > 0.5 {
                if self.tocando {
                    self.tira.desliza.desloc = alvo_atual; // no play a tira acompanha direto
                } else {
                    self.tira.desliza.alvo = Some(alvo_atual);
                }
            }
            self.tira.desliza.seguir_alvo(dt);
            if self.tira.desliza.vel == 0.0 {
                // o retângulo da câmera termina de chegar junto com a tira
                let t = instante_na_pos(&blocos, self.tira.desliza.desloc);
                let chegando = self.tira.desliza.alvo.is_some() && !self.agulha_livre() && (t - self.frame as f64).abs() < 0.5;
                self.folheando = chegando.then_some(t);
            }
            if self.tira.desliza.vel != 0.0 || self.tira.desliza.alvo.is_some() {
                ctx.request_repaint();
            }
        }

        // --- Desenho
        let desloc = self.tira.desliza.desloc;
        let p = ui.painter_at(area);
        let atual = self.celula_atual();
        let camada = self.camada;
        if tween {
            let (passo, f) = (MINI_LARGURA + ESPACO, self.frame as f32);
            let linha = Rect::from_min_max(pos2(area.min.x, tira.min.y + 1.0), pos2(area.max.x, tira.min.y + 7.0 + MINI_ALTURA));
            let x_de = |f: f32| na_tela(f * passo, desloc);
            let aqui = Rect::from_min_max(pos2(x_de(f), linha.min.y + 1.0), pos2(x_de(f + 1.0), linha.max.y - 1.0));
            p.rect_filled(aqui, 6, DESTAQUE.gamma_multiply(0.35));
            self.desenhar_faixa(&p, linha, camada, &x_de, false);
            for k in 1..self.projeto.duracao() {
                let x = x_de(k as f32);
                if (area.min.x..area.max.x).contains(&x) {
                    p.line_segment([pos2(x, linha.max.y - 10.0), pos2(x, linha.max.y - 4.0)], Stroke::new(1.0, Color32::from_black_alpha(110)));
                }
            }
            let num = Rect::from_min_size(aqui.left_top() + vec2(12.0, 3.0), vec2(20.0, 16.0));
            p.rect_filled(num, 4, DESTAQUE);
            p.text(num.center(), Align2::CENTER_CENTER, self.frame + 1, FontId::proportional(11.0), Color32::WHITE);
        }
        for b in blocos.iter().filter(|_| !tween) {
            let x = na_tela(b.x0, desloc);
            if x > area.max.x || x + b.largura < area.min.x {
                continue;
            }
            let caixa = Rect::from_min_size(pos2(x, tira.min.y + 4.0), vec2(b.largura, MINI_ALTURA));
            let Some(i) = b.celula else {
                // frame que esta camada ainda não tem (outra camada é mais longa)
                p.rect_stroke(caixa, 8, Stroke::new(1.0, Color32::from_gray(70)), StrokeKind::Inside);
                continue;
            };
            let cel = self.projeto.camadas[camada].celulas[i].clone();
            let selecionada = Some(i) == atual;
            // loop: fundo roxo contínuo atrás dos frames dele
            if let Some(no) = cel.laco {
                let vizinha = |j: Option<usize>| j.and_then(|j| self.projeto.camadas[camada].celulas.get(j)).is_some_and(|c| c.laco.is_some_and(|l| l.id == no.id));
                let (e, d) = (vizinha(i.checked_sub(1)), vizinha(Some(i + 1)));
                let r = Rect::from_min_max(caixa.min - vec2(if e { ESPACO / 2.0 } else { 3.0 }, 3.0), caixa.max + vec2(if d { ESPACO / 2.0 } else { 3.0 }, 3.0));
                let (ce, cd) = (if e { 0 } else { 9 }, if d { 0 } else { 9 });
                p.rect_filled(r, egui::CornerRadius { nw: ce, sw: ce, ne: cd, se: cd }, ROXO.gamma_multiply(0.7));
            }
            p.rect_filled(caixa, 8, PAPEL);
            let iw = MINI_ALTURA * self.projeto.largura as f32 / self.projeto.altura as f32;
            let img = Rect::from_center_size(pos2(caixa.min.x + MINI_LARGURA / 2.0, caixa.center().y), vec2(iw.min(MINI_LARGURA), MINI_ALTURA));
            let inicio = self.projeto.camadas[camada].inicio_da_celula(i);
            self.pintar_frame(&ctx, &p, camada, inicio, img, Color32::WHITE);
            if !cel.simbolos.is_empty() {
                Self::selo_de_simbolo(&p, caixa.left_bottom() + vec2(18.0, -18.0));
            }
            if let Some(id) = cel.desenho {
                let vinculado = || self.projeto.usos_do_desenho(id).iter().filter(|&&(c, j)| !self.projeto.camadas[c].celulas[j].copia).count() > 1;
                if !cel.copia && cel.laco.is_none() && vinculado() {
                    // elo de corrente: desenho vinculado
                    let c = caixa.left_bottom() + vec2(12.0, -9.0);
                    let elo = Stroke::new(1.6, Color32::DARK_GRAY);
                    p.rect_stroke(Rect::from_center_size(c - vec2(3.0, 0.0), vec2(9.0, 6.0)), 3.0, elo, StrokeKind::Middle);
                    p.rect_stroke(Rect::from_center_size(c + vec2(3.0, 0.0), vec2(9.0, 6.0)), 3.0, elo, StrokeKind::Middle);
                }
            }
            if cel.exposicao > 1 {
                let faixa = Rect::from_min_max(pos2(caixa.min.x + MINI_LARGURA, caixa.center().y - 2.0), pos2(caixa.max.x - 10.0, caixa.center().y + 2.0));
                if faixa.width() > 0.0 {
                    p.rect_filled(faixa, 2, Color32::from_gray(190));
                }
                p.text(caixa.right_top() + vec2(-12.0, 4.0), Align2::RIGHT_TOP, format!("x{}", cel.exposicao), FontId::proportional(12.0), Color32::from_gray(60));
            }
            let borda = if selecionada { Stroke::new(2.5, DESTAQUE) } else { Stroke::new(1.0, Color32::from_gray(90)) };
            p.rect_stroke(caixa, 8, borda, StrokeKind::Inside);
            if selecionada {
                let canto = if avancado { caixa.left_top() + vec2(2.0, -4.0) } else { caixa.right_top() + vec2(-22.0, -4.0) };
                let num = Rect::from_min_size(canto, vec2(20.0, 16.0));
                p.rect_filled(num, 4, DESTAQUE);
                p.text(num.center(), Align2::CENTER_CENTER, format!("{}", self.frame + 1), FontId::proportional(11.0), Color32::WHITE);
                if !avancado && livre {
                    // alça de exposição na borda direita
                    self.alca_exposicao(ui, caixa, i, cel.exposicao, agora);
                }
            }
        }
        // Avançado: puxar a borda do frame (ou do fim do loop) faz o loop
        if avancado && livre && !self.tocando && !self.projeto.camadas[camada].travada {
            let direita = match &self.arrasto_laco {
                Some(_) => atual.map(|i| self.projeto.camadas[camada].bloco(i).end - 1),
                None => atual.filter(|&i| self.projeto.camadas[camada].bloco(i).end == i + 1),
            };
            if let Some(b) = direita.and_then(|i| blocos.iter().find(|b| b.celula == Some(i))) {
                let borda = pos2(na_tela(b.x0 + b.largura, desloc) - 1.0, tira.min.y + 4.0 + MINI_ALTURA / 2.0);
                self.alca_laco(ui, borda, MINI_ALTURA, b.celula.unwrap_or(0), false, MINI_LARGURA + ESPACO);
            }
        }
        // Botão "+" no fim
        let mais = Rect::from_min_size(pos2(na_tela(fim_conteudo + ESPACO, desloc), tira.min.y + 4.0), vec2(MINI_LARGURA, MINI_ALTURA));
        let pontos = if livre { vec![mais.left_top(), mais.right_top(), mais.right_bottom(), mais.left_bottom(), mais.left_top()] } else { Vec::new() };
        for w in pontos.windows(2) {
            p.extend(Shape::dashed_line(&[w[0], w[1]], Stroke::new(1.2, TEXTO_FRACO), 6.0, 4.0));
        }
        if livre {
            icones::desenhar(&p, icones::area(mais.center(), 26.0), Icone::Mais, TEXTO);
        }

        if let Some((b, (_, f))) = self.bloco_na_mao.as_ref().and_then(|b| Some((b, b.alvo?))) {
            let de = lugar_na_tela(&blocos, b.inicio(), b.frames(), meio - desloc, tira.min.y + 4.0);
            // saiu do lugar: ali vai ficar vazio
            p.rect_filled(de, 8, FUNDO.gamma_multiply(0.78));
            self.marcar_alvo(&p, lugar_na_tela(&blocos, f, b.frames(), meio - desloc, tira.min.y + 4.0));
        }
        self.desenhar_bloco_na_mao(&ctx);

        // Triângulo (fixo no meio) e a forma de onda compacta embaixo
        let topo_tri = tira.max.y + 1.0;
        p.add(Shape::convex_polygon(
            vec![pos2(meio - 6.0, topo_tri), pos2(meio + 6.0, topo_tri), pos2(meio, topo_tri + 8.0)],
            DESTAQUE,
            Stroke::NONE,
        ));
        let onda = Rect::from_min_max(pos2(area.min.x, topo_tri + 10.0), pos2(area.max.x, area.max.y));
        self.onda_da_tira(&p, onda, &blocos, desloc, meio);

        // Menu do frame (segurar 0,5 s)
        if let Some((i, onde)) = self.tira.menu {
            let mut fechar = false;
            let r = egui::Area::new(Id::unique("menu_frame"))
                .fixed_pos(onde)
                .pivot(Align2::LEFT_BOTTOM)
                .constrain(true)
                .order(egui::Order::Foreground)
                .fade_in(false)
                .show(&ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.set_min_width(200.0);
                        for (rotulo, chave) in ACOES_FRAME {
                            if ui.button(crate::idioma::tr(rotulo)).clicked() {
                                menu_acao = Some((i, chave));
                                fechar = true;
                            }
                        }
                    });
                })
                .response;
            let fora = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !r.rect.contains(p)));
            if fechar || (fora && agora - self.tira.menu_aberto_em > 0.2) || i >= self.projeto.camadas[camada].celulas.len() {
                self.tira.menu = None;
            }
        }
        (menu_acao, novo_frame)
    }

    /// Alça na borda direita do frame selecionado: arrastar muda a exposição.
    fn alca_exposicao(&mut self, ui: &mut Ui, caixa: Rect, i: usize, exp: u16, agora: f64) {
        let camada = self.camada;
        let alca = Rect::from_min_max(pos2(caixa.max.x - 14.0, caixa.min.y), caixa.max);
        let ra = ui.interact(alca, Id::unique(("alca", camada, i)), Sense::drag());
        ui.painter().rect_filled(Rect::from_center_size(alca.center(), vec2(6.0, 26.0)), 3, DESTAQUE);
        if ra.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        if ra.drag_started() {
            self.confirmar_selecao();
            let base = self.projeto.instantaneo();
            self.arrasto = Some(ArrastoExposicao { celula: i, orig: exp, nova: exp, acc: 0.0, base, barrada: None });
        }
        let Some(mut a) = self.arrasto.take().filter(|a| a.celula == i) else { return };
        if ra.dragged() {
            a.acc += ra.drag_delta().x;
            let nova = (a.orig as f32 + (a.acc / MINI_POR_FRAME).round()).clamp(1.0, 999.0) as u16;
            if nova != a.nova {
                // ao vivo, em todas as camadas; o histórico registra ao soltar
                self.projeto.restaurar(&a.base);
                a.nova = nova;
                a.barrada = self.projeto.exposicao_em_todas(camada, i, nova).err();
                self.recompor = true;
            }
        }
        if !ra.drag_stopped() {
            self.arrasto = Some(a);
            return;
        }
        if let Some(nome) = a.barrada {
            self.aviso_pendente = Some(texto_sem_encurtar(&nome));
        }
        if self.projeto.camadas != a.base.camadas {
            self.historico.registrar(Mudanca::Estrutura { antes: a.base.camadas, depois: self.projeto.camadas.clone() });
            self.mudou_estrutura(agora);
        }
    }

    /// Forma de onda de todo o áudio, um tracinho por frame, alinhada com a tira.
    fn onda_da_tira(&mut self, p: &egui::Painter, r: Rect, blocos: &[Bloco], desloc: f32, meio: f32) {
        if self.projeto.audios.is_empty() {
            return;
        }
        let chave = (self.projeto.audios.clone(), self.projeto.fps as u32, self.projeto.duracao());
        if self.tira.picos.as_ref().is_none_or(|(k, _, _)| *k != chave) {
            match self.tocador.picos_por_frame(&chave.0, chave.1, chave.2, PARTES_ONDA) {
                Some(picos) => {
                    // escala pela parte "normal" do som, não pelo estalo mais alto
                    let mut ord = picos.clone();
                    ord.sort_by(f32::total_cmp);
                    let escala = ord.get(ord.len() * 95 / 100).copied().unwrap_or(0.0).max(0.02);
                    self.tira.picos = Some((chave, picos, escala));
                }
                None => {
                    p.ctx().request_repaint_after(std::time::Duration::from_millis(200));
                    return;
                }
            }
        }
        let Some((_, picos, escala)) = &self.tira.picos else { return };
        let cy = r.center().y;
        p.extend(Shape::dashed_line(&[pos2(r.min.x, cy), pos2(r.max.x, cy)], Stroke::new(1.0, Color32::from_gray(80)), 4.0, 4.0));
        let meia = r.height() / 2.0;
        for b in blocos {
            let passo = b.largura / (b.exp as usize * PARTES_ONDA) as f32;
            for k in 0..b.exp as usize * PARTES_ONDA {
                let i = b.inicio as usize * PARTES_ONDA + k;
                let Some(&v) = picos.get(i) else { continue };
                let x = meio + b.x0 + passo * k as f32 - desloc;
                if x > r.max.x || x + passo < r.min.x || v < 0.003 {
                    continue;
                }
                let h = ((v / escala).min(1.0) * meia).max(1.0);
                let barra = Rect::from_min_max(pos2(x + passo * 0.2, cy - h), pos2(x + passo * 0.8, cy + h));
                p.rect_filled(barra, 1, DESTAQUE.gamma_multiply(0.85));
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn blocos() -> Vec<Bloco> {
        // células de exposição 1, 3 e 1
        let mut v = Vec::new();
        let (mut x, mut ini) = (0.0, 0);
        for e in [1u16, 3, 1] {
            let l = largura_celula(e);
            v.push(Bloco { x0: x, largura: l, inicio: ini, exp: e as u32, celula: Some(v.len()) });
            x += l + ESPACO;
            ini += e as u32;
        }
        v
    }

    #[test]
    fn posicao_e_frame_batem() {
        let b = blocos();
        for f in 0..5 {
            assert_eq!(frame_na_pos(&b, pos_do_frame(&b, f)), f, "frame {f}");
        }
        assert_eq!(frame_na_pos(&b, -50.0), 0);
        assert_eq!(frame_na_pos(&b, 10_000.0), 4);
    }
}
