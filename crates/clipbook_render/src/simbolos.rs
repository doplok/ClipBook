//! Desenha as instâncias de symbols.
//!
//! Um frame do symbol é composto uma vez (a "fonte", recortada no que tem de desenhado) e depois
//! levado ao canvas pela conta inversa: para cada pixel da tela, de onde ele vem. As cores aqui
//! são pré-multiplicadas pelo alfa, senão as bordas ganhariam uma franja escura.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use clipbook_nucleo::{cantos, homografia, misturar_modo, Caixa, Celula, Desenho, Formato, Instancia, ModoMistura, Projeto, Retangulo, CANVAS_PARA_O_LADO, MAX_NIVEIS};

use crate::filtros;

/// Retângulo com sinal: x0, y0, x1, y1.
pub type Ret = [i32; 4];
/// Células da grade que leva um formato livre ao canvas.
const GRADE: usize = 32;
const LIMITE_FONTES: usize = 96 << 20;
const LIMITE_PRONTAS: usize = 64 << 20;

/// Pedaço de imagem pré-multiplicada com o lugar dela.
#[derive(Clone)]
pub struct Folha {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub px: Rc<Vec<u8>>,
}

impl Folha {
    fn vazia() -> Self {
        Self { x: 0, y: 0, w: 0, h: 0, px: Rc::new(Vec::new()) }
    }
    fn ret(&self) -> Ret {
        [self.x, self.y, self.x + self.w, self.y + self.h]
    }
    pub fn alfa(&self, x: i32, y: i32) -> u8 {
        if x < self.x || y < self.y || x >= self.x + self.w || y >= self.y + self.h { 0 } else { self.px[(((y - self.y) * self.w + x - self.x) * 4 + 3) as usize] }
    }
    /// Metade do tamanho (média de 2×2). O canto de cima fica no mesmo lugar.
    fn metade(&self) -> Self {
        let (w, h) = ((self.w + 1) / 2, (self.h + 1) / 2);
        let mut px = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let mut s = [0u32; 4];
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let (a, b) = (x * 2 + dx, y * 2 + dy);
                    if a < self.w && b < self.h {
                        let i = ((b * self.w + a) * 4) as usize;
                        (0..4).for_each(|c| s[c] += self.px[i + c] as u32);
                    }
                }
                let o = ((y * w + x) * 4) as usize;
                (0..4).for_each(|c| px[o + c] = ((s[c] + 2) / 4) as u8);
            }
        }
        Self { x: 0, y: 0, w, h, px: Rc::new(px) }
    }
}

/// Um frame do symbol, com versões menores para quando ele aparece reduzido. Num symbol enorme,
/// a primeira já é reduzida (o segundo número diz quantas vezes à metade).
struct Fonte(Vec<Folha>, u8);

/// Maior frame de symbol guardado no tamanho original, em pixels.
const MAIOR_FONTE: f64 = 16_000_000.0;

#[derive(Default)]
struct Guardado {
    /// symbol, frame de dentro e o que os Clipes dele mostram
    fontes: HashMap<(u64, u32, u64), Rc<Fonte>>,
    peso_fontes: usize,
    prontas: HashMap<u64, Folha>,
    peso_prontas: usize,
    caixas: HashMap<u64, Option<Caixa>>,
}

/// O que já foi calculado dos symbols. Precisa de [`Cache::limpar`] quando um symbol muda; mexer
/// nas instâncias não precisa.
#[derive(Default)]
pub struct Cache(RefCell<Guardado>);

fn por_instancia(h: &mut impl Hasher, i: &Instancia) {
    fn formato(h: &mut impl Hasher, f: &Option<Formato>) {
        match f {
            None => 0u8.hash(h),
            Some(Formato::Mistura { a, b, e }) => {
                3u8.hash(h);
                e.to_bits().hash(h);
                formato(h, &a.as_deref().cloned());
                formato(h, &b.as_deref().cloned());
            }
            Some(f) => {
                (if matches!(f, Formato::Malha { .. }) { 2u8 } else { 1 }).hash(h);
                f.caixa().unwrap_or_default().iter().chain(f.pontos().iter().flatten()).for_each(|v| v.to_bits().hash(h));
            }
        }
    }
    i.simbolo.hash(h);
    for v in [i.p[0], i.p[1], i.c[0], i.c[1], i.rot, i.sx, i.sy, i.inc] {
        v.to_bits().hash(h);
    }
    formato(h, &i.formato);
    if !i.cor.neutra() {
        let c = &i.cor;
        c.tinta.hash(h);
        [c.brilho, c.forca, c.saturacao].iter().chain(&c.canais).chain(&c.soma).for_each(|v| v.to_bits().hash(h));
    }
    if i.filtros.algum() {
        let (s, d, b) = (&i.filtros.sombra, &i.filtros.desfoque, &i.filtros.brilho);
        (s.ligada, d.ligado, b.ligado, s.cor, b.cor, s.so_ela).hash(h);
        [s.distancia, s.angulo, s.suavidade, s.forca, d.tamanho, b.tamanho, b.forca].iter().for_each(|v| v.to_bits().hash(h));
    }
}

/// O frame de dentro que a instância mostra depois de `andou` frames na tela.
pub fn quadro(p: &Projeto, i: &Instancia, andou: u32) -> u32 {
    i.quadro(p.simbolo(i.simbolo).map_or(1, |s| s.duracao()), andou)
}

