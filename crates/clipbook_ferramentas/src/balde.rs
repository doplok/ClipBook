//! Balde de tinta com tolerância e "fechar lacunas".
//!
//! 1. Marca como **barreira** todo pixel da imagem de referência que difere da
//!    cor do ponto tocado além da tolerância.
//! 2. Se `fechar_lacunas > 0`, engrossa a barreira esse tanto de pixels, para
//!    que linhas com pequenos buracos ainda fechem a área.
//! 3. Preenche por varredura (scanline) a partir do ponto.
//! 4. Expande o preenchimento de volta (`fechar_lacunas + 1` px) para ele
//!    chegar até a linha, e pinta **por baixo** do que já existe no desenho.

use clipbook_nucleo::{misturar, Desenho, Retangulo};

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct OpcoesBalde {
    /// 0 a 100
    pub tolerancia: u8,
    /// 0 a 10 px
    pub fechar_lacunas: u8,
    pub cor: [u8; 4],
}

impl Default for OpcoesBalde {
    fn default() -> Self {
        Self { tolerancia: 20, fechar_lacunas: 2, cor: [230, 80, 60, 255] }
    }
}

/// Preenche `alvo` a partir de `(x, y)`, sem sair de `regiao`. As bordas são achadas em
/// `referencia` (normalmente o desenho visível da camada). Devolve a região pintada.
pub fn preencher(alvo: &mut Desenho, referencia: &Desenho, regiao: &Retangulo, x: i32, y: i32, o: &OpcoesBalde) -> Option<Retangulo> {
    if !regiao.contem(x, y) {
        return None;
    }
    let (w, h) = (regiao.largura(), regiao.altura());
    let (x, y) = ((x - regiao.x0) as u32, (y - regiao.y0) as u32);
    let semente = referencia.pixel(x as i32 + regiao.x0, y as i32 + regiao.y0);
    let tol = o.tolerancia as i32 * 255 / 100;
    let parecido = |p: &[u8]| {
        // Pixels quase transparentes contam como "vazio", seja qual for o RGB.
        if semente[3] < 8 && p[3] < 8 {
            return true;
        }
        (0..4).map(|c| (p[c] as i32 - semente[c] as i32).abs()).max().unwrap_or(0) <= tol
    };
    let n = regiao.pixels();
    let original = || {
        let mut v = vec![!parecido(&[0; 4]); n];
        referencia.trechos(regiao, |px0, py, px| {
            let i = (py - regiao.y0) as usize * w as usize + (px0 - regiao.x0) as usize;
            v[i..].iter_mut().zip(px.chunks_exact(4)).for_each(|(b, p)| *b = !parecido(p));
        });
        v
    };
    let mut barreira = original();
    let lacuna = o.fechar_lacunas.min(10) as u32;
    if lacuna > 0 {
        barreira = dilatar(&barreira, w, h, lacuna);
        if barreira[y as usize * w as usize + x as usize] {
            // Tocou bem perto da linha: usa a barreira original.
            barreira = original();
        }
    }
    let mut cheio = vec![false; n];
    let mut pilha = vec![(x, y)];
    while let Some((sx, sy)) = pilha.pop() {
        let linha = sy as usize * w as usize;
        if cheio[linha + sx as usize] || barreira[linha + sx as usize] {
            continue;
        }
        let mut a = sx;
        while a > 0 && !barreira[linha + a as usize - 1] && !cheio[linha + a as usize - 1] {
            a -= 1;
        }
        let mut b = sx;
        while b + 1 < w && !barreira[linha + b as usize + 1] && !cheio[linha + b as usize + 1] {
            b += 1;
        }
        cheio[linha + a as usize..=linha + b as usize].fill(true);
        for ny in [sy.wrapping_sub(1), sy + 1] {
            if ny < h {
                // um ponto por trecho vazio basta: a varredura acha o resto
                let mut antes = false;
                for xx in a..=b {
                    let j = ny as usize * w as usize + xx as usize;
                    let livre = !cheio[j] && !barreira[j];
                    if livre && !antes {
                        pilha.push((xx, ny));
                    }
                    antes = livre;
                }
            }
        }
    }
    let cheio = dilatar(&cheio, w, h, lacuna + 1);
    let mut ret = Retangulo::default();
    for (py, linha) in (regiao.y0..).zip(cheio.chunks_exact(w as usize)) {
        let Some(a) = linha.iter().position(|c| *c) else { continue };
        let b = linha.iter().rposition(|c| *c).unwrap();
        ret = ret.uniao(&Retangulo::novo(regiao.x0 + a as i32, py, regiao.x0 + b as i32 + 1, py + 1));
    }
    alvo.editar(&ret, |px0, py, px| {
        let i = (py - regiao.y0) as usize * w as usize + (px0 - regiao.x0) as usize;
        for (p, _) in px.chunks_exact_mut(4).zip(&cheio[i..]).filter(|(_, c)| **c) {
            // Pinta por baixo: o pixel existente fica por cima da tinta.
            let mut novo = o.cor;
            misturar(&mut novo, [p[0], p[1], p[2], p[3]], 1.0);
            p.copy_from_slice(&novo);
        }
    });
    alvo.arrumar();
    (!ret.vazio()).then_some(ret)
}

