//! Ícones próprios do ClipBook, desenhados com formas simples (sem fontes ou
//! imagens de terceiros — parte do processo cleanroom).

use eframe::egui::{self, pos2, vec2, Color32, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, Ui};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icone {
    Voltar,
    Desfazer,
    Refazer,
    TelaCheia,
    Compartilhar,
    Menu,
    Pincel,
    Borracha,
    Laco,
    Balde,
    Texto,
    Musica,
    Inicio,
    Play,
    Pausa,
    Fim,
    Onion,
    Camadas,
    Mais,
    Hamburguer,
    Buscar,
    Casa,
    Olho,
    OlhoFechado,
    Cadeado,
    Selecionar,
    Dividir,
    Desagrupar,
    Inbetween,
    Velocidade,
    Symbols,
    Biblioteca,
    Giro,
    Camera,
    Losango,
    Regua,
    Copiar,
    Colar,
    Ima,
    Frames,
    Cor,
    Filtros,
    Forma,
    Editar,
    Pasta,
    Certo,
    Reta,
    Circulo,
    Elipse,
    Retangulo,
    Numeros,
    CadeadoAberto,
    Keyframe,
    Tween,
    Elo,
    Soltar,
    Mover,
    Loop,
    Lixo,
    Microfone,
    Arquivo,
    Lapis,
    Airbrush,
    Texturizado,
    Ajustes,
    /// Trava de eixo: anda só para os lados, ou só para cima e para baixo.
    Eixo,
}