/// Número que muda quando muda o que os symbols da célula mostram.
pub fn chave(p: &Projeto, cel: &Celula, andou: u32) -> u64 {
    let mut h = DefaultHasher::new();
    for i in &cel.simbolos {
        por_instancia(&mut h, i);
        i.opacidade.to_bits().hash(&mut h);
        let q = quadro(p, i, andou);
        (q, clipes(p, i, q)).hash(&mut h);
    }
    h.finish()
}

/// Muda quando muda o que os Clipes de dentro da instância mostram (0 = não tem nenhum).
pub fn clipes(p: &Projeto, i: &Instancia, quadro: u32) -> u64 {
    if p.tem_clipe_dentro(i.simbolo) { p.estado_dos_clipes(i.simbolo, &i.tempos(quadro)) } else { 0 }
}

/// Muda quando muda a imagem das instâncias, sem olhar o frame de dentro.
pub(crate) fn chave_da_imagem(cel: &Celula) -> u64 {
    let mut h = DefaultHasher::new();
    cel.simbolos.iter().for_each(|i| por_instancia(&mut h, i));
    h.finish()
}

impl Cache {
    pub fn limpar(&self) {
        *self.0.borrow_mut() = Guardado::default();
    }

    /// Retângulo de tudo o que o symbol mostra (todos os frames), em pixels de dentro dele.
    pub fn caixa(&self, p: &Projeto, id: u64) -> Option<Caixa> {
        if let Some(c) = self.0.borrow().caixas.get(&id) {
            return *c;
        }
        let c = p.caixa_do_simbolo(id);
        self.0.borrow_mut().caixas.insert(id, c);
        c
    }

    fn fonte(&self, p: &Projeto, i: &Instancia, quadro: u32, estado: u64, nivel: usize) -> Rc<Fonte> {
        let k = (i.simbolo, quadro, estado);
        if let Some(f) = self.0.borrow().fontes.get(&k) {
            return f.clone();
        }
        let f = Rc::new(self.compor_fonte(p, i.simbolo, &i.tempos(quadro), nivel).unwrap_or(Fonte(Vec::new(), 0)));
        let peso: usize = f.0.iter().map(|f| f.px.len()).sum();
        let mut g = self.0.borrow_mut();
        if g.peso_fontes + peso > LIMITE_FONTES {
            g.fontes.clear();
            g.peso_fontes = 0;
        }
        g.peso_fontes += peso;
        g.fontes.insert(k, f.clone());
        f
    }

    fn compor_fonte(&self, p: &Projeto, id: u64, tempos: &[u32], nivel: usize) -> Option<Fonte> {
        if nivel > MAX_NIVEIS {
            return None;
        }
        let s = p.simbolo(id)?;
        let visiveis: Vec<_> = (0..s.camadas.len()).filter(|&c| s.camadas[c].visivel).filter_map(|c| p.celula_viva_dentro(&s.camadas, c, tempos).map(|(cel, t)| (c, cel, t))).collect();
        let c = visiveis.iter().fold(None, |r, (_, cel, _)| clipbook_nucleo::unir(r, p.caixa_pintada(cel)))?;
        // com a câmera, um symbol pode ser um cenário inteiro; sem ela, um canvas para cada lado
        let lados = if p.camera.is_some() { CANVAS_PARA_O_LADO as f64 } else { 1.0 };
        let (w, h) = (p.largura as f64 * lados, p.altura as f64 * lados);
        let c = [c[0].max(-w), c[1].max(-h), c[2].min(w + p.largura as f64), c[3].min(h + p.altura as f64)];
        let mut red = 0u8;
        while (c[2] - c[0]) * (c[3] - c[1]) / 4f64.powi(red as i32) > MAIOR_FONTE && red < clipbook_nucleo::MAX_REDUCAO {
            red += 1;
        }
        // uma borda transparente de 1 px deixa o contorno liso
        let k = (1 << red) as f64;
        let r: Ret = [(c[0] / k).floor() as i32 - 1, (c[1] / k).floor() as i32 - 1, (c[2] / k).ceil() as i32 + 1, (c[3] / k).ceil() as i32 + 1];
        if r[2] <= r[0] || r[3] <= r[1] {
            return None;
        }
        let mut px = vec![0u8; ((r[2] - r[0]) * (r[3] - r[1]) * 4) as usize];
        let ctx = Ctx { p, cache: self, nivel, red };
        let viva = |c: usize| visiveis.iter().find(|v| v.0 == c).map(|(_, cel, t)| (&**cel, *t));
        let mut pintar = |out: &mut [u8], quais: &[usize]| {
            for (c, (cel, t)) in quais.iter().filter_map(|&c| Some((c, viva(c)?))) {
                ctx.celula(out, &r, cel, t, s.camadas[c].opacidade, None, s.camadas[c].modo, None);
            }
        };
        let mut forma = |m: usize| {
            let mut px = vec![0u8; ((r[2] - r[0]) * (r[3] - r[1]) * 4) as usize];
            if let Some((cel, t)) = viva(m) {
                ctx.celula(&mut px, &r, cel, t, 1.0, None, ModoMistura::Normal, None);
            }
            px.chunks_exact(4).map(|q| q[3]).collect()
        };
        crate::camadas::empilhar(&s.camadas, &mut px, &r, &|_| true, None, &mut pintar, &mut forma);
        multiplicar(&mut px);
        let mut v = vec![Folha { x: r[0], y: r[1], w: r[2] - r[0], h: r[3] - r[1], px: Rc::new(px) }];
        while v.len() < 7 && v.last().is_some_and(|f| f.w.min(f.h) > 8) {
            v.push(v.last().unwrap().metade());
        }
        Some(Fonte(v, red))
    }

