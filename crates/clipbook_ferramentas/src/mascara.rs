//! A cobertura de um traço (0–255 por pixel), em blocos como os do desenho: um risco comprido numa
//! cena enorme só ocupa memória por onde passou.

use std::collections::BTreeMap;

use clipbook_nucleo::{Retangulo, BLOCO};

/// `u8` para quase tudo; `u16` para a tinta que soma aos pouquinhos (airbrush).
#[derive(Default)]
pub struct Mascara<T = u8>(BTreeMap<(i32, i32), Vec<T>>);

const L: usize = BLOCO as usize;

impl<T: Copy + Default + Ord> Mascara<T> {
    #[inline]
    pub fn em(&self, x: i32, y: i32) -> T {
        self.0.get(&(y >> 8, x >> 8)).map_or(T::default(), |b| b[(y & 255) as usize * L + (x & 255) as usize])
    }

    /// Chama `f(x, y, cobertura)` em cada pedaço de linha de `r`, criando o que falta.
    pub fn editar(&mut self, r: &Retangulo, mut f: impl FnMut(i32, i32, &mut [T])) {
        if r.vazio() {
            return;
        }
        for by in r.y0 >> 8..=(r.y1 - 1) >> 8 {
            for bx in r.x0 >> 8..=(r.x1 - 1) >> 8 {
                let c = r.cortar(&quadrado(by, bx));
                let b = self.0.entry((by, bx)).or_insert_with(|| vec![T::default(); L * L]);
                for y in c.y0..c.y1 {
                    let i = (y & 255) as usize * L + (c.x0 & 255) as usize;
                    f(c.x0, y, &mut b[i..i + c.largura() as usize]);
                }
            }
        }
    }

    pub fn limpar(&mut self, r: &Retangulo) {
        for (&(by, bx), b) in &mut self.0 {
            let c = r.cortar(&quadrado(by, bx));
            for y in c.y0..c.y1 {
                let i = (y & 255) as usize * L + (c.x0 & 255) as usize;
                b[i..i + c.largura() as usize].fill(T::default());
            }
        }
    }

    /// Fica com o maior dos dois em cada pixel.
    pub fn juntar(&mut self, o: &Self) {
        for (k, b) in &o.0 {
            let meu = self.0.entry(*k).or_insert_with(|| vec![T::default(); L * L]);
            meu.iter_mut().zip(b).for_each(|(m, &p)| *m = (*m).max(p));
        }
    }

    pub fn vazia(&self) -> bool {
        self.0.values().all(|b| b.iter().all(|v| *v == T::default()))
    }

    /// Cada bloco que tem alguma coisa, e o lugar dele.
    pub fn cheios(&self) -> impl Iterator<Item = (Retangulo, &[T])> {
        self.0.iter().filter(|(_, b)| b.iter().any(|v| *v > T::default())).map(|(&(y, x), b)| (quadrado(y, x), &b[..]))
    }
}

fn quadrado(by: i32, bx: i32) -> Retangulo {
    Retangulo::novo(bx * BLOCO, by * BLOCO, (bx + 1) * BLOCO, (by + 1) * BLOCO)
}
