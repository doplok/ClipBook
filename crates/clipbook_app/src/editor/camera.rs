//! A câmera no Animador Avançado: o retângulo no canvas, os keyframes na timeline e os botões.
//!
//! Com ela escolhida, o dedo mexe nela e não nos desenhos. Mexer num frame sem keyframe cria um.
//! Um arrasto inteiro é um passo só do desfazer.

use clipbook_nucleo::{andado, degrau, FOLGA_CHAVES, passo_do_giro, Camera, FpsDaCamera, Mudanca, Pose, ZOOM_MAX, ZOOM_MIN};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Id, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui};

use super::inbetween::{cheio, curva, grafico_da_velocidade, moldura, PRONTAS};
use super::linhas::FRAME;
use super::simbolos::{menos_mais, segmento, segmento_escrito};
use super::vista::Vista;
use super::Editor;
use crate::icones::{self, Icone};
use crate::tema::*;

/// Verde-água: laranja é o app, azul é symbol e roxo é loop.
pub(super) const CAMERA: Color32 = AMBAR;
const ANTES: Color32 = Color32::from_rgb(0xFF, 0x8F, 0xB3);
const DEPOIS: Color32 = Color32::from_rgb(0x7B, 0xDD, 0x7B);
pub(super) const ALT_CAMERA: f32 = 48.0;
/// Alcance do dedo nos cantos, na bolinha e nos losangos.
const ALCANCE: f32 = 26.0;
/// O ímã pega a menos disto, em pontos da tela, do começo de um frame.
const ALCANCE_DO_IMA: f32 = 7.0;

#[derive(Clone, Copy, PartialEq)]
enum Cartao {
    Velocidade,
    Mais,
}

/// O que o dedo pegou, e a câmera como estava.
#[derive(Clone, Copy)]
enum Pega {
    /// Ponto da cena embaixo do dedo.
    Corpo(Pose, [f64; 2]),
    /// No Visor, a cena anda embaixo do dedo.
    Cena(Pose, Pos2),
    Zoom(Pose, f32),
    /// Giro sem o "ímã" e o último ângulo do dedo.
    Giro(Pose, f64, f64),
    Vista(Pos2),
}

struct ArrastoChave {
    i: usize,
    base: Camera,
    /// Onde o dedo pegou, em frames.
    pega: Option<f64>,
}

enum Balao {
    /// "+" da timeline: Camada ou Câmera.
    Novo,
    /// Copiar, Colar e Apagar do keyframe deste frame.
    Chave(f64),
}

#[derive(Default)]
pub(super) struct EstadoCamera {
    pub escolhida: bool,
    /// A tela mostra o que a câmera vê, e o dedo mexe na cena.
    pub visor: bool,
    pub fora_clara: bool,
    /// Já arrumou a vista desde que o projeto abriu.
    pub arrumou: bool,
    copiada: Option<Pose>,
    /// Como estava antes do arrasto em andamento.
    antes: Option<Camera>,
    pega: Option<Pega>,
    giro_livre: Option<f64>,
    cartao: Option<Cartao>,
    balao: Option<(Balao, Pos2, f64)>,
    arrasto: Option<ArrastoChave>,
    /// A timeline e os keyframes grudam no começo dos frames.
    pub ima: bool,
    /// O cartão mostra o gráfico deste keyframe, mesmo numa velocidade pronta.
    sua: Option<f64>,
    grafico: Option<usize>,
}

impl EstadoCamera {
    pub fn com(fora_clara: bool, ima: bool) -> Self {
        Self { fora_clara, ima, ..Default::default() }
    }
    pub fn fechar(&mut self) {
        (self.escolhida, self.visor, self.pega, self.cartao, self.balao, self.giro_livre) = (false, false, None, None, None, None);
        (self.sua, self.grafico) = (None, None);
    }
    pub fn fechar_balao(&mut self) -> bool {
        self.balao.take().is_some()
    }
    pub fn fechar_cartao(&mut self) -> bool {
        (self.sua, self.grafico) = (None, None);
        self.cartao.take().is_some()
    }
    pub fn na_mao(&self) -> bool {
        self.antes.is_some() || self.arrasto.is_some()
    }
}

/// Gruda de leve nos ângulos retos.
fn gruda(r: f64) -> f64 {
    let reto = (r / 90.0).round() * 90.0;
    if (r - reto).abs() < 3.0 { reto } else { (r * 10.0).round() / 10.0 }
}

/// "frame 7", ou "frame 7,25" quando cai entre dois ("7.25" em inglês).
pub(super) fn no_frame(f: f64) -> String {
    let n = f + 1.0;
    if (n - n.round()).abs() < 0.005 { format!("{n:.0}") } else if crate::idioma::ingles() { format!("{n:.2}") } else { format!("{n:.2}").replace('.', ",") }
}

fn zoom_ok(z: f64) -> f64 {
    z.clamp(ZOOM_MIN, ZOOM_MAX)
}

fn ponto(p: Pos2) -> [f64; 2] {
    [p.x as f64, p.y as f64]
}

fn no_f32(p: [f64; 2]) -> [f32; 2] {
    [p[0] as f32, p[1] as f32]
}

/// `pose` com o centro no lugar em que o ponto `p` da cena aparece em `q` do vídeo.
fn prender(pose: Pose, p: [f64; 2], q: [f64; 2], tam: [f64; 2]) -> Pose {
    let v = pose.desver(q, tam);
    Pose { c: [pose.c[0] + p[0] - v[0], pose.c[1] + p[1] - v[1]], ..pose }
}

impl Editor {
    /// Onde fica o aviso (embaixo do canvas) quando a câmera está escolhida.
    pub fn lugar_do_aviso(&self) -> Option<Pos2> {
        (self.cam.escolhida && self.cam.cartao.is_none() || self.tween_escolhida()).then(|| self.area_canvas.center_bottom() - vec2(0.0, 8.0))
    }

    // ------------------------------------------------------------ mudar a câmera

    /// Muda a pose neste frame, criando o keyframe se preciso. O passo do desfazer entra em
    /// [`Self::firmar_camera`].
    fn mexer_pose(&mut self, nova: Pose) {
        let f = self.instante();
        let Some(c) = &mut self.projeto.camera else { return };
        if self.cam.antes.is_none() {
            self.cam.antes = Some(c.clone());
        }
        c.por(f, Pose { z: zoom_ok(nova.z), ..nova });
    }

    /// O dedo soltou: arredonda a pose e guarda um passo no desfazer.
    pub(super) fn firmar_camera(&mut self) {
        (self.cam.pega, self.cam.giro_livre) = (None, None);
        let Some(antes) = self.cam.antes.take() else { return };
        let (f, tam) = (self.instante(), self.projeto.tamanho());
        let Some(c) = &mut self.projeto.camera else { return };
        if let Some(i) = c.chave_em(f) {
            c.chaves[i].pose = c.chaves[i].pose.arrumada(tam);
        }
        if *c == antes {
            return;
        }
        if c.chaves.len() > antes.chaves.len() {
            self.aviso_pendente = Some(tf!("Keyframe criado no frame {}", no_frame(f)));
        }
        let depois = Some(c.clone());
        self.historico.registrar(Mudanca::Camera { antes: Some(antes), depois });
        self.mudou_estrutura(self.agora);
    }

    /// O arrasto virou outra coisa: a câmera volta para onde estava.
    pub(super) fn largar_camera(&mut self) {
        (self.cam.pega, self.cam.giro_livre) = (None, None);
        if let Some(a) = self.cam.antes.take() {
            self.projeto.camera = Some(a);
        }
    }

    /// Uma mudança de uma vez só, com um passo no desfazer.
    fn mudar_camera(&mut self, f: impl FnOnce(&mut Camera)) {
        self.firmar_camera();
        self.estrutura(self.agora, |p| {
            if let Some(c) = &mut p.camera {
                f(c);
            }
        });
    }

    fn mudar_pose(&mut self, pose: Pose) {
        self.mexer_pose(pose);
        self.firmar_camera();
    }

    pub(super) fn criar_camera(&mut self) {
        if self.projeto.camera.is_none() {
            let (w, h) = (self.projeto.largura, self.projeto.altura);
            self.estrutura(self.agora, |p| p.camera = Some(Camera::nova(w, h)));
            self.aviso_pendente = Some(t!("Câmera criada. Ela começa do tamanho do canvas.").into());
        }
        self.escolher_camera();
        self.ajustar_a_tela();
    }

