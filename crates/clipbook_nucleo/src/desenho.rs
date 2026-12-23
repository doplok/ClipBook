//! Desenhos RGBA sem tamanho fixo (alfa **não** pré-multiplicado, como no PNG).
//!
//! Com a câmera, dá para desenhar fora do canvas. Guardar um retângulo com tudo custaria caro em
//! cenas grandes, então o desenho é um conjunto de blocos de [`BLOCO`]×[`BLOCO`] pixels, e só
//! existem os que têm alguma coisa. Cópias dividem os blocos até um lado mudar.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};

/// Lado de um bloco, em pixels.
pub const BLOCO: i32 = 256;
const L: usize = BLOCO as usize;
/// Quantas vezes dá para reduzir à metade (1/64).
pub const MAX_REDUCAO: u8 = 6;

/// Retângulo em pixels do canvas. Fora dele também vale, inclusive com números negativos.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub struct Retangulo {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32, // exclusivo
    pub y1: i32, // exclusivo
}

impl Retangulo {
    pub fn novo(x0: i32, y0: i32, x1: i32, y1: i32) -> Self {
        Self { x0, y0, x1, y1 }
    }
    pub fn vazio(&self) -> bool {
        self.x1 <= self.x0 || self.y1 <= self.y0
    }
    pub fn largura(&self) -> u32 {
        (self.x1 - self.x0).max(0) as u32
    }
    pub fn altura(&self) -> u32 {
        (self.y1 - self.y0).max(0) as u32
    }
    /// Quantos pixels cabem.
    pub fn pixels(&self) -> usize {
        self.largura() as usize * self.altura() as usize
    }
    pub fn contem(&self, x: i32, y: i32) -> bool {
        x >= self.x0 && y >= self.y0 && x < self.x1 && y < self.y1
    }
    /// O outro está inteiro aqui dentro?
    pub fn cobre(&self, o: &Retangulo) -> bool {
        o.vazio() || (o.x0 >= self.x0 && o.y0 >= self.y0 && o.x1 <= self.x1 && o.y1 <= self.y1)
    }
    pub fn uniao(&self, o: &Retangulo) -> Retangulo {
        if self.vazio() {
            return *o;
        }
        if o.vazio() {
            return *self;
        }
        Retangulo { x0: self.x0.min(o.x0), y0: self.y0.min(o.y0), x1: self.x1.max(o.x1), y1: self.y1.max(o.y1) }
    }
    /// A parte em comum (vazia quando não se tocam).
    pub fn cortar(&self, o: &Retangulo) -> Retangulo {
        let r = Retangulo { x0: self.x0.max(o.x0), y0: self.y0.max(o.y0), x1: self.x1.min(o.x1), y1: self.y1.min(o.y1) };
        if r.vazio() { Retangulo::default() } else { r }
    }
    pub fn mover(&self, d: [i32; 2]) -> Retangulo {
        Retangulo { x0: self.x0 + d[0], y0: self.y0 + d[1], x1: self.x1 + d[0], y1: self.y1 + d[1] }
    }
    /// Cresce `n` pixels para cada lado.
    pub fn folga(&self, n: i32) -> Retangulo {
        Retangulo { x0: self.x0 - n, y0: self.y0 - n, x1: self.x1 + n, y1: self.y1 + n }
    }
    /// O retângulo na imagem reduzida `n` vezes à metade, arredondado para fora.
    pub fn reduzido(&self, n: u8) -> Retangulo {
        let m = (1 << n) - 1;
        Retangulo { x0: self.x0 >> n, y0: self.y0 >> n, x1: (self.x1 + m) >> n, y1: (self.y1 + m) >> n }
    }
    /// O contrário de [`Self::reduzido`].
    pub fn ampliado(&self, n: u8) -> Retangulo {
        Retangulo { x0: self.x0 << n, y0: self.y0 << n, x1: self.x1 << n, y1: self.y1 << n }
    }
}

struct Bloco {
    px: Vec<u8>,
    /// Versões reduzidas (1/2, 1/4...), feitas só quando alguém pede.
    menores: OnceLock<Vec<Vec<u8>>>,
}