    /// A instância pronta no canvas, dentro de `limites`. `escala` encolhe o canvas (miniaturas).
    pub fn folha(&self, p: &Projeto, i: &Instancia, quadro: u32, escala: f64, limites: Ret) -> Folha {
        self.folha_no_nivel(p, i, quadro, escala, limites, 1)
    }

    fn folha_no_nivel(&self, p: &Projeto, i: &Instancia, quadro: u32, escala: f64, limites: Ret, nivel: usize) -> Folha {
        let mut h = DefaultHasher::new();
        por_instancia(&mut h, i);
        let estado = clipes(p, i, quadro);
        (quadro, estado, escala.to_bits(), limites).hash(&mut h);
        let k = h.finish();
        if let Some(f) = self.0.borrow().prontas.get(&k) {
            return f.clone();
        }
        let fonte = self.fonte(p, i, quadro, estado, nivel);
        let f = if i.cor.neutra() && !i.filtros.algum() {
            levar(&fonte, i, escala, limites)
        } else {
            // o que está fora dos limites também pode fazer sombra aqui dentro
            let g = filtros::folga(&i.filtros, escala);
            let f = levar(&fonte, i, escala, [limites[0] - g, limites[1] - g, limites[2] + g, limites[3] + g]);
            let r = [(f.x - g).max(limites[0]), (f.y - g).max(limites[1]), (f.x + f.w + g).min(limites[2]), (f.y + f.h + g).min(limites[3])];
            if f.px.is_empty() || r[2] <= r[0] || r[3] <= r[1] {
                Folha::vazia()
            } else {
                Folha { x: r[0], y: r[1], w: r[2] - r[0], h: r[3] - r[1], px: Rc::new(filtros::aplicar(&f.px, &f.ret(), &r, &i.cor, &i.filtros, escala)) }
            }
        };
        let mut g = self.0.borrow_mut();
        if g.peso_prontas + f.px.len() > LIMITE_PRONTAS {
            g.prontas.clear();
            g.peso_prontas = 0;
        }
        g.peso_prontas += f.px.len();
        g.prontas.insert(k, f.clone());
        f
    }

    /// Tem alguma coisa do symbol a até `raio` pixels do ponto?
    pub fn toca(&self, p: &Projeto, i: &Instancia, quadro: u32, ponto: [f64; 2], raio: f64) -> bool {
        // o toque é no desenho, não na sombra dele
        let i = &Instancia { cor: Default::default(), filtros: Default::default(), ..i.clone() };
        let perto = ponto.map(|v| v.floor() as i32);
        let f = self.folha(p, i, quadro, 1.0, janela(&[perto[0] - 64, perto[1] - 64, perto[0] + 64, perto[1] + 64]));
        let (x, y, r) = (ponto[0].floor() as i32, ponto[1].floor() as i32, raio.ceil() as i32);
        (-r..=r).any(|dy| (-r..=r).any(|dx| dx * dx + dy * dy <= r * r && f.alfa(x + dx, y + dy) > 20))
    }
}

pub fn canvas(p: &Projeto) -> Ret {
    [0, 0, p.largura as i32, p.altura as i32]
}

/// Retângulo maior, com os lados em múltiplos de 1024: pedaços vizinhos usam a mesma folha guardada.
fn janela(r: &Ret) -> Ret {
    [r[0] & !1023, r[1] & !1023, (r[2] + 1023) & !1023, (r[3] + 1023) & !1023]
}

pub(crate) fn multiplicar(px: &mut [u8]) {
    for q in px.chunks_exact_mut(4).filter(|q| q[3] < 255) {
        let a = q[3] as u32;
        (0..3).for_each(|c| q[c] = ((q[c] as u32 * a + 127) / 255) as u8);
    }
}

/// Volta para alfa não pré-multiplicado.
pub fn separar(q: [u8; 4]) -> [u8; 4] {
    let a = q[3] as u32;
    if a == 0 || a == 255 {
        return q;
    }
    let f = |v: u8| ((v as u32 * 255 + a / 2) / a).min(255) as u8;
    [f(q[0]), f(q[1]), f(q[2]), q[3]]
}

// ------------------------------------------------------------------ do symbol para o canvas

type M3 = [f64; 9];

fn vezes(a: &M3, b: &M3) -> M3 {
    std::array::from_fn(|i| (0..3).map(|k| a[i / 3 * 3 + k] * b[k * 3 + i % 3]).sum())
}

fn inversa(m: &M3) -> Option<M3> {
    let c = |a: usize, b: usize, d: usize, e: usize| m[a] * m[b] - m[d] * m[e];
    let adj = [c(4, 8, 5, 7), c(2, 7, 1, 8), c(1, 5, 2, 4), c(5, 6, 3, 8), c(0, 8, 2, 6), c(2, 3, 0, 5), c(3, 7, 4, 6), c(1, 6, 0, 7), c(0, 4, 1, 3)];
    let det = m[0] * adj[0] + m[1] * adj[3] + m[2] * adj[6];
    (det.abs() > 1e-12 && det.is_finite()).then(|| adj.map(|v| v / det))
}

