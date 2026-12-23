//! A câmera do projeto: o que ela vê é o que sai no vídeo.
//!
//! Uma [`Pose`] é um retângulo do tamanho do canvas em algum lugar da cena, maior ou menor
//! (zoom) e girado. Os [`Chave`]s guardam a pose inteira num frame; entre dois deles a câmera anda
//! sozinha, e aceita frações de frame: os desenhos mudam no ritmo do projeto e ela, mais vezes.

use serde::{Deserialize, Serialize};

use crate::{andado, degrau, ritmo, Retangulo};

type P = [f64; 2];

pub const ZOOM_MIN: f64 = 0.1;
pub const ZOOM_MAX: f64 = 10.0;
/// Com a câmera ligada, dá para desenhar até tantos canvas para cada lado.
pub const CANVAS_PARA_O_LADO: i32 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pose {
    /// Centro, em pixels do canvas.
    pub c: P,
    /// 1 = vê um canvas inteiro; 2 = vê metade dele, duas vezes maior.
    pub z: f64,
    /// Giro em graus. Soma as voltas: 720 são duas.
    pub r: f64,
}

fn gira(v: P, graus: f64) -> P {
    // os ângulos retos saem exatos
    let (s, c) = match graus.rem_euclid(360.0) {
        0.0 => (0.0, 1.0),
        90.0 => (1.0, 0.0),
        180.0 => (0.0, -1.0),
        270.0 => (-1.0, 0.0),
        _ => graus.to_radians().sin_cos(),
    };
    [v[0] * c - v[1] * s, v[0] * s + v[1] * c]
}

impl Pose {
    /// A câmera em cima do canvas: vê o mesmo que se não existisse.
    pub fn do_canvas(largura: u32, altura: u32) -> Self {
        Self { c: [largura as f64 / 2.0, altura as f64 / 2.0], z: 1.0, r: 0.0 }
    }

    /// Da cena para o vídeo de `tam` (largura, altura do canvas).
    pub fn ver(&self, p: P, tam: P) -> P {
        let d = gira([p[0] - self.c[0], p[1] - self.c[1]], -self.r);
        [tam[0] / 2.0 + d[0] * self.z, tam[1] / 2.0 + d[1] * self.z]
    }

    /// Do vídeo para a cena.
    pub fn desver(&self, q: P, tam: P) -> P {
        let d = gira([(q[0] - tam[0] / 2.0) / self.z, (q[1] - tam[1] / 2.0) / self.z], self.r);
        [self.c[0] + d[0], self.c[1] + d[1]]
    }

    /// Cantos na cena: de cima à esquerda, no sentido do relógio.
    pub fn cantos(&self, tam: P) -> [P; 4] {
        [[0.0, 0.0], [tam[0], 0.0], tam, [0.0, tam[1]]].map(|q| self.desver(q, tam))
    }

    /// Pixels da cena que ela alcança.
    pub fn caixa(&self, tam: P) -> Retangulo {
        let v = self.cantos(tam);
        let lado = |k: usize, f: fn(f64, f64) -> f64| v.iter().map(|p| p[k]).reduce(f).unwrap();
        // um nada de folga contra o arredondamento da conta, para não pegar um pixel a mais
        Retangulo::novo(
            (lado(0, f64::min) + 1e-6).floor() as i32,
            (lado(1, f64::min) + 1e-6).floor() as i32,
            (lado(0, f64::max) - 1e-6).ceil() as i32,
            (lado(1, f64::max) - 1e-6).ceil() as i32,
        )
    }

    /// Vê pixels inteiros, sem zoom nem giro? Então é uma cópia, sem conta nenhuma.
    pub fn em_pixels(&self, tam: P) -> Option<[i32; 2]> {
        let d = [self.c[0] - tam[0] / 2.0, self.c[1] - tam[1] / 2.0];
        (self.z == 1.0 && self.r.rem_euclid(360.0) == 0.0 && d.iter().all(|v| v.fract() == 0.0)).then(|| d.map(|v| v as i32))
    }