impl Clone for Bloco {
    fn clone(&self) -> Self {
        Self { px: self.px.clone(), menores: OnceLock::new() }
    }
}

impl Bloco {
    fn vazio() -> Self {
        Self { px: vec![0; L * L * 4], menores: OnceLock::new() }
    }

    /// Pixels do bloco reduzido `n` vezes à metade.
    fn nivel(&self, n: u8) -> &[u8] {
        if n == 0 {
            return &self.px;
        }
        &self.menores.get_or_init(|| {
            let mut v: Vec<Vec<u8>> = Vec::with_capacity(MAX_REDUCAO as usize);
            for k in 0..MAX_REDUCAO as usize {
                let m = metade(v.last().unwrap_or(&self.px), L >> k);
                v.push(m);
            }
            v
        })[n as usize - 1]
    }
}

/// Média de 2×2 de uma imagem quadrada. A cor pesa pelo alfa, senão as bordas escureceriam.
fn metade(px: &[u8], lado: usize) -> Vec<u8> {
    let m = lado / 2;
    let mut out = vec![0u8; m * m * 4];
    for (y, linha) in out.chunks_exact_mut(m * 4).enumerate() {
        let (a, b) = px[y * 2 * lado * 4..(y * 2 + 2) * lado * 4].split_at(lado * 4);
        for (x, o) in linha.chunks_exact_mut(4).enumerate() {
            let (p, q) = (&a[x * 8..x * 8 + 8], &b[x * 8..x * 8 + 8]);
            if p == q && p[..4] == p[4..] {
                o.copy_from_slice(&p[..4]);
                continue;
            }
            let quatro = [&p[..4], &p[4..], &q[..4], &q[4..]];
            let alfa: u32 = quatro.iter().map(|c| c[3] as u32).sum();
            if alfa > 0 {
                (0..3).for_each(|c| o[c] = ((quatro.iter().map(|k| k[c] as u32 * k[3] as u32).sum::<u32>() + alfa / 2) / alfa) as u8);
                o[3] = ((alfa + 2) / 4) as u8;
            }
        }
    }
    out
}

#[derive(Clone)]
pub struct Desenho {
    /// Tamanho do canvas (ou da imagem). O que está desenhado pode passar dele.
    pub largura: u32,
    pub altura: u32,
    /// (linha, coluna) do bloco.
    blocos: BTreeMap<(i32, i32), Arc<Bloco>>,
}

impl std::fmt::Debug for Desenho {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Desenho({}x{}, {} blocos)", self.largura, self.altura, self.blocos.len())
    }
}

impl PartialEq for Desenho {
    fn eq(&self, o: &Self) -> bool {
        (self.largura, self.altura) == (o.largura, o.altura) && diferenca(self, o).is_none()
    }
}

impl Desenho {
    pub fn vazio(largura: u32, altura: u32) -> Self {
        Self { largura, altura, blocos: BTreeMap::new() }
    }

    /// A partir de uma imagem RGBA inteira, linha a linha.
    pub fn de_px(largura: u32, altura: u32, px: &[u8]) -> Self {
        let mut d = Self::vazio(largura, altura);
        d.colar_regiao(&d.ret_total(), px);
        d
    }

    /// A imagem do tamanho do canvas, linha a linha.
    pub fn px(&self) -> Vec<u8> {
        self.copiar_regiao(&self.ret_total())
    }

    pub fn pixel(&self, x: i32, y: i32) -> [u8; 4] {
        match self.blocos.get(&(y >> 8, x >> 8)) {
            None => [0; 4],
            Some(b) => {
                let i = ((y & 255) as usize * L + (x & 255) as usize) * 4;
                b.px[i..i + 4].try_into().unwrap()
            }
        }
    }

    /// Troca a cor de um pixel. Para muitos, use [`Self::editar`].
    pub fn por(&mut self, x: i32, y: i32, cor: [u8; 4]) {
        self.editar(&Retangulo::novo(x, y, x + 1, y + 1), |_, _, px| px.copy_from_slice(&cor));
    }