fn levar(fonte: &Fonte, i: &Instancia, escala: f64, limites: Ret) -> Folha {
    let Some(f) = fonte.0.first() else { return Folha::vazia() };
    let m = i.matriz();
    // sem giro nem tamanho, num lugar inteiro: é só mudar a folha de lugar
    let grande = (1u32 << fonte.1) as f64;
    if escala == 1.0 && fonte.1 == 0 && i.formato.is_none() && [m[0], m[1], m[2], m[3]] == [1.0, 0.0, 0.0, 1.0] {
        let d = [m[4].round(), m[5].round()];
        if (m[4] - d[0]).abs() < 1e-6 && (m[5] - d[1]).abs() < 1e-6 && d[0].abs() < 1e6 && d[1].abs() < 1e6 {
            return Folha { x: f.x + d[0] as i32, y: f.y + d[1] as i32, ..f.clone() };
        }
    }
    let borda: Caixa = f.ret().map(|v| v as f64 * grande);
    let no_canvas = |q: [f64; 2]| i.em(q).map(|v| v * escala);
    let matriz = match &i.formato {
        None => Some([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]),
        Some(Formato::Perspectiva { caixa, p }) => {
            let h = homografia(p);
            let (l, a) = ((caixa[2] - caixa[0]).max(1e-6), (caixa[3] - caixa[1]).max(1e-6));
            Some(vezes(&[h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7], 1.0], &[1.0 / l, 0.0, -caixa[0] / l, 0.0, 1.0 / a, -caixa[1] / a, 0.0, 0.0, 1.0]))
        }
        _ => None,
    }
    .map(|f| vezes(&[m[0] * escala, m[2] * escala, m[4] * escala, m[1] * escala, m[3] * escala, m[5] * escala, 0.0, 0.0, 1.0], &f));
    // onde pode aparecer
    let pontos: Vec<[f64; 2]> = match matriz {
        Some(_) => cantos(&borda).into_iter().map(no_canvas).collect(),
        None => (0..=GRADE).flat_map(|y| (0..=GRADE).map(move |x| (x, y))).map(|(x, y)| no_canvas(na_grade(&borda, x, y))).collect(),
    };
    if pontos.iter().flatten().any(|v| !v.is_finite()) {
        return Folha::vazia();
    }
    let lado = |c: usize, maior: bool| pontos.iter().map(|p| p[c]).fold(if maior { f64::MIN } else { f64::MAX }, |a, b| if maior { a.max(b) } else { a.min(b) });
    let r = [
        (lado(0, false).floor() - 1.0).max(limites[0] as f64) as i32,
        (lado(1, false).floor() - 1.0).max(limites[1] as f64) as i32,
        (lado(0, true).ceil() + 1.0).min(limites[2] as f64) as i32,
        (lado(1, true).ceil() + 1.0).min(limites[3] as f64) as i32,
    ];
    if r[2] <= r[0] || r[3] <= r[1] {
        return Folha::vazia();
    }
    let mut px = vec![0u8; ((r[2] - r[0]) * (r[3] - r[1]) * 4) as usize];
    // quantos pixels do symbol cabem em um do canvas, para escolher a versão reduzida
    let nivel = |passo: f64| if passo.is_finite() { ((passo / grande).max(1.0).log2().round() as usize).min(fonte.0.len() - 1) } else { 0 };
    let da_folha = |n: usize| {
        let k = 1.0 / (1u32 << n) as f64;
        [k / grande, 0.0, -f.x as f64 * k - 0.5, 0.0, k / grande, -f.y as f64 * k - 0.5, 0.0, 0.0, 1.0]
    };
    match matriz {
        Some(m) => {
            let Some(inv) = inversa(&m) else { return Folha::vazia() };
            let (cx, cy) = ((r[0] + r[2]) as f64 / 2.0, (r[1] + r[3]) as f64 / 2.0);
            let k = (inv[6] * cx + inv[7] * cy + inv[8]).abs().max(1e-6);
            // área de um pixel do canvas, no centro
            let det = inv[0] * (inv[4] * inv[8] - inv[5] * inv[7]) - inv[1] * (inv[3] * inv[8] - inv[5] * inv[6]) + inv[2] * (inv[3] * inv[7] - inv[4] * inv[6]);
            let n = nivel((det.abs() / (k * k * k)).sqrt());
            varrer(&fonte.0[n], &vezes(&da_folha(n), &inv), &mut px, &r);
        }
        None => {
            let area: f64 = celulas().map(|c| c.map(|k| pontos[k])).map(|[a, b, c, d]| (cruz(a, b, c) + cruz(a, c, d)).abs() / 2.0).sum();
            let n = nivel(((f.w as f64 * f.h as f64) / area.max(1.0)).sqrt() * grande);
            let k = da_folha(n);
            let cantos_f = |i: usize| {
                let q = na_grade(&borda, i % (GRADE + 1), i / (GRADE + 1));
                [q[0] * k[0] + k[2], q[1] * k[4] + k[5]]
            };
            let img = fonte.0[n].imagem();
            em_faixas(&mut px, &r, |px, r| {
                for [a, b, c, d] in celulas() {
                    for t in [[a, b, c], [a, c, d]] {
                        triangulo(&img, t.map(|i| pontos[i]), t.map(cantos_f), px, r);
                    }
                }
            });
        }
    }
    Folha { x: r[0], y: r[1], w: r[2] - r[0], h: r[3] - r[1], px: Rc::new(px) }
}

fn na_grade(b: &Caixa, x: usize, y: usize) -> [f64; 2] {
    let g = GRADE as f64;
    [b[0] + (b[2] - b[0]) * x as f64 / g, b[1] + (b[3] - b[1]) * y as f64 / g]
}

