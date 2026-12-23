//! Mexer em vários frames de uma vez: a cena toda, ou os frames marcados na timeline.
//!
//! Enquanto a moldura laranja está na tela, nada do projeto muda: as camadas aparecem por uma
//! matriz. No OK, tudo é refeito uma vez só, sempre a partir do original, num passo do desfazer.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc};

use clipbook_nucleo::{aplicar, Caixa, Desenho, Mexida, Projeto, Retangulo};
use clipbook_render::{compor_reduzido, mexer_desenho, reducao, Cena};
use eframe::egui::{self, pos2, vec2, Align2, Color32, ColorImage, Id, Painter, Pos2, Rect, Sense, Shape, Stroke, TextureHandle, TextureOptions, Ui};

use super::simbolos::{folha, segmento};
use super::camera::angulo as angulo_de;
use super::Editor;
use crate::configuracoes::Layout;
use crate::icones::{self, Icone};
use crate::tema::*;

#[derive(Clone, Copy)]
enum Pega {
    Corpo([f64; 2]),
    Giro(f64),
    Tamanho(f64),
}

/// Os outros frames, bem fracos, numa imagem só.
struct Rastro {
    textura: TextureHandle,
    onde: Retangulo,
}

/// O projeto sendo refeito numa outra linha de trabalho.
struct Fazendo {
    quanto: Arc<AtomicU32>,
    parar: Arc<AtomicBool>,
    pronto: mpsc::Receiver<Option<Box<Projeto>>>,
}

pub(super) struct Mover {
    /// As camadas que vão (pelo id).
    vao: BTreeSet<u64>,
    /// Os frames marcados. `None` = entrou pela cena toda.
    marcados: Option<(u32, u32)>,
    todos: bool,
    s: Mexida,
    caixa: Option<Caixa>,
    pega: Option<(Pega, Mexida, Pos2)>,
    rastro: Option<Rastro>,
    camada: usize,
    fazendo: Option<Fazendo>,
}

impl Editor {
    /// Entra no modo. `faixa` = só estes frames, nestas camadas.
    pub(super) fn comecar_a_mover(&mut self, camadas: Option<BTreeSet<usize>>, faixa: Option<(u32, u32)>) {
        self.cancelar_inbetween();
        self.confirmar_selecao();
        self.soltar_simbolo();
        self.firmar_camera();
        self.cam.fechar();
        self.tw.fechar();
        self.parar_play();
        self.linhas.sair_de_selecionar();
        (self.painel_aberto, self.painel_camadas, self.simbolos.cartao, self.ficha) = (false, false, None, false);
        (self.fracao, self.folheando) = (0.0, None);
        self.audio_sel = usize::MAX;
        let vao = self.projeto.camadas.iter().enumerate().filter(|(i, c)| !c.travada && !c.background && camadas.as_ref().is_none_or(|v| v.contains(i))).map(|(_, c)| c.id).collect();
        self.mover = Some(Mover { vao, marcados: faixa, todos: faixa.is_none(), s: Mexida::nada([0.0; 2]), caixa: None, pega: None, rastro: None, camada: self.camada, fazendo: None });
        if self.layout == Layout::Avancado {
            self.abrir_linhas(true); // os nomes das camadas precisam estar à vista
        }
        self.refazer_a_moldura();
        if self.mover.as_ref().is_some_and(|m| m.vao.is_empty()) {
            self.mover = None;
            self.aviso_pendente = Some(t!("As camadas estão travadas. Destranque para mover.").into());
        } else if self.mover.as_ref().is_some_and(|m| m.caixa.is_none()) {
            self.mover = None;
            self.aviso_pendente = Some(t!("Não há nada desenhado nesses frames.").into());
        }
    }

    /// Está refazendo os desenhos: nada mais pode mudar.
    pub(super) fn movendo_agora(&self) -> bool {
        self.mover.as_ref().is_some_and(|m| m.fazendo.is_some())
    }

    /// `Some(vai?)` enquanto se mexe em vários frames.
    pub(super) fn vai_junto(&self, camada: usize) -> Option<bool> {
        Some(self.mover.as_ref()?.vao.contains(&self.projeto.camadas.get(camada)?.id))
    }