/// Desenha o ícone centrado em `r`, com traço `cor`.
pub fn desenhar(p: &Painter, r: Rect, icone: Icone, cor: Color32) {
    let c = r.center();
    let s = r.width().min(r.height()) / 24.0; // ícones pensados numa grade 24×24
    let pt = |x: f32, y: f32| c + vec2((x - 12.0) * s, (y - 12.0) * s);
    let st = Stroke::new(2.0 * s.max(0.75), cor);
    let linha = |pts: &[(f32, f32)]| {
        p.add(Shape::line(pts.iter().map(|&(x, y)| pt(x, y)).collect(), st));
    };
    match icone {
        // bolinha cheia, com os risquinhos da timeline
        Icone::Keyframe => {
            p.circle_filled(pt(12.0, 12.0), 5.5 * s, cor);
            linha(&[(12.0, 2.5), (12.0, 4.5)]);
            linha(&[(12.0, 19.5), (12.0, 21.5)]);
        }
        Icone::Tween => {
            p.circle_filled(pt(4.5, 12.0), 2.8 * s, cor);
            linha(&[(8.5, 12.0), (19.5, 12.0)]);
            linha(&[(15.5, 8.0), (19.5, 12.0), (15.5, 16.0)]);
        }
        // dois elos de uma corrente; abertos, com risquinhos
        Icone::Elo | Icone::Soltar => {
            let d = if icone == Icone::Elo { 0.0 } else { 2.2 };
            linha(&[(13.0 + d, 7.5 - d), (15.0 + d, 5.5 - d), (18.5 + d * 0.6, 5.5 - d * 0.6), (18.5 + d * 0.6, 9.0 - d * 0.6), (14.5 + d * 0.5, 13.0 - d * 0.5)]);
            linha(&[(11.0 - d, 16.5 + d), (9.0 - d, 18.5 + d), (5.5 - d * 0.6, 18.5 + d * 0.6), (5.5 - d * 0.6, 15.0 + d * 0.6), (9.5 - d * 0.5, 11.0 + d * 0.5)]);
            if icone == Icone::Elo {
                linha(&[(9.5, 14.5), (14.5, 9.5)]);
            } else {
                linha(&[(5.0, 8.0), (8.0, 9.0)]);
                linha(&[(16.0, 15.0), (19.0, 16.0)]);
            }
        }
        Icone::Mover => {
            linha(&[(12.0, 3.0), (12.0, 21.0)]);
            linha(&[(3.0, 12.0), (21.0, 12.0)]);
            for v in [[(9.5, 5.5), (12.0, 3.0), (14.5, 5.5)], [(9.5, 18.5), (12.0, 21.0), (14.5, 18.5)], [(5.5, 9.5), (3.0, 12.0), (5.5, 14.5)], [(18.5, 9.5), (21.0, 12.0), (18.5, 14.5)]] {
                linha(&v);
            }
        }
        Icone::Loop => {
            let v: Vec<Pos2> = (0..=24).map(|k| (180.0 + k as f32 / 24.0 * 310.0).to_radians()).map(|a| pt(12.0 + 8.0 * a.cos(), 12.0 + 8.0 * a.sin())).collect();
            p.add(Shape::line(v, st));
            linha(&[(4.0, 20.5), (4.0, 15.5), (9.0, 15.5)]);
        }
        Icone::Microfone => {
            p.rect_stroke(Rect::from_min_max(pt(9.0, 2.5), pt(15.0, 14.5)), 3.0 * s, st, egui::StrokeKind::Middle);
            let v: Vec<Pos2> = (0..=16).map(|k| (k as f32 / 16.0 * 180.0).to_radians()).map(|a| pt(12.0 + 7.0 * a.cos(), 11.0 + 7.0 * a.sin())).collect();
            p.add(Shape::line(v, st));
            linha(&[(12.0, 18.0), (12.0, 21.0)]);
            linha(&[(8.5, 21.0), (15.5, 21.0)]);
        }
        Icone::Arquivo => {
            linha(&[(6.0, 3.0), (14.0, 3.0), (18.0, 7.0), (18.0, 21.0), (6.0, 21.0), (6.0, 3.0)]);
            linha(&[(14.0, 3.0), (14.0, 7.0), (18.0, 7.0)]);
            linha(&[(9.0, 13.0), (15.0, 13.0)]);
            linha(&[(9.0, 17.0), (13.0, 17.0)]);
        }
        Icone::Lixo => {
            linha(&[(4.0, 6.5), (20.0, 6.5)]);
            linha(&[(9.0, 6.5), (9.5, 3.5), (14.5, 3.5), (15.0, 6.5)]);
            linha(&[(6.0, 6.5), (7.0, 20.5), (17.0, 20.5), (18.0, 6.5)]);
            linha(&[(10.0, 10.5), (10.0, 16.5)]);
            linha(&[(14.0, 10.5), (14.0, 16.5)]);
        }
        Icone::Symbols => {
            p.add(Shape::closed_line(vec![pt(12.0, 2.5), pt(17.0, 11.0), pt(7.0, 11.0)], st));
            p.add(Shape::closed_line(vec![pt(3.0, 13.5), pt(10.5, 13.5), pt(10.5, 21.0), pt(3.0, 21.0)], st));
            p.circle_stroke(pt(17.2, 17.2), 3.9 * s, st);
        }
        Icone::Biblioteca => {
            for v in [[(4.0, 4.0), (8.0, 4.0), (8.0, 20.0), (4.0, 20.0)], [(10.0, 4.0), (14.0, 4.0), (14.0, 20.0), (10.0, 20.0)], [(16.5, 5.0), (20.0, 4.2), (23.0, 19.2), (19.5, 20.0)]] {
                p.add(Shape::closed_line(v.iter().map(|&(x, y)| pt(x, y)).collect(), st));
            }
        }
        Icone::Giro => {
            let v: Vec<Pos2> = (0..=28).map(|k| (k as f32 / 28.0 * 313.0).to_radians()).map(|a| pt(12.0 + 8.0 * a.cos(), 12.0 + 8.0 * a.sin())).collect();
            p.add(Shape::line(v, st));
            linha(&[(20.0, 3.0), (20.0, 7.5), (15.5, 7.5)]);
        }
        // filmadora
        Icone::Camera => {
            p.rect_stroke(Rect::from_min_max(pt(2.0, 7.0), pt(15.0, 18.0)), 2.5 * s, st, egui::StrokeKind::Middle);
            p.add(Shape::closed_line(vec![pt(15.0, 11.5), pt(21.5, 8.0), pt(21.5, 17.0), pt(15.0, 13.5)], st));
        }
        Icone::Losango => {
            p.add(Shape::closed_line(vec![pt(12.0, 3.5), pt(20.5, 12.0), pt(12.0, 20.5), pt(3.5, 12.0)], st));
        }
        // régua inclinada, com os risquinhos
        Icone::Regua => {
            p.add(Shape::closed_line(vec![pt(3.0, 16.0), pt(16.0, 3.0), pt(21.0, 8.0), pt(8.0, 21.0)], st));
            for k in 0..4 {
                let (x, y) = (6.0 + 3.0 * k as f32, 13.0 - 3.0 * k as f32);
                let d = if k % 2 == 0 { 2.8 } else { 1.8 };
                linha(&[(x, y), (x + d, y + d)]);
            }
        }
        // duas folhas
        Icone::Copiar => {
            p.rect_stroke(Rect::from_min_max(pt(8.5, 8.5), pt(20.5, 20.5)), 2.5 * s, st, egui::StrokeKind::Middle);
            linha(&[(15.5, 4.0), (5.5, 3.5), (3.5, 5.5), (3.5, 15.5)]);
        }
        // prancheta com uma seta entrando
        Icone::Colar => {
            linha(&[(8.0, 5.0), (4.5, 5.0), (4.5, 21.0), (19.5, 21.0), (19.5, 5.0), (16.0, 5.0)]);
            p.rect_stroke(Rect::from_min_max(pt(8.0, 2.8), pt(16.0, 7.0)), 1.6 * s, st, egui::StrokeKind::Middle);
            linha(&[(12.0, 10.0), (12.0, 17.0)]);
            linha(&[(8.8, 14.0), (12.0, 17.3), (15.2, 14.0)]);
        }
        // ferradura
        Icone::Ima => {
            let arco = |r: f32| (0..=14).map(|k| std::f32::consts::PI * k as f32 / 14.0).map(|a| pt(12.0 - r * a.cos(), 12.5 + r * a.sin())).collect::<Vec<_>>();
            let mut v = vec![pt(3.5, 4.0)];
            v.extend(arco(8.5));
            v.extend([pt(20.5, 4.0), pt(15.5, 4.0)]);
            v.extend(arco(3.5).into_iter().rev());
            v.push(pt(8.5, 4.0));
            p.add(Shape::closed_line(v, st));
            linha(&[(3.5, 8.0), (8.5, 8.0)]);
            linha(&[(15.5, 8.0), (20.5, 8.0)]);
        }
        // fita de filme
        Icone::Frames => {
            p.rect_stroke(Rect::from_min_max(pt(2.5, 5.0), pt(21.5, 19.0)), 2.0 * s, st, egui::StrokeKind::Middle);
            linha(&[(8.8, 5.0), (8.8, 19.0)]);
            linha(&[(15.2, 5.0), (15.2, 19.0)]);
        }
        // gota, metade cheia
        Icone::Cor => {
            let gota = |a: f32| pt(12.0 + 6.4 * a.sin() * (a / 2.0).sin().abs().powf(0.9), 11.6 - 8.6 * a.cos());
            let v: Vec<Pos2> = (0..=36).map(|k| gota(k as f32 / 36.0 * std::f32::consts::TAU)).collect();
            p.add(Shape::closed_line(v, st));
            p.circle_filled(pt(12.0, 15.0), 2.6 * s, cor);
        }
        // um quadro e a sombra dele
        Icone::Filtros => {
            p.rect_filled(Rect::from_min_max(pt(9.0, 9.0), pt(21.5, 21.5)), 3.0 * s, cor.gamma_multiply(0.45));
            p.rect_stroke(Rect::from_min_max(pt(3.0, 3.0), pt(15.5, 15.5)), 3.0 * s, st, egui::StrokeKind::Middle);
        }
        // quadro em perspectiva
        Icone::Forma => {
            p.add(Shape::closed_line(vec![pt(4.0, 7.0), pt(20.0, 3.5), pt(20.0, 20.5), pt(4.0, 17.0)], st));
            for (x, y) in [(4.0, 7.0), (20.0, 3.5), (20.0, 20.5), (4.0, 17.0)] {
                p.circle_filled(pt(x, y), 2.2 * s, cor);
            }
        }
        Icone::Editar => {
            p.add(Shape::closed_line(vec![pt(4.0, 20.0), pt(5.0, 15.0), pt(16.0, 4.0), pt(20.0, 8.0), pt(9.0, 19.0)], st));
            linha(&[(13.5, 6.5), (17.5, 10.5)]);
        }
        Icone::Pasta => p_fechado(p, st, &[(3.0, 5.0), (9.5, 5.0), (11.5, 8.0), (21.0, 8.0), (21.0, 19.0), (3.0, 19.0)].map(|(x, y)| pt(x, y))),
        Icone::Certo => linha(&[(4.5, 12.5), (10.0, 18.0), (19.5, 6.5)]),
        Icone::Reta => {
            linha(&[(4.0, 19.0), (20.0, 5.0)]);
            p.circle_filled(pt(4.0, 19.0), 2.2 * s, cor);
            p.circle_filled(pt(20.0, 5.0), 2.2 * s, cor);
        }
        Icone::Circulo => {
            p.circle_stroke(c, 8.0 * s, st);
        }
        Icone::Elipse => {
            p.add(Shape::ellipse_stroke(c, vec2(9.5, 5.5) * s, st));
        }
        Icone::Retangulo => {
            p.rect_stroke(Rect::from_min_max(pt(3.0, 6.0), pt(21.0, 18.0)), 1.0, st, egui::StrokeKind::Middle);
        }
        Icone::Numeros => {
            linha(&[(9.5, 4.0), (7.5, 20.0)]);
            linha(&[(16.5, 4.0), (14.5, 20.0)]);
            linha(&[(4.5, 9.0), (20.0, 9.0)]);
            linha(&[(4.0, 15.0), (19.5, 15.0)]);
        }
        Icone::Voltar => linha(&[(15.0, 5.0), (8.0, 12.0), (15.0, 19.0)]),
        Icone::Desfazer | Icone::Refazer => {
            let m = if icone == Icone::Desfazer { 1.0 } else { -1.0 };
            let x = |v: f32| 12.0 + (v - 12.0) * m;
            let arco: Vec<(f32, f32)> =
                (0..=10).map(|i| {
                    let a = std::f32::consts::PI * (1.0 - i as f32 / 10.0);
                    (x(12.0 + 6.0 * a.cos() * -1.0), 13.0 - 5.0 * a.sin())
                }).collect();
            linha(&arco);
            linha(&[(x(9.0), 4.0), (x(6.0), 13.0), (x(14.0), 13.0)]);
        }
        Icone::TelaCheia => {
            linha(&[(4.0, 10.0), (4.0, 4.0), (10.0, 4.0)]);
            linha(&[(14.0, 20.0), (20.0, 20.0), (20.0, 14.0)]);
            linha(&[(4.0, 4.0), (20.0, 20.0)]);
        }
        Icone::Compartilhar => {
            for (x, y) in [(18.0, 5.0), (6.0, 12.0), (18.0, 19.0)] {
                p.circle_stroke(pt(x, y), 2.6 * s, st);
            }
            linha(&[(15.8, 6.3), (8.2, 10.7)]);
            linha(&[(8.2, 13.3), (15.8, 17.7)]);
        }
        Icone::Menu => {
            for y in [5.0, 12.0, 19.0] {
                p.circle_filled(pt(12.0, y), 2.0 * s, cor);
            }
        }
        Icone::Pincel => {
            linha(&[(20.0, 4.0), (11.0, 13.0)]);
            p.add(Shape::convex_polygon(
                vec![pt(11.0, 11.0), pt(13.0, 13.0), pt(9.0, 19.0), pt(4.0, 20.0), pt(5.0, 15.0)],
                cor,
                Stroke::NONE,
            ));
        }
        Icone::Lapis => {
            p.add(Shape::closed_line(vec![pt(4.0, 20.0), pt(5.2, 15.2), pt(16.8, 3.6), pt(20.4, 7.2), pt(8.8, 18.8)], st));
            linha(&[(14.3, 6.1), (17.9, 9.7)]);
            p.add(Shape::convex_polygon(vec![pt(4.0, 20.0), pt(4.8, 16.8), pt(7.2, 19.2)], cor, Stroke::NONE));
        }
        // a caneta de ar e a névoa
        Icone::Airbrush => {
            p.add(Shape::closed_line(vec![pt(2.8, 17.2), pt(11.0, 9.0), pt(15.0, 13.0), pt(6.8, 21.2)], st));
            p.add(Shape::closed_line(vec![pt(11.0, 9.0), pt(13.6, 6.4), pt(17.6, 10.4), pt(15.0, 13.0)], st));
            for (x, y, r) in [(17.4, 5.8, 1.3), (20.6, 7.4, 1.0), (17.6, 2.4, 1.0), (21.2, 3.2, 1.2), (14.4, 3.2, 0.8), (21.6, 11.0, 0.8)] {
                p.circle_filled(pt(x, y), r * s, cor);
            }
        }
        // cerdas falhando
        Icone::Texturizado => {
            for l in [[(3.0, 6.0), (17.0, 4.5)], [(4.0, 10.5), (12.5, 9.8)], [(15.5, 9.4), (21.0, 8.8)], [(3.0, 15.0), (18.5, 13.8)], [(5.0, 19.5), (9.5, 19.2)], [(12.5, 18.8), (20.0, 18.0)]] {
                linha(&l);
            }
        }
        Icone::Ajustes => {
            for (y, x) in [(7.5, 15.0), (16.5, 9.0)] {
                linha(&[(3.5, y), (x - 2.6, y)]);
                linha(&[(x + 2.6, y), (20.5, y)]);
                p.circle_stroke(pt(x, y), 2.6 * s, st);
            }
        }
        // os dois eixos e a bolinha presa num trilho
        Icone::Eixo => {
            linha(&[(5.0, 3.0), (5.0, 19.0), (21.0, 19.0)]);
            linha(&[(2.6, 5.6), (5.0, 3.0), (7.4, 5.6)]);
            linha(&[(18.4, 16.6), (21.0, 19.0), (18.4, 21.4)]);
            p.circle_filled(pt(13.5, 10.5), 3.3 * s, cor);
            linha(&[(8.6, 10.5), (9.0, 10.5)]);
            linha(&[(18.0, 10.5), (18.4, 10.5)]);
        }
        Icone::Borracha => {
            p.add(Shape::closed_line(vec![pt(3.0, 15.0), pt(13.0, 5.0), pt(21.0, 13.0), pt(13.0, 21.0), pt(9.0, 21.0)], st));
            linha(&[(8.0, 10.0), (16.0, 18.0)]);
        }
        Icone::Laco => {
            let pts: Vec<Pos2> = (0..=24)
                .map(|i| {
                    let a = i as f32 / 24.0 * std::f32::consts::TAU;
                    pt(12.0 + 8.5 * a.cos(), 10.0 + 6.0 * a.sin())
                })
                .collect();
            p.add(Shape::line(pts, st));
            linha(&[(7.0, 15.0), (6.0, 19.0), (9.0, 21.0)]);
        }
        Icone::Balde => {
            p.add(Shape::closed_line(vec![pt(4.0, 11.0), pt(11.0, 4.0), pt(18.0, 11.0), pt(11.0, 18.0)], st));
            linha(&[(9.0, 6.0), (6.0, 3.0)]);
            p.circle_filled(pt(20.0, 18.0), 2.2 * s, cor);
            linha(&[(20.0, 13.0), (20.0, 16.0)]);
        }
        Icone::Texto => {
            linha(&[(5.0, 6.0), (5.0, 4.0), (19.0, 4.0), (19.0, 6.0)]);
            linha(&[(12.0, 4.0), (12.0, 20.0)]);
            linha(&[(9.0, 20.0), (15.0, 20.0)]);
        }
        Icone::Musica => {
            linha(&[(9.0, 18.0), (9.0, 5.0), (19.0, 3.0), (19.0, 16.0)]);
            p.circle_stroke(pt(7.0, 18.0), 2.4 * s, st);
            p.circle_stroke(pt(17.0, 16.0), 2.4 * s, st);
        }
        Icone::Inicio => {
            linha(&[(5.0, 5.0), (5.0, 19.0)]);
            linha(&[(19.0, 5.0), (9.0, 12.0), (19.0, 19.0), (19.0, 5.0)]);
        }
        Icone::Fim => {
            linha(&[(19.0, 5.0), (19.0, 19.0)]);
            linha(&[(5.0, 5.0), (15.0, 12.0), (5.0, 19.0), (5.0, 5.0)]);
        }
        Icone::Play => {
            p.add(Shape::closed_line(vec![pt(7.0, 4.0), pt(20.0, 12.0), pt(7.0, 20.0)], st));
        }
        Icone::Pausa => {
            linha(&[(8.0, 5.0), (8.0, 19.0)]);
            linha(&[(16.0, 5.0), (16.0, 19.0)]);
        }
        Icone::Onion => {
            for (i, x) in [7.0, 12.0, 17.0].into_iter().enumerate() {
                let alfa = [90u8, 160, 255][i];
                let c2 = Color32::from_rgba_unmultiplied(cor.r(), cor.g(), cor.b(), alfa);
                p.rect_stroke(
                    Rect::from_center_size(pt(x, 12.0 - (i as f32 - 1.0) * 2.0), vec2(9.0 * s, 11.0 * s)),
                    2.0 * s,
                    Stroke::new(st.width, c2),
                    egui::StrokeKind::Middle,
                );
            }
        }
        Icone::Camadas => {
            p.add(Shape::closed_line(vec![pt(12.0, 4.0), pt(21.0, 9.0), pt(12.0, 14.0), pt(3.0, 9.0)], st));
            linha(&[(3.0, 14.0), (12.0, 19.0), (21.0, 14.0)]);
        }
        Icone::Mais => {
            linha(&[(12.0, 5.0), (12.0, 19.0)]);
            linha(&[(5.0, 12.0), (19.0, 12.0)]);
        }
        Icone::Hamburguer => {
            linha(&[(4.0, 7.0), (20.0, 7.0)]);
            linha(&[(4.0, 12.0), (20.0, 12.0)]);
            linha(&[(4.0, 17.0), (15.0, 17.0)]);
        }
        Icone::Buscar => {
            p.circle_stroke(pt(10.5, 10.5), 6.0 * s, st);
            linha(&[(15.0, 15.0), (20.0, 20.0)]);
        }
        Icone::Casa => {
            p.rect_stroke(Rect::from_min_max(pt(4.0, 7.0), pt(20.0, 19.0)), 3.0 * s, st, egui::StrokeKind::Middle);
            linha(&[(7.0, 4.0), (17.0, 4.0)]);
        }
        Icone::Olho | Icone::OlhoFechado => {
            let cima: Vec<Pos2> = (0..=12).map(|i| {
                let t = i as f32 / 12.0;
                pt(3.0 + 18.0 * t, 12.0 - 6.0 * (t * std::f32::consts::PI).sin())
            }).collect();
            let baixo: Vec<Pos2> = (0..=12).map(|i| {
                let t = i as f32 / 12.0;
                pt(3.0 + 18.0 * t, 12.0 + 6.0 * (t * std::f32::consts::PI).sin())
            }).collect();
            p.add(Shape::line(cima, st));
            p.add(Shape::line(baixo, st));
            p.circle_stroke(pt(12.0, 12.0), 2.5 * s, st);
            if icone == Icone::OlhoFechado {
                linha(&[(4.0, 4.0), (20.0, 20.0)]);
            }
        }
        Icone::Cadeado | Icone::CadeadoAberto => {
            p.rect_stroke(Rect::from_min_max(pt(5.0, 11.0), pt(19.0, 20.0)), 2.0 * s, st, egui::StrokeKind::Middle);
            let fim = if icone == Icone::Cadeado { 11.0 } else { 7.5 };
            linha(&[(8.0, 11.0), (8.0, 7.0), (12.0, 4.0), (16.0, 7.0), (16.0, fim)]);
        }
        // retângulo tracejado com um dedo de marcação (check)
        Icone::Selecionar => {
            for (x, dx) in [(3.0, 1.0), (21.0, -1.0)] {
                for (y, dy) in [(4.0, 1.0), (20.0, -1.0)] {
                    linha(&[(x + 4.0 * dx, y), (x, y), (x, y + 4.0 * dy)]);
                }
            }
            linha(&[(10.5, 4.0), (13.5, 4.0)]);
            linha(&[(10.5, 20.0), (13.5, 20.0)]);
            linha(&[(8.0, 12.0), (11.0, 15.0), (16.5, 9.0)]);
        }
        // tesoura
        Icone::Dividir => {
            p.circle_stroke(pt(7.0, 18.0), 3.0 * s, st);
            p.circle_stroke(pt(17.0, 18.0), 3.0 * s, st);
            linha(&[(8.8, 15.6), (16.5, 3.0)]);
            linha(&[(15.2, 15.6), (7.5, 3.0)]);
        }
        // loop riscado
        Icone::Desagrupar => {
            linha(&[(5.0, 12.0), (5.0, 9.0), (7.0, 7.0), (18.0, 7.0)]);
            linha(&[(15.0, 4.0), (18.5, 7.0), (15.0, 10.0)]);
            linha(&[(19.0, 12.0), (19.0, 15.0), (17.0, 17.0), (6.0, 17.0)]);
            linha(&[(9.0, 14.0), (5.5, 17.0), (9.0, 20.0)]);
            linha(&[(4.0, 3.0), (20.0, 21.0)]);
        }
        // de um desenho (cheio) ao outro (vazado), por um caminho
        Icone::Inbetween => {
            p.circle_filled(pt(5.0, 18.5), 3.4 * s, cor);
            p.circle_stroke(pt(19.0, 7.5), 3.0 * s, st);
            for (a, b) in [((5.6, 13.5), (6.8, 10.2)), ((8.6, 7.6), (11.4, 5.8))] {
                linha(&[a, b]);
            }
            linha(&[(13.4, 5.4), (15.0, 5.6)]);
        }
        Icone::Velocidade => {
            linha(&[(3.0, 4.0), (3.0, 20.0), (21.0, 20.0)]);
            linha(&[(4.0, 19.0), (8.0, 18.2), (10.6, 15.5), (13.4, 8.5), (16.0, 5.6), (20.5, 4.6)]);
        }
    }
}

fn p_fechado(p: &Painter, st: Stroke, v: &[Pos2]) {
    p.add(Shape::closed_line(v.to_vec(), st));
}

/// Botão de ícone com área de toque de `tamanho`.
pub fn botao(ui: &mut Ui, icone: Icone, tamanho: f32, cor: Color32, ativo: bool) -> Response {
    let sentido = if ativo { Sense::click() } else { Sense::hover() };
    let (r, resp) = ui.allocate_exact_size(vec2(tamanho, tamanho), sentido);
    let cor = if !ativo {
        crate::tema::DESATIVADO
    } else if resp.is_pointer_button_down_on() {
        crate::tema::TEXTO_FRACO
    } else {
        cor
    };
    desenhar(ui.painter(), r.shrink(tamanho * 0.22), icone, cor);
    resp
}

/// Retângulo de um ícone dentro de uma área.
pub fn area(centro: Pos2, lado: f32) -> Rect {
    Rect::from_center_size(centro, vec2(lado, lado))
}

#[allow(dead_code)]
pub fn ponto(x: f32, y: f32) -> Pos2 {
    pos2(x, y)
}