/// Os 4 cantos (índices na grade) de cada célula.
fn celulas() -> impl Iterator<Item = [usize; 4]> {
    let l = GRADE + 1;
    (0..GRADE * GRADE).map(move |i| {
        let k = i / GRADE * l + i % GRADE;
        [k, k + 1, k + l + 1, k + l]
    })
}

fn cruz(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// Uma folha para ler de várias threads.
#[derive(Clone, Copy)]
pub(crate) struct Imagem<'a> {
    pub w: i32,
    pub h: i32,
    pub px: &'a [u8],
}

impl Folha {
    fn imagem(&self) -> Imagem<'_> {
        Imagem { w: self.w, h: self.h, px: &self.px }
    }
}

#[inline(always)]
fn quatro(px: &[u8], i: usize) -> [u32; 4] {
    let q: [u8; 4] = px[i..i + 4].try_into().unwrap();
    q.map(u32::from)
}

/// Cor entre os 4 pixels vizinhos. Fora da folha é transparente.
#[inline(always)]
fn amostra(f: &Imagem, u: f64, v: f64) -> Option<[u8; 4]> {
    if !(u > -1.0 && v > -1.0 && u < f.w as f64 && v < f.h as f64) {
        return None;
    }
    misturadas(f, ((u + 1.0) * 256.0) as i32 - 256, ((v + 1.0) * 256.0) as i32 - 256)
}

/// Como [`amostra`], com o lugar em 1/256 de pixel.
#[inline(always)]
pub(crate) fn misturadas(f: &Imagem, u: i32, v: i32) -> Option<[u8; 4]> {
    let (xi, yi, fx, fy) = (u >> 8, v >> 8, (u & 255) as u32, (v & 255) as u32);
    let [a, b, c, d] = if xi >= 0 && yi >= 0 && xi + 1 < f.w && yi + 1 < f.h {
        let (i, l) = ((yi * f.w + xi) as usize * 4, f.w as usize * 4);
        let (de_cima, de_baixo): ([u8; 8], [u8; 8]) = (f.px[i..i + 8].try_into().unwrap(), f.px[i + l..i + l + 8].try_into().unwrap());
        let (s, z) = (u64::from_ne_bytes(de_cima), u64::from_ne_bytes(de_baixo));
        // dentro de uma cor lisa, ou no vazio, não há o que misturar
        if s == z && (s >> 32) as u32 == s as u32 {
            return (de_cima[3] > 0).then(|| [de_cima[0], de_cima[1], de_cima[2], de_cima[3]]);
        }
        [quatro(&de_cima, 0), quatro(&de_cima, 4), quatro(&de_baixo, 0), quatro(&de_baixo, 4)]
    } else {
        let em = |x: i32, y: i32| if x < 0 || y < 0 || x >= f.w || y >= f.h { [0; 4] } else { quatro(f.px, ((y * f.w + x) * 4) as usize) };
        [em(xi, yi), em(xi + 1, yi), em(xi, yi + 1), em(xi + 1, yi + 1)]
    };
    if a[3] | b[3] | c[3] | d[3] == 0 {
        return None;
    }
    Some(std::array::from_fn(|n| (((a[n] * (256 - fx) + b[n] * fx) * (256 - fy) + (c[n] * (256 - fx) + d[n] * fx) * fy + 32768) >> 16) as u8))
}

/// Divide as linhas de `r` entre os núcleos quando a área compensa.
pub(crate) fn em_faixas(px: &mut [u8], r: &Ret, f: impl Fn(&mut [u8], &Ret) + Sync) {
    let (w, h) = ((r[2] - r[0]) as usize, (r[3] - r[1]) as usize);
    let n = (w * h / 60_000).clamp(1, 4).min(std::thread::available_parallelism().map_or(1, |n| n.get()));
    if n == 1 {
        return f(px, r);
    }
    let linhas = h.div_ceil(n);
    std::thread::scope(|s| {
        for (k, faixa) in px.chunks_mut(linhas * w * 4).enumerate() {
            let f = &f;
            let y0 = r[1] + (k * linhas) as i32;
            let ret = [r[0], y0, r[2], y0 + (faixa.len() / (w * 4)) as i32];
            s.spawn(move || f(faixa, &ret));
        }
    });
}

/// Preenche `r` com a folha, pela matriz que leva do canvas à folha.
pub(crate) fn varrer(f: &Folha, m: &M3, px: &mut [u8], r: &Ret) {
    let f = f.imagem();
    em_faixas(px, r, |px, r| if m[6] == 0.0 && m[7] == 0.0 { varrer_reto(&f, &m.map(|v| v / m[8]), px, r) } else { varrer_perspectiva(&f, m, px, r) });
}

/// Sem perspectiva: cada linha anda em passos iguais, e dá para saber onde ela entra e sai.
fn varrer_reto(f: &Imagem, m: &M3, px: &mut [u8], r: &Ret) {
    let w = (r[2] - r[0]) as usize;
    const UM: f64 = (1i64 << 32) as f64;
    for (linha, y) in px.chunks_exact_mut(w * 4).zip(r[1]..r[3]) {
        let (x0, y) = (r[0] as f64 + 0.5, y as f64 + 0.5);
        let (u0, v0) = (m[0] * x0 + m[1] * y + m[2], m[3] * x0 + m[4] * y + m[5]);
        let (mut de, mut ate) = (0.0f64, w as f64);
        for (o, d, max) in [(u0, m[0], f.w as f64), (v0, m[3], f.h as f64)] {
            if d.abs() < 1e-12 {
                if o <= -1.0 || o >= max {
                    ate = 0.0;
                }
            } else {
                let (a, b) = ((-1.0 - o) / d, (max - o) / d);
                de = de.max(a.min(b));
                ate = ate.min(a.max(b) + 1.0);
            }
        }
        let (de, ate) = (de.ceil() as usize, ate.ceil().max(0.0) as usize);
        if de >= ate {
            continue;
        }
        let fixo = |v: f64| (v * UM) as i64;
        let (du, dv) = (fixo(m[0]), fixo(m[3]));
        let (mut u, mut v) = (fixo(u0 + m[0] * de as f64), fixo(v0 + m[3] * de as f64));
        for q in linha[de * 4..ate * 4].chunks_exact_mut(4) {
            if let Some(cor) = misturadas(f, (u >> 24) as i32, (v >> 24) as i32) {
                q.copy_from_slice(&cor);
            }
            u += du;
            v += dv;
        }
    }
}

