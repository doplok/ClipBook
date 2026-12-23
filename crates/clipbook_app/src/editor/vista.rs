//! Como a cena aparece na tela, e o pedaço dela que está montado.
//!
//! Sem câmera, a imagem montada é o canvas inteiro. Com ela, é o pedaço da cena que está na tela,
//! reduzido quando a vista está afastada. No play, a imagem é montada só quando o desenho muda; a
//! câmera lisa apenas move a imagem pronta, quantas vezes a tela conseguir.

use clipbook_nucleo::{aplicar, inv, FpsDaCamera, Pose, Retangulo, MAX_REDUCAO};
use clipbook_render::reducao;
use eframe::egui::{self, pos2, vec2, Color32, Painter, Pos2, Rect, Shape, Stroke, TextureOptions, Vec2};

use super::{girar, Editor, OPCOES_CANVAS};

/// Maior imagem montada de uma vez, em pixels.
const LIMITE: usize = 9_000_000;

/// Da cena para a tela: escala, giro em volta do centro do canvas e posição.
#[derive(Clone, Copy)]
pub(super) struct Vista {
    pub centro: Pos2,
    pub escala: f32,
    pub rot: f32,
    meio: Vec2,
    /// Da camada para a cena, e a volta, quando ela não acompanha a câmera por inteiro.
    m: Option<([f64; 6], [f64; 6])>,
}

fn leva(m: &[f64; 6], p: [f32; 2]) -> [f32; 2] {
    aplicar(m, [p[0] as f64, p[1] as f64]).map(|v| v as f32)
}

impl Vista {
    pub fn tela(&self, c: [f32; 2]) -> Pos2 {
        let c = self.m.as_ref().map_or(c, |(m, _)| leva(m, c));
        self.centro + girar((vec2(c[0], c[1]) - self.meio) * self.escala, self.rot)
    }
    pub fn cena(&self, p: Pos2) -> Pos2 {
        let q = (self.meio + girar(p - self.centro, -self.rot) / self.escala).to_pos2();
        self.m.as_ref().map_or(q, |(_, i)| leva(i, [q.x, q.y]).into())
    }
    /// Pixels da tela por pixel da camada.
    pub fn escala_da_camada(&self) -> f32 {
        self.escala * self.m.as_ref().map_or(1.0, |(m, _)| m[0].hypot(m[1]) as f32)
    }
}

/// O que está na textura.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Pedaco {
    /// Quantas vezes a cena foi reduzida à metade.
    pub n: u8,
    /// Região, nos pixels reduzidos.
    pub ret: Retangulo,
    /// Vista pela câmera, que anda em frações de pixel: sem os quadradinhos nítidos.
    suave: bool,
}

impl Pedaco {
    /// A região nos pixels da cena.
    pub fn cena(&self) -> Retangulo {
        self.ret.ampliado(self.n)
    }
    pub fn opcoes(&self) -> TextureOptions {
        if self.suave { TextureOptions::LINEAR } else { OPCOES_CANVAS }
    }
    /// Uma região da cena, nos pixels da textura que ela pode mudar.
    pub fn sujo(&self, r: &Retangulo) -> Retangulo {
        r.reduzido(self.n).folga(if self.n > 0 { 1 } else { 0 }).cortar(&self.ret)
    }
}

impl Editor {
    /// A câmera da cena está ligada? (dentro de um symbol ela não vale)
    pub(super) fn camera_da_cena(&self) -> bool {
        !self.dentro_de_simbolo() && self.projeto.camera_ligada().is_some()
    }

    /// O instante em que se está, em frames. Entre dois deles, no play e com a câmera escolhida.
    pub(super) fn instante(&self) -> f64 {
        self.frame as f64 + if self.tocando || self.agulha_livre() { self.fracao.clamp(0.0, 0.9999) } else { 0.0 }
    }