    fn blocos_em(&self, r: &Retangulo) -> impl Iterator<Item = (i32, i32, &Arc<Bloco>)> {
        let r = if r.vazio() { Retangulo::default() } else { *r };
        let (a, b) = (r.x0 >> 8, (r.x1 - 1) >> 8);
        let (c, d) = (r.y0 >> 8, (r.y1 - 1) >> 8);
        let vazio = r.vazio();
        (c..=d).filter(move |_| !vazio).flat_map(move |y| self.blocos.range((y, a)..=(y, b)).map(|(&(y, x), b)| (x, y, b)))
    }

    /// Chama `f(x, y, pixels)` em cada pedaço de linha de `r` que existe. O que falta é transparente.
    pub fn trechos<'a>(&'a self, r: &Retangulo, f: impl FnMut(i32, i32, &'a [u8])) {
        self.trechos_reduzidos(r, 0, f);
    }

    /// Como [`Self::trechos`], na imagem reduzida `n` vezes à metade (`r` nos pixels dela).
    pub fn trechos_reduzidos<'a>(&'a self, r: &Retangulo, n: u8, mut f: impl FnMut(i32, i32, &'a [u8])) {
        let lado = BLOCO >> n;
        for (bx, by, b) in self.blocos_em(&r.ampliado(n)) {
            let q = Retangulo::novo(bx * lado, by * lado, (bx + 1) * lado, (by + 1) * lado);
            let px = b.nivel(n);
            let c = r.cortar(&q);
            for y in c.y0..c.y1 {
                let i = ((y - q.y0) * lado + c.x0 - q.x0) as usize * 4;
                f(c.x0, y, &px[i..i + c.largura() as usize * 4]);
            }
        }
    }

    /// Chama `f(x, y, pixels)` em cada pedaço de linha de `r`, criando o que falta.
    pub fn editar(&mut self, r: &Retangulo, mut f: impl FnMut(i32, i32, &mut [u8])) {
        if r.vazio() {
            return;
        }
        for by in r.y0 >> 8..=(r.y1 - 1) >> 8 {
            for bx in r.x0 >> 8..=(r.x1 - 1) >> 8 {
                let q = Retangulo::novo(bx * BLOCO, by * BLOCO, (bx + 1) * BLOCO, (by + 1) * BLOCO);
                let c = r.cortar(&q);
                let b = Arc::make_mut(self.blocos.entry((by, bx)).or_insert_with(|| Arc::new(Bloco::vazio())));
                b.menores = OnceLock::new();
                for y in c.y0..c.y1 {
                    let i = ((y - q.y0) * BLOCO + c.x0 - q.x0) as usize * 4;
                    f(c.x0, y, &mut b.px[i..i + c.largura() as usize * 4]);
                }
            }
        }
    }

    /// Solta os blocos que ficaram sem nada.
    pub fn arrumar(&mut self) {
        self.blocos.retain(|_, b| b.px.iter().any(|v| *v != 0));
    }

    pub fn esta_vazio(&self) -> bool {
        self.blocos.values().all(|b| b.px.chunks_exact(4).all(|p| p[3] == 0))
    }

    /// Apaga tudo.
    pub fn limpar(&mut self) {
        self.blocos.clear();
    }

    /// Memória dos blocos, em bytes.
    pub fn peso(&self) -> usize {
        self.blocos.len() * L * L * 4
    }

    /// Menor retângulo com tudo o que está desenhado.
    pub fn caixa(&self) -> Option<Retangulo> {
        let mut r: Option<Retangulo> = None;
        for (&(by, bx), b) in &self.blocos {
            let q = Retangulo::novo(bx * BLOCO, by * BLOCO, (bx + 1) * BLOCO, (by + 1) * BLOCO);
            for (y, linha) in b.px.chunks_exact(L * 4).enumerate() {
                let y = q.y0 + y as i32;
                let cheio = |p: &[u8]| p[3] > 0;
                let Some(a) = linha.chunks_exact(4).position(cheio) else { continue };
                let z = linha.chunks_exact(4).rposition(cheio).unwrap_or(a);
                let l = Retangulo::novo(q.x0 + a as i32, y, q.x0 + z as i32 + 1, y + 1);
                r = Some(r.map_or(l, |r| r.uniao(&l)));
            }
        }
        r
    }