fn varrer_perspectiva(f: &Imagem, m: &M3, px: &mut [u8], r: &Ret) {
    let x0 = r[0] as f64 + 0.5;
    for (linha, y) in px.chunks_exact_mut(((r[2] - r[0]) * 4) as usize).zip(r[1]..r[3]) {
        let y = y as f64 + 0.5;
        let (mut a, mut b, mut c) = (m[0] * x0 + m[1] * y + m[2], m[3] * x0 + m[4] * y + m[5], m[6] * x0 + m[7] * y + m[8]);
        for q in linha.chunks_exact_mut(4) {
            // atrás de quem olha não aparece
            if c > 1e-9 {
                let k = 1.0 / c;
                if let Some(cor) = amostra(f, a * k, b * k) {
                    q.copy_from_slice(&cor);
                }
            }
            a += m[0];
            b += m[3];
            c += m[6];
        }
    }
}

fn triangulo(f: &Imagem, t: [[f64; 2]; 3], uv: [[f64; 2]; 3], px: &mut [u8], r: &Ret) {
    let area = cruz(t[0], t[1], t[2]);
    if area.abs() < 1e-9 {
        return;
    }
    let min = |c: usize| t[0][c].min(t[1][c]).min(t[2][c]);
    let max = |c: usize| t[0][c].max(t[1][c]).max(t[2][c]);
    let (x0, x1) = ((min(0) - 0.5).ceil().max(r[0] as f64) as i32, (max(0) - 0.5).floor().min(r[2] as f64 - 1.0) as i32);
    let (y0, y1) = ((min(1) - 0.5).ceil().max(r[1] as f64) as i32, (max(1) - 0.5).floor().min(r[3] as f64 - 1.0) as i32);
    if x1 < x0 {
        return;
    }
    // pesos dos cantos 0 e 1: quanto mudam a cada pixel para o lado
    let (da, db) = ((t[1][1] - t[2][1]) / area, (t[2][1] - t[0][1]) / area);
    let em = |k: usize, a: f64, b: f64| uv[0][k] * a + uv[1][k] * b + uv[2][k] * (1.0 - a - b);
    let (du, dv) = (em(0, da, db) - em(0, 0.0, 0.0), em(1, da, db) - em(1, 0.0, 0.0));
    for y in y0..=y1 {
        let q = [x0 as f64 + 0.5, y as f64 + 0.5];
        let (mut a, mut b) = (cruz(t[1], t[2], q) / area, cruz(t[2], t[0], q) / area);
        let (mut u, mut v) = (em(0, a, b), em(1, a, b));
        let i = (((y - r[1]) * (r[2] - r[0]) + x0 - r[0]) * 4) as usize;
        for q in px[i..i + (x1 - x0 + 1) as usize * 4].chunks_exact_mut(4) {
            if a >= -1e-7 && b >= -1e-7 && a + b <= 1.0 + 1e-7 {
                if let Some(cor) = amostra(f, u, v) {
                    // numa dobra, o pedaço de cima cobre; a borda lisa dele não fura o de baixo
                    if cor[3] >= q[3] {
                        q.copy_from_slice(&cor);
                    }
                }
            }
            a += da;
            b += db;
            u += du;
            v += dv;
        }
    }
}

// ------------------------------------------------------------------ mistura na cena

#[derive(Clone, Copy)]
pub(crate) struct Ctx<'a> {
    pub p: &'a Projeto,
    pub cache: &'a Cache,
    pub nivel: usize,
    /// Quantas vezes a imagem está reduzida à metade.
    pub red: u8,
}