/// Dilatação quadrada separável (rápida): `r` pixels em cada direção.
fn dilatar(m: &[bool], w: u32, h: u32, r: u32) -> Vec<bool> {
    if r == 0 {
        return m.to_vec();
    }
    let (w, h, r) = (w as usize, h as usize, r as usize);
    let mut tmp = vec![false; m.len()];
    for y in 0..h {
        let mut ultimo: Option<usize> = None;
        for x in 0..w + r {
            if x < w && m[y * w + x] {
                ultimo = Some(x);
            }
            if x >= r {
                let alvo = x - r;
                if alvo < w {
                    // há um verdadeiro em [alvo-r, alvo+r]?
                    if let Some(u) = ultimo {
                        if u + r >= alvo && u <= alvo + r {
                            tmp[y * w + alvo] = true;
                        }
                    }
                }
            }
        }
    }
    let mut out = vec![false; m.len()];
    for x in 0..w {
        let mut ultimo: Option<usize> = None;
        for y in 0..h + r {
            if y < h && tmp[y * w + x] {
                ultimo = Some(y);
            }
            if y >= r {
                let alvo = y - r;
                if alvo < h {
                    if let Some(u) = ultimo {
                        if u + r >= alvo && u <= alvo + r {
                            out[alvo * w + x] = true;
                        }
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod testes {
    use super::*;

    fn quadrado_com_buraco(buraco: i32) -> Desenho {
        let mut d = Desenho::vazio(40, 40);
        for i in 5..35 {
            for (x, y) in [(i, 5), (i, 34), (5, i), (34, i)] {
                if !(x == 34 && (18..18 + buraco).contains(&y)) {
                    d.por(x, y, [0, 0, 0, 255]);
                }
            }
        }
        d
    }

    #[test]
    fn preenche_dentro_e_para_na_linha() {
        let mut d = quadrado_com_buraco(0);
        let r = d.clone();
        preencher(&mut d, &r, &r.ret_total(), 20, 20, &OpcoesBalde { fechar_lacunas: 0, ..Default::default() }).unwrap();
        assert_eq!(d.pixel(20, 20), [230, 80, 60, 255]);
        assert_eq!(d.pixel(2, 2)[3], 0, "fora não pinta");
        assert_eq!(d.pixel(5, 20), [0, 0, 0, 255], "linha continua preta por cima");
    }

    #[test]
    fn fechar_lacunas_segura_buraco_pequeno() {
        let mut sem = quadrado_com_buraco(3);
        let r = sem.clone();
        preencher(&mut sem, &r, &r.ret_total(), 20, 20, &OpcoesBalde { fechar_lacunas: 0, ..Default::default() }).unwrap();
        assert!(sem.pixel(2, 2)[3] > 0, "sem fechar lacunas, vaza");

        let mut com = quadrado_com_buraco(3);
        preencher(&mut com, &r, &r.ret_total(), 20, 20, &OpcoesBalde { fechar_lacunas: 2, ..Default::default() }).unwrap();
        assert_eq!(com.pixel(2, 2)[3], 0, "com fechar lacunas, não vaza");
        assert_eq!(com.pixel(20, 20)[3], 255);
        assert_eq!(com.pixel(6, 20)[3], 255, "chega até a linha");
    }

    #[test]
    fn fora_do_canvas_e_ate_a_borda() {
        let mut d = Desenho::vazio(40, 40);
        for i in -300..-200 {
            for (x, y) in [(i, -300), (i, -201), (-300, i), (-201, i)] {
                d.por(x, y, [0, 0, 0, 255]);
            }
        }
        let r = d.clone();
        let regiao = Retangulo::novo(-320, -320, 50, 50);
        let o = OpcoesBalde::default();
        assert_eq!(preencher(&mut d, &r, &regiao, -250, -250, &o).unwrap(), Retangulo::novo(-300, -300, -200, -200));
        assert_eq!((d.pixel(-250, -250), d.pixel(-310, -310)[3]), (o.cor, 0));
        // numa área aberta, para na borda da região
        assert_eq!(preencher(&mut d, &r, &regiao, 0, 0, &o).unwrap(), regiao);
        assert_eq!((d.pixel(-320, 49), d.pixel(50, 0)[3], d.pixel(-321, 0)[3]), (o.cor, 0, 0));
    }
}
