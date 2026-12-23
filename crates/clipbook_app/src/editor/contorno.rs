//! A forma da máscara por cima da cena: contorno laranja e um leve tom por dentro, só enquanto a
//! camada dela está escolhida.

use clipbook_nucleo::Retangulo;
use clipbook_render::{forma_da_camada, reducao};
use eframe::egui::{self, Color32, ColorImage, Painter, Pos2, TextureHandle, TextureOptions};

use super::Editor;

/// A máscara desenhada, e do que ela depende: a imagem da cena em que foi feita e a redução.
#[derive(Default)]
pub(super) struct Contorno {
    textura: Option<TextureHandle>,
    onde: Retangulo,
    feito: Option<(u64, u8)>,
}

/// Dentro da forma, um tom fraco; na beira dela, a linha.
fn pintar(forma: &[u8], w: usize, h: usize) -> Vec<Color32> {
    let dentro = |x: i32, y: i32| x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h && forma[y as usize * w + x as usize] >= 128;
    let (linha, tom) = (Color32::from_rgba_unmultiplied(0xFF, 0x7A, 0x3D, 255), Color32::from_rgba_unmultiplied(0xFF, 0x7A, 0x3D, 46));
    let mut v = Vec::with_capacity(w * h);
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            // o anel fica por fora: a forma inteira continua à vista
            let perto = || [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, 1), (1, -1), (-1, -1)].iter().any(|(a, b)| dentro(x + a, y + b));
            v.push(if dentro(x, y) { tom } else if perto() { linha } else { Color32::TRANSPARENT });
        }
    }
    v
}

impl Editor {
    pub(super) fn desenhar_mascara(&mut self, p: &Painter, para_tela: &impl Fn([f32; 2]) -> Pos2) {
        let c = self.camada;
        let vale = !self.tocando && self.mover.is_none() && !self.cam.escolhida && self.projeto.camadas[c].visivel && self.projeto.camadas[c].mascara.is_some();
        if !vale {
            self.contorno = Contorno::default();
            return;
        }
        let area = self.projeto.area();
        // um pixel da linha perto de 1,5 ponto na tela
        let n = reducao((1.5 / self.vista().escala as f64).max(area.largura().max(area.altura()) as f64 / 900.0));
        let feito = Some((self.montagens, n));
        if self.contorno.feito != feito {
            let r = area.reduzido(n);
            let (w, h) = (r.largura() as usize, r.altura() as usize);
            let forma = self.com_cena(None, |cena| forma_da_camada(cena, c, &r, n));
            let img = ColorImage::new([w, h], pintar(&forma, w, h));
            match &mut self.contorno.textura {
                Some(t) if t.resolution() == [w, h] => t.set(img, TextureOptions::LINEAR),
                t => *t = Some(p.ctx().load_texture("máscara", img, TextureOptions::LINEAR)),
            }
            (self.contorno.onde, self.contorno.feito) = (r.ampliado(n), feito);
        }
        let Some(t) = &self.contorno.textura else { return };
        let o = self.contorno.onde;
        let mut malha = egui::Mesh::with_texture(t.id());
        for (q, uv) in [([o.x0, o.y0], [0.0, 0.0]), ([o.x1, o.y0], [1.0, 0.0]), ([o.x1, o.y1], [1.0, 1.0]), ([o.x0, o.y1], [0.0, 1.0])] {
            malha.vertices.push(egui::epaint::Vertex { pos: para_tela(q.map(|v| v as f32)), uv: uv.into(), color: Color32::WHITE });
        }
        malha.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
        p.add(egui::Shape::mesh(malha));
    }
}