    /// Retângulo dos blocos que existem, na imagem reduzida (maior que [`Self::caixa`], mas na hora).
    pub fn alcance(&self, n: u8) -> Option<Retangulo> {
        let lado = BLOCO >> n;
        self.blocos.keys().map(|&(y, x)| Retangulo::novo(x * lado, y * lado, (x + 1) * lado, (y + 1) * lado)).reduce(|a, b| a.uniao(&b))
    }

    /// Cópia com tudo deslocado.
    pub fn deslocado(&self, d: [i32; 2]) -> Self {
        if d == [0, 0] {
            return self.clone();
        }
        let mut novo = Self::vazio(self.largura, self.altura);
        for (&(by, bx), b) in &self.blocos {
            let q = Retangulo::novo(bx * BLOCO, by * BLOCO, (bx + 1) * BLOCO, (by + 1) * BLOCO);
            novo.editar(&q.mover(d), |x, y, px| {
                let i = ((y - d[1] - q.y0) * BLOCO + x - d[0] - q.x0) as usize * 4;
                px.copy_from_slice(&b.px[i..i + px.len()]);
            });
        }
        novo.arrumar();
        novo
    }

    /// Tem alguma coisa desenhada fora de `r`?
    pub fn passa_de(&self, r: &Retangulo) -> bool {
        self.blocos.iter().any(|(&(by, bx), b)| {
            let q = Retangulo::novo(bx * BLOCO, by * BLOCO, (bx + 1) * BLOCO, (by + 1) * BLOCO);
            !r.cobre(&q) && b.px.chunks_exact(4).enumerate().any(|(k, p)| p[3] > 0 && !r.contem(q.x0 + (k % L) as i32, q.y0 + (k / L) as i32))
        })
    }

    /// Cópia só com o que está dentro de `r`.
    pub fn recortado(&self, r: &Retangulo) -> Self {
        let mut novo = self.clone();
        novo.blocos.retain(|&(by, bx), _| !Retangulo::novo(bx * BLOCO, by * BLOCO, (bx + 1) * BLOCO, (by + 1) * BLOCO).cortar(r).vazio());
        let chaves: Vec<_> = novo.blocos.keys().copied().collect();
        for (by, bx) in chaves {
            let q = Retangulo::novo(bx * BLOCO, by * BLOCO, (bx + 1) * BLOCO, (by + 1) * BLOCO);
            if !r.cobre(&q) {
                novo.editar(&q, |x, y, px| {
                    for (k, p) in px.chunks_exact_mut(4).enumerate() {
                        if !r.contem(x + k as i32, y) {
                            p.fill(0);
                        }
                    }
                });
            }
        }
        novo.arrumar();
        novo
    }

    /// O canvas inteiro.
    pub fn ret_total(&self) -> Retangulo {
        Retangulo { x0: 0, y0: 0, x1: self.largura as i32, y1: self.altura as i32 }
    }

    /// Copia uma região, linha a linha.
    pub fn copiar_regiao(&self, r: &Retangulo) -> Vec<u8> {
        self.copiar_reduzido(r, 0)
    }

    /// Copia uma região da imagem reduzida `n` vezes à metade.
    pub fn copiar_reduzido(&self, r: &Retangulo, n: u8) -> Vec<u8> {
        let mut v = vec![0; r.pixels() * 4];
        let lw = r.largura() as usize;
        self.trechos_reduzidos(r, n, |x, y, px| {
            let i = ((y - r.y0) as usize * lw + (x - r.x0) as usize) * 4;
            v[i..i + px.len()].copy_from_slice(px);
        });
        v
    }