impl Ctx<'_> {
    /// Põe uma célula (desenho, traço ao vivo e symbols) em `out`, que cobre `r`. Com mais de uma
    /// coisa, elas se juntam antes: opacidade e modo valem para a camada inteira.
    #[allow(clippy::too_many_arguments)]
    pub fn celula(&self, out: &mut [u8], r: &Ret, cel: &Celula, andou: u32, opacidade: f32, tinta: Option<[u8; 3]>, modo: ModoMistura, previa: Option<(crate::Previa, Option<Retangulo>)>) {
        let n = self.red;
        let desenho = cel.imagem().and_then(|(id, desl)| Some((self.p.desenhos.get(&id)?, desl)));
        if cel.simbolos.is_empty() && previa.is_none() {
            if let Some(d) = desenho {
                crate::copiar_sobre(out, r, n, d, opacidade, tinta, modo);
            }
            return;
        }
        let no_canvas = n == 0 && crate::ret(&canvas(self.p)).cobre(&crate::ret(r));
        let limites = match self.nivel {
            0 if no_canvas => canvas(self.p),
            0 => janela(r),
            _ => *r,
        };
        let folhas: Vec<(Folha, f32)> = cel
            .simbolos
            .iter()
            .map(|i| (self.cache.folha_no_nivel(self.p, i, quadro(self.p, i, andou), 1.0 / (1u32 << n) as f64, limites, self.nivel + 1), i.opacidade as f32))
            .collect();
        if let ([(f, o)], None, None) = (&folhas[..], desenho, previa) {
            return por(out, r, f, o * opacidade, tinta, modo);
        }
        // camada comum: pôr uma coisa de cada vez dá o mesmo que juntar antes
        if opacidade == 1.0 && modo == ModoMistura::Normal && tinta.is_none() && previa.is_none() {
            if let Some(d) = desenho {
                crate::copiar_sobre(out, r, n, d, 1.0, None, modo);
            }
            return folhas.iter().for_each(|(f, o)| por(out, r, f, *o, None, modo));
        }
        let mut grupo = vec![0u8; out.len()];
        if let Some(d) = desenho {
            crate::copiar_sobre(&mut grupo, r, n, d, 1.0, None, ModoMistura::Normal);
        }
        if let Some((f, onde)) = previa {
            ao_vivo(&mut grupo, r, n, desenho, f, onde);
        }
        for (f, o) in &folhas {
            por(&mut grupo, r, f, *o, None, ModoMistura::Normal);
        }
        for (b, q) in out.chunks_exact_mut(4).zip(grupo.chunks_exact(4)) {
            if q[3] > 0 {
                let t = tinta.unwrap_or([q[0], q[1], q[2]]);
                misturar_modo(b, [t[0], t[1], t[2], q[3]], opacidade, modo);
            }
        }
    }
}

/// O traço ao vivo: troca em `out` os pixels de `onde` pelo que `f` faz com o desenho.
fn ao_vivo(out: &mut [u8], r: &Ret, n: u8, desenho: Option<(&Desenho, [i32; 2])>, f: crate::Previa, onde: Option<Retangulo>) {
    let alvo = onde.map_or(crate::ret(r), |o| o.reduzido(n).cortar(&crate::ret(r)));
    if alvo.vazio() {
        return;
    }
    // reduzida, a conta é feita no dobro do tamanho e depois vem a média
    let m = n.saturating_sub(1);
    let q = if n == 0 { alvo } else { alvo.ampliado(1) };
    let mut px = match desenho {
        Some((d, desl)) => d.copiar_reduzido(&q.mover([-(desl[0] >> m), -(desl[1] >> m)]), m),
        None => vec![0; q.pixels() * 4],
    };
    let (w, meio) = (q.largura() as usize, (1 << m) >> 1);
    for (k, p) in px.chunks_exact_mut(4).enumerate() {
        let (x, y) = (q.x0 + (k % w) as i32, q.y0 + (k / w) as i32);
        let cor = f((x << m) + meio, (y << m) + meio, [p[0], p[1], p[2], p[3]]);
        p.copy_from_slice(&cor);
    }
    if n > 0 {
        px = crate::reduzir(&px, q.largura(), q.altura(), alvo.largura(), alvo.altura());
    }
    let aw = alvo.largura() as usize * 4;
    for (linha, y) in px.chunks_exact(aw).zip(alvo.y0..) {
        let i = ((y - r[1]) as usize * (r[2] - r[0]) as usize + (alvo.x0 - r[0]) as usize) * 4;
        out[i..i + aw].copy_from_slice(linha);
    }
}

/// Mistura uma folha em `out`, que cobre `r`.
pub(crate) fn por(out: &mut [u8], r: &Ret, f: &Folha, opacidade: f32, tinta: Option<[u8; 3]>, modo: ModoMistura) {
    let (x0, x1) = (f.x.max(r[0]), (f.x + f.w).min(r[2]));
    if x1 <= x0 || opacidade <= 0.0 {
        return;
    }
    let o = (opacidade.min(1.0) * 256.0).round() as u32;
    for y in f.y.max(r[1])..(f.y + f.h).min(r[3]) {
        let a = ((y - f.y) * f.w + x0 - f.x) as usize * 4;
        let b = ((y - r[1]) * (r[2] - r[0]) + x0 - r[0]) as usize * 4;
        let n = (x1 - x0) as usize * 4;
        for (q, b) in f.px[a..a + n].chunks_exact(4).zip(out[b..b + n].chunks_exact_mut(4)) {
            if q[3] == 0 {
                continue;
            }
            if b[3] == 255 && modo == ModoMistura::Normal && tinta.is_none() {
                // o caso de quase sempre (papel embaixo), só com inteiros
                if q[3] == 255 && o == 256 {
                    b.copy_from_slice(q);
                    continue;
                }
                let resto = 255 * 256 - q[3] as u32 * o;
                (0..3).for_each(|c| b[c] = ((q[c] as u32 * o * 255 + b[c] as u32 * resto + 32640) / 65280).min(255) as u8);
                continue;
            }
            let s = separar([q[0], q[1], q[2], q[3]]);
            let t = tinta.unwrap_or([s[0], s[1], s[2]]);
            misturar_modo(b, [t[0], t[1], t[2], s[3]], opacidade, modo);
        }
    }
}

// ------------------------------------------------------------------ para o editor