    /// Onde a câmera está agora.
    pub(super) fn pose_agora(&self) -> Pose {
        let Some(c) = self.projeto.camera_ligada().filter(|_| !self.dentro_de_simbolo()) else { return Pose::do_canvas(self.projeto.largura, self.projeto.altura) };
        // folheando, ela anda junto com o dedo; os trechos que pulam continuam pulando
        let agora = self.instante();
        // com ela na mão, o keyframe escolhido aparece mesmo que caia no meio de um frame
        if let Some(i) = c.chave_em(agora).filter(|_| self.cam.escolhida && !self.tocando) {
            return c.chaves[i].pose;
        }
        let lisa = |t: &f64| c.fps != FpsDaCamera::Projeto && c.antes_de(*t).is_some_and(|i| c.chaves[i].velocidade.is_some() && !c.chaves[i].junto);
        if self.tocando {
            return c.no_ritmo(agora, self.projeto.fps);
        }
        c.em(self.folheando.filter(lisa).unwrap_or(agora))
    }

    /// A tela mostra só o que a câmera vê?
    pub(super) fn pela_camera(&self) -> bool {
        self.camera_da_cena() && (self.tocando || self.tela_cheia || (self.cam.escolhida && self.cam.visor))
    }

    /// Pixels da tela por pixel do canvas, com ele inteiro na área de desenho.
    pub(super) fn escala_base(&self) -> f32 {
        let margem = if self.tela_cheia { 0.0 } else { 12.0 };
        let a = self.area_canvas;
        ((a.width() - margem * 2.0) / self.projeto.largura as f32).min((a.height() - margem * 2.0) / self.projeto.altura as f32).max(0.01)
    }

    pub(super) fn vista(&self) -> Vista {
        let meio = vec2(self.projeto.largura as f32, self.projeto.altura as f32) / 2.0;
        if self.pela_camera() {
            let (zoom, rot, d) = self.vista_da_pose(&self.pose_agora(), 1.0);
            return Vista { centro: self.area_canvas.center() + d, escala: self.escala_base() * zoom, rot, meio, m: None };
        }
        Vista { centro: self.area_canvas.center() + self.deslocamento, escala: self.escala_base() * self.zoom, rot: self.rotacao, meio, m: None }
    }

    /// Da camada para a cena, se ela não acompanha a câmera por inteiro.
    pub(super) fn na_cena(&self, camada: usize) -> Option<[f64; 6]> {
        if !self.camera_da_cena() {
            return None;
        }
        self.projeto.camadas.get(camada)?.distancia.na_cena(&self.pose_agora(), self.projeto.tamanho())
    }

    /// A vista em que os pontos são os da camada.
    pub(super) fn vista_da_camada(&self, camada: usize) -> Vista {
        Vista { m: self.na_cena(camada).and_then(|m| Some((m, inv(&m)?))), ..self.vista() }
    }

    /// Um ponto da camada `de`, visto de dentro da camada `para`.
    pub(super) fn noutra_camada(&self, de: usize, para: usize, q: [f64; 2]) -> [f64; 2] {
        if de == para {
            return q;
        }
        let q = self.na_cena(de).map_or(q, |m| aplicar(&m, q));
        self.na_cena(para).and_then(|m| inv(&m)).map_or(q, |i| aplicar(&i, q))
    }

    /// Um retângulo da camada, nos pixels da cena.
    pub(super) fn ret_na_cena(&self, camada: usize, r: Retangulo) -> Retangulo {
        let Some(m) = self.na_cena(camada).filter(|_| !r.vazio()) else { return r };
        let q = [(r.x0, r.y0), (r.x1, r.y0), (r.x1, r.y1), (r.x0, r.y1)].map(|(x, y)| aplicar(&m, [x as f64, y as f64]));
        let l = |k: usize, f: fn(f64, f64) -> f64| q.iter().map(|p| p[k]).reduce(f).unwrap().clamp(-1e8, 1e8);
        Retangulo::novo(l(0, f64::min).floor() as i32 - 1, l(1, f64::min).floor() as i32 - 1, l(0, f64::max).ceil() as i32 + 1, l(1, f64::max).ceil() as i32 + 1)
    }

    /// Zoom, giro e posição da tela que deixam a pose reta e no meio, ocupando `k` da área.
    pub(super) fn vista_da_pose(&self, q: &Pose, k: f32) -> (f32, f32, Vec2) {
        let zoom = q.z as f32 * k;
        let rot = super::normalizar_angulo(-(q.r.rem_euclid(360.0).to_radians() as f32));
        let d = vec2((self.projeto.largura as f64 / 2.0 - q.c[0]) as f32, (self.projeto.altura as f64 / 2.0 - q.c[1]) as f32);
        (zoom, rot, girar(d * self.escala_base() * zoom, rot))
    }

