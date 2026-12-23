//! Cor, desfoque, sombra e brilho em volta de uma instância.
//!
//! O desfoque são três médias seguidas (quase um gaussiano), que custam o mesmo em qualquer
//! tamanho; abaixo do tamanho 3 a conta é a exata, porque as médias erram na borda. Os grandes são
//! feitos numa imagem menor: a diferença não aparece e fica bem mais rápido. As cores estão
//! pré-multiplicadas, então nada do que é transparente suja a borda.

use clipbook_nucleo::{Cor, Filtros};

use crate::simbolos::Ret;

/// Roda `f` em cada linha, dividindo entre os núcleos quando compensa.
fn por_linha<T: Send>(v: &mut [T], w: usize, custo: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    let h = v.len() / w.max(1);
    let n = (v.len() * custo / 120_000).clamp(1, 4).min(std::thread::available_parallelism().map_or(1, |n| n.get()));
    if n == 1 {
        return v.chunks_mut(w).enumerate().for_each(|(y, l)| f(y, l));
    }
    let linhas = h.div_ceil(n);
    std::thread::scope(|s| {
        for (k, faixa) in v.chunks_mut(linhas * w).enumerate() {
            let f = &f;
            s.spawn(move || faixa.chunks_mut(w).enumerate().for_each(|(y, l)| f(k * linhas + y, l)));
        }
    });
}

/// Metade da largura de cada uma das três médias.
fn caixas(s: f64) -> [usize; 3] {
    let mut w = (4.0 * s * s + 1.0).sqrt().floor() as i64;
    if w % 2 == 0 {
        w -= 1;
    }
    let m = ((12.0 * s * s - (3 * w * w + 12 * w + 9) as f64) / (-4 * w - 4) as f64).round() as i64;
    [0, 1, 2].map(|i| ((if i < m { w } else { w + 2 }) - 1) as usize / 2)
}

fn media<const N: usize>(a: &[[f32; N]], b: &mut [[f32; N]], r: usize) {
    let (w, k) = (a.len(), 1.0 / (2 * r + 1) as f32);
    let mut s = [0f32; N];
    a.iter().take(r + 1).for_each(|p| (0..N).for_each(|c| s[c] += p[c]));
    for x in 0..w {
        (0..N).for_each(|c| b[x][c] = s[c] * k);
        if x + r + 1 < w {
            (0..N).for_each(|c| s[c] += a[x + r + 1][c]);
        }
        if x >= r {
            (0..N).for_each(|c| s[c] -= a[x - r][c]);
        }
    }
}

/// Desfoca as linhas e devolve a imagem deitada: duas vezes seguidas dão o desfoque inteiro.
fn deitar<const N: usize>(a: &[[f32; N]], w: usize, s: f64) -> Vec<[f32; N]> {
    let h = a.len() / w;
    let mut linhas = a.to_vec();
    if s < 3.0 {
        let r = (3.5 * s).ceil() as usize;
        let k: Vec<f32> = (0..=2 * r).map(|i| (-(i as f64 - r as f64).powi(2) / (2.0 * s * s)).exp() as f32).collect();
        let t: f32 = k.iter().sum();
        por_linha(&mut linhas, w, r, |y, l| {
            let a = &a[y * w..(y + 1) * w];
            for (x, o) in l.iter_mut().enumerate() {
                let mut v = [0f32; N];
                let (i0, i1) = (r.saturating_sub(x), (2 * r).min(w - 1 + r - x));
                for i in i0..=i1 {
                    let p = &a[x + i - r];
                    (0..N).for_each(|c| v[c] += p[c] * k[i]);
                }
                *o = v.map(|v| v / t);
            }
        });
    } else {
        let r = caixas(s);
        por_linha(&mut linhas, w, 3, |_, l| {
            let mut t = vec![[0f32; N]; w];
            media(l, &mut t, r[0]);
            media(&t, l, r[1]);
            media(l, &mut t, r[2]);
            l.copy_from_slice(&t);
        });
    }
    let mut b = vec![[0f32; N]; w * h];
    por_linha(&mut b, h, 1, |x, col| col.iter_mut().enumerate().for_each(|(y, q)| *q = linhas[y * w + x]));
    b
}