/// O que a célula mostra, inteira, como um desenho (fundo transparente). Sem câmera, só o que
/// cabe no canvas.
pub fn celula_em_desenho(p: &Projeto, cache: &Cache, cel: &Celula, andou: u32) -> Desenho {
    let mut d = p.desenho_vazio();
    let Some(c) = p.caixa_pintada(cel) else { return d };
    let tudo = Retangulo::novo(c[0].floor() as i32 - 1, c[1].floor() as i32 - 1, c[2].ceil() as i32 + 1, c[3].ceil() as i32 + 1);
    let limite = if p.camera.is_some() { Retangulo { x0: -p.canvas().x1 * CANVAS_PARA_O_LADO, y0: -p.canvas().y1 * CANVAS_PARA_O_LADO, x1: p.canvas().x1 * (CANVAS_PARA_O_LADO + 1), y1: p.canvas().y1 * (CANVAS_PARA_O_LADO + 1) } } else { p.canvas() };
    let r = tudo.cortar(&limite);
    // em quadrados, para uma cena enorme não precisar caber inteira na memória
    for y in (r.y0..r.y1).step_by(1024) {
        for x in (r.x0..r.x1).step_by(1024) {
            let q = Retangulo::novo(x, y, (x + 1024).min(r.x1), (y + 1024).min(r.y1));
            let mut px = vec![0u8; q.pixels() * 4];
            Ctx { p, cache, nivel: 0, red: 0 }.celula(&mut px, &[q.x0, q.y0, q.x1, q.y1], cel, andou, 1.0, None, ModoMistura::Normal, None);
            d.colar_regiao(&q, &px);
        }
    }
    d
}

/// Põe os symbols da célula numa miniatura RGBA (não pré-multiplicada) do canvas.
pub fn simbolos_na_miniatura(p: &Projeto, cache: &Cache, cel: &Celula, andou: u32, px: &mut [u8], w: u32, h: u32) {
    let r = [0, 0, w as i32, h as i32];
    for i in &cel.simbolos {
        let f = cache.folha(p, i, quadro(p, i, andou), w as f64 / p.largura.max(1) as f64, r);
        por(px, &r, &f, i.opacidade as f32, None, ModoMistura::Normal);
    }
}

/// Miniatura quadrada de um frame do symbol, enquadrada em tudo o que ele mostra. RGBA não
/// pré-multiplicado.
pub fn miniatura_do_simbolo(p: &Projeto, cache: &Cache, id: u64, quadro: u32, lado: u32) -> Vec<u8> {
    let mut px = vec![0u8; (lado * lado * 4) as usize];
    if let Some(c) = cache.caixa(p, id) {
        let k = (lado as f64 * 0.88) / (c[2] - c[0]).max(c[3] - c[1]).max(1.0);
        let meio = lado as f64 / 2.0;
        let i = Instancia { p: [meio, meio], sx: k, sy: k, ..Instancia::nova(id, [(c[0] + c[2]) / 2.0, (c[1] + c[3]) / 2.0]) };
        let r = [0, 0, lado as i32, lado as i32];
        por(&mut px, &r, &cache.folha(p, &i, quadro, 1.0, r), 1.0, None, ModoMistura::Normal);
    }
    px
}

/// Uma imagem pré-multiplicada da cena, que cobre `rc`, nos pixels de dentro da instância.
fn visto_de_dentro(cena: Vec<u8>, rc: &Retangulo, i: &Instancia, alvo: &Retangulo) -> Vec<u8> {
    let f = Folha { x: rc.x0, y: rc.y0, w: rc.largura() as i32, h: rc.altura() as i32, px: Rc::new(cena) };
    let m = i.matriz();
    let mut px = vec![0u8; alvo.pixels() * 4];
    varrer(&f, &[m[0], m[2], m[4] - 0.5 - rc.x0 as f64, m[1], m[3], m[5] - 0.5 - rc.y0 as f64, 0.0, 0.0, 1.0], &mut px, &[alvo.x0, alvo.y0, alvo.x1, alvo.y1]);
    px
}

/// Põe o onion da cena ([`crate::onion_da_cena`], que cobre `rc`) por cima do fundo opaco que
/// [`cena_de_fundo`] fez.
pub fn onion_no_fundo(fundo: &mut [u8], mut onion: Vec<u8>, rc: &Retangulo, i: &Instancia, alvo: &Retangulo) {
    multiplicar(&mut onion);
    let px = visto_de_dentro(onion, rc, i, alvo);
    for (b, q) in fundo.chunks_exact_mut(4).zip(px.chunks_exact(4)).filter(|(_, q)| q[3] > 0) {
        let n = 255 - q[3] as u32;
        (0..3).for_each(|c| b[c] = (q[c] as u32 + (b[c] as u32 * n + 127) / 255).min(255) as u8);
    }
}

/// A cena (uma imagem opaca de `rc`) vista de dentro de uma instância: apagada, e mexida para o
/// symbol ficar reto. O resultado cobre `alvo`, nos pixels de dentro do symbol.
pub fn cena_de_fundo(p: &Projeto, cena: Vec<u8>, rc: &Retangulo, i: &Instancia, alvo: &Retangulo, forca: f32) -> Vec<u8> {
    let papel = match p.fundo_em(0).0 {
        Some(rgba) if rgba[3] == 255 => rgba,
        _ => [255; 4],
    };
    let mut px = visto_de_dentro(cena, rc, i, alvo);
    for q in px.chunks_exact_mut(4) {
        let a = q[3] as f32 / 255.0;
        (0..3).for_each(|c| q[c] = (papel[c] as f32 * (1.0 - forca * a) + q[c] as f32 * forca).round().min(255.0) as u8);
        q[3] = 255;
    }
    px
}