    /// Zoom nos limites e centro em pixels inteiros da cena: parada, a imagem sai nítida.
    pub fn arrumada(&self, tam: P) -> Self {
        let lugar = |k: usize| {
            let lim = tam[k] * CANVAS_PARA_O_LADO as f64;
            ((self.c[k] - tam[k] / 2.0).round() + tam[k] / 2.0).clamp(-lim, lim + tam[k])
        };
        Self { c: [lugar(0), lugar(1)], z: self.z.clamp(ZOOM_MIN, ZOOM_MAX), r: self.r.clamp(-36000.0, 36000.0) }
    }

    fn valida(&self) -> bool {
        self.c.iter().chain([&self.z, &self.r]).all(|v| v.is_finite()) && self.z > 0.0
    }

    /// Entre duas poses, na fração `s` do caminho. O zoom cresce em proporção (a mesma
    /// porcentagem por frame) e o centro acompanha o tamanho do retângulo: um ponto que a câmera
    /// aproxima não foge do lugar.
    pub fn entre(&self, b: &Pose, s: f64) -> Pose {
        if s <= 0.0 {
            return *self;
        }
        if s >= 1.0 {
            return *b;
        }
        let k = (b.z / self.z).ln();
        let u = if k.abs() < 1e-9 { s } else { (-k * s).exp_m1() / (-k).exp_m1() };
        Pose { c: [0, 1].map(|i| self.c[i] + (b.c[i] - self.c[i]) * u), z: self.z * (k * s).exp(), r: self.r + (b.r - self.r) * s }
    }
}

/// Quanto o giro muda quando o dedo vai de um ângulo a outro (graus), pelo lado mais curto.
pub fn passo_do_giro(antes: f64, agora: f64) -> f64 {
    let d = (agora - antes).rem_euclid(360.0);
    if d > 180.0 { d - 360.0 } else { d }
}

pub const VEL_CONSTANTE: [f64; 4] = [1.0 / 3.0, 1.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0];

/// Um keyframe.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Chave {
    /// Instante, em frames. Pode cair entre dois.
    #[serde(serialize_with = "instante")]
    pub frame: f64,
    #[serde(flatten)]
    pub pose: Pose,
    /// Velocidade até o próximo (a mesma curva do Inbetween). `None` = corte: fica parada e pula.
    pub velocidade: Option<[f64; 4]>,
    /// Até o próximo, anda só quando os desenhos mudam (para seguir um personagem).
    #[serde(default, skip_serializing_if = "nao")]
    pub junto: bool,
}

fn nao(v: &bool) -> bool {
    !*v
}

/// Um instante inteiro vai para o disco como número inteiro: versões antigas do app abrem.
fn instante<S: serde::Serializer>(v: &f64, s: S) -> Result<S::Ok, S::Error> {
    if v.fract() == 0.0 { s.serialize_u64(*v as u64) } else { s.serialize_f64(*v) }
}

/// Dois instantes mais perto que isto são o mesmo.
const MESMO: f64 = 1e-4;
/// Menor distância entre dois keyframes, em frames.
pub const FOLGA_CHAVES: f64 = 0.05;

impl Chave {
    pub fn nova(frame: impl Into<f64>, pose: Pose) -> Self {
        Self { frame: frame.into(), pose, velocidade: Some(VEL_CONSTANTE), junto: false }
    }
}

/// Quantas vezes por segundo a câmera anda. Os desenhos ficam sempre no fps do projeto.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FpsDaCamera {
    /// Só quando os desenhos mudam.
    Projeto,
    Trinta,
    /// Como era até a 1.0: é o que vale nos arquivos que não dizem nada.
    #[default]
    Sessenta,
}

impl FpsDaCamera {
    /// O número de verdade num projeto de `fps` (a 24, "60" anda 48 vezes por segundo).
    pub fn numero(self, fps: u16) -> u32 {
        let (video, cada) = match self {
            Self::Projeto => return fps.max(1) as u32,
            Self::Trinta => ritmo(fps, 30),
            Self::Sessenta => ritmo(fps, 60),
        };
        video / cada
    }