fn desfocar<const N: usize>(a: Vec<[f32; N]>, w: usize, s: f64) -> Vec<[f32; N]> {
    if s < 0.3 || a.is_empty() {
        return a;
    }
    let h = a.len() / w;
    // quantas vezes dá para diminuir e ainda sobrar um desfoque de 4 ou mais
    let n = (1..=4).map(|k| 1usize << k).take_while(|&n| s / n as f64 >= 4.0).last().unwrap_or(1);
    if n == 1 {
        return deitar(&deitar(&a, w, s), h, s);
    }
    let (mw, mh) = (w.div_ceil(n), h.div_ceil(n));
    let mut menor = vec![[0f32; N]; mw * mh];
    por_linha(&mut menor, mw, n * n, |y, l| {
        for linha in a[y * n * w..].chunks(w).take(n) {
            for (o, grupo) in l.iter_mut().zip(linha.chunks(n)) {
                grupo.iter().for_each(|p| (0..N).for_each(|c| o[c] += p[c]));
            }
        }
        let k = 1.0 / (n * n) as f32;
        l.iter_mut().for_each(|o| *o = o.map(|v| v * k));
    });
    // diminuir e aumentar já desfocam um pouco: 1/12 + 1/6
    let s = ((s / n as f64).powi(2) - 0.25).sqrt();
    let menor = deitar(&deitar(&menor, mw, s), mh, s);
    let lugar = |x: usize, fim: usize| {
        let v = ((x as f32 + 0.5) / n as f32 - 0.5).max(0.0);
        let i = (v as usize).min(fim - 1);
        (i, (i + 1).min(fim - 1), v - i as f32)
    };
    let mut a = a;
    por_linha(&mut a, w, 2, |y, l| {
        let (y0, y1, v) = lugar(y, mh);
        let (c0, c1) = (&menor[y0 * mw..][..mw], &menor[y1 * mw..][..mw]);
        let linha: Vec<[f32; N]> = c0.iter().zip(c1).map(|(p, q)| std::array::from_fn(|c| p[c] + (q[c] - p[c]) * v)).collect();
        for (x, o) in l.iter_mut().enumerate() {
            let (x0, x1, u) = lugar(x, mw);
            (0..N).for_each(|c| o[c] = linha[x0][c] + (linha[x1][c] - linha[x0][c]) * u);
        }
    });
    a
}

/// Quanto a imagem pronta passa da original para cada lado, em pixels dela.
pub fn folga(f: &Filtros, escala: f64) -> i32 {
    if f.algum() { (f.folga() * escala).ceil() as i32 + 2 } else { 0 }
}

