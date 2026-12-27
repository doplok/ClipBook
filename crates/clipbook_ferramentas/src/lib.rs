//! Ferramentas de desenho do ClipBook: pincel, borracha, balde, laço e texto.
//!
//! O traço em andamento é desenhado numa máscara separada ([`Traco`]) e só é
//! "carimbado" no desenho ao levantar o dedo. Assim a opacidade não acumula
//! onde os carimbos se sobrepõem e o desfazer vira um comando por traço.

mod balde;
mod dedo;
mod mascara;
mod pivo;
mod regua;
mod selecao;
mod textura;
mod texto;
mod tipos;

pub use balde::{preencher, OpcoesBalde};
pub use dedo::{risco_exemplo, PressaoDedo, TipoPressao};
pub use pivo::{Alca, Moldura, ALCAS, MAIOR, MENOR};
pub use regua::{FormaRegua, Regua};
pub use selecao::{levantar, mascara_laco, Deformacao, EstadoDaSelecao, Flutuante};
pub use tipos::{amostra, TipoPincel, TIPOS};
pub use texto::{rasterizar, Alinhamento, FonteTexto, OpcoesTexto};

use clipbook_nucleo::{misturar, Desenho, Retangulo};
use mascara::Mascara;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Modo {
    Pintar,
    Apagar,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct OpcoesPincel {
    pub tipo: TipoPincel,
    /// Diâmetro em pixels do canvas.
    pub tamanho: f32,
    /// 0.0 a 1.0
    pub opacidade: f32,
    /// 0.0 (macio) a 1.0 (duro)
    pub dureza: f32,
    /// Estabilizador, 0 a 10 (0 = desligado, como no FlipaClip): quanto o traço
    /// "segue atrasado" o dedo para ficar liso.
    pub estabilizador: u8,
    /// Se a pressão da caneta muda o tamanho.
    pub pressao_no_tamanho: bool,
    /// Pressão simulada pela velocidade do dedo (ver [`PressaoDedo`]).
    pub pressao_dedo: bool,
    /// Força da pressão por dedo deste pincel, 0 a 90 (%). `None`: a das Configurações.
    pub forca_dedo: Option<u8>,
    /// O ajuste próprio do tipo, 0 a 1: o grão do lápis, o fluxo do airbrush, a textura.
    pub especial: f32,
    pub cor: [u8; 4],
    /// Borda dura, sem antisserrilhado (pixels secos, estilo pixel art).
    pub borda_dura: bool,
}

impl Default for OpcoesPincel {
    fn default() -> Self {
        Self { tipo: TipoPincel::Pincel, tamanho: 6.0, opacidade: 1.0, dureza: 1.0, estabilizador: 0, pressao_no_tamanho: true, pressao_dedo: false, forca_dedo: None, especial: 0.7, cor: [20, 20, 20, 255], borda_dura: false }
    }
}

/// Um traço em andamento.
pub struct Traco {
    pub modo: Modo,
    pub opcoes: OpcoesPincel,
    /// Onde dá para desenhar.
    area: Retangulo,
    mascara: Mascara,
    /// A tinta do airbrush, que soma.
    nevoa: Mascara<u16>,
    /// Quanto o traço já andou (px), para o pincel seco ir falhando.
    andou: f32,
    spray: Option<tipos::Spray>,
    /// Região já tocada pelo traço inteiro.
    pub ret: Retangulo,
    /// Região alterada desde a última chamada a [`Traco::tirar_sujo`].
    sujo: Retangulo,
    ultimo: Option<(f32, f32, f32)>,
    suave: Option<(f32, f32)>,
    resto: f32,
    /// Últimos dois pontos (já estabilizados), para desenhar curvas entre eles.
    curva: Vec<(f32, f32, f32)>,
    dedo: Option<TracoDedo>,
}

/// Parte do traço com pressão por dedo: o corpo já está na máscara do traço; a ponta,
/// que ainda muda, fica numa máscara só dela, refeita a cada quadro.
struct TracoDedo {
    din: dedo::Dinamica,
    /// Pontos já pintados no corpo (a curva que passa por eles acabou).
    firmes: usize,
    mascara: Mascara,
    ret: Retangulo,
}

impl Traco {
    pub fn novo(area: Retangulo, modo: Modo, opcoes: OpcoesPincel) -> Self {
        Self {
            modo,
            opcoes,
            area,
            mascara: Mascara::default(),
            nevoa: Mascara::default(),
            andou: 0.0,
            spray: None,
            ret: Retangulo::default(),
            sujo: Retangulo::default(),
            ultimo: None,
            suave: None,
            resto: 0.0,
            curva: Vec::with_capacity(2),
            dedo: None,
        }
    }

    /// Liga a pressão por dedo. `dp`: quantos dp da tela vale um pixel do canvas.
    /// Depois disso, os pontos entram por [`Traco::quadro_dedo`].
    pub fn com_dedo(mut self, cfg: PressaoDedo, dp: f32) -> Self {
        let cfg = PressaoDedo { intensidade: self.opcoes.forca_dedo.unwrap_or(cfg.intensidade), ..cfg };
        if self.opcoes.tipo == TipoPincel::Airbrush {
            self.spray = Some(tipos::Spray::novo(cfg.intensidade));
            return self;
        }
        self.dedo = Some(TracoDedo { din: dedo::Dinamica::nova(cfg, dp), firmes: 0, mascara: Mascara::default(), ret: Retangulo::default() });
        self
    }

    pub fn usa_dedo(&self) -> bool {
        self.dedo.is_some() || self.spray.is_some()
    }

    /// A ponta ainda muda com o dedo parado: a tela precisa continuar desenhando.
    pub fn ponta_viva(&self) -> bool {
        self.spray.is_some() || self.dedo.as_ref().is_some_and(|d| d.din.viva())
    }

    /// Pontos que chegaram num quadro do app (canvas), na hora `t` (ms).
    pub fn quadro_dedo(&mut self, pontos: &[(f32, f32)], t: f32, soltou: bool) {
        if self.spray.is_some() {
            return self.borrifar(pontos, t, soltou);
        }
        let Some(mut d) = self.dedo.take() else { return };
        let pontos: Vec<_> = pontos.iter().map(|&(x, y)| self.suavizar(x, y)).collect();
        d.din.quadro(&pontos, t, soltou);
        // a ponta de antes sai
        d.mascara.limpar(&d.ret);
        self.sujo = self.sujo.uniao(&d.ret);
        d.ret = Retangulo::default();
        // trecho `i`: do meio (i-1, i) ao meio (i, i+1), com o ponto `i` como controle
        let n = d.din.pontos.len();
        let trecho = |i: usize| {
            let p = &d.din.pontos;
            let ini = if i <= 1 { p[0] } else { dedo::Ponto::meio(&p[i - 1], &p[i]) };
            let fim = if i + 1 < n { dedo::Ponto::meio(&p[i], &p[i + 1]) } else { p[i] };
            (ini, p[i], fim)
        };
        let firme = d.din.firme_ate();
        let mut firmes = d.firmes;
        while firmes + 2 < n && trecho(firmes + 1).2.s <= firme {
            firmes += 1;
            let r = self.pintar_trecho(&d.din, trecho(firmes), None);
            self.ret = self.ret.uniao(&r);
            self.sujo = self.sujo.uniao(&r);
        }
        let mut ret = Retangulo::default();
        for i in (firmes + 1).min(n.saturating_sub(1))..n {
            ret = ret.uniao(&self.pintar_trecho(&d.din, trecho(i), Some(&mut d.mascara)));
        }
        d.firmes = firmes;
        d.ret = ret;
        self.sujo = self.sujo.uniao(&ret);
        self.dedo = Some(d);
    }

    /// Carimbos ao longo de uma curva, no corpo ou na máscara da ponta.
    fn pintar_trecho(&mut self, din: &dedo::Dinamica, (a, c, b): (dedo::Ponto, dedo::Ponto, dedo::Ponto), ponta: Option<&mut Mascara>) -> Retangulo {
        let base = self.opcoes.tamanho.max(1.0) / 2.0;
        let comp = (c.x - a.x).hypot(c.y - a.y) + (b.x - c.x).hypot(b.y - c.y);
        let maior = base * a.l.max(c.l).max(b.l);
        let tipo = self.opcoes.tipo;
        let passo = if tipo == TipoPincel::Pincel { (maior * 0.2).max(0.5) } else { tipo.passo(base) };
        let n = (comp / passo).ceil().max(1.0) as usize;
        let mascara = match ponta {
            Some(m) => m,
            None => &mut self.mascara,
        };
        let mut ret = Retangulo::default();
        for k in 0..=n {
            let p = dedo::Ponto::curva(&a, &c, &b, k as f32 / n as f32);
            let l = din.largura(&p);
            let r = base * l;
            if tipo != TipoPincel::Pincel {
                if l > 0.02 {
                    let (t, u) = (k as f32 / n as f32, 1.0 - k as f32 / n as f32);
                    let dir = (u * (c.x - a.x) + t * (b.x - c.x), u * (c.y - a.y) + t * (b.y - c.y));
                    ret = ret.uniao(&tipos::carimbar(mascara, &self.area, &self.opcoes, &tipos::Ponta { x: p.x, y: p.y, p: l, dir, s: p.s / din.dp }));
                }
            } else if r >= 0.2 {
                ret = ret.uniao(&carimbar(mascara, &self.area, &self.opcoes, p.x, p.y, r));
            }
        }
        ret
    }

    /// Estabilizador: média móvel exponencial da posição.
    fn suavizar(&mut self, x: f32, y: f32) -> (f32, f32) {
        let k = 1.0 - (self.opcoes.estabilizador.min(10) as f32 / 12.0);
        let s = match self.suave {
            Some((px, py)) => (px + (x - px) * k, py + (y - py) * k),
            None => (x, y),
        };
        self.suave = Some(s);
        s
    }

    pub fn cobertura(&self, x: i32, y: i32) -> u8 {
        if self.opcoes.tipo == TipoPincel::Airbrush {
            return tipos::nevoa(self.nevoa.em(x, y), x, y);
        }
        let m = self.mascara.em(x, y).max(self.dedo.as_ref().map_or(0, |d| d.mascara.em(x, y)));
        tipos::no_papel(&self.opcoes, m, x, y)
    }

    pub fn tirar_sujo(&mut self) -> Retangulo {
        std::mem::take(&mut self.sujo)
    }

    /// Adiciona um ponto do dedo/caneta (coordenadas do canvas). `pressao` 0–1.
    ///
    /// Os pontos são ligados por curvas (Bézier quadrática pelos pontos médios), não
    /// por retas: assim um movimento rápido, com pontos espaçados, continua redondo.
    /// O último meio segmento só é desenhado em [`Traco::finalizar`] (ou no próximo ponto).
    pub fn ponto(&mut self, x: f32, y: f32, pressao: f32) {
        let (sx, sy) = self.suavizar(x, y);
        let p = pressao.clamp(0.05, 1.0);
        let novo = (sx, sy, p);
        match self.curva.as_slice() {
            [] => {
                // o pincel seco espera saber para onde o traço vai
                if self.opcoes.tipo != TipoPincel::Texturizado {
                    self.carimbo(sx, sy, p, (1.0, 0.0));
                }
                self.ultimo = Some(novo);
                self.curva.push(novo);
            }
            &[a] => {
                if dist(a, novo) < 0.01 {
                    return;
                }
                self.linha_ate(meio(a, novo));
                self.curva.push(novo);
            }
            &[_, b] => {
                if dist(b, novo) < 0.01 {
                    return;
                }
                // Curva do meio de (a,b) ao meio de (b,novo), com b como controle.
                let fim = meio(b, novo);
                let ini = self.ultimo.unwrap_or(b);
                let comp = dist(ini, b) + dist(b, fim);
                let n = (comp / 2.0).ceil().clamp(1.0, 256.0) as usize;
                for i in 1..=n {
                    let t = i as f32 / n as f32;
                    let u = 1.0 - t;
                    let q = |s: f32, c: f32, e: f32| u * u * s + 2.0 * u * t * c + t * t * e;
                    self.linha_ate((q(ini.0, b.0, fim.0), q(ini.1, b.1, fim.1), q(ini.2, b.2, fim.2)));
                }
                self.curva = vec![b, novo];
            }
            _ => unreachable!(),
        }
    }

    /// Desenha o pedaço que falta até o último ponto recebido.
    fn fechar(&mut self) {
        if let Some(&ult) = self.curva.last() {
            if self.curva.len() == 2 {
                self.linha_ate(ult);
            } else if self.opcoes.tipo == TipoPincel::Texturizado {
                self.carimbo(ult.0, ult.1, ult.2, (1.0, 0.0));
            }
        }
        self.curva.clear();
    }

    /// Carimbos em linha reta (curta) da última posição até `alvo`.
    fn linha_ate(&mut self, (sx, sy, p): (f32, f32, f32)) {
        let Some((lx, ly, lp)) = self.ultimo else {
            self.carimbo(sx, sy, p, (1.0, 0.0));
            self.ultimo = Some((sx, sy, p));
            return;
        };
        let dist = ((sx - lx).powi(2) + (sy - ly).powi(2)).sqrt();
        if dist <= 0.0 {
            return;
        }
        let tipo = self.opcoes.tipo;
        let passo = if tipo == TipoPincel::Pincel { (self.raio(p.max(lp)) * 0.25).max(0.5) } else { tipo.passo(self.opcoes.tamanho.max(1.0) / 2.0) };
        let andou = self.andou;
        let mut t = passo - self.resto;
        while t <= dist {
            let f = t / dist;
            self.andou = andou + t;
            self.carimbo(lx + (sx - lx) * f, ly + (sy - ly) * f, lp + (p - lp) * f, (sx - lx, sy - ly));
            t += passo;
        }
        self.andou = andou + dist;
        self.resto = dist - (t - passo);
        self.ultimo = Some((sx, sy, p));
    }

    fn raio(&self, pressao: f32) -> f32 {
        let base = self.opcoes.tamanho.max(1.0) / 2.0;
        if self.opcoes.pressao_no_tamanho { (base * (0.35 + 0.65 * pressao)).max(0.5) } else { base }
    }

    fn carimbo(&mut self, cx: f32, cy: f32, pressao: f32, dir: (f32, f32)) {
        let o = self.opcoes;
        let pressao = if o.pressao_no_tamanho || o.tipo == TipoPincel::Pincel { pressao } else { o.tipo.sem_pressao() };
        let raio = self.raio(pressao);
        let r = match o.tipo {
            TipoPincel::Pincel => carimbar(&mut self.mascara, &self.area, &o, cx, cy, raio),
            TipoPincel::Airbrush => tipos::soprar(&mut self.nevoa, &self.area, cx, cy, o.tamanho.max(1.0) / 2.0, o.especial * tipos::POR_BOLINHA * pressao),
            _ => tipos::carimbar(&mut self.mascara, &self.area, &o, &tipos::Ponta { x: cx, y: cy, p: pressao, dir, s: self.andou }),
        };
        self.ret = self.ret.uniao(&r);
        self.sujo = self.sujo.uniao(&r);
    }

    /// Cor que o pixel do desenho teria com o traço aplicado (para a prévia ao vivo).
    pub fn aplicado(&self, base: [u8; 4], x: i32, y: i32) -> [u8; 4] {
        let c = self.cobertura(x, y);
        if c == 0 {
            return base;
        }
        let mut px = base;
        aplicar_px(&mut px, self.modo, &self.opcoes, c);
        px
    }

    /// Termina o traço. Devolve se ele pintou alguma coisa dentro do papel.
    pub fn terminar(&mut self) -> bool {
        self.fechar();
        if let Some(t) = self.dedo.take() {
            // a ponta vira parte do traço
            self.mascara.juntar(&t.mascara);
            self.ret = self.ret.uniao(&t.ret);
        }
        !self.mascara.vazia() || !self.nevoa.vazia()
    }

    /// Região que o traço já tocou, com a ponta que ainda muda.
    pub fn alcance(&self) -> Retangulo {
        self.dedo.as_ref().map_or(self.ret, |d| self.ret.uniao(&d.ret))
    }

    /// Carimba o traço no desenho. Devolve a região tocada.
    pub fn finalizar(mut self, d: &mut Desenho) -> Option<Retangulo> {
        self.terminar();
        if self.ret.vazio() {
            return None;
        }
        if self.opcoes.tipo == TipoPincel::Airbrush {
            for (q, m) in self.nevoa.cheios() {
                self.passar(d, &q, |i, x, y| tipos::nevoa(m[i], x, y));
            }
        } else {
            for (q, m) in self.mascara.cheios() {
                self.passar(d, &q, |i, x, y| tipos::no_papel(&self.opcoes, m[i], x, y));
            }
        }
        Some(self.ret)
    }

    /// Aplica um bloco da máscara. `c(i, x, y)` = a cobertura do pixel.
    fn passar(&self, d: &mut Desenho, q: &Retangulo, c: impl Fn(usize, i32, i32) -> u8) {
        d.editar(&q.cortar(&self.ret), |x, y, px| {
            let i = ((y - q.y0) * q.largura() as i32 + x - q.x0) as usize;
            for (k, p) in px.chunks_exact_mut(4).enumerate() {
                let c = c(i + k, x + k as i32, y);
                if c > 0 {
                    aplicar_px(p, self.modo, &self.opcoes, c);
                }
            }
        });
    }
}

/// Uma bolinha do pincel na máscara. Devolve a região tocada.
fn carimbar(mascara: &mut Mascara, area: &Retangulo, o: &OpcoesPincel, cx: f32, cy: f32, r: f32) -> Retangulo {
    let dur = o.dureza.clamp(0.0, 1.0);
    let ret = Retangulo::novo((cx - r - 1.0).floor() as i32, (cy - r - 1.0).floor() as i32, (cx + r + 1.0).ceil() as i32, (cy + r + 1.0).ceil() as i32).cortar(area);
    mascara.editar(&ret, |x0, y, linha| {
        for (x, m) in (x0..).zip(linha) {
            let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
            // Borda com 1 px de antisserrilhado; dureza baixa = degradê maior.
            let interno = r * dur;
            let a = if o.borda_dura {
                // Pixel cheio ou vazio; o pixel sob o centro sempre entra (pincel de 1 px).
                let centro = x == cx.floor() as i32 && y == cy.floor() as i32;
                if d <= r || centro { 1.0 } else { 0.0 }
            } else if d <= interno {
                1.0
            } else if d >= r + 0.5 {
                0.0
            } else {
                1.0 - (d - interno) / (r + 0.5 - interno).max(1.0)
            };
            *m = (*m).max((a * 255.0) as u8);
        }
    });
    ret
}

fn dist(a: (f32, f32, f32), b: (f32, f32, f32)) -> f32 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

fn meio(a: (f32, f32, f32), b: (f32, f32, f32)) -> (f32, f32, f32) {
    ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0, (a.2 + b.2) / 2.0)
}