    /// Toque no nome da camada: vai junto ou fica.
    pub(super) fn trocar_quem_vai(&mut self, camada: usize) {
        if self.movendo_agora() || self.camada_bloqueada(camada) {
            return;
        }
        let id = self.projeto.camadas[camada].id;
        let Some(m) = &mut self.mover else { return };
        if !m.vao.remove(&id) {
            m.vao.insert(id);
        }
        self.refazer_a_moldura();
    }

    fn camadas_que_vao(&self) -> Vec<usize> {
        let Some(m) = &self.mover else { return Vec::new() };
        (0..self.projeto.camadas.len()).filter(|&c| m.vao.contains(&self.projeto.camadas[c].id)).collect()
    }

    fn faixa_do_mover(&self) -> (u32, u32) {
        let fim = self.projeto.duracao().max(1) - 1;
        match self.mover.as_ref().and_then(|m| m.marcados.filter(|_| !m.todos)) {
            Some((a, b)) => (a.min(fim), b.min(fim)),
            None => (0, fim),
        }
    }

    /// Os frames que vão, para a timeline pintar.
    pub(super) fn frames_do_mover(&self) -> Option<(u32, u32)> {
        self.mover.as_ref().map(|_| self.faixa_do_mover())
    }

    /// Mudou quem vai: a moldura cerca outra coisa.
    fn refazer_a_moldura(&mut self) {
        let caixa = self.projeto.caixa_de_varios(&self.camadas_que_vao(), self.faixa_do_mover());
        let Some(m) = &mut self.mover else { return };
        if let Some(c) = caixa.filter(|_| m.s.parada()) {
            m.s.o = [(c[0] + c[2]) / 2.0, (c[1] + c[3]) / 2.0];
        }
        (m.caixa, m.rastro) = (caixa, None);
        self.recompor = true;
    }

    /// As camadas levadas pela matriz, no frame que está na tela.
    pub(super) fn levadas_agora(&self) -> Option<(Vec<usize>, [f64; 6])> {
        let m = self.mover.as_ref().filter(|m| !m.s.parada())?;
        let (a, b) = self.faixa_do_mover();
        (a..=b).contains(&self.frame).then(|| (self.camadas_que_vao(), m.s.matriz()))
    }

    // ------------------------------------------------------------ canvas

    /// Os cantos, o centro, a bolinha do giro e o quadrado do tamanho, na tela.
    fn alcas_do_mover(&self, para_tela: &impl Fn([f32; 2]) -> Pos2) -> Option<([Pos2; 4], Pos2, Pos2, Pos2)> {
        let m = self.mover.as_ref()?;
        let c = m.caixa?;
        let mt = m.s.matriz();
        let tela = |p: [f64; 2]| para_tela(aplicar(&mt, p).map(|v| v as f32));
        let q = [[c[0], c[1]], [c[2], c[1]], [c[2], c[3]], [c[0], c[3]]].map(tela);
        let o = tela(m.s.o);
        let topo = q[0] + (q[1] - q[0]) / 2.0;
        let d = (topo - q[2] - (q[3] - q[2]) / 2.0).normalized();
        let d = if d.is_finite() { d } else { vec2(0.0, -1.0) };
        // sempre ao alcance do dedo, mesmo com a moldura maior que a tela
        let a = self.area_canvas.shrink(18.0);
        Some((q, o, a.clamp(topo + d * 28.0), a.clamp(q[2])))
    }

