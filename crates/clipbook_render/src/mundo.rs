//! O que a câmera vê.
//!
//! A cena é montada uma vez, reta, num [`Mundo`] (a região que interessa, reduzida quando a
//! câmera está afastada), e cada quadro do vídeo é um recorte dele, girado e no tamanho certo.
//! Com a câmera lisa, vários quadros saem da mesma cena montada.

use clipbook_nucleo::{Pose, Projeto, Retangulo, MAX_REDUCAO};

use crate::simbolos::{em_faixas, misturadas, Imagem};
use crate::{compor, compor_reduzido, reduzir, Cena};

/// Maior cena montada de uma vez, em pixels.
const LIMITE: usize = 24_000_000;

/// Uma região da cena, montada.
pub struct Mundo {
    /// Quantas vezes foi reduzida à metade.
    pub n: u8,
    /// Região, nos pixels reduzidos.
    pub ret: Retangulo,
    /// RGBA, linha a linha.
    pub px: Vec<u8>,
}

/// Quantas vezes reduzir à metade quando um pixel da imagem final cobre `passo` pixels da cena.
/// Sobra sempre ao menos um pixel da cena para cada pixel final.
pub fn reducao(passo: f64) -> u8 {
    if passo.is_finite() && passo > 1.0 { ((passo + 1e-9).log2().floor() as u8).min(MAX_REDUCAO) } else { 0 }
}

/// Pixels da cena por pixel de uma imagem final com `largura` de largura.
pub fn passo(p: &Projeto, pose: &Pose, largura: f64) -> f64 {
    p.largura as f64 / largura.max(1.0) / pose.z
}

/// Região (nos pixels reduzidos) que todas as poses alcançam, com uma folga para a borda.
pub fn regiao(p: &Projeto, poses: &[Pose], n: u8) -> Retangulo {
    poses.iter().fold(Retangulo::default(), |r, k| r.uniao(&k.caixa(p.tamanho()))).reduzido(n).folga(2)
}

impl Mundo {
    pub fn montar(c: &Cena, ret: Retangulo, n: u8) -> Self {
        Self { n, ret, px: compor_reduzido(c, &ret, n) }
    }

    /// O quadro que a câmera vê daqui.
    pub fn filmar(&self, pose: &Pose, tam: [f64; 2], w: u32, h: u32) -> Vec<u8> {
        let mut out = vec![0u8; (w * h * 4) as usize];
        if self.ret.vazio() {
            return out;
        }
        let k = 1.0 / (1u32 << self.n) as f64;
        // lugar, na cena montada, de um ponto do quadro
        let em = |x: f64, y: f64| {
            let p = pose.desver([x * tam[0] / w as f64, y * tam[1] / h as f64], tam);
            [p[0] * k - self.ret.x0 as f64 - 0.5, p[1] * k - self.ret.y0 as f64 - 0.5]
        };
        let (o, a, b) = (em(0.0, 0.0), em(1.0, 0.0), em(0.0, 1.0));
        let (dx, dy) = ([a[0] - o[0], a[1] - o[1]], [b[0] - o[0], b[1] - o[1]]);
        let img = Imagem { w: self.ret.largura() as i32, h: self.ret.altura() as i32, px: &self.px };
        // reduzindo, cada pixel é a média de 4 lugares dele; senão linhas finas piscariam
        let quatro = dx[0].hypot(dx[1]) > 1.001;
        let fixo = |v: f64| (v * (1i64 << 32) as f64).round() as i64;
        let lugares: &[[f64; 2]] = if quatro { &[[0.25, 0.25], [0.75, 0.25], [0.25, 0.75], [0.75, 0.75]] } else { &[[0.5, 0.5]] };
        let (du, dv) = (fixo(dx[0]), fixo(dx[1]));
        let desvios: Vec<[i64; 2]> = lugares.iter().map(|l| [0, 1].map(|i| fixo(dx[i] * l[0] + dy[i] * l[1]))).collect();
        em_faixas(&mut out, &[0, 0, w as i32, h as i32], |px, r| {
            for (linha, y) in px.chunks_exact_mut(w as usize * 4).zip(r[1]..r[3]) {
                let (mut u, mut v) = (fixo(o[0] + dy[0] * y as f64), fixo(o[1] + dy[1] * y as f64));
                for q in linha.chunks_exact_mut(4) {
                    if let [d] = desvios[..] {
                        if let Some(cor) = misturadas(&img, ((u + d[0]) >> 24) as i32, ((v + d[1]) >> 24) as i32) {
                            q.copy_from_slice(&cor);
                        }
                    } else {
                        let mut s = [2u32; 4];
                        for d in &desvios {
                            if let Some(cor) = misturadas(&img, ((u + d[0]) >> 24) as i32, ((v + d[1]) >> 24) as i32) {
                                (0..4).for_each(|c| s[c] += cor[c] as u32);
                            }
                        }
                        (0..4).for_each(|c| q[c] = (s[c] / 4) as u8);
                    }
                    u += du;
                    v += dv;
                }
            }
        });
        out
    }
}