    pub fn colar_regiao(&mut self, r: &Retangulo, dados: &[u8]) {
        let lw = r.largura() as usize;
        self.editar(r, |x, y, px| {
            let i = ((y - r.y0) as usize * lw + (x - r.x0) as usize) * 4;
            px.copy_from_slice(&dados[i..i + px.len()]);
        });
        let blocos = Retangulo::novo(r.x0 >> 8, r.y0 >> 8, ((r.x1 - 1) >> 8) + 1, ((r.y1 - 1) >> 8) + 1);
        self.blocos.retain(|&(y, x), b| !blocos.contem(x, y) || b.px.iter().any(|v| *v != 0));
    }

    /// Cada pedaço em que `self` e `depois` são diferentes (um por bloco).
    pub fn mudancas(&self, depois: &Desenho) -> Vec<Retangulo> {
        let chaves: BTreeSet<_> = self.blocos.keys().chain(depois.blocos.keys()).copied().collect();
        chaves.into_iter().filter_map(|(by, bx)| Some(no_bloco(self.blocos.get(&(by, bx)), depois.blocos.get(&(by, bx)))?.mover([bx * BLOCO, by * BLOCO]))).collect()
    }
}

/// Menor retângulo em que os dois desenhos são diferentes.
pub fn diferenca(a: &Desenho, b: &Desenho) -> Option<Retangulo> {
    a.mudancas(b).into_iter().reduce(|a, b| a.uniao(&b))
}

fn no_bloco(a: Option<&Arc<Bloco>>, b: Option<&Arc<Bloco>>) -> Option<Retangulo> {
    if let (Some(a), Some(b)) = (a, b) {
        if Arc::ptr_eq(a, b) {
            return None;
        }
    }
    let nada = [0u8; L * 4];
    let linha = |q: Option<&Arc<Bloco>>, y: usize| -> [u8; L * 4] { q.map_or(nada, |q| q.px[y * L * 4..(y + 1) * L * 4].try_into().unwrap()) };
    let mut r: Option<Retangulo> = None;
    for y in 0..L {
        let (la, lb) = (linha(a, y), linha(b, y));
        if la == lb {
            continue;
        }
        let dif = |k: &usize| la[k * 4..k * 4 + 4] != lb[k * 4..k * 4 + 4];
        let l = Retangulo::novo((0..L).find(dif)? as i32, y as i32, (0..L).rev().find(dif)? as i32 + 1, y as i32 + 1);
        r = Some(r.map_or(l, |r| r.uniao(&l)));
    }
    r
}

#[cfg(test)]
mod testes_blocos {
    use super::*;

    #[test]
    fn desenha_fora_do_canvas_e_o_vazio_nao_pesa() {
        let mut d = Desenho::vazio(100, 60);
        assert_eq!(d.caixa(), None);
        let lugares = [(5, 7), (-1, -1), (-300, 40), (8000, -2000), (255, 256), (256, 255)];
        for (k, &(x, y)) in lugares.iter().enumerate() {
            d.por(x, y, [k as u8 + 1, 2, 3, 255]);
        }
        for (k, &(x, y)) in lugares.iter().enumerate() {
            assert_eq!(d.pixel(x, y), [k as u8 + 1, 2, 3, 255]);
        }
        assert_eq!(d.caixa(), Some(Retangulo::novo(-300, -2000, 8001, 257)));
        assert!(d.peso() <= 6 * 256 * 256 * 4);
        // o canvas só vê o que está nele
        assert_eq!(d.px().chunks_exact(4).filter(|p| p[3] > 0).count(), 1);
        assert_eq!(d.recortado(&d.ret_total()).caixa(), Some(Retangulo::novo(5, 7, 6, 8)));
        // deslocar ida e volta não perde nada
        assert_eq!(d.deslocado([-777, 1333]).deslocado([777, -1333]), d);
    }