    fn padrao(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Camera {
    pub ligada: bool,
    #[serde(default, skip_serializing_if = "FpsDaCamera::padrao")]
    pub fps: FpsDaCamera,
    /// Em ordem, sempre com pelo menos um.
    pub chaves: Vec<Chave>,
    /// A imagem de fundo aparece só no canvas (senão ela se repete, espelhada).
    #[serde(default, skip_serializing_if = "nao")]
    pub fundo_so_no_canvas: bool,
}

impl Camera {
    /// Começa do tamanho do canvas e no fps do projeto.
    pub fn nova(largura: u32, altura: u32) -> Self {
        Self { ligada: true, fps: FpsDaCamera::Projeto, chaves: vec![Chave::nova(0u32, Pose::do_canvas(largura, altura))], fundo_so_no_canvas: false }
    }

    /// Último keyframe em `f` ou antes dele.
    pub fn antes_de(&self, f: f64) -> Option<usize> {
        self.chaves.iter().rposition(|k| k.frame <= f + 1e-9)
    }

    pub fn chave_em(&self, frame: impl Into<f64>) -> Option<usize> {
        let f = frame.into();
        self.chaves.iter().position(|k| (k.frame - f).abs() < MESMO)
    }

    /// Onde a câmera está no tempo `f`, em frames (pode ser entre dois). Antes do primeiro
    /// keyframe e depois do último ela fica parada. No fps do projeto, vale o começo do frame.
    pub fn em(&self, f: f64) -> Pose {
        self.no_caminho(if self.fps == FpsDaCamera::Projeto { (f + 1e-6).floor() } else { f })
    }

    /// O que se vê no tempo `f` de um projeto de `fps`: a de 30 anda de degrau em degrau.
    pub fn no_ritmo(&self, f: f64, fps: u16) -> Pose {
        self.em(if self.fps == FpsDaCamera::Trinta { degrau(f, fps, 30) } else { f })
    }

    fn no_caminho(&self, f: f64) -> Pose {
        let Some(i) = self.antes_de(f) else { return self.chaves[0].pose };
        let a = &self.chaves[i];
        let Some(b) = self.chaves.get(i + 1) else { return a.pose };
        let f = if a.junto { f.floor() } else { f };
        match a.velocidade {
            Some(v) => a.pose.entre(&b.pose, andado(&v, (f - a.frame) / (b.frame - a.frame))),
            None => a.pose,
        }
    }

    /// Muda de lugar entre este frame e o próximo, sem esperar os desenhos?
    pub fn lisa_em(&self, frame: u32) -> bool {
        self.anda_entre(frame as f64, frame as f64 + 1.0)
    }

    /// Algum trecho liso antes do frame `ate`?
    pub fn tem_lisa(&self, ate: u32) -> bool {
        self.anda_entre(0.0, ate as f64)
    }

    /// Entre `de` e `ate` (frames), ela muda de lugar sem ser junto com um desenho?
    fn anda_entre(&self, de: f64, ate: f64) -> bool {
        self.fps != FpsDaCamera::Projeto && self.chaves.windows(2).any(|w| {
            let (a, b) = (&w[0], &w[1]);
            let lisa = !a.junto && a.velocidade.is_some() && a.frame < ate && b.frame > de;
            // um corte, ou a chegada de um trecho junto com os desenhos, no meio de um frame
            let no_meio = b.frame > de && b.frame < ate && b.frame.fract() != 0.0;
            a.pose != b.pose && (lisa || no_meio)
        })
    }

    /// Garante um keyframe no frame, sem mudar o movimento que já existia. Devolve o índice.
    pub fn criar_chave(&mut self, frame: impl Into<f64>) -> usize {
        let frame = frame.into().max(0.0);
        if let Some(i) = self.chave_em(frame) {
            return i;
        }
        let pose = self.no_caminho(frame);
        let Some(i) = self.antes_de(frame) else {
            self.chaves.insert(0, Chave::nova(frame, pose));
            return 0;
        };
        let (f0, junto) = (self.chaves[i].frame, self.chaves[i].junto);
        let mut nova = Chave { junto, ..Chave::nova(frame, pose) };
        if let Some(b) = self.chaves.get(i + 1).map(|b| b.frame) {
            match self.chaves[i].velocidade {
                Some(v) => {
                    let (x, y) = cortar_velocidade(&v, (frame - f0) / (b - f0));
                    self.chaves[i].velocidade = Some(x);
                    nova.velocidade = Some(y);
                }
                None => nova.velocidade = None,
            }
        }
        self.chaves.insert(i + 1, nova);
        i + 1
    }

    /// Põe a câmera em `pose` no frame, criando o keyframe se preciso.
    pub fn por(&mut self, frame: impl Into<f64>, pose: Pose) -> usize {
        let i = self.criar_chave(frame);
        self.chaves[i].pose = pose;
        i
    }

    /// Tira o keyframe. O último que sobra não sai.
    pub fn tirar_chave(&mut self, i: usize) -> bool {
        if self.chaves.len() < 2 || i >= self.chaves.len() {
            return false;
        }
        self.chaves.remove(i);
        true
    }

    /// Leva o keyframe para outro instante, sem chegar a menos de `folga` frames dos vizinhos.
    /// Devolve onde ficou.
    pub fn mover_chave(&mut self, i: usize, frame: f64, folga: f64) -> f64 {
        let min = if i == 0 { 0.0 } else { self.chaves[i - 1].frame + folga };
        let max = self.chaves.get(i + 1).map_or(f64::MAX, |k| k.frame - folga);
        self.chaves[i].frame = frame.clamp(min, max.max(min));
        self.chaves[i].frame
    }

    // ---- frames que entram e saem da animação inteira

    /// Entraram `n` frames em `frame`: os keyframes de depois andam junto.
    pub fn abrir(&mut self, frame: u32, n: u32) {
        self.chaves.iter_mut().filter(|k| k.frame >= frame as f64 && k.frame > 0.0).for_each(|k| k.frame += n as f64);
    }

    /// Saíram os frames `ini..fim`.
    pub fn fechar(&mut self, ini: u32, fim: u32) {
        let n = fim.saturating_sub(ini) as f64;
        let (ini, fim) = (ini as f64, fim as f64);
        let resto = Chave { frame: ini, ..self.chaves[self.antes_de(ini).unwrap_or(0)].clone() };
        self.chaves.retain(|k| k.frame < ini || k.frame >= fim);
        self.chaves.iter_mut().filter(|k| k.frame >= fim).for_each(|k| k.frame -= n);
        if self.chaves.is_empty() {
            self.chaves.push(resto);
        }
    }

    /// Veio do disco: em ordem, sem números impossíveis. Devolve `false` se não sobrou nada.
    pub fn arrumar(&mut self, tam: P) -> bool {
        self.chaves.retain(|k| k.pose.valida() && k.frame.is_finite() && k.frame >= 0.0);
        self.chaves.sort_by(|a, b| a.frame.total_cmp(&b.frame));
        self.chaves.dedup_by(|a, b| (a.frame - b.frame).abs() < MESMO);
        for k in &mut self.chaves {
            k.pose = k.pose.arrumada(tam);
            if let Some(v) = &mut k.velocidade {
                if v.iter().any(|x| !x.is_finite()) {
                    *v = VEL_CONSTANTE;
                }
                v.iter_mut().for_each(|x| *x = x.clamp(0.0, 1.0));
            }
        }
        !self.chaves.is_empty()
    }
}

/// Corta a curva de velocidade em `x` do tempo: as duas partes, juntas, dão o mesmo movimento.
fn cortar_velocidade(c: &[f64; 4], x: f64) -> ([f64; 4], [f64; 4]) {
    let f = |a: f64, b: f64, t: f64| 3.0 * (1.0 - t) * (1.0 - t) * t * a + 3.0 * (1.0 - t) * t * t * b + t * t * t;
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..60 {
        let m = (lo + hi) / 2.0;
        if f(c[0], c[2], m) < x { lo = m } else { hi = m }
    }
    let t = (lo + hi) / 2.0;
    let m = |p: P, q: P| [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t];
    let p = [[0.0, 0.0], [c[0], c[1]], [c[2], c[3]], [1.0, 1.0]];
    let (a, b, d) = (m(p[0], p[1]), m(p[1], p[2]), m(p[2], p[3]));
    let (e, g) = (m(a, b), m(b, d));
    let h = m(e, g);
    let n = |p: P, o: P, k: P| {
        let y = if (k[1] - o[1]).abs() < 1e-12 { 0.0 } else { (p[1] - o[1]) / (k[1] - o[1]) };
        [((p[0] - o[0]) / (k[0] - o[0])).clamp(0.0, 1.0), y.clamp(0.0, 1.0)]
    };
    let junta = |a: P, b: P| [a[0], a[1], b[0], b[1]];
    (junta(n(a, p[0], h), n(e, p[0], h)), junta(n(g, h, p[3]), n(d, h, p[3])))
}

/// Quantas vezes por segundo a câmera lisa anda num projeto de `fps`: o múltiplo mais perto de 60,
/// para todo desenho durar o mesmo tanto.
pub fn fps_liso(fps: u16) -> u32 {
    let f = fps.max(1) as u32;
    f * (60 / f).max(1)
}

#[cfg(test)]
mod testes {
    use super::*;

    const T: P = [1920.0, 1080.0];
    const VEL: [[f64; 4]; 4] = [VEL_CONSTANTE, [0.42, 0.0, 1.0, 1.0], [0.0, 0.0, 0.58, 1.0], [0.42, 0.0, 0.58, 1.0]];

    struct Acaso(u64);
    impl Acaso {
        fn n(&mut self, a: f64, b: f64) -> f64 {
            self.0 = self.0 * 16807 % 2147483647;
            a + (b - a) * self.0 as f64 / 2147483647.0
        }
        fn pose(&mut self) -> Pose {
            Pose { c: [self.n(-9000.0, 9000.0), self.n(-6000.0, 6000.0)], z: self.n(0.1f64.ln(), 10f64.ln()).exp(), r: self.n(-900.0, 900.0) }
        }
        fn no_quadro(&mut self) -> P {
            [self.n(0.0, T[0]), self.n(0.0, T[1])]
        }
    }
    fn dist(a: P, b: P) -> f64 {
        (a[0] - b[0]).hypot(a[1] - b[1])
    }
    fn chaves(v: Vec<(u32, Pose, Option<[f64; 4]>)>) -> Camera {
        Camera { chaves: v.into_iter().map(|(f, p, v)| Chave { velocidade: v, ..Chave::nova(f, p) }).collect(), fps: FpsDaCamera::Sessenta, ..Camera::nova(1920, 1080) }
    }
    fn longe(a: &Pose, b: &Pose) -> f64 {
        (dist(a.c, b.c) / 1000.0).max((a.r - b.r).abs()).max((a.z / b.z - 1.0).abs())
    }

    #[test]
    fn cena_e_video_vao_e_voltam() {
        let mut a = Acaso(7);
        for _ in 0..20000 {
            let (k, p) = (a.pose(), [a.n(-15000.0, 15000.0), a.n(-9000.0, 9000.0)]);
            assert!(dist(p, k.desver(k.ver(p, T), T)) < 1e-6);
        }
        let k = Pose::do_canvas(1920, 1080);
        for x in (0..1920).step_by(7) {
            for y in (0..1080).step_by(11) {
                assert_eq!(k.ver([x as f64, y as f64], T), [x as f64, y as f64]);
            }
        }
        assert_eq!(k.caixa(T), Retangulo::novo(0, 0, 1920, 1080));
        assert_eq!(k.em_pixels(T), Some([0, 0]));
        let deitada = Pose { r: 90.0, ..k };
        assert_eq!(deitada.caixa(T), Retangulo::novo(420, -420, 1500, 1500));
    }

    #[test]
    fn cantos_da_camera_sao_os_do_video_e_a_caixa_cobre_tudo() {
        let mut a = Acaso(7);
        for _ in 0..5000 {
            let k = a.pose();
            for (c, q) in k.cantos(T).into_iter().zip([[0.0, 0.0], [T[0], 0.0], T, [0.0, T[1]]]) {
                assert!(dist(k.ver(c, T), q) < 1e-6);
            }
            let (c, p) = (k.caixa(T), k.desver(a.no_quadro(), T));
            assert!(p[0] >= c.x0 as f64 - 1e-5 && p[0] <= c.x1 as f64 + 1e-5 && p[1] >= c.y0 as f64 - 1e-5 && p[1] <= c.y1 as f64 + 1e-5);
        }
    }

    #[test]
    fn keyframes_exatos_e_sem_salto() {
        let mut a = Acaso(7);
        for i in 0..5000 {
            let (x, y) = (a.pose(), a.pose());
            let k = chaves(vec![(3, x, Some(VEL[i % 4])), (20, y, Some(VEL[0]))]);
            assert_eq!([k.em(0.0), k.em(3.0), k.em(20.0), k.em(99.5)], [x, x, y, y]);
            assert!(longe(&x.entre(&y, 1e-9), &x) < 1e-4 && longe(&x.entre(&y, 1.0 - 1e-9), &y) < 1e-4);
        }
    }

    #[test]
    fn zoom_e_pan_em_ritmo_constante() {
        let a = Pose::do_canvas(1920, 1080);
        let b = Pose { z: 4.0, ..a };
        for i in 0..24 {
            let r = a.entre(&b, (i + 1) as f64 / 24.0).z / a.entre(&b, i as f64 / 24.0).z;
            assert!((r - 4f64.powf(1.0 / 24.0)).abs() < 1e-9);
        }
        let mut s = Acaso(7);
        for _ in 0..2000 {
            let (a, b) = (Pose { r: 0.0, ..s.pose() }, Pose { r: 0.0, ..s.pose() });
            let v: Vec<f64> = (1..20).map(|i| i as f64 / 20.0).map(|t| dist(a.entre(&b, t - 1e-5).c, a.entre(&b, t + 1e-5).c) * a.entre(&b, t).z).collect();
            let (min, max) = (v.iter().copied().fold(f64::MAX, f64::min), v.iter().copied().fold(0.0, f64::max));
            assert!(max / min - 1.0 < 1e-3, "{min} {max}");
        }
    }

    #[test]
    fn aproximar_de_um_ponto_nao_faz_ele_fugir() {
        let mut s = Acaso(7);
        for _ in 0..3000 {
            let a = Pose { c: s.no_quadro(), z: s.n(0.3, 2.0), r: 0.0 };
            let z = a.z * s.n(1.5, 6.0);
            let alvo = s.no_quadro();
            let p = a.desver(alvo, T);
            let b = Pose { c: [p[0] - (alvo[0] - T[0] / 2.0) / z, p[1] - (alvo[1] - T[1] / 2.0) / z], z, r: 0.0 };
            for i in 0..=20 {
                assert!(dist(a.entre(&b, i as f64 / 20.0).ver(p, T), alvo) < 1e-6);
            }
        }
    }

    #[test]
    fn keyframe_novo_no_meio_nao_muda_o_movimento() {
        let mut s = Acaso(7);
        for i in 0..4000 {
            let k = chaves(vec![(0, s.pose(), Some(VEL[i % 4])), (24, s.pose(), None)]);
            let mut n = k.clone();
            assert_eq!(n.criar_chave(1 + i as u32 % 23), 1);
            for f in 0..=48 {
                assert!(longe(&k.em(f as f64 / 2.0), &n.em(f as f64 / 2.0)) < 1e-5);
            }
        }
        // num corte, continua parada até o fim
        let (a, b) = (s.pose(), s.pose());
        let mut k = chaves(vec![(0, a, None), (10, b, None)]);
        assert_eq!((k.em(9.99), k.em(10.0)), (a, b));
        k.criar_chave(5);
        assert_eq!((k.em(9.99), k.em(10.0)), (a, b));
    }

    #[test]
    fn de_b_para_a_e_o_contrario() {
        let mut s = Acaso(7);
        for _ in 0..3000 {
            let (a, b, t) = (s.pose(), s.pose(), s.n(0.0, 1.0));
            assert!(longe(&a.entre(&b, t), &b.entre(&a, 1.0 - t)) < 1e-6);
        }
    }

    #[test]
    fn gestos() {
        let mut s = Acaso(7);
        for i in 0..4000 {
            let k = s.pose();
            let (p, d) = (k.cantos(T)[i % 4], [s.n(-500.0, 500.0), s.n(-500.0, 500.0)]);
            // arrastar: o canto segue o dedo
            let n = Pose { c: [k.c[0] + d[0], k.c[1] + d[1]], ..k };
            assert!(dist(n.cantos(T)[i % 4], [p[0] + d[0], p[1] + d[1]]) < 1e-6);
            // puxar o canto: o zoom acompanha
            let f = s.n(0.3, 3.0);
            let alvo = [k.c[0] + (p[0] - k.c[0]) * f, k.c[1] + (p[1] - k.c[1]) * f];
            let n = Pose { z: k.z * dist(p, k.c) / dist(alvo, k.c), ..k };
            assert!(dist(n.cantos(T)[i % 4], alvo) < 1e-6);
        }
        let (mut r, mut ant) = (0.0, 170.0);
        for g in (170..=970).step_by(13) {
            let a = ((g + 180) % 360 - 180) as f64;
            r += passo_do_giro(ant, a);
            ant = a;
        }
        assert_eq!(r, 793.0, "passa de uma volta");
    }

    #[test]
    fn lisa_ou_junto_com_os_desenhos() {
        let a = Pose::do_canvas(1920, 1080);
        let b = Pose { c: [2880.0, 540.0], ..a };
        let mut k = chaves(vec![(0, a, Some(VEL_CONSTANTE)), (24, b, Some(VEL_CONSTANTE)), (30, b, None), (40, a, None)]);
        // 12 fps: 5 posições por desenho, de 16 em 16 pixels
        assert_eq!(fps_liso(12), 60);
        for i in 0..120 {
            assert!((k.em((i + 1) as f64 / 5.0).c[0] - k.em(i as f64 / 5.0).c[0] - 16.0).abs() < 1e-6);
        }
        assert!(k.lisa_em(3) && !k.lisa_em(24) && !k.lisa_em(33) && !k.lisa_em(50) && k.tem_lisa(40));
        k.chaves[0].junto = true;
        assert_eq!(k.em(3.8), k.em(3.0));
        assert!(!k.tem_lisa(40));
        assert_eq!([8, 10, 12, 15, 24, 25, 30, 60].map(fps_liso), [56, 60, 60, 60, 48, 50, 60, 60]);
    }

    #[test]
    fn a_camera_anda_no_fps_dela() {
        let a = Pose::do_canvas(1920, 1080);
        let b = Pose { c: [2880.0, 540.0], ..a };
        let mut k = chaves(vec![(0, a, Some(VEL_CONSTANTE)), (24, b, None)]);
        // quantos lugares diferentes ela mostra em um segundo de um projeto de 12 fps
        let lugares = |k: &Camera, fps: u16| {
            let mut v: Vec<Pose> = (0..240).map(|i| k.no_ritmo(i as f64 / 240.0 * fps as f64, fps)).collect();
            v.dedup();
            v.len()
        };
        assert_eq!(Camera::nova(10, 10).fps, FpsDaCamera::Projeto);
        for (fps, quantos) in [(FpsDaCamera::Projeto, 12), (FpsDaCamera::Trinta, 30), (FpsDaCamera::Sessenta, 60)] {
            k.fps = fps;
            assert_eq!(fps.numero(12), quantos);
            assert_eq!(k.tem_lisa(40), fps != FpsDaCamera::Projeto);
            assert!(longe(&k.no_ritmo(6.0, 12), &k.em(6.0)) < 1e-6, "no começo do frame, todas iguais");
            if quantos < 60 {
                assert_eq!(lugares(&k, 12), quantos as usize);
            }
        }
        assert_eq!(k.no_ritmo(3.7, 12), k.em(3.7));
        assert_eq!([8, 12, 18, 24].map(|f| (FpsDaCamera::Trinta.numero(f), FpsDaCamera::Sessenta.numero(f))), [(28, 56), (30, 60), (27, 54), (24, 48)]);
        // um keyframe no meio de um frame vale a partir do seguinte, e criar outro não muda o caminho
        k.fps = FpsDaCamera::Projeto;
        let mut n = k.clone();
        n.criar_chave(4.5);
        n.fps = FpsDaCamera::Sessenta;
        k.fps = FpsDaCamera::Sessenta;
        assert!((0..96).all(|i| longe(&k.em(i as f64 / 4.0), &n.em(i as f64 / 4.0)) < 1e-5));
        // o arquivo antigo não diz nada e continua liso; o novo guarda a escolha
        let antigo = serde_json::to_string(&k).unwrap();
        assert!(!antigo.contains("fps") && serde_json::from_str::<Camera>(&antigo).unwrap() == k);
        for fps in [FpsDaCamera::Projeto, FpsDaCamera::Trinta] {
            k.fps = fps;
            assert_eq!(serde_json::from_str::<Camera>(&serde_json::to_string(&k).unwrap()).unwrap(), k);
        }
    }

    #[test]
    fn keyframe_entre_dois_frames() {
        let a = Pose::do_canvas(1920, 1080);
        let b = Pose { c: [2880.0, 540.0], ..a };
        let c = |v| Camera { chaves: vec![Chave { velocidade: v, ..Chave::nova(0u32, a) }, Chave::nova(4.37, b)], fps: FpsDaCamera::Sessenta, ..Camera::nova(1920, 1080) };
        let k = c(None);
        assert_eq!((k.em(4.3699), k.em(4.37)), (a, b), "o corte cai no instante exato");
        assert!(k.lisa_em(4) && !k.lisa_em(3) && !k.lisa_em(5) && k.tem_lisa(5) && !k.tem_lisa(4));
        let k = c(Some(VEL_CONSTANTE));
        assert!((k.em(4.37 / 2.0).c[0] - (a.c[0] + b.c[0]) / 2.0).abs() < 1e-6 && k.lisa_em(4) && !k.lisa_em(5));
        assert_eq!((k.chave_em(4.37), k.chave_em(4u32)), (Some(1), None));
        // um no meio, em qualquer instante, não muda o movimento
        let mut s = Acaso(3);
        for i in 0..2000 {
            let k = chaves(vec![(0, s.pose(), Some(VEL[i % 4])), (24, s.pose(), None)]);
            let mut n = k.clone();
            n.criar_chave(s.n(0.1, 23.9));
            assert!((0..=96).all(|f| longe(&k.em(f as f64 / 4.0), &n.em(f as f64 / 4.0)) < 1e-5));
        }
        // no disco: inteiro continua inteiro
        let t = serde_json::to_string(&c(None)).unwrap();
        assert!(t.contains("\"frame\":0,") && t.contains("\"frame\":4.37"), "{t}");
        assert_eq!(serde_json::from_str::<Camera>(&t).unwrap(), c(None));
    }

    #[test]
    fn frames_que_entram_e_saem() {
        let a = Pose::do_canvas(1920, 1080);
        let k = chaves(vec![(0, a, None), (4, Pose { z: 2.0, ..a }, None), (9, Pose { z: 3.0, ..a }, None)]);
        let em = |k: &Camera| k.chaves.iter().map(|c| c.frame as u32).collect::<Vec<_>>();
        let mut x = k.clone();
        x.abrir(4, 2);
        assert_eq!(em(&x), [0, 6, 11]);
        x.fechar(4, 6);
        assert_eq!(x, k);
        x.fechar(3, 6);
        assert_eq!(em(&x), [0, 6]);
        x.fechar(0, 50);
        assert_eq!(x.chaves.len(), 1);
        let mut x = k.clone();
        assert_eq!((x.mover_chave(1, 50.0, 1.0), x.mover_chave(1, 0.0, 1.0), x.mover_chave(2, 70.0, 1.0)), (8.0, 1.0, 70.0));
        assert!(x.tirar_chave(0) && x.tirar_chave(0) && !x.tirar_chave(0));
    }
}