/// Os quadros do vídeo, do tamanho `w`×`h`, com a câmera em cada uma das `poses` sobre o mesmo
/// frame. Cada um vai para `sai`, na ordem; devolver `false` para.
pub fn filmar(c: &Cena, poses: &[Pose], w: u32, h: u32, sai: &mut dyn FnMut(Vec<u8>) -> bool) -> bool {
    let p = c.projeto;
    let tam = p.tamanho();
    let mut i = 0;
    while i < poses.len() {
        // camadas Longe ou presas na tela: cada uma é filmada de um lugar
        if p.camera_das_distancias().is_some() && poses[i] != Pose::do_canvas(p.largura, p.altura) {
            let proprio = crate::Cache::default();
            let ctx = crate::simbolos::Ctx { p, cache: c.cache.unwrap_or(&proprio), nivel: 0, red: 0 };
            if !sai(c.filmar_por_camadas(&ctx, &poses[i], w, h)) {
                return false;
            }
            i += 1;
            continue;
        }
        // em cima do canvas, a conta é a mesma de um projeto sem câmera
        if poses[i].em_pixels(tam) == Some([0, 0]) {
            let px = compor(c);
            if !sai(if (w, h) == (p.largura, p.altura) { px } else { reduzir(&px, p.largura, p.altura, w, h) }) {
                return false;
            }
            i += 1;
            continue;
        }
        // juntos enquanto couberem numa cena só e não sobrar muita coisa em volta
        let nivel = |v: &[Pose]| reducao(v.iter().map(|k| passo(p, k, w as f64)).fold(f64::MAX, f64::min));
        let mut n = nivel(&poses[i..=i]);
        let mut ret = regiao(p, &poses[i..=i], n);
        let mut soma = ret.pixels();
        let mut j = i + 1;
        while j < poses.len() {
            let m = nivel(&poses[i..=j]);
            let r = regiao(p, &poses[i..=j], m);
            soma += regiao(p, &poses[j..=j], nivel(&poses[j..=j])).pixels();
            if r.pixels() > soma || r.pixels() > LIMITE {
                break;
            }
            (n, ret) = (m, r);
            j += 1;
        }
        while ret.pixels() > LIMITE && n < MAX_REDUCAO {
            n += 1;
            ret = regiao(p, &poses[i..j], n);
        }
        let mundo = Mundo::montar(c, ret, n);
        for pose in &poses[i..j] {
            if !sai(mundo.filmar(pose, tam, w, h)) {
                return false;
            }
        }
        i = j;
    }
    true
}

/// O frame como sai no vídeo: pela câmera, se ela estiver ligada.
pub fn quadro_final(c: &Cena, w: u32, h: u32) -> Vec<u8> {
    let p = c.projeto;
    let pose = p.camera_ligada().map_or(Pose::do_canvas(p.largura, p.altura), |k| k.em(c.frame as f64));
    let mut out = Vec::new();
    filmar(c, &[pose], w, h, &mut |px| {
        out = px;
        true
    });
    out
}

#[cfg(test)]
mod testes {
    use super::*;
    use clipbook_nucleo::{Camera, Celula, Desenho, Fundo, Instancia, ModoMistura};

    fn pintar(d: &mut Desenho, r: Retangulo, cor: [u8; 4]) {
        d.editar(&r, |_, _, px| px.chunks_exact_mut(4).for_each(|q| q.copy_from_slice(&cor)));
    }

    /// Uma cena que passa dos quatro lados do canvas, em duas camadas.
    fn cena() -> Projeto {
        let mut p = Projeto::novo("t", 192, 108, 12);
        p.camera = Some(Camera::nova(192, 108));
        let mut d = p.desenho_vazio();
        for k in -40..60i32 {
            let cor = [(k * 7).rem_euclid(256) as u8, (k * 31).rem_euclid(256) as u8, 120, if k % 3 == 0 { 140 } else { 255 }];
            pintar(&mut d, Retangulo::novo(k * 16, (k * 37).rem_euclid(300) - 100, k * 16 + 14, (k * 37).rem_euclid(300) - 30), cor);
        }
        let id = p.adicionar_desenho(d);
        p.camadas[0].celulas = vec![Celula { desloc: [3, -5], ..Celula::com(id, 2) }];
        let c = p.nova_camada();
        let mut d = p.desenho_vazio();
        pintar(&mut d, Retangulo::novo(-200, 20, 400, 60), [250, 200, 20, 255]);
        let id = p.adicionar_desenho(d);
        p.camadas[c].celulas = vec![Celula::com(id, 2)];
        (p.camadas[c].modo, p.camadas[c].opacidade) = (ModoMistura::Multiplicar, 0.7);
        p
    }

