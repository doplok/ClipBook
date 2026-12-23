//! Composição de frames do ClipBook: fundo + onion skin + camadas.
//!
//! Fase 0: composição na CPU, por região, para atualizar só o pedaço do canvas
//! que o traço tocou. A troca por shaders wgpu fica para quando medirmos o
//! desempenho no celular (o resultado visual é o mesmo).

mod camadas;
mod filtros;
mod mexer;
mod mundo;
pub mod palco;
mod simbolos;
mod virar;

pub use camadas::{forma_da_camada, onion_da_cena};
pub use mexer::mexer_desenho;
pub use mundo::{filmar, passo, quadro_final, reducao, regiao, Mundo};
pub use virar::virar_desenho;

pub use simbolos::{canvas, celula_em_desenho, cena_de_fundo, chave, clipes, miniatura_do_simbolo, onion_no_fundo, quadro, separar, simbolos_na_miniatura, Cache, Folha, Ret};

use clipbook_nucleo::{misturar_modo, Desenho, ModoMistura, Pose, Projeto, Retangulo, COR_PAPEL};
use simbolos::em_faixas;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct OpcoesOnion {
    pub ativo: bool,
    /// Desenhos antes (0–5)
    pub antes: u8,
    /// Desenhos depois (0–5)
    pub depois: u8,
    /// Opacidade do mais próximo (cai pela metade a cada passo)
    pub opacidade: f32,
    /// `None` = cor original do desenho
    pub cor_antes: Option<[u8; 3]>,
    pub cor_depois: Option<[u8; 3]>,
    /// Só a camada ativa, ou todas (padrão desde a 0.9.5, também para quem já usava o app)
    pub so_ativa: bool,
    /// No começo, mostra os últimos desenhos (e no fim, os primeiros): ciclos de caminhada.
    pub emendar: bool,
}

impl Default for OpcoesOnion {
    fn default() -> Self {
        Self {
            ativo: true,
            antes: 1,
            depois: 1,
            opacidade: 0.35,
            cor_antes: Some([230, 60, 60]),
            cor_depois: Some([63, 143, 224]),
            so_ativa: false,
            emendar: true,
        }
    }
}

/// Pré-visualização de um traço ainda não confirmado numa camada.
pub type Previa<'a> = &'a dyn Fn(i32, i32, [u8; 4]) -> [u8; 4];