    #[test]
    fn copia_divide_os_blocos_e_so_o_que_muda_aparece() {
        let mut a = Desenho::vazio(1000, 1000);
        a.editar(&Retangulo::novo(0, 0, 1000, 1000), |_, _, px| px.fill(90));
        let mut b = a.clone();
        assert_eq!(a.mudancas(&b), vec![]);
        b.por(500, 600, [0; 4]);
        b.por(510, 605, [1; 4]);
        b.por(-10, 0, [9; 4]);
        let m = a.mudancas(&b);
        assert_eq!(m, vec![Retangulo::novo(-10, 0, -9, 1), Retangulo::novo(500, 600, 511, 606)]);
        assert_eq!(a.pixel(500, 600), [90; 4], "a outra cópia não muda");
        // voltar: colar o que havia em cada pedaço
        for r in &m {
            b.colar_regiao(r, &a.copiar_regiao(r));
        }
        assert_eq!(a, b);
    }

    #[test]
    fn reduzir_faz_a_media_e_refaz_quando_muda() {
        let mut d = Desenho::vazio(8, 8);
        d.editar(&Retangulo::novo(-4, 0, 4, 4), |_, _, px| px.chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&[200, 100, 50, 255])));
        let r = Retangulo::novo(-1, 0, 1, 1);
        assert_eq!(d.copiar_reduzido(&r, 2), [200, 100, 50, 255].repeat(2));
        assert_eq!(d.copiar_reduzido(&Retangulo::novo(0, 0, 1, 1), 3), [200, 100, 50, 64], "metade em x e em y");
        d.editar(&Retangulo::novo(0, 0, 4, 4), |_, _, px| px.fill(0));
        assert_eq!(d.copiar_reduzido(&r, 2), [200, 100, 50, 255, 0, 0, 0, 0]);
    }
}

/// "Over" em alfa não pré-multiplicado: `cima` sobre `baixo`, com opacidade extra.
#[inline]
pub fn misturar(baixo: &mut [u8], cima: [u8; 4], opacidade: f32) {
    if cima[3] == 255 && opacidade == 1.0 {
        baixo.copy_from_slice(&cima);
        return;
    }
    let sa = cima[3] as f32 / 255.0 * opacidade;
    if sa <= 0.0 {
        return;
    }
    let da = baixo[3] as f32 / 255.0;
    let oa = sa + da * (1.0 - sa);
    if oa <= 0.0 {
        return;
    }
    for c in 0..3 {
        let v = (cima[c] as f32 * sa + baixo[c] as f32 * da * (1.0 - sa)) / oa;
        baixo[c] = v.round().clamp(0.0, 255.0) as u8;
    }
    baixo[3] = (oa * 255.0).round() as u8;
}

/// Modo de mistura de uma camada (fórmulas do W3C *Compositing and Blending Level 1*).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModoMistura {
    #[default]
    Normal,
    /// Escurece: `Cb × Cs`.
    Multiplicar,
    /// Clareia: operador *plus*, limitado a 1.
    Adicionar,
    /// Hard-light com os papéis trocados: decide pela cor de baixo.
    Sobrepor,
}

impl ModoMistura {
    pub const TODOS: [ModoMistura; 4] = [Self::Normal, Self::Multiplicar, Self::Adicionar, Self::Sobrepor];

    pub fn e_normal(&self) -> bool {
        *self == Self::Normal
    }

    pub fn nome(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Multiplicar => "Multiplicar",
            Self::Adicionar => "Adicionar",
            Self::Sobrepor => "Sobrepor",
        }
    }

    pub fn dica(self) -> &'static str {
        match self {
            Self::Normal => "cobre o que está embaixo",
            Self::Multiplicar => "escurece; ótimo para sombras",
            Self::Adicionar => "clareia; para brilho e luz (some sobre o branco)",
            Self::Sobrepor => "realça contraste; use sobre cores médias",
        }
    }

    /// Função de mistura B(Cb, Cs), canais de 0 a 1.
    #[inline]
    fn b(self, cb: f32, cs: f32) -> f32 {
        match self {
            Self::Normal | Self::Adicionar => cs,
            Self::Multiplicar => cb * cs,
            Self::Sobrepor => {
                if cb <= 0.5 {
                    2.0 * cb * cs
                } else {
                    let s = 2.0 * cb - 1.0;
                    cs + s - cs * s
                }
            }
        }
    }
}

