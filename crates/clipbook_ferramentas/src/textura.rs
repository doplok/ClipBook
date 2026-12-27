//! As texturas dos pincéis: ladrilhos de 256×256 que se repetem sem emenda e são sempre iguais.
//! O grão fica preso no papel: se fosse sorteado a cada traço, a animação tremeria sozinha.

use std::sync::OnceLock;

const L: usize = 256;

pub(crate) struct Texturas {
    /// O grão do papel (lápis).
    pub papel: Vec<f32>,
    /// Manchas mais largas, para as falhas do pincel seco.
    pub manchas: Vec<f32>,
    /// Quanto de tinta cada cerda segura.
    pub cerdas: Vec<f32>,
}

pub(crate) fn texturas() -> &'static Texturas {
    static T: OnceLock<Texturas> = OnceLock::new();
    T.get_or_init(|| {
        let mut s = 5;
        let c: Vec<f32> = (0..L).map(|_| acaso(&mut s)).collect();
        let cerdas = igualar(&(0..L).map(|i| c[i] * 2.0 + c[(i + 1) % L] + c[(i + L - 1) % L]).collect::<Vec<_>>());
        Texturas { papel: ladrilho(7, &[(1, 0.62), (4, 0.38)]), manchas: ladrilho(33, &[(2, 0.3), (5, 0.7)]), cerdas }
    })
}

fn acaso(s: &mut u32) -> f32 {
    *s = s.wrapping_add(0x6D2B_79F5);
    let mut t = (*s ^ *s >> 15).wrapping_mul(1 | *s);
    t = t.wrapping_add((t ^ t >> 7).wrapping_mul(61 | t)) ^ t;
    (t ^ t >> 14) as f32 / u32::MAX as f32
}

/// Deixa todos os valores de 0 a 1 igualmente comuns: a força da textura fica previsível.
fn igualar(v: &[f32]) -> Vec<f32> {
    let mut ordem: Vec<usize> = (0..v.len()).collect();
    ordem.sort_by(|&a, &b| v[a].total_cmp(&v[b]));
    let mut r = vec![0.0; v.len()];
    for (i, p) in ordem.into_iter().enumerate() {
        r[p] = i as f32 / v.len() as f32;
    }
    r
}

/// Soma de camadas de ruído: `(raio do borrão, peso)`.
fn ladrilho(semente: u32, camadas: &[(usize, f32)]) -> Vec<f32> {
    let mut s = semente;
    let mut soma = vec![0.0; L * L];
    for &(raio, peso) in camadas {
        let mut a: Vec<f32> = (0..L * L).map(|_| acaso(&mut s)).collect();
        for deitado in [true, false] {
            a = (0..L * L)
                .map(|i| {
                    let (y, x) = (i / L, i % L);
                    let em = |k: usize| if deitado { a[y * L + (x + L + k - raio) % L] } else { a[(y + L + k - raio) % L * L + x] };
                    (0..=2 * raio).map(em).sum()
                })
                .collect();
        }
        for (t, v) in soma.iter_mut().zip(igualar(&a)) {
            *t += v * peso;
        }
    }
    igualar(&soma)
}

#[inline]
pub(crate) fn em(t: &[f32], x: i32, y: i32) -> f32 {
    t[(y & 255) as usize * L + (x & 255) as usize]
}

/// Entre dois pontos do ladrilho, sem degraus.
#[inline]
pub(crate) fn liso(t: &[f32], x: f32, y: f32) -> f32 {
    let (a, b) = (x.floor(), y.floor());
    let (u, v, a, b) = (x - a, y - b, a as i32, b as i32);
    let l = |b| em(t, a, b) * (1.0 - u) + em(t, a + 1, b) * u;
    l(b) * (1.0 - v) + l(b + 1) * v
}
