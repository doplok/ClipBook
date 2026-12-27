//! Trava de eixo (só no Animador Avançado): o que se arrasta anda só para os lados, ou só para cima
//! e para baixo. O primeiro movimento do dedo escolhe qual; soltar e arrastar de novo escolhe outra vez.

use eframe::egui::{pos2, vec2, Align2, FontId, Painter, Pos2, Rect, Shape, Stroke};

use super::Editor;
use crate::configuracoes::Layout;
use crate::tema::*;

/// O dedo precisa andar isto (em pontos da tela) para o eixo ser escolhido.
const DECIDE: f64 = 8.0;

#[derive(Default)]
pub(super) struct TravaDeEixo {
    pub ligado: bool,
    /// 0 = X, 1 = Y, no arrasto em andamento.
    qual: Option<usize>,
    /// De onde saiu, e o quanto andou.
    guia: Option<([f64; 2], [f64; 2])>,
}

impl TravaDeEixo {
    pub fn com(ligado: bool) -> Self {
        Self { ligado, ..Default::default() }
    }

    /// Um arrasto novo começou, ou acabou.
    pub fn soltar(&mut self) {
        (self.qual, self.guia) = (None, None);
    }

    /// O quanto o que está em `de` anda, com o dedo tendo andado `d`. `px` = um ponto da tela, em
    /// pixels do canvas.
    fn andar(&mut self, de: [f64; 2], d: [f64; 2], px: f64) -> [f64; 2] {
        if self.qual.is_none() && d[0].hypot(d[1]) >= DECIDE * px {
            self.qual = Some((d[1].abs() > d[0].abs()) as usize);
        }
        let d = match self.qual {
            None => return [0.0, 0.0],
            Some(0) => [d[0], 0.0],
            Some(_) => [0.0, d[1]],
        };
        self.guia = Some((de, d));
        d
    }
}

impl Editor {
    pub(super) fn trocar_eixo(&mut self) {
        self.eixo.ligado = !self.eixo.ligado;
        self.eixo.soltar();
        self.aviso_pendente = Some(if self.eixo.ligado { t!("Trava de eixo ligada: arraste para os lados ou para cima e para baixo") } else { t!("Trava de eixo desligada") }.into());
    }

    /// O arrasto `d` de algo que estava em `de`, com a trava, se ela está ligada.
    pub(super) fn com_eixo(&mut self, de: [f64; 2], d: [f64; 2], px: f64) -> [f64; 2] {
        if self.eixo.ligado && self.layout == Layout::Avancado { self.eixo.andar(de, d, px) } else { d }
    }

    /// A linha por onde ele anda, e quanto já andou.
    pub(super) fn desenhar_eixo(&self, p: &Painter, para_tela: &impl Fn([f32; 2]) -> Pos2) {
        let (Some((de, d)), Some(e)) = (self.eixo.guia, self.eixo.qual) else { return };
        let tela = |q: [f64; 2]| para_tela(q.map(|v| v as f32));
        let mut ponta = de;
        ponta[e] += 100.0;
        let o = tela(de);
        let v = (tela(ponta) - o).normalized() * 4000.0;
        p.add(Shape::line_segment([o - v, o + v], Stroke::new(2.0, AMBAR)));
        p.circle(o, 3.5, AMBAR, Stroke::NONE);
        let texto = format!("{} {:+.0}", ["X", "Y"][e], d[e]);
        let g = p.layout_no_wrap(texto, FontId::proportional(14.0), TEXTO);
        let agora = tela([de[0] + d[0], de[1] + d[1]]);
        // em cima do dedo, sem sair da tela
        let c = p.clip_rect().shrink2(vec2(g.size().x / 2.0 + 14.0, 18.0));
        let c = c.clamp(pos2(agora.x, agora.y - 62.0));
        p.rect_filled(Rect::from_center_size(c, g.size() + vec2(18.0, 10.0)), 8, FUNDO.gamma_multiply(0.92));
        p.text(c, Align2::CENTER_CENTER, format!("{} {:+.0}", ["X", "Y"][e], d[e]), FontId::proportional(14.0), TEXTO);
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_primeiro_movimento_escolhe_e_o_outro_nao_muda_um_pixel() {
        let mut t = TravaDeEixo { ligado: true, ..Default::default() };
        assert_eq!(t.andar([5.0, 5.0], [3.0, -4.0], 1.0), [0.0, 0.0], "ainda não decidiu");
        assert_eq!(t.andar([5.0, 5.0], [9.0, -4.0], 1.0), [9.0, 0.0]);
        assert_eq!(t.andar([5.0, 5.0], [9.0, -400.0], 1.0), [9.0, 0.0], "não troca no meio");
        t.soltar();
        assert_eq!(t.andar([5.0, 5.0], [2.0, -40.0], 1.0), [0.0, -40.0], "soltar e arrastar de novo troca");
        t.soltar();
        assert_eq!(t.andar([5.0, 5.0], [9.0, 0.0], 3.0), [0.0, 0.0], "com zoom, o alcance é o do dedo");
    }
}