pub struct Cena<'a> {
    pub projeto: &'a Projeto,
    pub frame: u32,
    /// Instante das camadas Tweening e da câmera, em frames: de `frame` até antes do próximo.
    pub instante: f64,
    /// As camadas Tweening mostram o instante certo, sem esperar o ritmo delas (no GIF, que é mais
    /// lento que elas).
    pub exato: bool,
    /// Onde a câmera está, para as camadas Longe e Presas na tela (`None` = a do projeto).
    pub camera: Option<Pose>,
    /// Só estas camadas (`None` = todas).
    pub so: Option<&'a [usize]>,
    /// Camadas que aparecem levadas por uma matriz (a prévia de mexer em vários frames).
    pub levadas: Option<(&'a [usize], [f64; 6])>,
    /// A camada em que se desenha: se uma máscara a recorta, o que ficou de fora aparece fraco.
    pub fantasma: Option<usize>,
    pub camada_ativa: usize,
    /// `None` desliga o onion (por exemplo durante o play e na exportação)
    pub onion: Option<OpcoesOnion>,
    pub fundo: bool,
    /// (camada, função) para mostrar o traço ao vivo
    pub previa: Option<(usize, Previa<'a>)>,
    /// Onde a prévia muda alguma coisa (`None` = pode ser em qualquer lugar).
    pub previa_em: Option<Retangulo>,
    /// A prévia fica no lugar de tudo o que a camada mostra, symbols também.
    pub so_previa: bool,
    /// Symbols já calculados. Sem ele tudo sai igual, só que mais devagar.
    pub cache: Option<&'a Cache>,
    /// Imagem opaca no lugar do fundo, e onde ela fica (a cena, ao editar um symbol por dentro).
    /// Em volta dela continua o papel.
    pub imagem_de_fundo: Option<(&'a Desenho, Retangulo)>,
}

impl<'a> Cena<'a> {
    pub fn simples(projeto: &'a Projeto, frame: u32) -> Self {
        Self { projeto, frame, instante: frame as f64, exato: false, camera: None, so: None, levadas: None, fantasma: None, camada_ativa: 0, onion: None, fundo: true, previa: None, previa_em: None, so_previa: false, cache: None, imagem_de_fundo: None }
    }
}

/// Compõe uma região do frame. Devolve RGBA (alfa não pré-multiplicado) só da região.
pub fn compor_regiao(c: &Cena, r: &Retangulo) -> Vec<u8> {
    compor_reduzido(c, r, 0)
}

/// Como [`compor_regiao`], com a cena reduzida `n` vezes à metade (`r` nos pixels reduzidos).
pub fn compor_reduzido(c: &Cena, r: &Retangulo, n: u8) -> Vec<u8> {
    let p = c.projeto;
    let r: Ret = [r.x0, r.y0, r.x1.max(r.x0), r.y1.max(r.y0)];
    let mut out = vec![0u8; (r[2] - r[0]) as usize * (r[3] - r[1]) as usize * 4];
    let proprio;
    let cache = match c.cache {
        Some(c) => c,
        None => {
            proprio = Cache::default();
            &proprio
        }
    };
    let ctx = simbolos::Ctx { p, cache, nivel: 0, red: n };
    if c.fundo || c.imagem_de_fundo.is_some() {
        fundo(c, &mut out, &r, n);
    }
    c.camadas_na_cena(&ctx, &mut out, &r);
    out
}

/// Frame inteiro, do tamanho do canvas.
pub fn compor(c: &Cena) -> Vec<u8> {
    compor_regiao(c, &c.projeto.canvas())
}

fn ret(r: &Ret) -> Retangulo {
    Retangulo::novo(r[0], r[1], r[2], r[3])
}

fn fundo(c: &Cena, out: &mut [u8], r: &Ret, n: u8) {
    let p = c.projeto;
    let (cor, imagem) = p.fundo_em(c.frame);
    // pedaço desligado: transparente (o editor põe o quadriculado por baixo)
    let papel = if c.imagem_de_fundo.is_some() { COR_PAPEL } else { cor.unwrap_or([0; 4]) };
    out.chunks_exact_mut(4).for_each(|px| px.copy_from_slice(&papel));
    let rw = (r[2] - r[0]) as usize;
    // (imagem, onde ela está na cena, repetir espelhada). O desenho do fundo só sai daqui quando a
    // câmera o repete em volta; se não, ele vem com a camada Background, como as outras.
    let (d, em, repete) = match (c.imagem_de_fundo, imagem) {
        (Some((d, em)), _) => (d, em, false),
        (None, Some(desenho)) if fundo_repete(p) || p.background().is_none() => {
            let Some(d) = p.desenhos.get(&desenho) else { return };
            (d, p.canvas(), fundo_repete(p))
        }
        _ => return,
    };
    let (w, h) = (em.largura() as i32, em.altura() as i32);
    // pixel reduzido da cena → pixel da imagem
    let lugar = |v: i32, de: i32, tam: i32| -> Option<i32> {
        let v = (v << n) + ((1 << n) >> 1) - de;
        let v = if repete {
            let k = v.rem_euclid(2 * tam);
            if k < tam { k } else { 2 * tam - 1 - k }
        } else {
            v
        };
        (v >= 0 && v < tam).then_some(v >> n)
    };
    let colunas: Vec<Option<i32>> = (r[0]..r[2]).map(|x| lugar(x, em.x0, w)).collect();
    // só o pedaço da imagem que aparece aqui
    let faixa = |v: &mut dyn Iterator<Item = i32>| v.fold(None, |a: Option<(i32, i32)>, x| Some(a.map_or((x, x + 1), |(m, n)| (m.min(x), n.max(x + 1)))));
    let (Some((x0, x1)), Some((y0, y1))) = (faixa(&mut colunas.iter().flatten().copied()), faixa(&mut (r[1]..r[3]).filter_map(|y| lugar(y, em.y0, h)))) else { return };
    let px = d.copiar_reduzido(&Retangulo::novo(x0, y0, x1, y1), n);
    let pw = x1 - x0;
    em_faixas(out, r, |out, r| {
        for (linha, y) in out.chunks_exact_mut((rw * 4).max(4)).zip(r[1]..r[3]) {
            let Some(y) = lugar(y, em.y0, h) else { continue };
            for (q, x) in linha.chunks_exact_mut(4).zip(&colunas) {
                if let Some(x) = x {
                    let i = ((y - y0) * pw + x - x0) as usize * 4;
                    misturar_modo(q, px[i..i + 4].try_into().unwrap(), 1.0, ModoMistura::Normal);
                }
            }
        }
    });
}

/// A câmera repete o desenho do fundo, espelhado, em volta do canvas.
pub fn fundo_repete(p: &Projeto) -> bool {
    p.camera_ligada().is_some_and(|k| !k.fundo_so_no_canvas)
}

/// Um desenho deslocado, por cima de `out`, que cobre `r` na cena reduzida `n` vezes à metade.
#[allow(clippy::too_many_arguments)]
fn copiar_sobre(out: &mut [u8], r: &Ret, n: u8, (d, desl): (&Desenho, [i32; 2]), opacidade: f32, tinta: Option<[u8; 3]>, modo: ModoMistura) {
    let rw = (r[2] - r[0]) as usize;
    let m = (1 << n) - 1;
    let pintar = |out: &mut [u8], r: &Ret, x: i32, y: i32, px: &[u8]| {
        let i = ((y - r[1]) as usize * rw + (x - r[0]) as usize) * 4;
        for (b, px) in out[i..i + px.len()].chunks_exact_mut(4).zip(px.chunks_exact(4)) {
            if px[3] == 0 {
                continue;
            }
            let px = match tinta {
                Some(t) => [t[0], t[1], t[2], px[3]],
                None => px.try_into().unwrap(),
            };
            misturar_modo(b, px, opacidade, modo);
        }
    };
    if desl[0] & m == 0 && desl[1] & m == 0 {
        let d2 = [desl[0] >> n, desl[1] >> n];
        return em_faixas(out, r, |out, r| d.trechos_reduzidos(&ret(r).mover([-d2[0], -d2[1]]), n, |x, y, px| pintar(out, r, x + d2[0], y + d2[1], px)));
    }
    // o deslocamento cai no meio de um pixel reduzido: mistura os vizinhos, senão o desenho
    // andaria aos pulinhos
    let (lado, d2) = ((1 << n) as f32, [desl[0] >> n, desl[1] >> n]);
    let (fx, fy) = ((desl[0] & m) as f32 / lado, (desl[1] & m) as f32 / lado);
    let alvo = ret(r).cortar(&match d.alcance(n) {
        Some(c) => c.mover(d2).folga(1),
        None => return,
    });
    if alvo.vazio() {
        return;
    }
    let fonte = Retangulo { x0: alvo.x0 - d2[0] - 1, y0: alvo.y0 - d2[1] - 1, x1: alvo.x1 - d2[0], y1: alvo.y1 - d2[1] };
    let px = d.copiar_reduzido(&fonte, n);
    let fw = fonte.largura() as usize;
    em_faixas(out, r, |out, r| {
        let mut linha = vec![0u8; alvo.largura() as usize * 4];
        for y in alvo.y0.max(r[1])..alvo.y1.min(r[3]) {
            let i = (y - alvo.y0) as usize * fw * 4;
            for (x, q) in linha.chunks_exact_mut(4).enumerate() {
                let viz = [(i + x * 4, fx * fy), (i + x * 4 + 4, (1.0 - fx) * fy), (i + (fw + x) * 4, fx * (1.0 - fy)), (i + (fw + x) * 4 + 4, (1.0 - fx) * (1.0 - fy))];
                let alfa: f32 = viz.iter().map(|&(k, p)| px[k + 3] as f32 * p).sum();
                q.fill(0);
                if alfa >= 0.5 {
                    (0..3).for_each(|c| q[c] = (viz.iter().map(|&(k, p)| px[k + c] as f32 * px[k + 3] as f32 * p).sum::<f32>() / alfa).round() as u8);
                    q[3] = alfa.round() as u8;
                }
            }
            pintar(out, r, alvo.x0, y, &linha);
        }
    });
}

/// Reduz uma imagem RGBA (média por caixa) — usado nas miniaturas da timeline e capas.
pub fn reduzir(px: &[u8], w: u32, h: u32, nw: u32, nh: u32) -> Vec<u8> {
    let mut out = vec![0u8; (nw * nh * 4) as usize];
    for ny in 0..nh {
        let (y0, y1) = (ny * h / nh, ((ny + 1) * h / nh).max(ny * h / nh + 1).min(h));
        for nx in 0..nw {
            let (x0, x1) = (nx * w / nw, ((nx + 1) * w / nw).max(nx * w / nw + 1).min(w));
            let mut soma = [0u32; 4];
            let mut n = 0;
            for y in y0..y1 {
                for x in x0..x1 {
                    let i = ((y * w + x) * 4) as usize;
                    let a = px[i + 3] as u32;
                    for c in 0..3 {
                        soma[c] += px[i + c] as u32 * a;
                    }
                    soma[3] += a;
                    n += 1;
                }
            }
            let o = ((ny * nw + nx) * 4) as usize;
            if soma[3] > 0 {
                for c in 0..3 {
                    out[o + c] = (soma[c] / soma[3]) as u8;
                }
                out[o + 3] = (soma[3] / n.max(1)) as u8;
            }
        }
    }
    out
}

/// Miniatura de um frame (para a timeline e a capa do projeto).
pub fn miniatura(p: &Projeto, frame: u32, largura: u32) -> (u32, u32, Vec<u8>) {
    let altura = (largura * p.altura / p.largura.max(1)).max(1);
    (largura, altura, quadro_final(&Cena::simples(p, frame), largura, altura))
}

/// Conta-gotas: cor visível no ponto (sem onion).
pub fn conta_gotas(p: &Projeto, frame: u32, x: i32, y: i32) -> Option<[u8; 4]> {
    if !p.area().contem(x, y) {
        return None;
    }
    let v = compor_regiao(&Cena::simples(p, frame), &Retangulo { x0: x, y0: y, x1: x + 1, y1: y + 1 });
    Some([v[0], v[1], v[2], v[3]])
}

#[cfg(test)]
mod testes {
    use super::*;

    use clipbook_nucleo::Celula;

    #[test]
    fn frame_deslocado_aparece_no_lugar() {
        let mut p = Projeto::novo("t", 6, 4, 12);
        let id = p.garantir_desenho(0, 0);
        p.desenhos.get_mut(&id).unwrap().por(1, 1, [0, 0, 0, 255]);
        for d in [[0, 0], [3, 1], [-1, -1], [5, 0], [-2, 0], [0, 9], [-9, -9]] {
            p.camadas[0].celulas[0].desloc = d;
            let rapido = compor(&Cena::simples(&p, 0));
            let igual = |_: i32, _: i32, b: [u8; 4]| b;
            assert_eq!(rapido, compor(&Cena { previa: Some((0, &igual)), ..Cena::simples(&p, 0) }), "{d:?}");
            let escuros: Vec<u32> = (0..24).filter(|&k| rapido[k as usize * 4] == 0).collect();
            let (x, y) = (1 + d[0], 1 + d[1]);
            let dentro = (0..6).contains(&x) && (0..4).contains(&y);
            assert_eq!(escuros, if dentro { vec![(y * 6 + x) as u32] } else { vec![] }, "{d:?}");
        }
    }
    fn projeto_3_desenhos() -> Projeto {
        let mut p = Projeto::novo("t", 4, 1, 12);
        p.fundo_antigo = Some(clipbook_nucleo::Fundo::Cor { rgba: [255, 255, 255, 255] });
        p.camadas[0].celulas.clear();
        for x in 0..3 {
            let mut d = p.desenho_vazio();
            d.por(x, 0, [0, 0, 0, 255]);
            let id = p.adicionar_desenho(d);
            p.camadas[0].celulas.push(Celula::com(id, 2));
        }
        p
    }

    #[test]
    fn compoe_frame_com_exposicao() {
        let p = projeto_3_desenhos();
        let f = compor(&Cena::simples(&p, 3)); // frame 3 = desenho do meio
        assert_eq!(&f[4..8], &[0, 0, 0, 255]);
        assert_eq!(&f[0..4], &[255, 255, 255, 255]);
    }

    #[test]
    fn onion_tinge_vizinhos() {
        let p = projeto_3_desenhos();
        let cena = Cena { onion: Some(OpcoesOnion::default()), ..Cena::simples(&p, 2) };
        let f = compor(&cena);
        assert!(f[0] > f[1], "antes = avermelhado: {:?}", &f[0..4]);
        assert!(f[10] > f[8], "depois = azulado: {:?}", &f[8..12]);
        assert_eq!(&f[12..16], &[255, 255, 255, 255]);
    }

    /// No primeiro frame, o "antes" vem do fim da animação; desligado, não aparece.
    #[test]
    fn onion_emenda_o_fim_no_comeco() {
        let p = projeto_3_desenhos();
        let cena = Cena { onion: Some(OpcoesOnion::default()), ..Cena::simples(&p, 0) };
        let f = compor(&cena);
        assert!(f[8] > f[10] && f[8] < 255, "o último desenho, avermelhado: {:?}", &f[8..12]);
        let cena = Cena { onion: Some(OpcoesOnion { emendar: false, ..Default::default() }), ..Cena::simples(&p, 0) };
        let f = compor(&cena);
        assert_eq!(&f[8..12], &[255, 255, 255, 255]);
    }

    #[test]
    fn camada_em_multiplicar_escurece_a_de_baixo() {
        let mut p = projeto_3_desenhos(); // camada 0: preto no x = 0..2 (um por célula)
        let c = p.nova_camada();
        let mut d = p.desenho_vazio();
        for x in 0..4 {
            d.por(x, 0, [128, 128, 128, 255]);
        }
        let id = p.adicionar_desenho(d);
        p.camadas[c].celulas = vec![Celula::com(id, 6)];
        p.camadas[c].modo = ModoMistura::Multiplicar;
        let f = compor(&Cena::simples(&p, 0));
        assert_eq!(&f[0..4], &[0, 0, 0, 255], "preto × cinza = preto");
        assert_eq!(&f[4..8], &[128, 128, 128, 255], "branco × cinza = cinza");
        p.camadas[c].modo = ModoMistura::Adicionar;
        let f = compor(&Cena::simples(&p, 0));
        assert_eq!(&f[0..4], &[128, 128, 128, 255], "preto + cinza = cinza");
        assert_eq!(&f[4..8], &[255, 255, 255, 255], "branco + cinza = branco");
    }

    #[test]
    fn reduzir_mantem_media() {
        let px = [0, 0, 0, 255, 255, 255, 255, 255];
        assert_eq!(reduzir(&px, 2, 1, 1, 1), vec![127, 127, 127, 255]);
    }

    // ---- symbols

    use clipbook_nucleo::{Formato, Instancia};

    /// Um quadrado com borda suave e um miolo translúcido, e a mesma coisa como symbol.
    fn dois_iguais() -> (Projeto, Projeto, u64) {
        let mut p = Projeto::novo("t", 60, 40, 12);
        let mut d = p.desenho_vazio();
        for y in 10..30 {
            for x in 12..40 {
                d.por(x, y, [(x * 5) as u8, (y * 8) as u8, 40, if x < 20 { 130 } else { 255 }]);
            }
        }
        let id = p.adicionar_desenho(d);
        p.camadas[0].celulas = vec![Celula::com(id, 1)];
        let desenho = p.clone();
        let camadas = p.camada_de_um_frame(Celula::com(id, 1));
        let s = p.adicionar_simbolo("s", camadas);
        p.camadas[0].celulas = vec![Celula { simbolos: vec![Instancia::nova(s, p.centro_do_simbolo(s))], ..Celula::vazia(1) }];
        (desenho, p, s)
    }

    fn maior_diferenca(a: &[u8], b: &[u8]) -> u8 {
        a.iter().zip(b).map(|(x, y)| x.abs_diff(*y)).max().unwrap_or(0)
    }

    #[test]
    fn virar_symbol_nao_muda_a_imagem() {
        let (d, mut s, _) = dois_iguais();
        let cena = |p: &Projeto| compor(&Cena::simples(p, 0));
        assert!(maior_diferenca(&cena(&d), &cena(&s)) <= 1);
        // em todos os modos e com opacidade na camada
        let mut d = d;
        for modo in ModoMistura::TODOS {
            for p in [&mut d, &mut s] {
                (p.camadas[0].modo, p.camadas[0].opacidade) = (modo, 0.6);
            }
            assert!(maior_diferenca(&cena(&d), &cena(&s)) <= 2, "{modo:?}");
        }
        // deslocado um número inteiro de pixels
        let (mut d, mut s, _) = dois_iguais();
        d.camadas[0].celulas[0].desloc = [-9, 7];
        let i = &mut s.camadas[0].celulas[0].simbolos[0];
        i.p = [i.p[0] - 9.0, i.p[1] + 7.0];
        assert!(maior_diferenca(&cena(&d), &cena(&s)) <= 1);
    }

    /// 360°, espelhar duas vezes e formatos sem mexer dão a mesma imagem; por regiões também.
    #[test]
    fn contas_diferentes_mesma_imagem() {
        let (_, base, s) = dois_iguais();
        let certo = compor(&Cena::simples(&base, 0));
        let caixa = base.caixa_do_simbolo(s).unwrap();
        for (nome, muda) in [
            ("360", Box::new(|i: &mut Instancia| i.rot = 360.0) as Box<dyn Fn(&mut Instancia)>),
            ("180 e espelho", Box::new(|i: &mut Instancia| (i.rot, i.sx, i.sy) = (180.0, -1.0, -1.0))),
            ("perspectiva", Box::new(move |i: &mut Instancia| i.formato = Some(Formato::perspectiva(&None, caixa)))),
            ("malha", Box::new(move |i: &mut Instancia| i.formato = Some(Formato::malha(&None, caixa)))),
        ] {
            let mut p = base.clone();
            muda(&mut p.camadas[0].celulas[0].simbolos[0]);
            let px = compor(&Cena::simples(&p, 0));
            assert!(maior_diferenca(&certo, &px) <= 3, "{nome}: {}", maior_diferenca(&certo, &px));
        }
        // em pedaços, com o cache guardado
        let mut p = base.clone();
        (p.camadas[0].celulas[0].simbolos[0].rot, p.camadas[0].celulas[0].simbolos[0].opacidade) = (33.0, 0.5);
        let cache = Cache::default();
        let cena = Cena { cache: Some(&cache), ..Cena::simples(&p, 0) };
        let inteiro = compor(&cena);
        for (x0, y0) in [(0, 0), (30, 0), (0, 20), (30, 20)] {
            let px = compor_regiao(&cena, &Retangulo { x0, y0, x1: x0 + 30, y1: y0 + 20 });
            for y in 0..20 {
                let a = ((y0 + y) * 60 + x0) as usize * 4;
                assert_eq!(px[y as usize * 120..][..120], inteiro[a..a + 120]);
            }
        }
    }

    #[test]
    fn symbol_dentro_de_symbol_e_traco_ao_vivo() {
        let (_, mut p, s) = dois_iguais();
        let certo = compor(&Cena::simples(&p, 0));
        let camadas = p.camada_de_um_frame(Celula { simbolos: vec![Instancia::nova(s, p.centro_do_simbolo(s))], ..Celula::vazia(1) });
        let fora = p.adicionar_simbolo("fora", camadas);
        p.camadas[0].celulas[0].simbolos = vec![Instancia::nova(fora, p.centro_do_simbolo(fora))];
        assert!(maior_diferenca(&certo, &compor(&Cena::simples(&p, 0))) <= 1);
        // o traço ao vivo fica embaixo do symbol, como vai ficar depois de pronto
        let verde = |_: i32, _: i32, _: [u8; 4]| [0, 255, 0, 255];
        let px = compor(&Cena { previa: Some((0, &verde)), ..Cena::simples(&p, 0) });
        let em = |x: usize, y: usize| [px[(y * 60 + x) * 4], px[(y * 60 + x) * 4 + 1], px[(y * 60 + x) * 4 + 2]];
        assert_eq!((em(2, 2), em(30, 20)), ([0, 255, 0], [150, 160, 40]));
        // um ciclo num arquivo estragado não trava
        p.simbolos.iter_mut().find(|x| x.id == s).unwrap().camadas[0].celulas[0].simbolos.push(Instancia::nova(fora, [0.0, 0.0]));
        compor(&Cena::simples(&p, 0));
    }

    #[test]
    fn miniatura_do_symbol_e_fundo_apagado() {
        let (_, p, s) = dois_iguais();
        let cache = Cache::default();
        let m = miniatura_do_simbolo(&p, &cache, s, 0, 50);
        assert!(m[(25 * 50 + 25) * 4 + 3] == 255 && m[3] == 0);
        let cena = compor(&Cena::simples(&p, 0));
        let f = cena_de_fundo(&p, cena.clone(), &p.canvas(), &Instancia::nova(s, [3.0, 3.0]), &p.canvas(), 1.0);
        assert!(maior_diferenca(&cena, &f) <= 1, "sem mudança, a cena aparece igual");
        let i = &p.camadas[0].celulas[0].simbolos[0];
        assert!(cache.toca(&p, i, 0, [30.0, 20.0], 1.0) && !cache.toca(&p, i, 0, [3.0, 3.0], 3.0));
    }

    /// Cada filtro num symbol grande em 1080p: com o resultado guardado e mudando a cada quadro.
    #[test]
    #[ignore]
    fn tempo_dos_filtros() {
        let mut p = Projeto::novo("t", 1920, 1080, 12);
        let mut d = p.desenho_vazio();
        for y in 200..800 {
            for x in 300..900 {
                d.por(x, y, [200, 90, 40, 255]);
            }
        }
        let id = p.adicionar_desenho(d);
        let camadas = p.camada_de_um_frame(Celula::com(id, 1));
        let s = p.adicionar_simbolo("s", camadas);
        let c = p.centro_do_simbolo(s);
        let cache = Cache::default();
        for nome in ["nada", "desfoque 40", "sombra 40", "brilho 50", "cor"] {
            for muda in [false, true] {
                let t = std::time::Instant::now();
                for k in 0..20 {
                    let mut i = Instancia::nova(s, c);
                    let v = if muda { k as f64 * 0.1 } else { 0.0 };
                    match nome {
                        "desfoque 40" => (i.filtros.desfoque.ligado, i.filtros.desfoque.tamanho) = (true, 40.0 - v),
                        "sombra 40" => (i.filtros.sombra.ligada, i.filtros.sombra.suavidade) = (true, 40.0 - v),
                        "brilho 50" => (i.filtros.brilho.ligado, i.filtros.brilho.tamanho) = (true, 50.0 - v),
                        "cor" => i.cor.brilho = 0.2 + v * 0.1,
                        _ => {}
                    }
                    p.camadas[0].celulas[0].simbolos = vec![i];
                    drop(compor(&Cena { cache: Some(&cache), ..Cena::simples(&p, 0) }));
                }
                eprintln!("{nome}{}: {:.1} ms", if muda { " mudando" } else { "" }, t.elapsed().as_secs_f64() * 50.0);
            }
        }
    }

    /// Quanto leva cada quadro em 1080p (cargo test --release -p clipbook_render -- --ignored --nocapture).
    #[test]
    #[ignore]
    fn tempo_de_tres_symbols_girando() {
        let mut p = Projeto::novo("t", 1920, 1080, 12);
        let mut d = p.desenho_vazio();
        for y in 200..800 {
            for x in 300..900 {
                d.por(x, y, [200, 90, 40, 255]);
            }
        }
        let id = p.adicionar_desenho(d);
        let camadas = p.camada_de_um_frame(Celula::com(id, 1));
        let s = p.adicionar_simbolo("s", camadas);
        let c = p.centro_do_simbolo(s);
        let caixa = p.caixa_do_simbolo(s).unwrap();
        for formato in [None, Some(Formato::perspectiva(&None, caixa)), Some(Formato::malha(&None, caixa))] {
            let cache = Cache::default();
            let mut vazio = p.clone();
            vazio.camadas[0].celulas[0].simbolos.clear();
            let t = std::time::Instant::now();
            (0..30).for_each(|_| drop(compor(&Cena::simples(&vazio, 0))));
            eprintln!("só o papel: {:.1} ms", t.elapsed().as_secs_f64() * 1000.0 / 30.0);
            let t = std::time::Instant::now();
            for k in 0..30 {
                let v = (0..3).map(|j| Instancia { p: [400.0 + 550.0 * j as f64, 540.0], rot: k as f64 * 7.0 + 1.0, sx: 0.9, formato: formato.clone(), ..Instancia::nova(s, c) });
                p.camadas[0].celulas[0].simbolos = v.collect();
                compor(&Cena { cache: Some(&cache), ..Cena::simples(&p, 0) });
            }
            eprintln!("{:.1} ms por quadro", t.elapsed().as_secs_f64() * 1000.0 / 30.0);
        }
    }
}