fn aplicar_px(px: &mut [u8], modo: Modo, o: &OpcoesPincel, cobertura: u8) {
    let a = cobertura as f32 / 255.0 * o.opacidade.clamp(0.0, 1.0);
    match modo {
        Modo::Pintar => misturar(px, o.cor, a),
        Modo::Apagar => {
            px[3] = (px[3] as f32 * (1.0 - a)).round() as u8;
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn traco_fora_do_papel_nao_pinta() {
        for (x, pinta) in [(-200.0, false), (20.0, true)] {
            let mut t = Traco::novo(Retangulo::novo(0, 0, 64, 64), Modo::Pintar, OpcoesPincel::default());
            t.ponto(x, 20.0, 1.0);
            t.ponto(x + 1.0, 22.0, 1.0);
            assert_eq!(t.terminar(), pinta);
            let mut d = Desenho::vazio(64, 64);
            assert_eq!(t.finalizar(&mut d).is_some(), pinta);
        }
    }

    #[test]
    fn com_espaco_o_traco_sai_do_canvas() {
        let area = Retangulo::novo(-5000, -5000, 5000, 5000);
        let mut t = Traco::novo(area, Modo::Pintar, OpcoesPincel { tamanho: 8.0, ..Default::default() });
        t.ponto(-900.0, -20.0, 1.0);
        t.ponto(1300.0, 40.0, 1.0);
        t.terminar();
        let visto: Vec<u8> = (-900..1300).map(|x| t.cobertura(x, 10)).collect();
        let mut d = Desenho::vazio(64, 64);
        let r = t.finalizar(&mut d).unwrap();
        assert!(r.x0 < -900 && r.x1 > 1295 && d.caixa().is_some_and(|c| r.cobre(&c)));
        assert!((-900..1300).zip(visto).all(|(x, v)| d.pixel(x, 10)[3].abs_diff(v) <= 1));
        assert!((-890..1290).step_by(50).all(|x| (-30..50).any(|y| d.pixel(x, y)[3] == 255)), "linha contínua");
    }

    #[test]
    fn traco_pinta_e_borracha_apaga() {
        let mut d = Desenho::vazio(50, 20);
        let mut t = Traco::novo(Retangulo::novo(0, 0, 50, 20), Modo::Pintar, OpcoesPincel { tamanho: 4.0, estabilizador: 0, ..Default::default() });
        t.ponto(5.0, 10.0, 1.0);
        t.ponto(45.0, 10.0, 1.0);
        let r = t.finalizar(&mut d).unwrap();
        assert!(r.x0 <= 4 && r.x1 >= 46);
        for x in 6..44 {
            assert_eq!(d.pixel(x, 10)[3], 255, "linha contínua em x={x}");
        }
        assert_eq!(d.pixel(25, 1)[3], 0);

        let mut b = Traco::novo(Retangulo::novo(0, 0, 50, 20), Modo::Apagar, OpcoesPincel { tamanho: 8.0, estabilizador: 0, ..Default::default() });
        b.ponto(25.0, 10.0, 1.0);
        b.finalizar(&mut d).unwrap();
        assert_eq!(d.pixel(25, 10)[3], 0);
        assert_eq!(d.pixel(40, 10)[3], 255);
    }

    #[test]
    fn opacidade_nao_acumula_no_mesmo_traco() {
        let mut d = Desenho::vazio(20, 20);
        let mut t = Traco::novo(Retangulo::novo(0, 0, 20, 20), Modo::Pintar, OpcoesPincel { tamanho: 6.0, opacidade: 0.5, estabilizador: 0, ..Default::default() });
        for _ in 0..10 {
            t.ponto(10.0, 10.0, 1.0);
            t.ponto(11.0, 10.0, 1.0);
        }
        t.finalizar(&mut d);
        let a = d.pixel(10, 10)[3];
        assert!((126..=129).contains(&a), "alfa {a}");
    }

    #[test]
    fn pontos_espacados_viram_curva() {
        // Movimento rápido: só 3 pontos formando um canto em L.
        let mut d = Desenho::vazio(100, 100);
        let mut t = Traco::novo(Retangulo::novo(0, 0, 100, 100), Modo::Pintar, OpcoesPincel { tamanho: 4.0, estabilizador: 0, ..Default::default() });
        t.ponto(10.0, 10.0, 1.0);
        t.ponto(90.0, 10.0, 1.0);
        t.ponto(90.0, 90.0, 1.0);
        t.finalizar(&mut d).unwrap();
        assert_eq!(d.pixel(80, 20)[3], 255, "a curva passa por dentro do canto");
        assert_eq!(d.pixel(89, 11)[3], 0, "sem bico no canto");
        assert_eq!(d.pixel(10, 10)[3], 255, "começa no primeiro ponto");
        assert_eq!(d.pixel(90, 89)[3], 255, "termina no último ponto");
    }

    #[test]
    fn borda_dura_so_tem_pixel_cheio_ou_vazio() {
        let mut d = Desenho::vazio(60, 30);
        let o = OpcoesPincel { tamanho: 9.0, estabilizador: 0, borda_dura: true, ..Default::default() };
        let mut t = Traco::novo(Retangulo::novo(0, 0, 60, 30), Modo::Pintar, o);
        t.ponto(5.3, 7.1, 1.0);
        t.ponto(40.7, 21.9, 1.0);
        t.ponto(55.2, 9.4, 1.0);
        t.finalizar(&mut d).unwrap();
        assert!(d.px().chunks_exact(4).all(|p| p[3] == 0 || p[3] == 255), "sem meio-tom");
        // pincel de 1 px desenha
        let mut t = Traco::novo(Retangulo::novo(0, 0, 60, 30), Modo::Pintar, OpcoesPincel { tamanho: 1.0, pressao_no_tamanho: false, ..o });
        let mut d = Desenho::vazio(60, 30);
        t.ponto(3.5, 3.5, 1.0);
        t.finalizar(&mut d).unwrap();
        assert_eq!(d.pixel(3, 3)[3], 255);
    }

    fn risco_dedo(passo: f32, quadros: usize, parado: usize) -> (Traco, f32) {
        let o = OpcoesPincel { tamanho: 12.0, pressao_dedo: true, ..Default::default() };
        let mut t = Traco::novo(Retangulo::novo(0, 0, 800, 60), Modo::Pintar, o).com_dedo(PressaoDedo::default(), 1.0);
        let mut h = 0.0;
        for k in 0..quadros + parado {
            let x = 20.0 + passo * k.min(quadros) as f32;
            h = k as f32 * 16.0;
            let meio = if k <= quadros { passo / 2.0 } else { 0.0 };
            t.quadro_dedo(&[(x - meio, 30.0), (x, 30.0)], h, false);
        }
        (t, h)
    }

    /// Espessura do traço na coluna `x`.
    fn espessura(d: &Desenho, x: i32) -> f32 {
        (0..d.altura as i32).map(|y| d.pixel(x, y)[3] as f32 / 255.0).sum()
    }

    #[test]
    fn dedo_rapido_afina_e_termina_em_ponta() {
        let (t, _) = risco_dedo(30.0, 24, 0);
        let mut d = Desenho::vazio(800, 60);
        t.finalizar(&mut d).unwrap();
        let (corpo, fim) = (espessura(&d, 400), espessura(&d, 700));
        assert!((corpo - 6.0).abs() < 1.0, "corpo rápido com metade da espessura: {corpo}");
        assert!(fim < corpo / 2.0, "ponta: {fim}");
        assert!((30..690).all(|x| d.pixel(x, 30)[3] > 200), "sem falhas no meio");
    }

    #[test]
    fn dedo_parado_termina_redondo_e_toque_faz_um_ponto() {
        let (t, _) = risco_dedo(30.0, 20, 30);
        assert!(!t.ponta_viva());
        let mut d = Desenho::vazio(800, 60);
        t.finalizar(&mut d).unwrap();
        assert!(espessura(&d, 615) > 4.0, "{}", espessura(&d, 615));
        let o = OpcoesPincel { tamanho: 12.0, ..Default::default() };
        let mut t = Traco::novo(Retangulo::novo(0, 0, 60, 60), Modo::Pintar, o).com_dedo(PressaoDedo::default(), 1.0);
        t.quadro_dedo(&[(30.0, 30.0)], 0.0, false);
        let mut d = Desenho::vazio(60, 60);
        t.finalizar(&mut d).unwrap();
        assert!((espessura(&d, 30) - 12.0).abs() < 1.5, "{}", espessura(&d, 30));
    }

    #[test]
    fn dedo_ao_soltar_fica_o_que_estava_na_tela() {
        let (mut t, h) = risco_dedo(30.0, 24, 0);
        let visto: Vec<u8> = (0..60).flat_map(|y| (0..800).map(move |x| (x, y))).map(|(x, y)| t.cobertura(x, y)).collect();
        t.quadro_dedo(&[], h + 90.0, true);
        let mut d = Desenho::vazio(800, 60);
        t.finalizar(&mut d).unwrap();
        let px = d.px();
        for (i, v) in visto.iter().enumerate() {
            assert!((px[i * 4 + 3] as i32 - *v as i32).abs() <= 1, "pixel {i}");
        }
    }
}
