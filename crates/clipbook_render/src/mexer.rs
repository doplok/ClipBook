//! Um desenho girado, maior ou menor, refeito a partir do original.

use std::rc::Rc;

use clipbook_nucleo::{aplicar, inv, Desenho, Retangulo, MAX_REDUCAO};

use crate::mundo::reducao;
use crate::simbolos::{multiplicar, separar, varrer, Folha};

/// Maior pedaço do original montado de uma vez, em pixels.
const LIMITE: usize = 24_000_000;

/// O desenho levado pela matriz `m`, dentro de `area`. Andar em pixels inteiros não muda nenhum pixel.
pub fn mexer_desenho(d: &Desenho, m: &[f64; 6], area: &Retangulo) -> Desenho {
    let inteiro = |v: f64| (v - v.round()).abs() < 1e-6;
    if m[..4] == [1.0, 0.0, 0.0, 1.0] && inteiro(m[4]) && inteiro(m[5]) {
        return d.deslocado([m[4].round() as i32, m[5].round() as i32]).recortado(area);
    }
    let mut novo = Desenho::vazio(d.largura, d.altura);
    let (Some(c), Some(i)) = (d.caixa(), inv(m)) else { return novo };
    let limites = |r: &Retangulo, m: &[f64; 6]| {
        let q = [(r.x0, r.y0), (r.x1, r.y0), (r.x1, r.y1), (r.x0, r.y1)].map(|(x, y)| aplicar(m, [x as f64, y as f64]));
        let l = |k: usize, f: fn(f64, f64) -> f64| q.iter().map(|p| p[k]).reduce(f).unwrap().clamp(-1e8, 1e8);
        Retangulo::novo(l(0, f64::min).floor() as i32 - 1, l(1, f64::min).floor() as i32 - 1, l(0, f64::max).ceil() as i32 + 1, l(1, f64::max).ceil() as i32 + 1)
    };
    // menor, cada pixel novo junta vários do original
    let k = (m[0] * m[3] - m[1] * m[2]).abs().sqrt().max(1e-6);
    let alvo = limites(&c, m).cortar(area);
    // em quadrados, para uma cena enorme não precisar caber inteira na memória
    for y in (alvo.y0..alvo.y1).step_by(1024) {
        for x in (alvo.x0..alvo.x1).step_by(1024) {
            let q = Retangulo::novo(x, y, (x + 1024).min(alvo.x1), (y + 1024).min(alvo.y1));
            let de = limites(&q, &i).cortar(&c.folga(1));
            if de.vazio() {
                continue;
            }
            let mut n = reducao(1.0 / k);
            while de.reduzido(n).pixels() > LIMITE && n < MAX_REDUCAO {
                n += 1;
            }
            let r = de.reduzido(n).folga(1);
            let mut px = d.copiar_reduzido(&r, n);
            if px.chunks_exact(4).all(|q| q[3] == 0) {
                continue;
            }
            multiplicar(&mut px);
            let z = 1.0 / (1u32 << n) as f64;
            let f = Folha { x: r.x0, y: r.y0, w: r.largura() as i32, h: r.altura() as i32, px: Rc::new(px) };
            let m3 = [i[0] * z, i[2] * z, i[4] * z - r.x0 as f64 - 0.5, i[1] * z, i[3] * z, i[5] * z - r.y0 as f64 - 0.5, 0.0, 0.0, 1.0];
            let mut out = vec![0u8; q.pixels() * 4];
            varrer(&f, &m3, &mut out, &[q.x0, q.y0, q.x1, q.y1]);
            out.chunks_exact_mut(4).for_each(|q| q.copy_from_slice(&separar([q[0], q[1], q[2], q[3]])));
            novo.colar_regiao(&q, &out);
        }
    }
    novo.arrumar();
    novo
}

#[cfg(test)]
mod testes {
    use super::*;
    use clipbook_nucleo::Mexida;

    #[test]
    fn andar_gira_e_aumenta_sem_perder_o_que_sai() {
        let mut d = Desenho::vazio(80, 60);
        d.editar(&Retangulo::novo(20, 10, 40, 20), |_, _, px| px.chunks_exact_mut(4).for_each(|q| q.copy_from_slice(&[200, 40, 10, 255])));
        let area = Retangulo::novo(-800, -600, 880, 660);
        let o = [30.0, 15.0];
        let caixa = |s: Mexida| mexer_desenho(&d, &s.matriz(), &area).caixa().unwrap();
        // sai do canvas e continua guardado, pixel por pixel
        let fora = mexer_desenho(&d, &Mexida { d: [-50.0, 3.0], ..Mexida::nada(o) }.matriz(), &area);
        assert_eq!(fora.caixa(), Some(Retangulo::novo(-30, 13, -10, 23)));
        assert_eq!(mexer_desenho(&fora, &Mexida { d: [50.0, -3.0], ..Mexida::nada(o) }.matriz(), &area), d);
        let perto = |a: Retangulo, b: [i32; 4]| [a.x0, a.y0, a.x1, a.y1].iter().zip(b).all(|(a, b)| (a - b).abs() <= 1);
        assert!(perto(caixa(Mexida { rot: 90.0, ..Mexida::nada(o) }), [25, 5, 35, 25]), "{:?}", caixa(Mexida { rot: 90.0, ..Mexida::nada(o) }));
        assert!(perto(caixa(Mexida { k: 2.0, ..Mexida::nada(o) }), [10, 5, 50, 25]));
        assert!(perto(caixa(Mexida { k: 0.5, ..Mexida::nada(o) }), [25, 12, 35, 18]));
        // a cor do meio é a mesma
        assert_eq!(mexer_desenho(&d, &Mexida { k: 2.0, rot: 30.0, ..Mexida::nada(o) }.matriz(), &area).pixel(30, 15), [200, 40, 10, 255]);
    }
}