    /// O quadro da câmera na tela, quando é por ela que se vê.
    pub(super) fn moldura_da_tela(&self) -> Rect {
        let s = self.escala_base();
        Rect::from_center_size(self.area_canvas.center(), vec2(self.projeto.largura as f32 * s, self.projeto.altura as f32 * s))
    }

    /// Que pedaço da cena precisa estar montado. O que já está serve enquanto a vista couber nele.
    pub(super) fn pedaco_preciso(&self, ctx: &egui::Context) -> Pedaco {
        let p = &self.projeto;
        if p.camera_ligada().is_none() {
            return Pedaco { n: 0, ret: p.canvas(), suave: false };
        }
        let v = self.vista();
        let suave = self.pela_camera();
        // meio pixel a menos por pixel da tela não se nota, e gasta 4 vezes menos
        let n = reducao(1.19 / (v.escala * ctx.pixels_per_point()) as f64);
        let visto = if suave {
            // tudo por onde a câmera passa até o próximo desenho
            let c = p.camera.as_ref().unwrap();
            // (a mesma parte o frame inteiro: senão ela seria montada de novo a cada passo)
            let passos = if self.tocando || self.linhas.em_movimento() { 0..9 } else { 0..0 };
            passos.fold(self.pose_agora().caixa(p.tamanho()), |r, k| r.uniao(&c.no_ritmo(self.frame as f64 + k as f64 / 8.0, p.fps).caixa(p.tamanho()))).folga(2 << n)
        } else {
            let a = self.area_canvas;
            let q = [a.left_top(), a.right_top(), a.right_bottom(), a.left_bottom()].map(|q| v.cena(q));
            let lado = |f: fn(f32, f32) -> f32, y: bool| q.iter().map(|q| if y { q.y } else { q.x }).reduce(f).unwrap();
            Retangulo::novo(lado(f32::min, false).floor() as i32, lado(f32::min, true).floor() as i32, lado(f32::max, false).ceil() as i32, lado(f32::max, true).ceil() as i32)
        }
        .cortar(&p.area());
        let atual = self.pedaco;
        if !self.tocando && self.textura.is_some() && atual.n == n && atual.suave == suave && atual.cena().cobre(&visto) {
            return atual;
        }
        let lado = ctx.input(|i| i.max_texture_side) as u32;
        let cabe = |r: &Retangulo| r.largura() <= lado && r.altura() <= lado && r.pixels() <= LIMITE;
        let folga = if self.tocando { 0 } else { (visto.largura().max(visto.altura()) / 6) as i32 };
        let com_folga = visto.folga(folga).cortar(&p.area()).reduzido(n);
        if cabe(&com_folga) {
            return Pedaco { n, ret: com_folga, suave };
        }
        let mut n = n;
        while n < MAX_REDUCAO && !cabe(&visto.reduzido(n)) {
            n += 1;
        }
        Pedaco { n, ret: visto.reduzido(n), suave }
    }

    /// Desenha a imagem pronta no lugar dela.
    pub(super) fn pintar_cena(&self, p: &Painter, v: &Vista) {
        if self.palco.ligado {
            return self.pintar_palco(p, v);
        }
        let Some(t) = &self.textura else { return };
        let r = self.pedaco.cena();
        let (x0, y0, x1, y1) = (r.x0 as f32, r.y0 as f32, r.x1 as f32, r.y1 as f32);
        // uma malha de 2 triângulos (pode estar girada)
        let mut m = egui::Mesh::with_texture(t.id());
        for (c, uv) in [([x0, y0], pos2(0.0, 0.0)), ([x1, y0], pos2(1.0, 0.0)), ([x1, y1], pos2(1.0, 1.0)), ([x0, y1], pos2(0.0, 1.0))] {
            m.vertices.push(egui::epaint::Vertex { pos: v.tela(c), uv, color: Color32::WHITE });
        }
        m.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
        p.add(Shape::mesh(m));
    }

    /// Borda escura de 1 pixel em volta de um quadro reto.
    pub(super) fn sombra_do_quadro(p: &Painter, cantos: [Pos2; 4]) {
        p.add(Shape::closed_line(cantos.to_vec(), Stroke::new(2.0, Color32::from_black_alpha(80))));
    }
}