    fn com(p: &Projeto, pose: Pose) -> Projeto {
        let mut p = p.clone();
        p.camera.as_mut().unwrap().chaves[0].pose = pose;
        p
    }

    fn media(a: &[u8], b: &[u8]) -> f64 {
        a.iter().zip(b).map(|(x, y)| x.abs_diff(*y) as f64).sum::<f64>() / a.len() as f64
    }

    #[test]
    fn camera_no_canvas_e_igual_a_sem_camera() {
        let p = cena();
        let mut sem = p.clone();
        sem.camera = None;
        assert_eq!(quadro_final(&Cena::simples(&p, 0), 192, 108), compor(&Cena::simples(&sem, 0)));
        // andando pixels inteiros, é um recorte da cena
        let base = Pose::do_canvas(192, 108);
        let q = quadro_final(&Cena::simples(&com(&p, Pose { c: [base.c[0] - 150.0, base.c[1] + 40.0], ..base }), 0), 192, 108);
        let r = p.canvas().mover([-150, 40]);
        assert_eq!(q, crate::compor_regiao(&Cena::simples(&p, 0), &r));
        // quatro voltas de 90 graus também
        let q = quadro_final(&Cena::simples(&com(&p, Pose { r: 180.0, ..base }), 0), 192, 108);
        let certo: Vec<u8> = compor(&Cena::simples(&p, 0)).chunks_exact(4).rev().flatten().copied().collect();
        assert!(media(&q, &certo) < 0.01);
    }

    #[test]
    fn afastada_e_aproximada_mostram_o_lugar_certo() {
        let p = cena();
        let base = Pose::do_canvas(192, 108);
        // metade do tamanho: é a média de 2 por 2 da cena inteira
        for (z, n) in [(0.5, 1u8), (0.25, 2)] {
            let k = Pose { z, ..base };
            let q = quadro_final(&Cena::simples(&com(&p, k), 0), 192, 108);
            let r = k.caixa(p.tamanho());
            let certo = reduzir(&crate::compor_regiao(&Cena::simples(&p, 0), &r), r.largura(), r.altura(), 192, 108);
            assert_eq!(reducao(1.0 / z), n);
            assert!(media(&q, &certo) < 1.5, "{z}: {}", media(&q, &certo));
        }
        // duas vezes maior: um ponto no meio de uma cor lisa
        let mut p = p;
        p.camadas.truncate(1);
        let mut d = p.desenho_vazio();
        pintar(&mut d, Retangulo::novo(500, 300, 520, 310), [10, 200, 30, 255]);
        let id = p.adicionar_desenho(d);
        p.camadas[0].celulas = vec![Celula::com(id, 1)];
        for r in [0.0, 37.0, 90.0, 900.0] {
            let k = Pose { c: [510.0, 305.0], z: 3.0, r };
            let q = quadro_final(&Cena::simples(&com(&p, k), 0), 192, 108);
            let verdes = q.chunks_exact(4).filter(|c| c[0] < 130).count() as f64;
            assert_eq!(q[(54 * 192 + 96) * 4..][..3], [10, 200, 30]);
            assert!((verdes - 60.0 * 30.0).abs() < 130.0, "{r}: {verdes}");
        }
    }

    #[test]
    fn varios_quadros_de_uma_cena_saem_iguais_a_um_por_um() {
        let p = cena();
        let a = Pose { c: [10.0, 30.0], z: 0.8, r: 12.0 };
        let b = Pose { c: [300.0, 80.0], z: 1.7, r: -40.0 };
        let poses: Vec<Pose> = (0..5).map(|i| a.entre(&b, i as f64 / 5.0)).collect();
        let mut juntos = Vec::new();
        filmar(&Cena::simples(&p, 0), &poses, 96, 54, &mut |q| { juntos.push(q); true });
        assert_eq!(juntos.len(), 5);
        for (q, k) in juntos.iter().zip(&poses) {
            let so = quadro_final(&Cena::simples(&com(&p, *k), 0), 96, 54);
            assert!(media(q, &so) < 1.0, "{}", media(q, &so));
        }
    }

