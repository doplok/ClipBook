//! Introdução na primeira vez (relatório 1.0, seção 15): quatro telas, cada uma com um fundo
//! calmo desenhado pelo app (sem vídeo), que vai se misturando no próximo.
//!
//! 1. Bem-vindo: bosque com folhas caindo e raios de sol que respiram; o banner flutuando.
//! 2. Desenhe e veja mexer: papel de caderno; a pessoa desenha de verdade e o desenho pula em 6
//!    frames, com o onion e a fileira de frames embaixo. Nada é salvo.
//! 3. O Tweening faz o meio: céu com nuvens; a estrela vai de um keyframe ao outro, e a pessoa
//!    arrasta a estrela do fim.
//! 4. Pronto para animar: noite com vaga-lumes.
//!
//! Passa deslizando ou em Próximo; Voltar e Pular sempre. Nunca passa sozinha. Com "Reduzir
//! movimento", as folhas param e as telas trocam sem deslizar.

use eframe::egui::{self, epaint::PathShape, pos2, vec2, Align2, Color32, FontId, Id, Pos2, Rect, Sense, Shape, Stroke, TextureHandle, Ui, Vec2};

use crate::icones::{self, Icone};
use crate::tema::*;

const PAGINAS: [(&str, &str); 4] = [
    ("Bem-vindo ao ClipBook", "Desenhe, anime e dê vida às suas ideias, quadro a quadro."),
    ("Desenhe e veja mexer", "Cada desenho é um frame. Passando rápido, eles viram movimento. Desenhe aqui em cima!"),
    ("O Tweening faz o meio", "Você desenha o começo e o fim, e o app cria os frames do meio. Arraste a estrela."),
    ("Pronto para animar", "Exporte em vídeo, GIF ou spritesheet. Para ver esta introdução de novo, vá em Configurações."),
];

/// Largura de referência das cenas (a da prévia); tudo é desenhado nela e escalado.
const W: f32 = 384.0;
const H: f32 = 820.0;

struct Folha {
    x: f32,
    y: f32,
    vy: f32,
    z: f32,
    r: f32,
    fr: f32,
    fa: f32,
    am: f32,
    cor: Color32,
}

struct Arvore {
    x: f32,
    base: f32,
    alt: f32,
    cor: Color32,
    tronco: Color32,
    k: f32,
    copas: [(f32, f32, f32); 7],
}

pub struct Introducao {
    pagina: usize,
    /// Onde a faixa das páginas está (0 a 3), andando até `pagina`.
    p: f32,
    arrasto: Option<(f32, f32, f64)>,
    t: f64,
    ultimo: Option<f64>,
    folhas: Vec<Folha>,
    poeira: Vec<[f32; 5]>,
    nuvens: Vec<[f32; 4]>,
    estrelas: Vec<[f32; 3]>,
    vagalumes: Vec<[f32; 3]>,
    arvores: [Vec<Arvore>; 4],
    /// Página 2: os riscos (em 600 × 420).
    riscos: Vec<Vec<Pos2>>,
    dica: bool,
    riscando: bool,
    solto: f64,
    /// Página 3: a estrela do fim (em 640 × 440).
    b: Pos2,
    puxando: bool,
    banner: Option<TextureHandle>,
}

/// Sorteio simples e repetível.
struct Sorte(u32);
impl Sorte {
    fn n(&mut self, a: f32, b: f32) -> f32 {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12345);
        a + (b - a) * ((self.0 >> 8) as f32 / (1u32 << 24) as f32)
    }
}