/// Como [`misturar`], mas com o modo da camada. Alfa não pré-multiplicado.
#[inline]
pub fn misturar_modo(baixo: &mut [u8], cima: [u8; 4], opacidade: f32, modo: ModoMistura) {
    // Sem nada embaixo, todos os modos dão o mesmo que Normal (W3C: Cs' = Cs quando αb = 0).
    if modo == ModoMistura::Normal || baixo[3] == 0 {
        return misturar(baixo, cima, opacidade);
    }
    let sa = cima[3] as f32 / 255.0 * opacidade;
    if sa <= 0.0 {
        return;
    }
    let da = baixo[3] as f32 / 255.0;
    if modo == ModoMistura::Adicionar {
        // Porter-Duff "plus" em pré-multiplicado, limitado a 1.
        let oa = (sa + da).min(1.0);
        for c in 0..3 {
            let co = (sa * cima[c] as f32 / 255.0 + da * baixo[c] as f32 / 255.0).min(1.0);
            baixo[c] = (co / oa * 255.0).round().clamp(0.0, 255.0) as u8;
        }
        baixo[3] = (oa * 255.0).round() as u8;
        return;
    }
    let oa = sa + da * (1.0 - sa);
    for c in 0..3 {
        let cs = cima[c] as f32 / 255.0;
        let cb = baixo[c] as f32 / 255.0;
        let cs2 = (1.0 - da) * cs + da * modo.b(cb, cs);
        let co = sa * cs2 + da * cb * (1.0 - sa);
        baixo[c] = (co / oa * 255.0).round().clamp(0.0, 255.0) as u8;
    }
    baixo[3] = (oa * 255.0).round() as u8;
}

#[cfg(test)]
mod testes_mistura {
    use super::*;

    fn um(baixo: [u8; 4], cima: [u8; 4], m: ModoMistura) -> [u8; 4] {
        let mut b = baixo;
        misturar_modo(&mut b, cima, 1.0, m);
        b
    }

    #[test]
    fn multiplicar() {
        let cor = [255, 122, 61, 255];
        assert_eq!(um([255, 255, 255, 255], cor, ModoMistura::Multiplicar), cor, "branco × cor = cor");
        assert_eq!(um([0, 0, 0, 255], cor, ModoMistura::Multiplicar), [0, 0, 0, 255], "preto × cor = preto");
        assert_eq!(um([128, 128, 128, 255], [128, 128, 128, 255], ModoMistura::Multiplicar), [64, 64, 64, 255]);
    }

    #[test]
    fn adicionar() {
        assert_eq!(um([100, 200, 0, 255], [100, 100, 50, 255], ModoMistura::Adicionar), [200, 255, 50, 255]);
        // meia opacidade soma metade
        let mut b = [100, 100, 100, 255];
        misturar_modo(&mut b, [100, 100, 100, 255], 0.5, ModoMistura::Adicionar);
        assert_eq!(b, [150, 150, 150, 255]);
    }

    #[test]
    fn sobrepor() {
        let cor = [255, 122, 61, 255];
        let r = um([128, 128, 128, 255], cor, ModoMistura::Sobrepor);
        for c in 0..3 {
            assert!((r[c] as i32 - cor[c] as i32).abs() <= 1, "cinza 50% devolve a cor: {r:?}");
        }
        assert_eq!(um([0, 0, 0, 255], cor, ModoMistura::Sobrepor), [0, 0, 0, 255], "preto continua preto");
        assert_eq!(um([255, 255, 255, 255], cor, ModoMistura::Sobrepor), [255, 255, 255, 255], "branco continua branco");
    }

    #[test]
    fn sem_fundo_e_como_normal() {
        for m in ModoMistura::TODOS {
            assert_eq!(um([0, 0, 0, 0], [10, 20, 30, 200], m), [10, 20, 30, 200], "{m:?}");
        }
    }

    #[test]
    fn transparente_nao_muda() {
        for m in ModoMistura::TODOS {
            assert_eq!(um([40, 50, 60, 255], [255, 0, 0, 0], m), [40, 50, 60, 255], "{m:?}");
        }
    }
}