    pub(super) fn usar_mover(&mut self, ctx: &egui::Context, resp: &egui::Response, para_canvas: &impl Fn(Pos2) -> Pos2, para_tela: &impl Fn([f32; 2]) -> Pos2) {
        if self.movendo_agora() {
            return;
        }
        let Some((_, o, giro, canto)) = self.alcas_do_mover(para_tela) else {
            if resp.clicked() {
                self.aviso_pendente = Some(t!("Toque no nome de uma camada para ela ir junto").into());
            }
            return;
        };
        let Some(m) = &mut self.mover else { return };
        let no_canvas = |p: Pos2| {
            let c = para_canvas(p);
            [c.x as f64, c.y as f64]
        };
        if resp.drag_started() {
            let p = ctx.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos()).unwrap_or_default();
            let pega = if giro.distance(p) < 26.0 {
                Pega::Giro(angulo_de(o, p))
            } else if canto.distance(p) < 26.0 {
                Pega::Tamanho(o.distance(p).max(8.0) as f64)
            } else {
                Pega::Corpo(no_canvas(p))
            };
            m.pega = Some((pega, m.s, o));
        }
        let Some((pega, z, o)) = m.pega else { return };
        if let Some(p) = resp.interact_pointer_pos().filter(|_| resp.dragged()) {
            m.s = match pega {
                Pega::Corpo(q0) => {
                    let q = no_canvas(p);
                    let mut s = Mexida { d: [z.d[0] + q[0] - q0[0], z.d[1] + q[1] - q0[1]], ..z };
                    if s.so_anda() {
                        s.d = s.d.map(f64::round); // só arrastar não mexe em pixel nenhum
                    }
                    s
                }
                Pega::Giro(a0) => {
                    let d = angulo_de(o, p) - a0;
                    let r = z.rot + d - 360.0 * (d / 360.0).round();
                    let reto = (r / 90.0).round() * 90.0;
                    Mexida { rot: if (r - reto).abs() < 3.0 { reto } else { r }, ..z }
                }
                Pega::Tamanho(d0) => Mexida { k: (z.k * o.distance(p) as f64 / d0).clamp(0.1, 20.0), ..z },
            };
            self.recompor = true;
        } else {
            m.pega = None;
        }
    }

    pub(super) fn largar_mover(&mut self) {
        if let Some((_, z, _)) = self.mover.as_mut().and_then(|m| m.pega.take()) {
            self.mover.as_mut().unwrap().s = z;
            self.recompor = true;
        }
    }

    pub(super) fn desenhar_mover(&mut self, p: &Painter, para_tela: &impl Fn([f32; 2]) -> Pos2) {
        if self.tocando {
            return;
        }
        self.desenhar_rastro(p, para_tela);
        let Some((q, o, giro, canto)) = self.alcas_do_mover(para_tela) else { return };
        let topo = q[0] + (q[1] - q[0]) / 2.0;
        let v = [q[0], q[1], q[2], q[3], q[0]];
        p.extend(Shape::dashed_line(&v, Stroke::new(4.0, Color32::from_rgb(0x33, 0x22, 0x11)), 7.0, 4.0));
        p.extend(Shape::dashed_line(&v, Stroke::new(2.2, DESTAQUE), 7.0, 4.0));
        p.line_segment([topo, giro], Stroke::new(2.0, DESTAQUE));
        p.circle(giro, 11.0, DESTAQUE, Stroke::new(2.0, Color32::WHITE));
        icones::desenhar(p, icones::area(giro, 13.0), Icone::Giro, Color32::BLACK);
        let r = Rect::from_center_size(canto, vec2(19.0, 19.0));
        p.rect_filled(r, 4, DESTAQUE);
        p.rect_stroke(r, 4, Stroke::new(2.0, Color32::WHITE), egui::StrokeKind::Middle);
        p.circle(o, 4.0, Color32::WHITE, Stroke::new(2.0, Color32::from_rgb(0x11, 0x22, 0x33)));
        for (nome, onde) in [("mover giro", giro), ("mover tamanho", canto), ("mover centro", o)] {
            self.linhas.lugares.botoes.insert(nome, onde);
        }
    }

    /// Os outros frames que vão junto, bem fracos, para se ver o caminho inteiro.
    fn desenhar_rastro(&mut self, p: &Painter, para_tela: &impl Fn([f32; 2]) -> Pos2) {
        let Some(m) = &self.mover else { return };
        let Some(c) = m.caixa else { return };
        if m.rastro.is_none() {
            let (a, b) = self.faixa_do_mover();
            let quem = self.camadas_que_vao();
            let area = Retangulo::novo(c[0].floor() as i32 - 2, c[1].floor() as i32 - 2, c[2].ceil() as i32 + 2, c[3].ceil() as i32 + 2).cortar(&self.projeto.area());
            let n = reducao((area.largura().max(area.altura()) as f64 / 700.0).max(1.0)).max(1);
            let r = area.reduzido(n);
            if r.vazio() {
                return;
            }
            let mut soma = vec![0.0f32; r.pixels() as usize * 4];
            let passo = ((b - a + 1) as usize).div_ceil(8).max(1);
            for f in (a..=b).step_by(passo).filter(|f| *f != self.frame) {
                let cena = Cena { so: Some(&quem), fundo: false, cache: Some(&self.simbolos.cache), ..Cena::simples(&self.projeto, f) };
                for (s, d) in soma.chunks_exact_mut(4).zip(compor_reduzido(&cena, &r, n).chunks_exact(4)) {
                    let al = d[3] as f32 / 255.0 * 0.14;
                    for k in 0..3 {
                        s[k] = d[k] as f32 / 255.0 * al + s[k] * (1.0 - al);
                    }
                    s[3] = al + s[3] * (1.0 - al);
                }
            }
            let px: Vec<Color32> = soma.chunks_exact(4).map(|s| Color32::from_rgba_premultiplied((s[0] * 255.0) as u8, (s[1] * 255.0) as u8, (s[2] * 255.0) as u8, (s[3] * 255.0) as u8)).collect();
            let img = ColorImage::new([r.largura() as usize, r.altura() as usize], px);
            let textura = p.ctx().load_texture("rastro", img, TextureOptions::LINEAR);
            self.mover.as_mut().unwrap().rastro = Some(Rastro { textura, onde: r.ampliado(n) });
        }
        let m = self.mover.as_ref().unwrap();
        let Some(r) = &m.rastro else { return };
        let mt = m.s.matriz();
        let o = r.onde;
        let mut malha = egui::Mesh::with_texture(r.textura.id());
        for (c, uv) in [([o.x0, o.y0], [0.0, 0.0]), ([o.x1, o.y0], [1.0, 0.0]), ([o.x1, o.y1], [1.0, 1.0]), ([o.x0, o.y1], [0.0, 1.0])] {
            let q = aplicar(&mt, c.map(f64::from)).map(|v| v as f32);
            malha.vertices.push(egui::epaint::Vertex { pos: para_tela(q), uv: uv.into(), color: Color32::WHITE });
        }
        malha.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
        p.add(Shape::mesh(malha));
    }

    // ------------------------------------------------------------ barra e fim

    /// No lugar das ferramentas: Cancelar, que frames vão, e OK.
    pub(super) fn barra_do_mover(&mut self, ui: &mut Ui) {
        let (a, b) = self.mover.as_ref().and_then(|m| m.marcados).unwrap_or((0, 0));
        let Some(m) = &self.mover else { return };
        let (marcados, todos) = (m.marcados.is_some(), m.todos);
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 54.0), Sense::hover());
        let botao = |ui: &Ui, r: Rect, texto: &str, cheio: bool| {
            let resp = ui.interact(r, Id::unique(("barra do mover", texto)), Sense::click());
            ui.painter().rect_filled(r, 14, if cheio { DESTAQUE } else { PAINEL_CLARO });
            ui.painter().text(r.center(), Align2::CENTER_CENTER, texto, egui::FontId::proportional(15.0), if cheio { Color32::BLACK } else { TEXTO });
            resp.clicked()
        };
        let esq = Rect::from_center_size(pos2(area.min.x + 43.0, area.center().y), vec2(86.0, 44.0));
        let dir = Rect::from_center_size(pos2(area.max.x - 31.0, area.center().y), vec2(62.0, 44.0));
        let meio = Rect::from_min_max(pos2(esq.max.x + 8.0, area.center().y - 20.0), pos2(dir.min.x - 8.0, area.center().y + 20.0));
        let (cancelar, ok) = (botao(ui, esq, t!("Cancelar"), false), botao(ui, dir, "OK", true));
        let l = &mut self.linhas.lugares.botoes;
        (l.insert(t!("Cancelar"), esq.center()), l.insert("OK", dir.center()));
        if marcados {
            let texto: &'static str = t!("Marcados");
            let mut filho = ui.new_child(egui::UiBuilder::new().max_rect(meio));
            if let Some(k) = segmento(&mut filho, meio.width(), &[texto, t!("Todos")], todos as usize) {
                self.mover.as_mut().unwrap().todos = k == 1;
                self.refazer_a_moldura();
                self.aviso_pendente = Some(if k == 1 { t!("Todos os frames vão").into() } else { tf!("Vão os frames {} a {}", a + 1, b + 1) });
            }
        } else {
            ui.painter().text(meio.center(), Align2::CENTER_CENTER, t!("Mover todos os frames"), egui::FontId::proportional(14.5), TEXTO_FRACO);
        }
        if cancelar {
            self.cancelar_mover();
        } else if ok {
            self.aplicar_mover(ui.ctx());
        }
    }

    pub(super) fn cancelar_mover(&mut self) {
        if let Some(m) = self.mover.take() {
            if let Some(f) = &m.fazendo {
                f.parar.store(true, Ordering::Relaxed);
            }
            self.camada = m.camada.min(self.projeto.camadas.len() - 1);
            self.recompor = true;
        }
    }

    fn aplicar_mover(&mut self, ctx: &egui::Context) {
        self.parar_play();
        let quem = self.camadas_que_vao();
        let faixa = self.faixa_do_mover();
        let Some(m) = &mut self.mover else { return };
        if m.fazendo.is_some() {
            return;
        }
        if m.s.parada() || quem.is_empty() {
            return self.cancelar_mover();
        }
        let (s, faixa) = (m.s, m.marcados.filter(|_| !m.todos).map(|_| faixa));
        let (quanto, parar) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicBool::new(false)));
        let (tx, pronto) = mpsc::channel();
        m.fazendo = Some(Fazendo { quanto: quanto.clone(), parar: parar.clone(), pronto });
        // os pixels são compartilhados: copiar o projeto é barato
        let (mut p, ctx) = (Box::new(self.projeto.clone()), ctx.clone());
        std::thread::spawn(move || {
            let (area, mt) = (p.area(), s.matriz());
            let mut passar = |d: &Desenho, t: f32| {
                quanto.store((t * 1000.0) as u32, Ordering::Relaxed);
                ctx.request_repaint();
                (!parar.load(Ordering::Relaxed)).then(|| mexer_desenho(d, &mt, &area))
            };
            let feito = p.mexer_varios(&quem, faixa, &s, &mut passar);
            let _ = tx.send(feito.then_some(p));
            ctx.request_repaint();
        });
    }

    /// Espera os desenhos ficarem prontos, com o quanto já foi, e guarda tudo num passo só.
    pub(super) fn acompanhar_mover(&mut self, ctx: &egui::Context) {
        let Some(m) = &self.mover else { return };
        let Some(f) = &m.fazendo else { return };
        match f.pronto.try_recv() {
            Ok(Some(novo)) => {
                let n = self.camadas_que_vao().len();
                let (a, b) = self.faixa_do_mover();
                let camada = m.camada;
                self.mover = None;
                let novos: Vec<_> = novo.desenhos.keys().copied().filter(|id| !self.projeto.desenhos.contains_key(id)).collect();
                self.estrutura(self.agora, |p| {
                    let novo = *novo;
                    p.proximo_id = p.proximo_id.max(novo.proximo_id);
                    p.desenhos.extend(novo.desenhos.into_iter().filter(|(id, _)| novos.contains(id)));
                    p.camadas = novo.camadas;
                });
                for id in novos {
                    self.mudou_desenho(id, self.agora);
                }
                self.camada = camada.min(self.projeto.camadas.len() - 1);
                let frames = b - a + 1;
                self.aviso_pendente = Some(tf!("Pronto: {frames} {} em {n} {}, e um Desfazer volta tudo", if frames == 1 { "frame" } else { "frames" }, if n == 1 { t!("camada") } else { t!("camadas") }, frames = frames, n = n));
            }
            Ok(None) | Err(mpsc::TryRecvError::Disconnected) => {
                self.mover.as_mut().unwrap().fazendo = None;
                self.aviso_pendente = Some(t!("Não deu para mover. Nada mudou.").into());
            }
            Err(mpsc::TryRecvError::Empty) => {
                let t = f.quanto.load(Ordering::Relaxed) as f32 / 1000.0;
                let mut parou = false;
                folha(ctx, "movendo", false, |ui, largura| {
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new(t!("Movendo os frames")).size(17.0));
                    ui.add(egui::ProgressBar::new(t).desired_width(largura).fill(DESTAQUE));
                    parou = ui.add(egui::Button::new(t!("Cancelar")).min_size(vec2(largura, 44.0))).clicked();
                    false
                });
                ctx.request_repaint_after(std::time::Duration::from_millis(60));
                if parou {
                    self.cancelar_mover();
                }
            }
        }
    }

    // ------------------------------------------------------------ roteiro de teste

    pub fn ver_mover_teste(&self) -> String {
        let Some(m) = &self.mover else { return "sem mover".into() };
        format!("mover {:?} frames {:?} · d {:?} rot {:.1} k {:.2} · {}", self.camadas_que_vao(), self.faixa_do_mover(), m.s.d, m.s.rot, m.s.k, if m.fazendo.is_some() { "fazendo" } else { "" })
    }
}