fn hex(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

fn faixa(s: &mut Sorte, grupos: &[(u32, f32, f32, usize, u32)]) -> Vec<Arvore> {
    let mut v = Vec::new();
    for (k, &(cor, base, alt, n, tronco)) in grupos.iter().enumerate() {
        for i in 0..n {
            let x = (i as f32 + 0.2 + s.n(0.0, 0.6)) / n as f32 * (W + 120.0);
            let a = alt * (0.75 + s.n(0.0, 0.5));
            let copas = std::array::from_fn(|j| {
                let ang = j as f32 / 7.0 * std::f32::consts::TAU;
                (ang.cos() * a * 0.17, -a * 0.62 + ang.sin() * a * 0.15, a * (0.22 + s.n(0.0, 0.08)))
            });
            v.push(Arvore { x, base, alt: a, cor: hex(cor), tronco: hex(tronco), k: k as f32, copas });
        }
    }
    v
}

impl Introducao {
    pub fn new() -> Self {
        let mut s = Sorte(7);
        let cores = [0x8fb996, 0x6e9a78, 0xb7cf8a, 0xd9a441, 0xc9713d];
        let folhas = (0..26)
            .map(|_| Folha {
                x: s.n(-20.0, W + 20.0),
                y: s.n(-H, H),
                vy: s.n(18.0, 42.0),
                z: s.n(0.6, 1.25),
                r: s.n(0.0, 6.0),
                fr: s.n(0.5, 1.1),
                fa: s.n(0.0, 6.0),
                am: s.n(14.0, 40.0),
                cor: hex(cores[s.n(0.0, 4.99) as usize]),
            })
            .collect();
        let arvores = [
            {
                let mut a = faixa(&mut s, &[(0xbccfb6, 500.0, 190.0, 6, 0xa7a08f)]);
                a.extend(faixa(&mut s, &[(0x8fb996, 560.0, 230.0, 4, 0x7a6656), (0x6e9a78, 600.0, 260.0, 3, 0x5f4c3f)]));
                a
            },
            Vec::new(),
            faixa(&mut s, &[(0xa7c9a0, 610.0, 120.0, 7, 0x8c8070)]),
            faixa(&mut s, &[(0x0f1714, 560.0, 210.0, 5, 0x0f1714), (0x0b110f, 620.0, 250.0, 3, 0x0b110f)]),
        ];
        Self {
            pagina: 0,
            p: 0.0,
            arrasto: None,
            t: 0.0,
            ultimo: None,
            folhas,
            poeira: (0..18).map(|_| [s.n(0.0, W), s.n(0.0, H * 0.7), s.n(0.8, 2.0), s.n(0.3, 1.0), s.n(0.0, 6.0)]).collect(),
            nuvens: (0..5).map(|i| [i as f32 * 110.0 + s.n(0.0, 40.0), s.n(60.0, 300.0), s.n(0.7, 1.3), s.n(4.0, 9.0)]).collect(),
            estrelas: (0..60).map(|_| [s.n(0.0, W), s.n(0.0, H * 0.55), s.n(0.5, 2.0)]).collect(),
            vagalumes: (0..16).map(|_| [s.n(20.0, W - 20.0), s.n(250.0, 560.0), s.n(0.0, 6.0)]).collect(),
            arvores,
            riscos: desenho_inicial(),
            dica: true,
            riscando: false,
            solto: -10.0,
            b: pos2(500.0, 130.0),
            puxando: false,
            banner: None,
        }
    }

    /// Para o roteiro de teste: vai direto a uma página.
    pub fn ir_teste(&mut self, k: usize) {
        self.pagina = k.min(PAGINAS.len() - 1);
        self.p = self.pagina as f32;
    }

    /// A tela inteira. `true` = acabou (Pular ou Começar a animar).
    pub fn ui(&mut self, ui: &mut Ui) -> bool {
        let ctx = ui.ctx().clone();
        let agora = ctx.input(|i| i.time);
        let dt = self.ultimo.map_or(0.0, |u| (agora - u).clamp(0.0, 0.05)) as f32;
        self.ultimo = Some(agora);
        let vivo = crate::movimento::velocidade() > 0.0;
        if vivo {
            self.t += dt as f64;
            for f in &mut self.folhas {
                f.y += f.vy * dt;
                if f.y > H + 20.0 {
                    f.y = -20.0;
                }
            }
        }
        let tela = ctx.content_rect();
        let mut fim = false;
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(FUNDO)).show(ui, |ui| {
            let r = tela;
            let z = r.width() / W;
            // arrastar para os lados (o papel e a estrela têm o dedo antes)
            let fundo = ui.interact(r, Id::unique("intro_fundo"), Sense::drag());
            if fundo.drag_started() {
                self.arrasto = Some((fundo.interact_pointer_pos().map_or(0.0, |p| p.x), self.p, agora));
            }
            if let (Some((x0, p0, _)), Some(pos)) = (self.arrasto, fundo.interact_pointer_pos()) {
                let mut p = p0 - (pos.x - x0) / r.width();
                let ult = (PAGINAS.len() - 1) as f32;
                if p < 0.0 {
                    p *= 0.3;
                }
                if p > ult {
                    p = ult + (p - ult) * 0.3;
                }
                self.p = p;
            }
            if fundo.drag_stopped() {
                if let Some((x0, _, t0)) = self.arrasto.take() {
                    let dx = fundo.interact_pointer_pos().map_or(x0, |p| p.x) - x0;
                    let v = -dx / r.width() / ((agora - t0).max(0.05) as f32);
                    if dx.abs() > r.width() * 0.18 || v.abs() > 1.2 {
                        self.ir(if dx < 0.0 { self.pagina + 1 } else { self.pagina.saturating_sub(1) });
                    }
                }
            }
            if self.arrasto.is_none() {
                let alvo = self.pagina as f32;
                self.p = if vivo { self.p + (alvo - self.p) * (1.0 - (-dt * 11.0 / crate::movimento::velocidade().max(0.5)).exp()) } else { alvo };
                if (self.p - alvo).abs() < 0.001 {
                    self.p = alvo;
                }
            }
            // os fundos: o de agora, e o próximo por cima, misturando
            let p = self.p.clamp(0.0, (PAGINAS.len() - 1) as f32);
            let k = p.floor() as usize;
            let a = p - k as f32;
            let px = p * 40.0;
            let pinta = ui.painter().with_clip_rect(r);
            self.cena(&pinta, r, z, k, px, 1.0);
            if a > 0.001 && k + 1 < PAGINAS.len() {
                self.cena(&pinta, r, z, k + 1, px, a);
            }
            // o conteúdo de cada página, deslizando
            let caixa = Rect::from_min_size(r.min + vec2(0.0, 70.0 * z.min(1.0)), vec2(r.width(), r.height() * 0.56));
            for i in 0..PAGINAS.len() {
                let d = i as f32 - self.p;
                if d.abs() >= 1.0 {
                    continue;
                }
                let c = caixa.translate(vec2(d * r.width(), 0.0));
                match i {
                    0 => self.pagina_banner(ui, c),
                    1 => self.pagina_desenho(ui, c),
                    2 => self.pagina_tween(ui, c),
                    _ => pagina_exportar(ui, c),
                }
            }
            // Pular
            let pular = Rect::from_min_size(pos2(r.max.x - 96.0, r.min.y + 14.0), vec2(82.0, 40.0));
            let rp = ui.interact(pular, Id::unique("intro_pular"), Sense::click());
            ui.painter().rect_filled(pular, 20, Color32::from_black_alpha(if rp.is_pointer_button_down_on() { 110 } else { 70 }));
            ui.painter().text(pular.center(), Align2::CENTER_CENTER, t!("Pular"), FontId::proportional(15.0), Color32::WHITE);
            fim |= rp.clicked();
            fim |= self.rodape(ui, r);
        });
        if vivo || self.arrasto.is_some() {
            ctx.request_repaint();
        }
        if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
            self.ir(self.pagina + 1);
        }
        if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
            self.ir(self.pagina.saturating_sub(1));
        }
        fim
    }

    fn ir(&mut self, k: usize) {
        self.pagina = k.min(PAGINAS.len() - 1);
        if crate::movimento::velocidade() == 0.0 {
            self.p = self.pagina as f32;
        }
    }

    /// Título, texto, bolinhas, Voltar e Próximo.
    fn rodape(&mut self, ui: &mut Ui, r: Rect) -> bool {
        let (titulo, texto) = PAGINAS[self.pagina];
        let (titulo, texto) = (crate::idioma::tr(titulo), crate::idioma::tr(texto));
        let largura = r.width() - 32.0;
        let corpo = ui.painter().layout(texto.into(), FontId::proportional(15.5), TEXTO_FRACO, largura - 36.0);
        let alto = 30.0 + 10.0 + corpo.size().y + 26.0 + 56.0 + 36.0;
        let card = Rect::from_min_size(pos2(r.min.x + 16.0, r.max.y - alto - 18.0), vec2(largura, alto));
        let p = ui.painter();
        p.rect_filled(card, 24, PAINEL.gamma_multiply(0.97));
        let mut y = card.min.y + 22.0;
        p.text(pos2(card.min.x + 18.0, y), Align2::LEFT_TOP, titulo, FontId::proportional(23.0), TEXTO);
        y += 40.0;
        p.galley(pos2(card.min.x + 18.0, y), corpo.clone(), TEXTO_FRACO);
        y += corpo.size().y + 18.0;
        for i in 0..PAGINAS.len() {
            let on = i == self.pagina;
            let c = pos2(card.min.x + 22.0 + i as f32 * 16.0, y);
            if on {
                p.rect_filled(Rect::from_center_size(c + vec2(4.0, 0.0), vec2(18.0, 7.0)), 4, DESTAQUE);
            } else {
                p.circle_filled(c, 3.5, TEXTO_FRACO.gamma_multiply(0.5));
            }
        }
        let fundo_b = card.max.y - 18.0 - 52.0;
        let ult = self.pagina == PAGINAS.len() - 1;
        let prox = Rect::from_min_size(pos2(card.max.x - 18.0 - 190.0, fundo_b), vec2(190.0, 52.0));
        let rp = ui.interact(prox, Id::unique("intro_proximo"), Sense::click());
        ui.painter().rect_filled(prox, 16, if rp.is_pointer_button_down_on() { DESTAQUE.gamma_multiply(0.85) } else { DESTAQUE });
        ui.painter().text(prox.center(), Align2::CENTER_CENTER, if ult { t!("Começar a animar") } else { t!("Próximo") }, FontId::proportional(16.5), SOBRE_DESTAQUE);
        let mut fim = false;
        if rp.clicked() {
            if ult {
                fim = true;
            } else {
                self.ir(self.pagina + 1);
            }
        }
        if self.pagina > 0 {
            let volta = Rect::from_min_size(pos2(card.min.x + 18.0, fundo_b), vec2(100.0, 52.0));
            let rv = ui.interact(volta, Id::unique("intro_voltar"), Sense::click());
            if rv.is_pointer_button_down_on() {
                ui.painter().rect_filled(volta, 16, PAINEL_CLARO);
            }
            ui.painter().text(volta.center(), Align2::CENTER_CENTER, t!("Voltar"), FontId::proportional(16.0), TEXTO);
            if rv.clicked() {
                self.ir(self.pagina - 1);
            }
        }
        fim
    }

    // ------------------------------------------------------------ fundos

    fn cena(&self, p: &egui::Painter, r: Rect, z: f32, k: usize, px: f32, alfa: f32) {
        let t = self.t as f32;
        let a = |c: Color32| c.gamma_multiply(alfa);
        let em = |x: f32, y: f32| r.min + vec2(x * z, y * z * (r.height() / (H * z)).min(1.15));
        let gradiente = |cima: Color32, baixo: Color32, ate: f32| {
            let mut m = egui::Mesh::default();
            let meio = r.min.y + r.height() * ate;
            m.colored_vertex(r.left_top(), a(cima));
            m.colored_vertex(r.right_top(), a(cima));
            m.colored_vertex(pos2(r.max.x, meio), a(baixo));
            m.colored_vertex(pos2(r.min.x, meio), a(baixo));
            m.colored_vertex(r.right_bottom(), a(baixo));
            m.colored_vertex(r.left_bottom(), a(baixo));
            m.add_triangle(0, 1, 2);
            m.add_triangle(0, 2, 3);
            m.add_triangle(3, 2, 4);
            m.add_triangle(3, 4, 5);
            p.add(Shape::mesh(m));
        };
        let arvores = |lista: &[Arvore], fator: f32| {
            for v in lista {
                let x = v.x - 40.0 - px * fator * (0.3 + v.k * 0.3);
                p.rect_filled(Rect::from_min_max(em(x - 3.0 - v.k, v.base - v.alt * 0.45), em(x + 3.0 + v.k, v.base + 40.0)), 0, a(v.tronco));
                for (dx, dy, rr) in v.copas {
                    p.circle_filled(em(x + dx, v.base + dy), rr * z, a(v.cor));
                }
                p.circle_filled(em(x, v.base - v.alt * 0.66), v.alt * 0.25 * z, a(v.cor));
            }
            // o chão de cada faixa
            for k in 0..2 {
                if let Some(v) = lista.iter().find(|v| v.k == k as f32) {
                    let base = v.base;
                    let mut pts = vec![em(0.0, H)];
                    let mut x = 0.0;
                    while x <= W {
                        pts.push(em(x, base + 6.0 + (x / 70.0 + k as f32).sin() * 5.0));
                        x += 20.0;
                    }
                    pts.push(em(W, H));
                    p.add(Shape::convex_polygon(pts, a(v.cor), Stroke::NONE));
                }
            }
        };
        match k {
            0 => {
                gradiente(hex(0xdfe9d9), hex(0xf2efe3), 0.6);
                p.circle_filled(em(300.0, 150.0), 200.0 * z, a(Color32::from_rgba_unmultiplied(255, 246, 214, 60)));
                p.circle_filled(em(300.0, 150.0), 110.0 * z, a(Color32::from_rgba_unmultiplied(255, 246, 214, 70)));
                // raios de luz que respiram devagar
                let luz = a(Color32::from_rgba_unmultiplied(255, 251, 232, ((0.10 + 0.05 * (t * 0.4).sin()) * 255.0) as u8));
                for i in 0..3 {
                    let i = i as f32;
                    let q = vec![em(250.0 + i * 60.0, 0.0), em(310.0 + i * 60.0, 0.0), em(120.0 + i * 90.0, H * 0.7), em(40.0 + i * 90.0, H * 0.7)];
                    p.add(Shape::convex_polygon(q, luz, Stroke::NONE));
                }
                arvores(&self.arvores[0], 1.0);
                for f in &self.folhas {
                    let x = f.x + (t * f.fr + f.fa).sin() * f.am - px * 0.8;
                    let ang = f.r + (t * f.fr * 1.3 + f.fa).sin() * 0.9;
                    folhinha(p, em(x, f.y), f.z * z, ang, a(f.cor));
                }
            }
            1 => {
                p.rect_filled(r, 0, a(hex(0xf7f4ec)));
                let mut y = 40.0;
                while y < H {
                    p.line_segment([em(0.0, y), em(W, y)], Stroke::new(1.0, a(hex(0xbcd0e2))));
                    y += 28.0;
                }
                p.line_segment([em(52.0 - px * 0.2, 0.0), em(52.0 - px * 0.2, H)], Stroke::new(1.2, a(hex(0xe5a7a2))));
                for m in &self.poeira {
                    let x = (m[0] + t * m[3] * 8.0) % W;
                    p.circle_filled(em(x, m[1] + (t * 0.5 + m[4]).sin() * 6.0), m[2] * z, a(Color32::from_rgba_unmultiplied(122, 106, 90, 51)));
                }
            }
            2 => {
                gradiente(hex(0xbfe0f0), hex(0xeef4ea), 0.65);
                for n in &self.nuvens {
                    let x = (n[0] + t * n[3]) % (W + 160.0) - 80.0 - px * 0.4;
                    for (dx, dy, rr) in [(0.0, 0.0, 22.0), (24.0, -10.0, 28.0), (52.0, 0.0, 20.0), (26.0, 6.0, 22.0)] {
                        p.circle_filled(em(x + dx * n[2], n[1] + dy * n[2]), rr * n[2] * z, a(Color32::WHITE));
                    }
                }
                arvores(&self.arvores[2], 0.8);
            }
            _ => {
                gradiente(hex(0x141d1a), hex(0x2b3b32), 0.7);
                for e in &self.estrelas {
                    let brilho = 0.25 + 0.35 * (0.5 + 0.5 * (t * e[2] + e[0]).sin());
                    p.rect_filled(Rect::from_min_size(em(e[0], e[1]), vec2(1.5, 1.5)), 0, a(Color32::WHITE.gamma_multiply(brilho)));
                }
                arvores(&self.arvores[3], 0.7);
                for v in &self.vagalumes {
                    let x = v[0] + (t * 0.3 + v[2]).sin() * 30.0 - px * 0.6;
                    let y = v[1] + (t * 0.23 + v[2]).cos() * 20.0;
                    let b = 0.5 + 0.5 * (t * 1.2 + v[2] * 3.0).sin();
                    for (raio, k) in [(14.0, 0.18), (8.0, 0.35), (3.0, 0.9)] {
                        p.circle_filled(em(x, y), raio * z, a(Color32::from_rgba_unmultiplied(226, 240, 160, (255.0 * k * b) as u8)));
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------ páginas

    fn pagina_banner(&mut self, ui: &mut Ui, c: Rect) {
        if self.banner.is_none() {
            self.banner = crate::galeria::banner(ui.ctx());
        }
        let Some(t) = &self.banner else { return };
        let [lw, lh] = t.resolution();
        let l = c.width() * 0.84;
        let tam = vec2(l, l * lh as f32 / lw as f32);
        let flutua = (self.t as f32 * 1.1).sin() * 6.0;
        let img = Rect::from_center_size(c.center() + vec2(0.0, flutua - 20.0), tam);
        ui.painter().image(t.id(), img, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    }

    fn pagina_desenho(&mut self, ui: &mut Ui, c: Rect) {
        let l = c.width() - 40.0;
        let papel = Rect::from_min_size(pos2(c.min.x + 20.0, c.min.y + 10.0), vec2(l, l * 420.0 / 600.0));
        let p = ui.painter();
        p.rect_filled(papel.translate(vec2(0.0, 4.0)), 18, Color32::from_black_alpha(30));
        p.rect_filled(papel, 18, Color32::WHITE);
        let esc = papel.width() / 600.0;
        let para_tela = |q: Pos2| papel.min + q.to_vec2() * esc;
        let resp = ui.interact(papel, Id::unique("intro_papel"), Sense::drag());
        if let Some(pos) = resp.interact_pointer_pos() {
            let q = pos2((pos.x - papel.min.x) / esc, (pos.y - papel.min.y) / esc);
            if resp.drag_started() || (resp.is_pointer_button_down_on() && !self.riscando) {
                if self.dica {
                    self.riscos.clear();
                    self.dica = false;
                }
                self.riscando = true;
                self.riscos.push(vec![q]);
            } else if self.riscando {
                if let Some(s) = self.riscos.last_mut() {
                    if s.last().is_none_or(|u| u.distance(q) > 1.5) {
                        s.push(q);
                    }
                }
            }
        }
        if self.riscando && !resp.is_pointer_button_down_on() && !resp.dragged() {
            self.riscando = false;
            self.solto = self.t;
        }
        // o desenho pula em 6 frames; enquanto se risca, fica parado no primeiro
        let k = if self.riscando || self.t - self.solto < 0.5 { 0 } else { (self.t * 10.0) as usize % 6 };
        let clip = p.with_clip_rect(papel.shrink(2.0));
        if !self.riscando {
            pinta_pulo(&clip, &self.riscos, (k + 5) % 6, &para_tela, esc, Color32::from_rgba_unmultiplied(143, 185, 150, 102));
        }
        pinta_pulo(&clip, &self.riscos, k, &para_tela, esc, hex(0x2b2b2b));
        // Limpar
        let limpar = Rect::from_min_size(papel.right_top() + vec2(-86.0, 8.0), vec2(78.0, 34.0));
        let rl = ui.interact(limpar, Id::unique("intro_limpar"), Sense::click());
        ui.painter().rect_filled(limpar, 17, PAINEL_CLARO.gamma_multiply(0.9));
        ui.painter().text(limpar.center(), Align2::CENTER_CENTER, t!("Limpar"), FontId::proportional(14.0), TEXTO);
        if rl.clicked() {
            self.riscos.clear();
            self.dica = false;
        }
        // a fileira de frames
        let fl = (papel.width() - 5.0 * 6.0) / 6.0;
        for i in 0..6 {
            let q = Rect::from_min_size(pos2(papel.min.x + i as f32 * (fl + 6.0), papel.max.y + 14.0), vec2(fl, fl * 50.0 / 72.0));
            ui.painter().rect_filled(q, 7, Color32::WHITE);
            let e = q.width() / 600.0;
            let mini = |v: Pos2| q.min + v.to_vec2() * e;
            pinta_pulo(&ui.painter().with_clip_rect(q), &self.riscos, i, &mini, e, hex(0x2b2b2b));
            if i == k {
                ui.painter().rect_stroke(q, 7, Stroke::new(2.5, DESTAQUE), egui::StrokeKind::Outside);
            }
        }
    }

    fn pagina_tween(&mut self, ui: &mut Ui, c: Rect) {
        let l = c.width() - 24.0;
        let area = Rect::from_min_size(pos2(c.min.x + 12.0, c.min.y), vec2(l, l * 440.0 / 640.0));
        let e = area.width() / 640.0;
        let tela = |q: Pos2| area.min + q.to_vec2() * e;
        let a = pos2(120.0, 330.0);
        let b = self.b;
        let suave = |u: f32| if u < 0.5 { 2.0 * u * u } else { 1.0 - 2.0 * (1.0 - u).powi(2) };
        let meio = |u: f32| {
            let s = suave(u);
            pos2(a.x + (b.x - a.x) * s, a.y + (b.y - a.y) * s - (s * std::f32::consts::PI).sin() * 70.0)
        };
        // puxar a estrela do fim
        let resp = ui.interact(Rect::from_center_size(tela(b), vec2(150.0, 150.0) * e), Id::unique("intro_estrela"), Sense::drag());
        if resp.dragged() {
            self.puxando = true;
            if let Some(pos) = resp.interact_pointer_pos() {
                self.b = pos2(((pos.x - area.min.x) / e).clamp(40.0, 600.0), ((pos.y - area.min.y) / e).clamp(40.0, 400.0));
            }
        } else {
            self.puxando = false;
        }
        let p = ui.painter();
        // o caminho tracejado
        let pts: Vec<Pos2> = (0..=40).map(|i| tela(meio(i as f32 / 40.0))).collect();
        for par in pts.chunks(2) {
            if let [x, y] = par {
                p.line_segment([*x, *y], Stroke::new(3.0, Color32::from_white_alpha(170)));
            }
        }
        for i in 1..11 {
            estrela(p, tela(meio(i as f32 / 11.0)), 30.0 * e, Color32::from_rgba_unmultiplied(244, 200, 74, 70), 0.28);
        }
        estrela(p, tela(a), 34.0 * e, hex(0xf4c84a), 1.0);
        estrela(p, tela(b), 34.0 * e, hex(0xf4c84a), 1.0);
        let t = self.t as f32;
        let u = if self.puxando { 1.0 } else { (t * 0.45) % 2.0 };
        let v = if u > 1.0 { 2.0 - u } else { u };
        estrela(p, tela(meio(v)), 40.0 * e, hex(0xffd75e), 1.0);
        p.circle_stroke(tela(b), (52.0 + (t * 3.0).sin() * 4.0) * e, Stroke::new(4.0 * e.max(0.6), Color32::WHITE));
        // a timeline: dois keyframes, os do meio feitos pelo app
        let n = 12;
        let lc = (area.width() - (n - 1) as f32 * 4.0) / n as f32;
        for i in 0..n {
            let q = Rect::from_min_size(pos2(area.min.x + i as f32 * (lc + 4.0), area.max.y + 16.0), vec2(lc, 24.0));
            let agora = !self.puxando && (v * 11.0).round() as usize == i;
            p.rect_filled(q, 5, if agora { DESTAQUE } else { Color32::from_white_alpha(150) });
            if i == 0 || i == n - 1 {
                p.circle_filled(q.center(), 5.0, LILAS);
            }
        }
    }
}

fn pagina_exportar(ui: &mut Ui, c: Rect) {
    let itens = [(Icone::Play, t!("Vídeo")), (Icone::Loop, t!("GIF")), (Icone::Symbols, t!("Spritesheet"))];
    let l = (c.width() - 32.0 - 2.0 * 12.0) / 3.0;
    for (i, (ic, nome)) in itens.into_iter().enumerate() {
        let q = Rect::from_min_size(pos2(c.min.x + 16.0 + i as f32 * (l + 12.0), c.center().y - l * 0.6), vec2(l, l * 1.15));
        ui.painter().rect_filled(q, 20, Color32::from_rgba_unmultiplied(255, 255, 255, 22));
        ui.painter().rect_stroke(q, 20, Stroke::new(1.0, Color32::from_white_alpha(40)), egui::StrokeKind::Inside);
        icones::desenhar(ui.painter(), icones::area(q.center() - vec2(0.0, 14.0), 36.0), ic, DESTAQUE);
        ui.painter().text(q.center() + vec2(0.0, 30.0), Align2::CENTER_CENTER, nome, FontId::proportional(15.0), Color32::WHITE);
    }
}

/// O rostinho que a página 2 já traz, para mostrar o pulo antes de a pessoa desenhar.
fn desenho_inicial() -> Vec<Vec<Pos2>> {
    let s: [&[(f32, f32)]; 4] = [
        &[(-26.0, 20.0), (-30.0, -6.0), (-14.0, -28.0), (12.0, -30.0), (30.0, -10.0), (28.0, 16.0), (6.0, 32.0), (-18.0, 30.0), (-26.0, 20.0)],
        &[(-12.0, -6.0), (-11.0, -2.0)],
        &[(10.0, -6.0), (11.0, -2.0)],
        &[(-12.0, 10.0), (0.0, 18.0), (12.0, 10.0)],
    ];
    s.iter().map(|v| v.iter().map(|&(x, y)| pos2(300.0 + x * 2.2, 300.0 + y * 2.2)).collect()).collect()
}

/// As 6 poses do pulo: (altura, estica x, estica y).
const POSES: [(f32, f32, f32); 6] = [(0.0, 1.0, 1.0), (-70.0, 0.96, 1.06), (-105.0, 1.0, 1.0), (-70.0, 0.96, 1.06), (0.0, 1.0, 1.0), (6.0, 1.16, 0.82)];

fn pinta_pulo(p: &egui::Painter, riscos: &[Vec<Pos2>], k: usize, para_tela: &dyn Fn(Pos2) -> Pos2, esc: f32, cor: Color32) {
    let base = riscos.iter().flatten().map(|q| q.y).fold(0.0f32, f32::max);
    let (y, sx, sy) = POSES[k];
    let mexe = |q: Pos2| para_tela(pos2(300.0 + (q.x - 300.0) * sx, base + y + (q.y - base) * sy));
    let st = Stroke::new((7.0 * esc).max(1.0), cor);
    for s in riscos {
        if s.len() == 1 {
            p.circle_filled(mexe(s[0]), st.width / 2.0, cor);
            continue;
        }
        p.add(Shape::Path(PathShape::line(s.iter().map(|&q| mexe(q)).collect(), st)));
        for &q in [s[0], *s.last().unwrap()].iter() {
            p.circle_filled(mexe(q), st.width / 2.0, cor);
        }
    }
}

fn folhinha(p: &egui::Painter, c: Pos2, z: f32, ang: f32, cor: Color32) {
    let (s, co) = ang.sin_cos();
    let gira = |v: Vec2| c + vec2(v.x * co - v.y * s, v.x * s + v.y * co) * z;
    let pts: Vec<Pos2> = (0..16)
        .map(|i| {
            let a = i as f32 / 16.0 * std::f32::consts::TAU;
            gira(vec2(a.cos() * 5.5, a.sin() * 9.0))
        })
        .collect();
    p.add(Shape::convex_polygon(pts, cor, Stroke::NONE));
    p.line_segment([gira(vec2(0.0, -8.0)), gira(vec2(0.0, 10.0))], Stroke::new(z.max(0.6), Color32::from_black_alpha(34)));
}

fn estrela(p: &egui::Painter, c: Pos2, r: f32, cor: Color32, alfa: f32) {
    let pts: Vec<Pos2> = (0..10)
        .map(|i| {
            let a = i as f32 / 10.0 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
            let q = if i % 2 == 1 { r * 0.45 } else { r };
            c + vec2(a.cos() * q, a.sin() * q)
        })
        .collect();
    // a estrela não é convexa: um leque a partir do centro
    let mut m = egui::Mesh::default();
    m.colored_vertex(c, cor);
    for &q in &pts {
        m.colored_vertex(q, cor);
    }
    for i in 0..10u32 {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % 10);
    }
    p.add(Shape::mesh(m));
    let mut fechado = pts.clone();
    fechado.push(pts[0]);
    p.add(Shape::Path(PathShape::line(fechado, Stroke::new((3.0 * r / 34.0).max(1.0), hex(0x3a3226).gamma_multiply(alfa)))));
}