    pub(super) fn escolher_camera(&mut self) {
        self.cancelar_inbetween();
        self.confirmar_selecao();
        self.soltar_simbolo();
        self.linhas.sair_de_selecionar();
        self.tw.fechar();
        (self.tocando, self.painel_aberto) = (false, false);
        self.audio_sel = usize::MAX;
        let Some(c) = &self.projeto.camera else { return };
        if !c.ligada {
            self.mudar_camera(|c| c.ligada = true);
            self.aviso_pendente = Some(t!("Câmera ligada").into());
        }
        self.cam.arrumou = true;
        if !self.cam.escolhida {
            self.cam.escolhida = true;
            (self.fracao, self.folheando) = (0.0, None);
            self.camera_inteira_na_tela();
        }
    }

    /// Afasta a vista até caberem os quadros de todos os keyframes.
    fn camera_inteira_na_tela(&mut self) {
        let Some(c) = &self.projeto.camera else { return };
        let tam = self.projeto.tamanho();
        let r = c.chaves.iter().fold(clipbook_nucleo::Retangulo::default(), |r, k| r.uniao(&k.pose.caixa(tam)));
        let z = (tam[0] / r.largura().max(1) as f64).min(tam[1] / r.altura().max(1) as f64);
        let pose = Pose { c: [(r.x0 + r.x1) as f64 / 2.0, (r.y0 + r.y1) as f64 / 2.0], z, r: 0.0 };
        self.por_vista(&pose, 0.72);
    }

    fn por_vista(&mut self, pose: &Pose, k: f32) {
        (self.zoom, self.rotacao, self.deslocamento) = self.vista_da_pose(pose, k);
        self.rotacao_livre = self.rotacao;
    }

    /// Zoom, giro e posição do botão de ajustar a tela.
    pub(super) fn vista_ajustada(&self) -> (f32, f32, egui::Vec2) {
        if !self.camera_da_cena() {
            return (1.0, 0.0, egui::Vec2::ZERO);
        }
        self.vista_da_pose(&self.pose_agora(), if self.cam.escolhida { 0.72 } else { 0.94 })
    }

    fn apagar_chave(&mut self, frame: f64) {
        let Some(c) = &self.projeto.camera else { return };
        if c.chaves.len() < 2 {
            self.aviso_pendente = Some(t!("A câmera precisa de pelo menos um keyframe").into());
        } else if let Some(i) = c.chave_em(frame) {
            self.mudar_camera(|c| {
                c.tirar_chave(i);
            });
        }
    }

    /// Com a câmera escolhida, as setas da timeline vão de keyframe em keyframe.
    pub(super) fn vizinho(&self, lado: i32) -> Option<f64> {
        let aqui = self.instante();
        let chaves: Vec<f64> = if self.cam.escolhida {
            self.projeto.camera.as_ref()?.chaves.iter().map(|k| k.frame).collect()
        } else if self.tween_escolhida() {
            self.projeto.camadas[self.camada].tween.as_ref()?.chaves.iter().map(|k| k.frame).collect()
        } else {
            return None;
        };
        let mut v = chaves.into_iter().filter(|&f| f < self.projeto.duracao() as f64 + if self.cam.escolhida { 0.0 } else { 1e-3 });
        if lado < 0 { v.rfind(|&f| f < aqui - 1e-3) } else { v.find(|&f| f > aqui + 1e-3) }
    }

    /// Até onde a agulha vai: na Tweening, até o fim do último frame (o "End").
    pub(super) fn ultimo_instante(&self) -> f64 {
        let total = self.projeto.duracao() as f64;
        if !self.tween_escolhida() {
            total - 0.01
        } else if self.dentro_de_simbolo() {
            total - 1.0
        } else {
            total - clipbook_nucleo::QUASE
        }
    }

    /// Para em qualquer instante. Com uma camada escolhida, no frame dele.
    pub(super) fn ir_para_instante(&mut self, t: f64) {
        let t = t.clamp(0.0, self.ultimo_instante());
        let f = (t + 1e-6).floor().min(self.projeto.duracao() as f64 - 1.0);
        self.ir_para(f as u32);
        if self.agulha_livre() {
            self.fracao = (t - f).max(0.0);
        }
    }

    /// Para o play. No "Testar", volta para onde estava.
    pub(super) fn parar_play(&mut self) {
        if !self.tocando {
            return;
        }
        if let Some((_, volta)) = self.so_trecho.take() {
            self.ir_para_instante(volta);
        }
        (self.tocando, self.recompor) = (false, true);
    }

    /// A câmera escolhida anda no fps do projeto? Então ela só para no começo dos frames.
    pub(super) fn camera_no_projeto(&self) -> bool {
        self.cam.escolhida && self.projeto.camera.as_ref().is_some_and(|c| c.fps == FpsDaCamera::Projeto)
    }

    fn ima(&self) -> bool {
        self.cam.ima || self.camera_no_projeto()
    }

    /// Com o ímã ligado, um instante perto do começo de um frame vira ele.
    pub(super) fn com_ima(&self, t: f64) -> f64 {
        if self.dentro_de_simbolo() || self.camera_no_projeto() {
            return t.round().min(self.projeto.duracao() as f64 - 1.0); // só frames inteiros
        }
        let perto = ((t - t.round()) * FRAME as f64).abs() < ALCANCE_DO_IMA as f64;
        if self.cam.ima && perto { t.round() } else { t }
    }

    /// O "Testar" chegou ao fim? Então para e volta para onde estava.
    pub(super) fn acabou_o_trecho(&mut self, frame: u32) -> bool {
        let Some((fim, volta)) = self.so_trecho else { return false };
        let t = frame as f64 + self.fracao;
        if t < fim && frame >= self.frame {
            return false;
        }
        self.so_trecho = None;
        self.ir_para_instante(volta);
        true
    }

    pub(super) fn testar_trecho(&mut self, de: f64, ate: f64) {
        let volta = self.instante();
        self.ir_para_instante(de);
        self.so_trecho = Some((ate, volta));
        (self.tocando, self.acumulado, self.recompor) = (true, 0.0, true);
    }

    // ------------------------------------------------------------ dedo no canvas

    /// Centro, cantos e bolinha do giro, na tela.
    fn alcas_da_camera(&self, v: &Vista) -> (Pos2, [Pos2; 4], Pos2) {
        let pose = self.pose_agora();
        let q = pose.cantos(self.projeto.tamanho()).map(|c| v.tela(no_f32(c)));
        let o = v.tela(no_f32(pose.c));
        let topo = q[0] + (q[1] - q[0]) / 2.0;
        let d = (topo - o).normalized();
        (o, q, topo + if d.is_finite() { d } else { vec2(0.0, -1.0) } * 34.0)
    }