/// Aplica a cor e os filtros. `px` (pré-multiplicado) cobre `de`; o resultado cobre `para`.
pub fn aplicar(px: &[u8], de: &Ret, para: &Ret, cor: &Cor, f: &Filtros, escala: f64) -> Vec<u8> {
    let (w, h) = ((para[2] - para[0]) as usize, (para[3] - para[1]) as usize);
    let mut out = vec![0u8; w * h * 4];
    let dw = (de[2] - de[0]) as usize;
    if w == 0 || h == 0 || px.is_empty() {
        return out;
    }
    let colorido;
    let px = if cor.neutra() {
        px
    } else {
        colorido = colorir(px, dw, cor);
        &colorido
    };
    if !f.algum() {
        for y in de[1].max(para[1])..de[3].min(para[3]) {
            let (x0, x1) = (de[0].max(para[0]), de[2].min(para[2]));
            if x1 > x0 {
                let (a, b) = (((y - de[1]) as usize * dw + (x0 - de[0]) as usize) * 4, ((y - para[1]) as usize * w + (x0 - para[0]) as usize) * 4);
                let n = (x1 - x0) as usize * 4;
                out[b..b + n].copy_from_slice(&px[a..a + n]);
            }
        }
        return out;
    }
    // tudo o que pode aparecer: o desenho e a volta dele
    let g = folga(f, escala);
    let r: Ret = [de[0] - g, de[1] - g, de[2] + g, de[3] + g];
    let (rw, rh) = ((r[2] - r[0]) as usize, (r[3] - r[1]) as usize);
    let g = g as usize;
    let no_meio = |x: usize, y: usize| (x >= g && y >= g && x < rw - g && y < rh - g).then(|| ((y - g) * dw + x - g) * 4);
    let desf = if f.desfoque.ligado { f.desfoque.tamanho * escala } else { 0.0 };
    let desenho: Vec<[f32; 4]> = desfocar((0..rw * rh).map(|i| no_meio(i % rw, i / rw).map_or([0.0; 4], |k| [px[k], px[k + 1], px[k + 2], px[k + 3]].map(f32::from))).collect(), rw, desf);
    // sombra e brilho: só o alfa, pintado de uma cor
    let halo = |s: f64| -> Vec<[f32; 1]> { desfocar(desenho.iter().map(|q| [q[3]]).collect(), rw, s * escala) };
    let sombra = (f.sombra.ligada && f.sombra.forca > 0.0).then(|| {
        let (sn, cs) = f.sombra.angulo.to_radians().sin_cos();
        let d = [cs, sn].map(|v| (v * f.sombra.distancia * escala).round() as i32);
        (halo(f.sombra.suavidade), f.sombra.forca as f32, f.sombra.cor.map(f32::from), d)
    });
    let brilho = (f.brilho.ligado && f.brilho.forca > 0.0).then(|| (halo(f.brilho.tamanho), f.brilho.forca as f32, f.brilho.cor.map(f32::from), [0, 0]));
    let so_sombra = f.sombra.ligada && f.sombra.so_ela;
    por_linha(&mut out, w * 4, 1, |y, l| {
        let y = y as i32 + para[1] - r[1];
        for (x, q) in l.chunks_exact_mut(4).enumerate() {
            let x = x as i32 + para[0] - r[0];
            let em = |x: i32, y: i32| (x >= 0 && y >= 0 && (x as usize) < rw && (y as usize) < rh).then(|| y as usize * rw + x as usize);
            let mut c = [0f32; 4];
            let mut sobre = |t: [f32; 4]| {
                let k = 1.0 - t[3] / 255.0;
                (0..4).for_each(|i| c[i] = t[i] + c[i] * k);
            };
            for (v, forca, cor, d) in [&sombra, &brilho].into_iter().flatten() {
                if let Some(i) = em(x - d[0], y - d[1]) {
                    let a = (v[i][0] * forca).min(255.0);
                    if a > 0.0 {
                        sobre([cor[0] * a / 255.0, cor[1] * a / 255.0, cor[2] * a / 255.0, a]);
                    }
                }
            }
            if let Some(i) = em(x, y).filter(|_| !so_sombra) {
                if desenho[i][3] > 0.0 {
                    sobre(desenho[i]);
                }
            }
            (0..4).for_each(|i| q[i] = (c[i] + 0.5).clamp(0.0, 255.0) as u8);
            // arredondar não pode deixar a cor maior que o alfa
            (0..3).for_each(|i| q[i] = q[i].min(q[3]));
        }
    });
    out
}

fn colorir(px: &[u8], w: usize, cor: &Cor) -> Vec<u8> {
    let m = cor.matriz().map(|l| [l[0] as f32, l[1] as f32, l[2] as f32, l[3] as f32 / 255.0]);
    let mut v = px.to_vec();
    por_linha(&mut v, w.max(1) * 4, 1, |_, l| {
        for q in l.chunks_exact_mut(4).filter(|q| q[3] > 0) {
            let (c, a) = ([q[0] as f32, q[1] as f32, q[2] as f32], q[3] as f32);
            (0..3).for_each(|i| q[i] = ((m[i][0] * c[0] + m[i][1] * c[1] + m[i][2] * c[2] + m[i][3] * a).clamp(0.0, a) + 0.5) as u8);
        }
    });
    v
}

#[cfg(test)]
mod testes {
    use super::*;
    use clipbook_nucleo::{BrilhoEmVolta, Desfoque, Sombra};

