//! Ferramenta Texto: transforma texto em pixels.
//!
//! O resultado vira um [`Flutuante`](crate::Flutuante), então o texto pode ser
//! movido, girado e escalado como uma seleção antes de ser confirmado.

use ab_glyph::{point, Font, FontRef, PxScale, ScaleFont};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum FonteTexto {
    /// Ubuntu Light (UFL)
    Normal,
    /// Hack (MIT/Bitstream Vera)
    Mono,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Alinhamento {
    Esquerda,
    Centro,
    Direita,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct OpcoesTexto {
    /// Altura da letra em pixels do canvas
    pub tamanho: f32,
    pub cor: [u8; 4],
    pub fonte: FonteTexto,
    pub alinhamento: Alinhamento,
    pub negrito: bool,
    /// Contorno em volta das letras (0 = sem)
    pub contorno: f32,
    pub cor_contorno: [u8; 4],
}

impl Default for OpcoesTexto {
    fn default() -> Self {
        Self {
            tamanho: 64.0,
            cor: [20, 20, 20, 255],
            fonte: FonteTexto::Normal,
            alinhamento: Alinhamento::Centro,
            negrito: true,
            contorno: 0.0,
            cor_contorno: [255, 255, 255, 255],
        }
    }
}

fn fonte(f: FonteTexto) -> FontRef<'static> {
    let bytes = match f {
        FonteTexto::Normal => epaint_default_fonts::UBUNTU_LIGHT,
        FonteTexto::Mono => epaint_default_fonts::HACK_REGULAR,
    };
    FontRef::try_from_slice(bytes).expect("fonte embutida válida")
}

/// Rasteriza `texto` (pode ter várias linhas). Devolve RGBA, largura e altura;
/// `None` se o texto estiver vazio.
pub fn rasterizar(texto: &str, o: &OpcoesTexto) -> Option<(Vec<u8>, u32, u32)> {
    if texto.trim().is_empty() {
        return None;
    }
    let f = fonte(o.fonte);
    let escala = PxScale::from(o.tamanho.clamp(4.0, 1000.0));
    let sf = f.as_scaled(escala);
    let linhas: Vec<&str> = texto.lines().collect();
    let altura_linha = sf.height() + sf.line_gap();
    let larguras: Vec<f32> = linhas
        .iter()
        .map(|l| {
            let mut w = 0.0;
            let mut anterior = None;
            for c in l.chars() {
                let id = sf.glyph_id(c);
                if let Some(a) = anterior {
                    w += sf.kern(a, id);
                }
                w += sf.h_advance(id);
                anterior = Some(id);
            }
            w
        })
        .collect();
    let largura_texto = larguras.iter().cloned().fold(0.0, f32::max);
    // Negrito "falso": desenha a letra várias vezes deslocada.
    let engrossar = if o.negrito { (o.tamanho / 24.0).max(1.0) } else { 0.0 };
    let margem = (o.contorno + engrossar + 2.0).ceil();
    let w = (largura_texto + engrossar + margem * 2.0).ceil() as u32;
    let h = (altura_linha * linhas.len() as f32 + margem * 2.0).ceil() as u32;
    if w == 0 || h == 0 || w > 8192 || h > 8192 {
        return None;
    }
    let mut cobertura = vec![0f32; (w * h) as usize];

    for (n, linha) in linhas.iter().enumerate() {
        let x_inicio = margem
            + match o.alinhamento {
                Alinhamento::Esquerda => 0.0,
                Alinhamento::Centro => (largura_texto - larguras[n]) / 2.0,
                Alinhamento::Direita => largura_texto - larguras[n],
            };
        let base_y = margem + sf.ascent() + altura_linha * n as f32;
        let mut x = x_inicio;
        let mut anterior = None;
        for c in linha.chars() {
            let id = sf.glyph_id(c);
            if let Some(a) = anterior {
                x += sf.kern(a, id);
            }
            let passos = engrossar.ceil() as i32;
            for k in 0..=passos {
                let dx = if passos == 0 { 0.0 } else { engrossar * k as f32 / passos as f32 };
                let g = id.with_scale_and_position(escala, point(x + dx, base_y));
                if let Some(contorno) = f.outline_glyph(g) {
                    let b = contorno.px_bounds();
                    contorno.draw(|gx, gy, cv| {
                        let px = b.min.x as i32 + gx as i32;
                        let py = b.min.y as i32 + gy as i32;
                        if px >= 0 && py >= 0 && (px as u32) < w && (py as u32) < h {
                            let i = (py as u32 * w + px as u32) as usize;
                            cobertura[i] = cobertura[i].max(cv);
                        }
                    });
                }
            }
            x += sf.h_advance(id);
            anterior = Some(id);
        }
    }

    let mut px = vec![0u8; (w * h * 4) as usize];
    // Contorno: cobertura dilatada num disco de raio `contorno`, por baixo.
    if o.contorno > 0.0 {
        let r = o.contorno.ceil() as i32;
        let mut cont = vec![0f32; cobertura.len()];
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                let mut m = 0f32;
                'busca: for dy in -r..=r {
                    for dx in -r..=r {
                        let d = ((dx * dx + dy * dy) as f32).sqrt();
                        if d > o.contorno + 0.5 {
                            continue;
                        }
                        let (sx, sy) = (x + dx, y + dy);
                        if sx < 0 || sy < 0 || sx >= w as i32 || sy >= h as i32 {
                            continue;
                        }
                        let c = cobertura[(sy as u32 * w + sx as u32) as usize] * (o.contorno + 0.5 - d).clamp(0.0, 1.0);
                        m = m.max(c);
                        if m >= 1.0 {
                            break 'busca;
                        }
                    }
                }
                cont[(y as u32 * w + x as u32) as usize] = m;
            }
        }
        for (i, &c) in cont.iter().enumerate() {
            if c > 0.0 {
                let a = (c * o.cor_contorno[3] as f32).round() as u8;
                px[i * 4..i * 4 + 4].copy_from_slice(&[o.cor_contorno[0], o.cor_contorno[1], o.cor_contorno[2], a]);
            }
        }
    }
    for (i, &c) in cobertura.iter().enumerate() {
        if c > 0.0 {
            let a = (c.min(1.0) * o.cor[3] as f32).round() as u8;
            clipbook_nucleo::misturar(&mut px[i * 4..i * 4 + 4], [o.cor[0], o.cor[1], o.cor[2], a], 1.0);
        }
    }
    Some((px, w, h))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn texto_vira_pixels() {
        let (px, w, h) = rasterizar("Olá\nClipBook", &OpcoesTexto::default()).unwrap();
        assert!(w > 100 && h > 100, "{w}x{h}");
        let tinta = px.chunks_exact(4).filter(|p| p[3] > 128).count();
        assert!(tinta > 500, "{tinta}");
        assert!(rasterizar("   ", &OpcoesTexto::default()).is_none());
    }

    #[test]
    fn contorno_aumenta_a_area() {
        let sem = rasterizar("A", &OpcoesTexto { contorno: 0.0, ..Default::default() }).unwrap();
        let com = rasterizar("A", &OpcoesTexto { contorno: 4.0, ..Default::default() }).unwrap();
        let conta = |px: &[u8]| px.chunks_exact(4).filter(|p| p[3] > 128).count();
        assert!(conta(&com.0) > conta(&sem.0));
    }
}