    /// Um dedo no canvas com a câmera escolhida.
    pub(super) fn usar_camera(&mut self, ctx: &egui::Context, resp: &egui::Response, v: &Vista) {
        let tam = self.projeto.tamanho();
        if resp.drag_started() {
            let m = ctx.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos()).unwrap_or_default();
            let pose = self.pose_agora();
            let (o, cantos, giro) = self.alcas_da_camera(v);
            let dentro = pose.ver(ponto(v.cena(m)), tam);
            self.cam.pega = Some(if self.cam.visor {
                Pega::Cena(pose, m)
            } else if giro.distance(m) < ALCANCE {
                Pega::Giro(pose, pose.r, angulo(o, m))
            } else if cantos.iter().any(|c| c.distance(m) < ALCANCE) {
                Pega::Zoom(pose, o.distance(m).max(8.0))
            } else if (0..2).all(|k| dentro[k] >= 0.0 && dentro[k] <= tam[k]) {
                Pega::Corpo(pose, ponto(v.cena(m)))
            } else {
                Pega::Vista(m)
            });
        }
        if let (Some(pega), Some(m), true) = (self.cam.pega, resp.interact_pointer_pos(), resp.dragged()) {
            match pega {
                Pega::Corpo(z, o) => {
                    let q = ponto(v.cena(m));
                    self.mexer_pose(Pose { c: [z.c[0] + q[0] - o[0], z.c[1] + q[1] - o[1]], ..z });
                }
                Pega::Cena(z, m0) => {
                    let s = self.escala_base() as f64;
                    let q = [tam[0] / 2.0 + (m.x - m0.x) as f64 / s, tam[1] / 2.0 + (m.y - m0.y) as f64 / s];
                    self.mexer_pose(prender(z, z.c, q, tam));
                }
                Pega::Zoom(z, d) => {
                    let o = v.tela(no_f32(z.c));
                    self.mexer_pose(Pose { z: z.z * d as f64 / o.distance(m).max(4.0) as f64, ..z });
                }
                Pega::Giro(z, livre, a0) => {
                    let a = angulo(v.tela(no_f32(z.c)), m);
                    let livre = livre + passo_do_giro(a0, a);
                    self.cam.pega = Some(Pega::Giro(z, livre, a));
                    self.mexer_pose(Pose { r: gruda(livre), ..z });
                }
                Pega::Vista(m0) => {
                    self.deslocamento += m - m0;
                    self.cam.pega = Some(Pega::Vista(m));
                }
            }
        }
    }

    /// No Visor, dois dedos dão zoom e giro: o ponto entre eles fica entre eles.
    pub(super) fn camera_com_dois_dedos(&mut self, centro: Pos2, andou: egui::Vec2, zoom: f32, giro: f32) {
        let tam = self.projeto.tamanho();
        let s = self.escala_base() as f64;
        let meio = self.area_canvas.center();
        let no_video = |p: Pos2| [tam[0] / 2.0 + (p.x - meio.x) as f64 / s, tam[1] / 2.0 + (p.y - meio.y) as f64 / s];
        let pose = self.pose_agora();
        let preso = pose.desver(no_video(centro - andou), tam);
        let livre = self.cam.giro_livre.unwrap_or(pose.r) - giro.to_degrees() as f64;
        self.cam.giro_livre = Some(livre);
        let nova = Pose { z: zoom_ok(pose.z * zoom as f64), r: gruda(livre), ..pose };
        self.cam.pega = None;
        self.mexer_pose(prender(nova, preso, no_video(centro), tam));
    }

    // ------------------------------------------------------------ desenho no canvas

    pub(super) fn desenhar_camera(&mut self, p: &Painter, v: &Vista) {
        let Some(c) = self.projeto.camera_ligada() else { return };
        let tam = self.projeto.tamanho();
        let canvas = Pose::do_canvas(self.projeto.largura, self.projeto.altura);
        let quadro = |q: &Pose| q.cantos(tam).map(|c| v.tela(no_f32(c)));
        if self.dentro_de_simbolo() {
            return Self::sombra_do_quadro(p, quadro(&canvas));
        }
        if self.pela_camera() {
            if !self.tocando && !self.tela_cheia {
                let r = self.moldura_da_tela().shrink(6.0);
                cantos_grossos(p, [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()], 22.0);
            }
            return;
        }
        let (o, q, giro) = self.alcas_da_camera(v);
        // o lado de fora, mais escuro
        let mut m = egui::Mesh::default();
        let cor = Color32::from_black_alpha(if self.cam.fora_clara { 38 } else { 125 });
        let longe = 20_000.0;
        let (a, b) = ((q[1] - q[0]).normalized() * longe, (q[3] - q[0]).normalized() * longe);
        for (k, d) in [-a - b, a - b, a + b, b - a].into_iter().enumerate() {
            m.colored_vertex(q[k], cor);
            m.colored_vertex(q[k] + d, cor);
        }
        for k in 0..4u32 {
            let (i, j) = (k * 2, (k * 2 + 2) % 8);
            m.add_triangle(i, i + 1, j);
            m.add_triangle(j, i + 1, j + 1);
        }
        p.add(Shape::mesh(m));
        if !self.cam.escolhida {
            p.add(Shape::closed_line(q.to_vec(), Stroke::new(1.5, CAMERA.gamma_multiply(0.9))));
            return;
        }
        // os quadros dos keyframes vizinhos e o caminho do centro
        let f = self.instante();
        for (k, cor) in [(c.chaves.iter().rfind(|k| k.frame < f), ANTES), (c.chaves.iter().find(|k| k.frame > f), DEPOIS)] {
            if let Some(k) = k {
                p.add(Shape::closed_line(quadro(&k.pose).to_vec(), Stroke::new(1.6, cor.gamma_multiply(0.85))));
            }
        }
        let (ini, fim) = (c.chaves[0].frame, c.chaves.last().unwrap().frame);
        if fim > ini {
            let salto = ((fim - ini) / 600.0).ceil().max(1.0) as usize;
            let frames = (ini.ceil() as u32..=fim as u32).step_by(salto).map(f64::from);
            let pts: Vec<Pos2> = frames.map(|f| v.tela(no_f32(c.em(f).c))).collect();
            p.add(Shape::line(pts.clone(), Stroke::new(2.0, CAMERA.gamma_multiply(0.7))));
            for q in pts {
                p.circle(q, 2.8, Color32::WHITE, Stroke::new(1.4, CAMERA));
            }
            for k in &c.chaves {
                losango(p, v.tela(no_f32(k.pose.c)), 6.0, CAMERA, Color32::WHITE);
            }
        }
        p.add(Shape::closed_line(q.to_vec(), Stroke::new(4.0, Color32::from_black_alpha(90))));
        p.add(Shape::closed_line(q.to_vec(), Stroke::new(2.2, CAMERA)));
        cantos_grossos(p, q, 20.0);
        p.line_segment([q[0] + (q[1] - q[0]) / 2.0, giro], Stroke::new(2.0, CAMERA));
        p.circle(giro, 13.0, CAMERA, Stroke::new(2.0, Color32::WHITE));
        icones::desenhar(p, icones::area(giro, 15.0), Icone::Giro, Color32::BLACK);
        p.line_segment([o - vec2(7.0, 0.0), o + vec2(7.0, 0.0)], Stroke::new(2.0, CAMERA));
        p.line_segment([o - vec2(0.0, 7.0), o + vec2(0.0, 7.0)], Stroke::new(2.0, CAMERA));
        let l = &mut self.linhas.lugares.botoes;
        for (nome, onde) in [("camera centro", o), ("camera canto", q[2]), ("camera giro", giro)] {
            l.insert(nome, onde);
        }
    }

    // ------------------------------------------------------------ barra de cima

    /// A fileira das ferramentas, com a câmera escolhida.
    pub(super) fn barra_da_camera(&mut self, ui: &mut Ui) {
        // no fps do projeto a agulha não para no meio de um frame (só em cima de um keyframe que já estava lá)
        if !self.tocando && self.fracao != 0.0 && self.camera_no_projeto() && self.projeto.camera.as_ref().unwrap().chave_em(self.instante()).is_none() {
            self.fracao = 0.0;
        }
        let Some(c) = &self.projeto.camera else { return };
        let tem = c.chave_em(self.instante()).is_some();
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            let velocidade = self.cam.cartao == Some(Cartao::Velocidade);
            let mais = self.cam.cartao == Some(Cartao::Mais);
            let botoes: [(&'static str, Option<Icone>, Color32); 5] = [
                ("OK", None, DESTAQUE),
                ("Keyframe", Some(Icone::Losango), if tem { CAMERA } else { PAINEL_CLARO }),
                ("Velocidade", None, if velocidade { CAMERA } else { PAINEL_CLARO }),
                ("Visor", Some(Icone::Olho), if self.cam.visor { CAMERA } else { PAINEL_CLARO }),
                ("Mais", None, if mais { CAMERA } else { PAINEL_CLARO }),
            ];
            // tudo numa linha só, até em telas estreitas
            let larguras = botoes.map(|(nome, icone, _)| ui.painter().layout_no_wrap(crate::idioma::tr(&nome).to_string(), FontId::proportional(14.0), TEXTO).size().x + if icone.is_some() { 20.0 } else { 0.0 });
            let sobra = ((ui.available_width() - 20.0 - larguras.iter().sum::<f32>()) / 5.0).clamp(6.0, 22.0);
            for ((nome, icone, cor), l) in botoes.into_iter().zip(larguras) {
                let (r, resp) = ui.allocate_exact_size(vec2(l + sobra, 42.0), Sense::click());
                let tinta = if cor == PAINEL_CLARO { TEXTO } else { Color32::BLACK };
                ui.painter().rect_filled(r, 12, cor);
                let mut x = r.center().x - l / 2.0;
                if let Some(i) = icone {
                    icones::desenhar(ui.painter(), icones::area(pos2(x + 7.0, r.center().y), 16.0), i, tinta);
                    x += 20.0;
                }
                ui.painter().text(pos2(x, r.center().y), Align2::LEFT_CENTER, crate::idioma::tr(&nome), FontId::proportional(14.0), tinta);
                self.linhas.lugares.botoes.insert(nome, r.center());
                if resp.clicked() {
                    self.botao_da_camera(nome);
                }
            }
        });
    }

    fn botao_da_camera(&mut self, nome: &str) {
        self.firmar_camera();
        self.cam.balao = None;
        let f = self.instante();
        match nome {
            "OK" => self.cam.fechar(),
            "Keyframe" if self.projeto.camera.as_ref().is_some_and(|c| c.chave_em(f).is_some()) => self.apagar_chave(f),
            "Keyframe" => self.mudar_camera(|c| {
                c.criar_chave(f);
            }),
            "Velocidade" => {
                if self.trecho().is_none() {
                    self.aviso_pendente = Some(t!("A velocidade vale entre dois keyframes. Crie mais um.").into());
                } else {
                    self.cam.cartao = (self.cam.cartao != Some(Cartao::Velocidade)).then_some(Cartao::Velocidade);
                }
            }
            "Visor" => {
                self.cam.visor = !self.cam.visor;
                self.recompor = true;
                if !self.cam.visor {
                    self.camera_inteira_na_tela();
                }
                self.aviso_pendente = Some(if self.cam.visor { t!("Arraste a cena. Dois dedos dão zoom e giro.") } else { t!("Arraste o retângulo da câmera") }.into());
            }
            _ => self.cam.cartao = (self.cam.cartao != Some(Cartao::Mais)).then_some(Cartao::Mais),
        }
    }

    /// Keyframe que começa o trecho em que se está (no último, o trecho que chega nele).
    fn trecho(&self) -> Option<usize> {
        let c = self.projeto.camera.as_ref()?;
        let i = c.antes_de(self.instante()).unwrap_or(0);
        (c.chaves.len() > 1).then(|| i.min(c.chaves.len() - 2))
    }

    // ------------------------------------------------------------ cartões e balões

    pub(super) fn janelas_da_camera(&mut self, ctx: &egui::Context) {
        self.balao_da_camera(ctx);
        if self.cam.escolhida && !self.tocando && !self.tela_cheia {
            match self.cam.cartao {
                Some(Cartao::Velocidade) => self.cartao_da_velocidade(ctx),
                Some(Cartao::Mais) => self.cartao_mais(ctx),
                None => {}
            }
        }
    }

    fn cartao_da_velocidade(&mut self, ctx: &egui::Context) {
        let Some(i) = self.trecho() else {
            self.cam.cartao = None;
            return;
        };
        let c = self.projeto.camera.as_ref().unwrap();
        let (k, b) = (c.chaves[i].clone(), c.chaves[i + 1].frame);
        let (junto_sempre, fps) = (c.fps == FpsDaCamera::Projeto, self.projeto.fps);
        let (mut nova, mut junto, mut fechar, mut testar) = (None, None, false, false);
        let mut puxada = None;
        let mut grafico = self.cam.grafico;
        let tela = ctx.content_rect();
        let mut lugares = Vec::new();
        moldura(ctx, "camera_velocidade", pos2(tela.center().x, tela.max.y - 10.0), Align2::CENTER_BOTTOM, |ui| {
            let largura = (tela.width() - 48.0).min(344.0);
            ui.set_width(largura);
            fechar = cabeca(ui, &tf!("Do frame {} ao {}", no_frame(k.frame), no_frame(b)), &mut lugares);
            // ensaio: a bolinha anda como a câmera vai andar
            let (r, _) = ui.allocate_exact_size(vec2(largura, 28.0), Sense::hover());
            let x_de = |f: f64| r.min.x + 14.0 + (r.width() - 28.0) * f as f32;
            let p = ui.painter();
            p.line_segment([pos2(x_de(0.0), r.center().y), pos2(x_de(1.0), r.center().y)], Stroke::new(3.0, DESATIVADO));
            let t = (self.agora % 1.9 / 1.4).min(1.0);
            let n = (b - k.frame).max(1.0);
            let t = match c.fps {
                _ if junto_sempre || k.junto => (t * n).floor() / n,
                FpsDaCamera::Trinta => degrau(t * n, fps, 30) / n,
                _ => t,
            };
            let x = k.velocidade.map_or(if t >= 1.0 { 1.0 } else { 0.0 }, |v| andado(&v, t));
            p.circle_filled(pos2(x_de(x), r.center().y), 9.0, CAMERA);
            ui.ctx().request_repaint();
            // as seis, lado a lado
            let igual = |v: &[f64; 4]| k.velocidade.is_some_and(|a| a.iter().zip(v).all(|(a, b)| (a - b).abs() < 1e-9));
            let pronta = k.velocidade.is_none() || PRONTAS.iter().any(|p| igual(&p.1));
            let sua = k.velocidade.is_some() && (!pronta || self.cam.sua == Some(k.frame));
            let mut frase = t!("Puxe as bolinhas do gráfico para criar a sua.");
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let l = (largura - 20.0) / 6.0;
                let todas = PRONTAS.iter().map(|(n, v, f)| (*n, Some(*v), *f)).chain([(t!("Corte"), None, t!("Fica parada e pula de uma vez no próximo keyframe.")), ("Sua", Some(k.velocidade.unwrap_or(PRONTAS[3].1)), "")]);
                for (nome, v, f) in todas {
                    let ligado = if nome == "Sua" { sua } else { !sua && v.map_or(k.velocidade.is_none(), |v| igual(&v)) };
                    let (r, resp) = ui.allocate_exact_size(vec2(l, 58.0), Sense::click());
                    let tinta = if ligado { Color32::BLACK } else { TEXTO };
                    ui.painter().rect_filled(r, 10, if ligado { CAMERA } else { PAINEL_CLARO });
                    let g = Rect::from_center_size(r.center() - vec2(0.0, 9.0), vec2(24.0, 22.0));
                    ui.painter().add(match v {
                        Some(v) => curva(&v, g, 2.2, tinta),
                        None => Shape::line(vec![g.left_bottom(), g.right_bottom(), g.right_top()], Stroke::new(2.2, tinta)),
                    });
                    ui.painter().text(pos2(r.center().x, r.max.y - 11.0), Align2::CENTER_CENTER, crate::idioma::tr(&nome), FontId::proportional(11.0), tinta);
                    lugares.push((nome, r.center()));
                    if ligado && nome != "Sua" {
                        frase = f;
                    }
                    if resp.clicked() && !ligado {
                        nova = Some((v, nome == "Sua"));
                    }
                }
            });
            if let Some(v) = k.velocidade.filter(|_| sua) {
                let (n, onde) = grafico_da_velocidade(ui, vec2(largura, 150.0), &v, &mut grafico, CAMERA);
                puxada = n;
                lugares.push(("gráfico", onde));
            }
            ui.label(egui::RichText::new(crate::idioma::tr(&frase)).size(13.0).color(TEXTO_FRACO));
            let r = ui.add_sized(vec2(largura, 40.0), egui::Button::new(egui::RichText::new(t!("Testar este trecho")).size(15.0)).corner_radius(12).fill(PAINEL_CLARO));
            lugares.push((t!("Testar"), r.rect.center()));
            testar = r.clicked();
            if k.velocidade.is_some() && junto_sempre {
                ui.label(egui::RichText::new(t!("A câmera está no fps do projeto: todo trecho já anda com os desenhos.")).size(13.0).color(TEXTO_FRACO));
            } else if k.velocidade.is_some() {
                ui.push_id("ritmo", |ui| junto = segmento(ui, largura, &[t!("Lisa"), t!("Igual aos desenhos")], k.junto as usize));
                let frase = if k.junto { t!("Anda só quando o desenho muda. Use quando a câmera segue um personagem.") } else { t!("Mais lisa que os desenhos. Eles continuam no fps do projeto.") };
                ui.label(egui::RichText::new(frase).size(13.0).color(TEXTO_FRACO));
            }
        });
        self.linhas.lugares.botoes.extend(lugares);
        self.cam.grafico = grafico;
        if let Some((v, sua)) = nova {
            self.cam.sua = sua.then_some(k.frame);
            if v != k.velocidade {
                self.mudar_camera(|c| c.chaves[i].velocidade = v);
            }
        }
        if let Some(v) = puxada {
            // o passo do desfazer entra quando o dedo solta
            if self.cam.antes.is_none() {
                self.cam.antes = self.projeto.camera.clone();
            }
            if let Some(c) = &mut self.projeto.camera {
                c.chaves[i].velocidade = Some(v);
            }
        }
        if testar {
            self.testar_trecho(k.frame, b);
        }
        if let Some(j) = junto {
            self.mudar_camera(|c| c.chaves[i].junto = j == 1);
        }
        if fechar {
            self.cam.cartao = None;
        }
    }

    fn cartao_mais(&mut self, ctx: &egui::Context) {
        let (pose, tam) = (self.pose_agora(), self.projeto.tamanho());
        let canvas = Pose::do_canvas(self.projeto.largura, self.projeto.altura);
        let so_no_canvas = self.projeto.camera.as_ref().is_some_and(|c| c.fundo_so_no_canvas);
        let com_imagem = self.projeto.background().is_some_and(|b| self.projeto.camadas[b].celulas.iter().any(|c| c.desenho.is_some()));
        let tela = ctx.content_rect();
        let (agora, fps) = (self.agora, self.projeto.fps);
        let da_camera = self.projeto.camera.as_ref().map_or(FpsDaCamera::Projeto, |c| c.fps);
        // num projeto de 24 fps, por exemplo, "30" seria igual ao projeto: não aparece
        let opcoes: Vec<FpsDaCamera> = [FpsDaCamera::Projeto, FpsDaCamera::Trinta, FpsDaCamera::Sessenta].into_iter().filter(|&f| f == da_camera || f == FpsDaCamera::Projeto || f.numero(fps) != fps as u32).collect();
        let (mut nova, mut fora, mut fundo, mut fim, mut fechar, mut novo_fps) = (None, None, None, None, false, None);
        let mut lugares = Vec::new();
        moldura(ctx, "camera_mais", pos2(tela.center().x, tela.max.y - 10.0), Align2::CENTER_BOTTOM, |ui| {
            let largura = (tela.width() - 48.0).min(344.0);
            ui.set_width(largura);
            fechar = cabeca(ui, t!("Câmera"), &mut lugares);
            ui.spacing_mut().item_spacing.y = 4.0;
            if opcoes.len() > 1 {
                ui.label(egui::RichText::new(t!("Fps da câmera")).size(13.0).color(TEXTO_FRACO));
                let nomes: Vec<(&'static str, String)> = opcoes.iter().map(|f| match f {
                    FpsDaCamera::Projeto => ("câmera no projeto", tf!("Projeto ({fps})", fps = fps)),
                    FpsDaCamera::Trinta => ("câmera a 30", f.numero(fps).to_string()),
                    FpsDaCamera::Sessenta => ("câmera a 60", f.numero(fps).to_string()),
                }).collect();
                let atual = opcoes.iter().position(|f| *f == da_camera).unwrap_or(0);
                ui.push_id("fps", |ui| novo_fps = segmento_escrito(ui, largura, &nomes, atual).map(|k| opcoes[k]));
                // ensaio: a bolinha vai e volta no passo escolhido
                let (r, _) = ui.allocate_exact_size(vec2(largura, 26.0), Sense::hover());
                let n = da_camera.numero(fps) as f64;
                let t = ((agora * n).floor() / n % 2.4) / 1.2;
                let x = r.min.x + 14.0 + (r.width() - 28.0) * (1.0 - (1.0 - t).abs()) as f32;
                ui.painter().line_segment([pos2(r.min.x + 14.0, r.center().y), pos2(r.max.x - 14.0, r.center().y)], Stroke::new(3.0, DESATIVADO));
                ui.painter().circle_filled(pos2(x, r.center().y), 8.0, CAMERA);
                ui.ctx().request_repaint();
                let frase = match da_camera {
                    FpsDaCamera::Projeto => t!("Anda junto com os seus desenhos, no fps do projeto."),
                    FpsDaCamera::Trinta => t!("Mais lisa que os desenhos. Eles continuam no fps do projeto."),
                    FpsDaCamera::Sessenta => t!("A mais lisa. Se a câmera segue um personagem, ele pode tremer."),
                };
                ui.label(egui::RichText::new(frase).size(13.0).color(TEXTO_FRACO));
            }
            let numero = |v: f64| format!("{:.0}", v).replace("-0", "0").replace('-', "−");
            if let Some(d) = menos_mais(ui, largura, t!("Para os lados"), &format!("{:.0}", pose.c[0] - tam[0] / 2.0), true, true) {
                nova = Some(Pose { c: [pose.c[0] + d as f64 * 20.0, pose.c[1]], ..pose });
            }
            if let Some(d) = menos_mais(ui, largura, t!("Para cima e para baixo"), &format!("{:.0}", pose.c[1] - tam[1] / 2.0), true, true) {
                nova = Some(Pose { c: [pose.c[0], pose.c[1] + d as f64 * 20.0], ..pose });
            }
            if let Some(d) = menos_mais(ui, largura, t!("Zoom"), &format!("{:.0}%", pose.z * 100.0), pose.z > ZOOM_MIN, pose.z < ZOOM_MAX) {
                nova = Some(Pose { z: zoom_ok((pose.z * 100.0 + d as f64 * 5.0).round() / 100.0), ..pose });
            }
            if let Some(d) = menos_mais(ui, largura, t!("Giro"), &format!("{}°", numero(pose.r)), true, true) {
                nova = Some(Pose { r: pose.r.round() + d as f64, ..pose });
            }
            let metade = vec2((largura - 8.0) / 2.0, 40.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if ui.add(egui::Button::new(t!("Voltar ao normal")).min_size(metade)).clicked() {
                    nova = Some(canvas);
                }
                if ui.add_enabled(self.cam.copiada.is_some(), egui::Button::new(t!("Colar keyframe")).min_size(metade)).clicked() {
                    nova = self.cam.copiada;
                }
            });
            ui.label(egui::RichText::new(t!("Fora da câmera")).size(13.0).color(TEXTO_FRACO));
            ui.push_id("fora", |ui| fora = segmento(ui, largura, &[t!("Escuro"), t!("Claro")], self.cam.fora_clara as usize));
            if com_imagem {
                ui.label(egui::RichText::new(t!("Imagem de fundo")).size(13.0).color(TEXTO_FRACO));
                ui.push_id("fundo", |ui| fundo = segmento(ui, largura, &[t!("Repetida"), t!("Só no canvas")], so_no_canvas as usize));
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let b = ui.add(egui::Button::new(t!("Desligar")).min_size(metade));
                lugares.push((t!("Desligar"), b.rect.center()));
                if b.clicked() {
                    fim = Some(false);
                }
                let b = ui.add(egui::Button::new(egui::RichText::new(t!("Apagar câmera")).color(VERMELHO)).min_size(metade));
                lugares.push((t!("Apagar câmera"), b.rect.center()));
                if b.clicked() {
                    fim = Some(true);
                }
            });
        });
        self.linhas.lugares.botoes.extend(lugares);
        if let Some(p) = nova {
            self.mudar_pose(p);
        }
        if let Some(f) = novo_fps {
            self.mudar_camera(|c| c.fps = f);
        }
        if let Some(k) = fora {
            self.cam.fora_clara = k == 1;
        }
        if let Some(k) = fundo {
            self.mudar_camera(|c| c.fundo_so_no_canvas = k == 1);
        }
        if let Some(apagar) = fim {
            self.cam.fechar();
            self.estrutura(self.agora, |p| match &mut p.camera {
                c if apagar => *c = None,
                Some(c) => c.ligada = false,
                None => {}
            });
            self.ajustar_a_tela();
            self.aviso_pendente = Some(if apagar { t!("Câmera apagada. O desfazer traz de volta.") } else { t!("Câmera desligada. O que está fora ficou guardado.") }.into());
        } else if fechar {
            self.cam.cartao = None;
        }
    }

    /// O "+" da timeline pergunta o que entra.
    pub(super) fn perguntar_camada_ou_camera(&mut self, onde: Pos2) {
        self.cam.balao = Some((Balao::Novo, onde, self.agora));
    }

    fn balao_da_camera(&mut self, ctx: &egui::Context) {
        let Some((b, onde, desde)) = &self.cam.balao else { return };
        let (onde, desde) = (*onde, *desde);
        let mut tocou = None;
        let nomes: &[&'static str] = match b {
            Balao::Novo if self.projeto.camera.is_some() || self.dentro_de_simbolo() => &["Normal", "Tweening"],
            Balao::Novo => &["Normal", "Câmera", "Tweening"],
            Balao::Chave(_) => &["Copiar", "Colar", "Apagar"],
        };
        let frame = if let Balao::Chave(f) = b { *f } else { 0.0 };
        let tem_copia = self.cam.copiada.is_some();
        let mut lugares = Vec::new();
        let r = moldura(ctx, "camera_balao", onde, if matches!(b, Balao::Novo) { Align2::LEFT_BOTTOM } else { Align2::CENTER_BOTTOM }, |ui| {
            ui.horizontal(|ui| {
                for nome in nomes {
                    let b = ui.add_enabled(*nome != "Colar" || tem_copia, egui::Button::new(crate::idioma::tr(&*nome)));
                    lugares.push((*nome, b.rect.center()));
                    if b.clicked() {
                        tocou = Some(*nome);
                    }
                }
            });
        });
        self.linhas.lugares.botoes.extend(lugares);
        let fora = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !r.contains(p)));
        if tocou.is_some() || (fora && self.agora - desde > 0.2) || self.tocando {
            self.cam.balao = None;
        }
        match tocou {
            Some("Normal") => self.nova_camada_nas_linhas(),
            Some("Tweening") => self.pedir_tweening(),
            Some("Câmera") => self.criar_camera(),
            Some("Copiar") => {
                self.cam.copiada = Some(self.pose_agora());
                self.aviso_pendente = Some(t!("Copiado. Em outro frame: Mais, Colar keyframe.").into());
            }
            Some("Colar") => {
                if let Some(p) = self.cam.copiada {
                    self.mudar_pose(p);
                }
            }
            Some("Apagar") => self.apagar_chave(frame),
            _ => {}
        }
    }

    // ------------------------------------------------------------ roteiro de teste

    pub fn ver_camera_teste(&self) -> String {
        let Some(c) = &self.projeto.camera else { return format!("frame {} · sem câmera · pedaço {:?}", self.frame + 1, self.pedaco) };
        let v: Vec<String> = c.chaves.iter().map(|k| format!("{}:({:.0},{:.0}) {:.0}% {:.0}°{}", no_frame(k.frame), k.pose.c[0], k.pose.c[1], k.pose.z * 100.0, k.pose.r, if k.velocidade.is_none() { " corte" } else { "" })).collect();
        let (c, r) = (if c.ligada { "ligada" } else { "desligada" }, self.pedaco.ret);
        format!("frame {}+{:.2} · {c}{}{} · {} · textura {}x{} n={}", self.frame + 1, self.fracao, if self.cam.escolhida { " escolhida" } else { "" }, if self.cam.visor { " visor" } else { "" }, v.join(" | "), r.largura(), r.altura(), self.pedaco.n)
    }

    /// Um passeio com giro e zoom, para ver o play.
    pub fn camera_de_teste(&mut self) {
        self.mudar_camera(|c| {
            c.por(4u32, Pose { c: [760.0, 300.0], z: 0.7, r: 20.0 });
        });
    }

    pub fn tocar_teste(&mut self, tocar: bool) {
        (self.tocando, self.recompor) = (tocar, true);
    }

    /// Se a câmera anda lisa, e a quantos fps o vídeo sairia.
    pub fn conferir_camera_teste(&self) -> String {
        format!("câmera lisa: {} · vídeo a {} fps", self.projeto.camera_ligada().is_some_and(|c| c.tem_lisa(self.projeto.duracao())), clipbook_video::fps_do_video(&self.projeto, false))
    }

    // ------------------------------------------------------------ timeline

    /// Altura da linha da câmera (0 se não há).
    pub(super) fn altura_da_camera(&self) -> f32 {
        if self.projeto.camera.is_some() && !self.dentro_de_simbolo() { ALT_CAMERA } else { 0.0 }
    }

    /// Keyframe embaixo do dedo.
    pub(super) fn chave_no_ponto(&self, x: f32, x_de: &impl Fn(f32) -> f32) -> Option<usize> {
        let v = &self.projeto.camera.as_ref()?.chaves;
        let d = |i: &usize| (x_de(v[*i].frame as f32) - x).abs();
        (0..v.len()).filter(|i| d(i) < ALCANCE).min_by(|a, b| d(a).total_cmp(&d(b)))
    }

    /// Toque na linha da câmera.
    pub(super) fn tocar_na_linha_da_camera(&mut self, p: Pos2, x_de: &impl Fn(f32) -> f32) {
        let total = self.projeto.duracao() as f64;
        match self.chave_no_ponto(p.x, x_de) {
            Some(i) => {
                let f = self.projeto.camera.as_ref().unwrap().chaves[i].frame;
                let aqui = self.cam.escolhida && (self.instante() - f).abs() < 1e-3;
                self.escolher_camera();
                if f < total {
                    self.ir_para_instante(f);
                }
                if aqui || f >= total {
                    self.cam.balao = Some((Balao::Chave(f), pos2(x_de(f as f32), p.y - 22.0), self.agora));
                }
            }
            None => {
                self.escolher_camera();
                // com o ímã, o toque vale o frame inteiro
                let t = ((p.x - x_de(0.0)) / FRAME) as f64;
                self.ir_para_instante(if self.ima() { t.floor().min(total - 1.0) } else { t });
            }
        }
    }

    pub(super) fn pegar_chave(&mut self, i: usize) {
        self.escolher_camera();
        self.cam.balao = None;
        self.cam.arrasto = self.projeto.camera.clone().map(|base| ArrastoChave { i, base, pega: None });
    }

    /// Leva o keyframe embaixo do dedo. `frame` = o instante em que o dedo está.
    pub(super) fn seguir_chave(&mut self, frame: Option<f64>, embaixo: bool) {
        let Some(mut a) = self.cam.arrasto.take() else { return };
        if let Some(dedo) = frame {
            // o dedo pode ter pego do lado: o keyframe anda o tanto que o dedo anda
            let f = a.base.chaves[a.i].frame + dedo - *a.pega.get_or_insert(dedo);
            let mut c = a.base.clone();
            let t = self.com_ima(f.max(0.0)).min(self.projeto.duracao() as f64 - 1.0);
            let vizinhos = [a.i.checked_sub(1), Some(a.i + 1)].map(|k| k.and_then(|k| c.chaves.get(k)).map(|k| k.frame));
            let ficou = c.mover_chave(a.i, t, FOLGA_CHAVES);
            // com o ímã, quem encosta no vizinho para no frame do lado dele, se houver lugar
            if self.ima() && ficou != t {
                let (lo, hi) = (vizinhos[0].map_or(0.0, |f| f.floor() + 1.0), vizinhos[1].map_or(f64::MAX, |f| f.ceil() - 1.0));
                if lo <= hi {
                    c.mover_chave(a.i, t.clamp(lo, hi), FOLGA_CHAVES);
                }
            }
            self.projeto.camera = Some(c);
        }
        if embaixo {
            self.cam.arrasto = Some(a);
            return;
        }
        let depois = self.projeto.camera.clone();
        if depois.as_ref() != Some(&a.base) {
            let f = depois.as_ref().unwrap().chaves[a.i].frame;
            self.historico.registrar(Mudanca::Camera { antes: Some(a.base), depois });
            self.mudou_estrutura(self.agora);
            self.ir_para_instante(f);
            self.aviso_pendente = Some(tf!("Keyframe foi para o frame {}", no_frame(f)));
        }
    }

    pub(super) fn com_chave_na_mao(&self) -> bool {
        self.cam.arrasto.is_some()
    }

    /// A barra da câmera, com os keyframes em losango.
    pub(super) fn desenhar_linha_da_camera(&mut self, p: &Painter, linha: Rect, x_de: &impl Fn(f32) -> f32) {
        let Some(c) = &self.projeto.camera else { return };
        let total = self.projeto.duracao();
        let forca = if c.ligada { 1.0 } else { 0.4 };
        if self.cam.escolhida {
            p.rect_filled(linha.shrink2(vec2(0.0, 1.0)), 0, PAINEL.gamma_multiply(0.8));
        }
        let y = linha.center().y;
        let barra = Rect::from_min_max(pos2(x_de(0.0) + 2.0, linha.min.y + 7.0), pos2(x_de(total as f32) - 2.0, linha.max.y - 7.0));
        p.rect_filled(barra, 10, CAMERA.gamma_multiply(0.22 * forca));
        if self.cam.escolhida {
            p.rect_stroke(barra, 10, Stroke::new(1.6, CAMERA.gamma_multiply(forca)), StrokeKind::Inside);
        }
        let x = |f: f64| x_de(f as f32);
        for k in c.chaves.windows(2) {
            let (a, b) = (pos2(x(k[0].frame), y), pos2(x(k[1].frame), y));
            let st = Stroke::new(3.0, CAMERA.gamma_multiply(0.75 * forca));
            match k[0].velocidade {
                // corte: um degrau no fim
                None => {
                    p.extend(Shape::dashed_line(&[a, b], Stroke::new(2.0, st.color), 4.0, 5.0));
                }
                Some(_) if k[0].junto || c.fps == FpsDaCamera::Projeto => {
                    p.line_segment([a, b], st);
                    for f in k[0].frame as u32 + 1..k[1].frame.ceil() as u32 {
                        p.circle_filled(pos2(x(f as f64), y), 3.0, st.color);
                    }
                }
                Some(_) => {
                    p.line_segment([a, b], st);
                }
            }
        }
        let agora = self.instante();
        for k in &c.chaves {
            let aqui = (k.frame - agora).abs() < 1e-3 && self.cam.escolhida;
            let o = pos2(x(k.frame), y);
            losango(p, o, if aqui { 12.0 } else { 10.0 }, if aqui { Color32::WHITE } else { CAMERA.gamma_multiply(forca) }, if aqui { CAMERA } else { FUNDO });
        }
        self.linhas.lugares.camera_y = y;
    }

    /// Cabeça da linha: tocar escolhe; tocar de novo abre as opções.
    pub(super) fn cabeca_da_camera(&mut self, ui: &mut Ui, p: &Painter, r: Rect, visivel: Rect) {
        let Some((ligada, fps)) = self.projeto.camera.as_ref().map(|c| (c.ligada, c.fps.numero(self.projeto.fps))) else { return };
        let escolhida = self.cam.escolhida;
        p.rect_filled(r, 9, if escolhida { CAMERA.gamma_multiply(0.28) } else { PAINEL_CLARO });
        if escolhida {
            p.rect_stroke(r, 9, Stroke::new(2.0, CAMERA), StrokeKind::Inside);
        }
        let cor = if ligada { CAMERA } else { DESATIVADO };
        icones::desenhar(p, icones::area(r.center() - vec2(0.0, 7.0), 21.0), Icone::Camera, cor);
        p.text(r.center() + vec2(0.0, 12.0), Align2::CENTER_CENTER, if ligada { tf!("Câmera · {}", fps) } else { t!("desligada").to_string() }, FontId::proportional(11.0), if ligada { TEXTO } else { TEXTO_FRACO });
        self.linhas.lugares.botoes.insert("cabeça da câmera", visivel.center());
        if ui.interact(visivel, Id::unique("cabeca_da_camera"), Sense::click()).clicked() {
            if escolhida {
                self.cam.cartao = Some(Cartao::Mais);
            } else {
                self.escolher_camera();
            }
        }
    }
}