    /// O desfoque gaussiano pela definição.
    fn certo(a: &[f32], w: usize, s: f64) -> Vec<f32> {
        let h = a.len() / w;
        let r = (5.0 * s).ceil() as i64;
        let k: Vec<f64> = (-r..=r).map(|i| (-(i * i) as f64 / (2.0 * s * s)).exp()).collect();
        let t: f64 = k.iter().sum();
        let passa = |a: &dyn Fn(i64, i64) -> f64, x: i64, y: i64, dx: i64, dy: i64| (-r..=r).map(|i| a(x + i * dx, y + i * dy) * k[(i + r) as usize]).sum::<f64>() / t;
        let em = |x: i64, y: i64| if x < 0 || y < 0 || x >= w as i64 || y >= h as i64 { 0.0 } else { a[y as usize * w + x as usize] as f64 };
        let l: Vec<f64> = (0..w * h).map(|i| passa(&em, (i % w) as i64, (i / w) as i64, 1, 0)).collect();
        let em = |x: i64, y: i64| if x < 0 || y < 0 || x >= w as i64 || y >= h as i64 { 0.0 } else { l[y as usize * w + x as usize] };
        (0..w * h).map(|i| passa(&em, (i % w) as i64, (i / w) as i64, 0, 1) as f32).collect()
    }

    #[test]
    fn desfoque_quase_igual_ao_exato() {
        let (w, h) = (120usize, 90usize);
        let a: Vec<f32> = (0..w * h).map(|i| if (40..80).contains(&(i % w)) && (30..60).contains(&(i / w)) { 255.0 } else { 0.0 }).collect();
        for s in [0.5, 1.0, 2.0, 2.9, 3.0, 4.5, 7.0, 8.0, 10.0, 16.0, 25.0, 40.0] {
            let b = desfocar(a.iter().map(|&v| [v]).collect(), w, s);
            let d = b.iter().zip(certo(&a, w, s)).map(|(x, y)| (x[0] - y).abs()).fold(0.0, f32::max);
            assert!(d < 6.0, "tamanho {s}: diferença {d}");
        }
    }

    #[test]
    fn sombra_no_lugar_e_brilho_em_volta() {
        let de: Ret = [10, 10, 30, 30];
        let px = [200u8, 100, 50, 255].repeat(400);
        let para: Ret = [0, 0, 80, 80];
        let em = |v: &[u8], x: i32, y: i32| -> [u8; 4] { v[((y * 80 + x) * 4) as usize..][..4].try_into().unwrap() };
        let f = Filtros { sombra: Sombra { ligada: true, distancia: 30.0, angulo: 0.0, suavidade: 0.0, forca: 1.0, cor: [1, 2, 3], so_ela: false }, ..Default::default() };
        let v = aplicar(&px, &de, &para, &Cor::default(), &f, 1.0);
        assert_eq!((em(&v, 15, 15), em(&v, 45, 15), em(&v, 35, 15)), ([200, 100, 50, 255], [1, 2, 3, 255], [0; 4]));
        let so = aplicar(&px, &de, &para, &Cor::default(), &Filtros { sombra: Sombra { so_ela: true, ..f.sombra }, ..f }, 1.0);
        assert_eq!((em(&so, 15, 15), em(&so, 45, 15)), ([0; 4], [1, 2, 3, 255]));
        let f = Filtros { brilho: BrilhoEmVolta { ligado: true, tamanho: 5.0, forca: 2.0, cor: [255, 255, 0] }, desfoque: Desfoque { ligado: true, tamanho: 0.0 }, ..Default::default() };
        let v = aplicar(&px, &de, &para, &Cor::default(), &f, 1.0);
        assert_eq!(em(&v, 20, 20), [200, 100, 50, 255]);
        assert!(em(&v, 7, 20)[3] > 60 && em(&v, 7, 20)[2] == 0 && em(&v, 60, 60) == [0; 4]);
        // cortado num pedaço, sai igual
        let para2: Ret = [5, 5, 41, 23];
        let p = aplicar(&px, &de, &para2, &Cor::default(), &f, 1.0);
        for y in 5..23 {
            for x in 5..41 {
                assert_eq!(p[(((y - 5) * 36 + x - 5) * 4) as usize..][..4], em(&v, x, y));
            }
        }
    }

    #[test]
    fn cor_com_transparencia() {
        let c = Cor { tinta: [255, 0, 0], forca: 1.0, ..Cor::default() };
        assert_eq!(colorir(&[10, 20, 30, 128, 0, 0, 0, 0], 2, &c), [128, 0, 0, 128, 0, 0, 0, 0]);
    }
}