    #[test]
    fn symbol_fora_do_canvas_aparece() {
        let mut p = cena();
        p.camadas.truncate(1);
        let mut d = p.desenho_vazio();
        pintar(&mut d, Retangulo::novo(900, -400, 960, -360), [10, 20, 200, 255]);
        let id = p.adicionar_desenho(d);
        let camadas = p.camada_de_um_frame(Celula::com(id, 1));
        let s = p.adicionar_simbolo("s", camadas);
        p.camadas[0].celulas = vec![Celula { simbolos: vec![Instancia { rot: 45.0, ..Instancia::nova(s, p.centro_do_simbolo(s)) }], ..Celula::vazia(1) }];
        for z in [1.0, 0.3, 0.1, 4.0] {
            let q = quadro_final(&Cena::simples(&com(&p, Pose { c: [930.0, -380.0], z, r: 0.0 }), 0), 192, 108);
            let c = &q[(54 * 192 + 96) * 4..][..4];
            assert!(c[2] > 190 && c[0] < 60, "{z}: {c:?}");
        }
    }

    #[test]
    fn fundo_continua_alem_do_canvas() {
        let mut p = cena();
        p.camadas.truncate(1);
        p.camadas[0].celulas = vec![Celula::vazia(1)];
        let longe = Pose { c: [5000.0, 54.0], z: 1.0, r: 0.0 };
        let cor = |p: &Projeto| quadro_final(&Cena::simples(&com(p, longe), 0), 192, 108)[..4].to_vec();
        p.fundo_antigo = Some(Fundo::Cor { rgba: [1, 2, 3, 255] });
        assert_eq!(cor(&p), [1, 2, 3, 255]);
        // imagem: se repete virada, e a emenda não aparece
        let px: Vec<u8> = (0..108).flat_map(|_| (0..192u32).flat_map(|x| [x as u8, 0, 0, 255])).collect();
        let id = p.adicionar_desenho(Desenho::de_px(192, 108, &px));
        p.fundo_antigo = Some(Fundo::Imagem { desenho: id });
        let q = crate::compor_regiao(&Cena::simples(&p, 0), &Retangulo::novo(-3, 0, 1, 1));
        assert_eq!(q.chunks_exact(4).map(|c| c[0]).collect::<Vec<_>>(), [2, 1, 0, 0]);
        let q = crate::compor_regiao(&Cena::simples(&p, 0), &Retangulo::novo(190, 0, 194, 1));
        assert_eq!(q.chunks_exact(4).map(|c| c[0]).collect::<Vec<_>>(), [190, 191, 191, 190]);
        p.camera.as_mut().unwrap().fundo_so_no_canvas = true;
        assert_eq!(cor(&p), clipbook_nucleo::COR_PAPEL);
    }

    /// cargo test --release -p clipbook_render tempo_da_camera -- --ignored --nocapture
    #[test]
    #[ignore]
    fn tempo_da_camera() {
        let mut p = Projeto::novo("t", 1920, 1080, 12);
        p.camera = Some(Camera::nova(1920, 1080));
        let mut d = p.desenho_vazio();
        pintar(&mut d, Retangulo::novo(-2880, -1620, 4800, 2700), [90, 160, 120, 255]);
        let id = p.adicionar_desenho(d);
        p.camadas[0].celulas = vec![Celula::com(id, 1)];
        for x in [300, 900] {
            let c = p.nova_camada();
            let mut d = p.desenho_vazio();
            pintar(&mut d, Retangulo::novo(x, 100, x + 500, 900), [200, 60, 40, 255]);
            let id = p.adicionar_desenho(d);
            p.camadas[c].celulas = vec![Celula::com(id, 1)];
        }
        let base = Pose::do_canvas(1920, 1080);
        for (nome, pose) in [("no canvas", base), ("pan quebrado", Pose { c: [1000.3, 500.7], ..base }), ("170% girando", Pose { z: 1.7, r: 20.0, ..base }), ("100% girando", Pose { r: 30.0, ..base }), ("60%", Pose { z: 0.6, r: 10.0, ..base }), ("25%", Pose { z: 0.25, r: 5.0, ..base })] {
            let q = com(&p, pose);
            quadro_final(&Cena::simples(&q, 0), 1920, 1080);
            let t = std::time::Instant::now();
            (0..20).for_each(|_| drop(quadro_final(&Cena::simples(&q, 0), 1920, 1080)));
            eprintln!("{nome}: {:.1} ms", t.elapsed().as_secs_f64() * 50.0);
        }
    }
}