/// Título e OK. `true` = tocou no OK.
fn cabeca(ui: &mut Ui, titulo: &str, lugares: &mut Vec<(&'static str, Pos2)>) -> bool {
    let mut ok = false;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(crate::idioma::tr(&titulo)).strong().size(16.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let b = ui.add(cheio(t!("OK")));
            lugares.push(("ok do cartão", b.rect.center()));
            ok = b.clicked();
        });
    });
    ok
}

/// Ângulo do dedo em volta do centro, em graus.
pub(super) fn angulo(o: Pos2, m: Pos2) -> f64 {
    ((m.y - o.y) as f64).atan2((m.x - o.x) as f64).to_degrees()
}

fn losango(p: &Painter, o: Pos2, r: f32, cor: Color32, borda: Color32) {
    p.add(Shape::convex_polygon(vec![o - vec2(0.0, r), o + vec2(r, 0.0), o + vec2(0.0, r), o - vec2(r, 0.0)], cor, Stroke::new(1.8, borda)));
}

/// Cantos como os de um visor.
fn cantos_grossos(p: &Painter, q: [Pos2; 4], lado: f32) {
    for k in 0..4 {
        let braco = |o: Pos2| {
            let d = o - q[k];
            q[k] + d.normalized() * lado.min(d.length() * 0.4)
        };
        let v = vec![braco(q[(k + 3) % 4]), q[k], braco(q[(k + 1) % 4])];
        p.add(Shape::line(v.clone(), Stroke::new(9.0, Color32::from_black_alpha(110))));
        p.add(Shape::line(v, Stroke::new(6.0, CAMERA)));
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::editor::{Ferramenta, Layout};
    use clipbook_nucleo::{Celula, Desenho, Instancia, Projeto, Retangulo};

    /// Tela de 400×600, projeto de 200×100 com 12 frames.
    fn editor(nome: &str) -> Editor {
        let dir = std::env::temp_dir().join(format!("clipbook_cam_{nome}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let pasta = dir.join("projetos").join("t");
        std::fs::create_dir_all(&pasta).unwrap();
        let mut p = Projeto::novo("t", 200, 100, 12); p.garantir_background();
        p.camadas[1].celulas = vec![Celula::vazia(12)];
        let mut ed = Editor::new(p, pasta);
        ed.layout = Layout::Avancado;
        ed.area_canvas = Rect::from_min_size(pos2(0.0, 100.0), vec2(400.0, 600.0));
        ed
    }

    fn pose(x: f64, y: f64, z: f64, r: f64) -> Pose {
        Pose { c: [x, y], z, r }
    }

    #[test]
    fn mexer_em_outro_frame_cria_o_keyframe_e_um_desfazer_volta_tudo() {
        let mut ed = editor("chave");
        ed.criar_camera();
        assert!(ed.cam.escolhida && ed.camera_da_cena());
        ed.ir_para(6);
        for k in 1..5 {
            ed.mexer_pose(pose(100.0 + k as f64 * 10.3, 50.0, 1.0, 0.0));
        }
        assert!(ed.cam.na_mao());
        ed.firmar_camera();
        assert_eq!(ed.aviso_pendente.take().as_deref(), Some("Keyframe criado no frame 7"));
        let c = ed.projeto.camera.clone().unwrap();
        assert_eq!((c.chaves.len(), c.chaves[1].pose.c), (2, [141.0, 50.0]), "parou num pixel inteiro");
        ed.desfazer(0.0);
        assert_eq!(ed.projeto.camera.as_ref().unwrap().chaves.len(), 1, "o arrasto inteiro é um passo");
        ed.desfazer(0.0);
        assert!(ed.projeto.camera.is_none());
        ed.refazer(0.0);
        ed.refazer(0.0);
        assert_eq!(ed.projeto.camera, Some(c));
        // um segundo dedo no meio do arrasto: a câmera volta
        ed.mexer_pose(pose(0.0, 0.0, 3.0, 45.0));
        ed.largar_camera();
        assert_eq!(ed.pose_agora(), pose(141.0, 50.0, 1.0, 0.0));
        // o último keyframe não sai
        ed.apagar_chave(6.0);
        ed.apagar_chave(0.0);
        assert_eq!(ed.projeto.camera.as_ref().unwrap().chaves.len(), 1);
    }

    #[test]
    fn no_fps_do_projeto_ela_espera_o_desenho() {
        let mut ed = editor("fps");
        ed.criar_camera();
        ed.ir_para(8);
        ed.mudar_pose(pose(180.0, 50.0, 1.0, 0.0));
        let x = |ed: &mut Editor, frame: u32, fracao: f64| {
            (ed.frame, ed.fracao) = (frame, fracao);
            ed.pose_agora().c[0]
        };
        // já nasce no fps do projeto: no play, nada anda no meio de um frame
        ed.tocando = true;
        assert_eq!([x(&mut ed, 3, 0.0), x(&mut ed, 3, 0.9), x(&mut ed, 4, 0.0)], [130.0, 130.0, 140.0]);
        ed.tocando = false;
        // a agulha para sempre no começo de um frame, mesmo com o ímã desligado
        ed.cam.ima = false;
        assert_eq!((ed.com_ima(3.4), ed.com_ima(3.6), ed.com_ima(99.0)), (3.0, 4.0, 11.0));
        ed.mudar_camera(|c| c.fps = FpsDaCamera::Sessenta);
        assert_eq!(ed.com_ima(3.4), 3.4);
        ed.tocando = true;
        assert!((x(&mut ed, 3, 0.5) - 135.0).abs() < 1e-6);
        ed.tocando = false;
        // um keyframe que ficou no meio de um frame continua dando para ver e mexer
        x(&mut ed, 3, 0.5);
        ed.mudar_pose(pose(20.0, 50.0, 1.0, 0.0));
        ed.mudar_camera(|c| c.fps = FpsDaCamera::Projeto);
        assert_eq!(x(&mut ed, 3, 0.5), 20.0);
        for certo in [FpsDaCamera::Sessenta, FpsDaCamera::Sessenta, FpsDaCamera::Projeto] {
            ed.desfazer(0.0);
            assert_eq!(ed.projeto.camera.as_ref().unwrap().fps, certo);
        }
    }

    #[test]
    fn dois_dedos_no_visor_seguram_o_ponto() {
        let mut ed = editor("visor");
        ed.criar_camera();
        ed.cam.visor = true;
        ed.mudar_pose(pose(160.0, 20.0, 1.5, 30.0));
        let (m, andou) = (pos2(150.0, 420.0), vec2(13.0, -7.0));
        let antes = ed.vista().cena(m - andou);
        ed.camera_com_dois_dedos(m, andou, 1.2, 0.3);
        let depois = ed.vista().cena(m);
        assert!(antes.distance(depois) < 0.01, "{antes:?} {depois:?}");
        assert!((ed.pose_agora().z - 1.8).abs() < 1e-6 && (ed.pose_agora().r - (30.0 - 0.3f64.to_degrees())).abs() < 0.06);
    }

    #[test]
    fn a_vista_mostra_o_mesmo_que_a_conta_da_camera() {
        let mut ed = editor("vista");
        ed.criar_camera();
        ed.mudar_pose(pose(260.0, -40.0, 0.7, 400.0));
        let tam = ed.projeto.tamanho();
        for visor in [true, false] {
            // pela câmera, ou com o botão de ajustar, o quadro fica reto e no meio
            ed.cam.visor = visor;
            if !visor {
                ed.ajustar_a_tela();
            }
            let q = ed.pose_agora().cantos(tam).map(|c| ed.vista().tela(no_f32(c)));
            let r = Rect::from_min_max(q[0], q[2]);
            assert!((r.center() - ed.area_canvas.center()).length() < 0.05 && (q[0].y - q[1].y).abs() < 0.05, "{q:?}");
            let k = if visor { 1.0 } else { 0.72 };
            assert!((r.width() - ed.moldura_da_tela().width() * k).abs() < 0.05);
        }
        ed.cam.fechar();
        assert!(!ed.pela_camera());
        ed.tocando = true;
        assert!(ed.pela_camera(), "o play mostra só o que a câmera vê");
    }

    #[test]
    fn mover_o_losango_e_um_passo() {
        let mut ed = editor("losango");
        ed.criar_camera();
        ed.ir_para(4);
        ed.mudar_pose(pose(150.0, 50.0, 1.0, 0.0));
        ed.pegar_chave(1);
        // o dedo pega um pouco do lado: o keyframe anda o tanto que o dedo anda
        for f in [4.2, 5.2, 8.2, 30.2, 9.3] {
            ed.seguir_chave(Some(f), true);
        }
        ed.seguir_chave(None, false);
        assert_eq!((ed.projeto.camera.as_ref().unwrap().chaves[1].frame, ed.frame), (9.0, 9));
        assert_eq!((ed.vizinho(-1), ed.vizinho(1)), (Some(0.0), None));
        ed.desfazer(0.0);
        assert_eq!(ed.projeto.camera.as_ref().unwrap().chaves[1].frame, 4.0);
    }

    fn mancha(p: &Projeto, r: Retangulo) -> Desenho {
        let mut d = p.desenho_vazio();
        d.editar(&r, |_, _, px| px.chunks_exact_mut(4).for_each(|q| q.copy_from_slice(&[200, 40, 40, 255])));
        d
    }

    #[test]
    fn balde_laco_e_symbol_fora_do_canvas() {
        let mut ed = editor("fora");
        ed.criar_camera();
        ed.mudar_pose(pose(-300.0, 50.0, 1.0, 0.0));
        ed.cam.fechar();
        // o balde para na borda da câmera e do canvas
        ed.usar_balde(pos2(-350.0, 20.0), 0.0);
        let id = ed.projeto.camadas[1].celulas[0].desenho.unwrap();
        assert_eq!(ed.projeto.desenhos[&id].caixa(), Some(Retangulo::novo(-400, 0, 200, 100)));
        ed.desfazer(0.0);
        ed.aviso_pendente = None;
        ed.usar_balde(pos2(-350.0, 900.0), 0.0);
        assert!(ed.aviso_pendente.is_some(), "sem nada em volta, avisa");
        // Laço: move de fora para mais longe
        let d = mancha(&ed.projeto, Retangulo::novo(-330, 40, -310, 60));
        let id = ed.projeto.adicionar_desenho(d);
        ed.projeto.camadas[1].celulas = vec![Celula::com(id, 12)];
        ed.ferramenta = Ferramenta::Laco;
        assert_eq!(ed.selecionar_tudo(), None);
        ed.mexer_selecao(|f| f.centro[0] -= 500.0);
        ed.confirmar_selecao();
        assert_eq!(ed.projeto.desenhos[&id].caixa(), Some(Retangulo::novo(-830, 40, -810, 60)));
        ed.desfazer(0.0);
        assert_eq!(ed.projeto.desenhos[&id].caixa(), Some(Retangulo::novo(-330, 40, -310, 60)));
        // vira symbol sem sair do lugar, e por dentro a câmera da cena não vale
        assert_eq!(ed.selecionar_tudo(), None);
        ed.virar_simbolo("Bola");
        let i: Instancia = ed.projeto.camadas[1].celulas[0].simbolos[0].clone();
        assert_eq!(i.p, [-320.0, 50.0]);
        let camera = ed.projeto.camera.clone();
        ed.abrir_escolhido();
        assert!(ed.dentro_de_simbolo() && !ed.camera_da_cena() && ed.projeto.camera_ligada().is_some());
        assert_eq!(ed.com_tudo_montado(|e| e.projeto.camera.clone()), camera, "o que é salvo tem a câmera da cena");
        ed.sair_do_simbolo();
        assert_eq!(ed.projeto.camera, camera);
    }

    #[test]
    fn desligada_o_de_fora_fica_guardado() {
        let mut ed = editor("desliga");
        ed.criar_camera();
        let d = mancha(&ed.projeto, Retangulo::novo(-330, 40, 20, 60));
        let id = ed.projeto.adicionar_desenho(d.clone());
        ed.projeto.camadas[1].celulas = vec![Celula::com(id, 12)];
        ed.mudar_camera(|c| c.ligada = false);
        ed.cam.fechar();
        // sem câmera as ferramentas ficam no canvas e não estragam o resto
        ed.usar_balde(pos2(100.0, 10.0), 0.0);
        let agora = &ed.projeto.desenhos[&id];
        assert_eq!(agora.caixa(), Some(Retangulo::novo(-330, 0, 200, 100)));
        assert_eq!(agora.pixel(-300, 50), [200, 40, 40, 255]);
        ed.salvar();
        let (p, avisos) = clipbook_arquivo::carregar_pasta(&ed.dir).unwrap();
        assert!(avisos.is_empty() && p.desenhos[&id] == ed.projeto.desenhos[&id] && p.camera == ed.projeto.camera);
    }
}
