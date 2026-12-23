//! A cena em lâminas, para o play: só é montado de novo o que mudou por dentro.
//!
//! Um symbol de uma camada Tweening vira uma imagem só, que anda, gira e muda de tamanho na hora
//! de pintar. O resto é montado em grupos, e cada grupo guarda a imagem até o desenho mudar.
//! Com a cena parada quem vale é a conta exata de [`crate::compor`].

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use clipbook_nucleo::{mascara_de, Distancia, Filtros, Instancia, ModoMistura, Pose, Retangulo};

use crate::simbolos::{chave, clipes, quadro, Folha};
use crate::{compor_reduzido, Cache, Cena};

/// Maior symbol, em pixels da cena, que anda sozinho quando a forma dele vai junto na imagem.
const MAIOR: f64 = 6_000_000.0;

/// Camadas seguidas montadas numa imagem só.
#[derive(Clone, Debug, PartialEq)]
pub struct Grupo {
    pub camadas: Vec<usize>,
    /// Com o papel embaixo: cobre tudo.
    pub fundo: bool,
    /// Todas a esta distância da câmera, e a imagem está nos pontos das camadas. `None` = há
    /// distâncias diferentes, e a imagem já está nos pontos da cena.
    pub distancia: Option<Distancia>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Lamina {
    Grupo(Grupo),
    /// Uma camada Tweening que anda sozinha.
    Solta(usize),
}

/// O symbol de uma camada solta, agora.
pub struct Solto {
    /// Como ele entra na imagem: sem o que a matriz faz.
    pub i: Instancia,
    pub quadro: u32,
    /// O que os Clipes de dentro mostram.
    pub clipes: u64,
    /// Da imagem para a camada.
    pub m: [f64; 6],
    pub opacidade: f32,
}

impl Solto {
    /// Muda quando a imagem dele muda.
    pub fn chave(&self, n: u8) -> u64 {
        let mut h = DefaultHasher::new();
        let cel = clipbook_nucleo::Celula { simbolos: vec![self.i.clone()], ..clipbook_nucleo::Celula::vazia(1) };
        // `chave` quer o projeto só para saber o frame de dentro, que já se sabe
        crate::simbolos::chave_da_imagem(&cel).hash(&mut h);
        (self.quadro, self.clipes, n).hash(&mut h);
        h.finish()
    }

    /// A imagem dele, reduzida `n` vezes à metade, com as cores multiplicadas pela transparência.
    pub fn folha(&self, c: &Cena, cache: &Cache, n: u8) -> Folha {
        const LONGE: i32 = 60_000;
        cache.folha(c.projeto, &self.i, self.quadro, 1.0 / (1u32 << n) as f64, [-LONGE, -LONGE, LONGE, LONGE])
    }
}

/// O symbol da camada, se ela puder andar sozinha (mesmo sem nada neste instante).
fn solta(c: &Cena, ci: usize) -> bool {
    let camada = &c.projeto.camadas[ci];
    camada.tweening() && camada.modo == ModoMistura::Normal && mascara_de(&c.projeto.camadas, ci).is_none_or(|m| !c.projeto.camadas[m].visivel) && {
        let viva = c.projeto.celula_viva_em(ci, c.instante_de(ci));
        viva.is_none_or(|(cel, _)| {
            let i = &cel.simbolos[0];
            (i.formato.is_none() && !i.filtros.algum()) || c.projeto.caixa_pintada(&cel).is_none_or(|b| (b[2] - b[0]) * (b[3] - b[1]) < MAIOR)
        })
    }
}

/// As lâminas, de baixo para cima. A primeira é sempre o grupo do papel.
pub fn laminas(c: &Cena) -> Vec<Lamina> {
    let camadas = &c.projeto.camadas;
    let com_camera = c.pose_das_distancias().is_some();
    let distancia = |ci: usize| if com_camera { camadas[ci].distancia } else { Distancia::Normal };
    // de quem o grupo depende para ficar num lugar só: a camada e a máscara dela
    let lugar = |ci: usize| {
        let d = distancia(ci);
        let m = mascara_de(camadas, ci).filter(|&m| camadas[m].visivel);
        m.is_none_or(|m| distancia(m) == d).then_some(d)
    };
    let pintadas: Vec<usize> = (0..camadas.len()).filter(|&i| camadas[i].visivel && camadas[i].mascara.is_none()).collect();
    // multiplicar, clarear… precisam do que está embaixo
    let base = pintadas.iter().rposition(|&i| camadas[i].modo != ModoMistura::Normal).map_or(0, |k| k + 1);
    let mut grupo = Grupo { camadas: pintadas[..base].to_vec(), fundo: true, distancia: Some(Distancia::Normal) };
    if pintadas[..base].iter().any(|&i| lugar(i) != Some(Distancia::Normal)) {
        grupo.distancia = None;
    }
    let mut v = Vec::new();
    let mut aberto = Some(grupo);
    for &ci in &pintadas[base..] {
        if solta(c, ci) {
            v.extend(aberto.take().map(Lamina::Grupo));
            v.push(Lamina::Solta(ci));
            continue;
        }
        let d = lugar(ci);
        match &mut aberto {
            Some(g) if g.distancia == d => g.camadas.push(ci),
            _ => {
                v.extend(aberto.take().map(Lamina::Grupo));
                aberto = Some(Grupo { camadas: vec![ci], fundo: false, distancia: d });
            }
        }
    }
    v.extend(aberto.map(Lamina::Grupo));
    v
}

/// O primeiro frame de dentro que mostra o mesmo que `q`, para não guardar a mesma imagem duas vezes.
fn primeiro_igual(c: &Cena, simbolo: u64, q: u32) -> u32 {
    let Some(s) = c.projeto.simbolo(simbolo) else { return q };
    let mut de = 0;
    for camada in s.camadas.iter().filter(|c| c.visivel) {
        if camada.tweening() {
            return q;
        }
        let Some(k) = camada.celula_no_frame(q) else {
            de = de.max(camada.inicio_da_celula(camada.celulas.len()));
            continue;
        };
        if !camada.celulas[k].simbolos.is_empty() {
            return q;
        }
        de = de.max(camada.inicio_da_celula(k));
    }
    de.min(q)
}

/// O symbol da camada solta neste instante.
pub fn solto(c: &Cena, ci: usize) -> Option<Solto> {
    let p = c.projeto;
    let (cel, andou) = p.celula_viva_em(ci, c.instante_de(ci))?;
    let i = cel.simbolos.first()?;
    let opacidade = (i.opacidade as f32 * p.camadas[ci].opacidade).clamp(0.0, 1.0);
    let q = primeiro_igual(c, i.simbolo, quadro(p, i, andou));
    let clipes = clipes(p, i, q);
    let reto = Instancia { p: [0.0; 2], c: [0.0; 2], rot: 0.0, sx: 1.0, sy: 1.0, inc: 0.0, opacidade: 1.0, ..i.clone() };
    if i.formato.is_none() && !i.filtros.algum() {
        return Some(Solto { i: Instancia { filtros: Filtros::default(), ..reto }, quadro: q, clipes, m: i.matriz(), opacidade });
    }
    // sombra e formato não giram com a matriz: só o lugar fica de fora
    Some(Solto { i: Instancia { p: [0.0; 2], opacidade: 1.0, ..i.clone() }, quadro: q, clipes, m: [1.0, 0.0, 0.0, 1.0, i.p[0], i.p[1]], opacidade })
}

impl Grupo {
    /// As camadas e as máscaras que as recortam.
    fn todas(&self, c: &Cena) -> Vec<usize> {
        let mut v = self.camadas.clone();
        for &ci in &self.camadas {
            if let Some(m) = mascara_de(&c.projeto.camadas, ci).filter(|m| c.projeto.camadas[*m].visivel && !v.contains(m)) {
                v.push(m);
            }
        }
        v
    }

    /// Muda quando muda o que o grupo mostra.
    pub fn chave(&self, c: &Cena) -> u64 {
        let p = c.projeto;
        let mut h = DefaultHasher::new();
        (self.fundo, &self.camadas).hash(&mut h);
        if self.fundo {
            (p.fundo_em(c.frame), crate::fundo_repete(p)).hash(&mut h);
        }
        for ci in self.todas(c) {
            let k = &p.camadas[ci];
            (k.opacidade.to_bits(), format!("{:?}", k.modo), k.mascara.as_ref().map(|m| m.fora)).hash(&mut h);
            if let Some((cel, andou)) = p.celula_viva_em(ci, c.instante_de(ci)) {
                (ci, cel.imagem(), chave(p, &cel, andou)).hash(&mut h);
            }
        }
        if let (None, Some(k)) = (self.distancia, c.pose_das_distancias()) {
            [k.c[0], k.c[1], k.z, k.r].map(f64::to_bits).hash(&mut h);
        }
        if self.fundo && c.imagem_de_fundo.is_some() {
            c.frame.hash(&mut h);
        }
        h.finish()
    }

    /// Onde o grupo pinta alguma coisa, nos pontos dele (`None` = pode ser em qualquer lugar).
    pub fn alcance(&self, c: &Cena) -> Option<Retangulo> {
        if self.fundo || self.distancia.is_none() {
            return None;
        }
        Some(self.camadas.iter().fold(Retangulo::default(), |r, &ci| {
            let caixa = c.projeto.celula_viva_em(ci, c.instante_de(ci)).and_then(|(cel, _)| c.projeto.caixa_pintada(&cel));
            caixa.map_or(r, |b| r.uniao(&Retangulo::novo(b[0].floor() as i32 - 1, b[1].floor() as i32 - 1, b[2].ceil() as i32 + 1, b[3].ceil() as i32 + 1)))
        }))
    }

    /// RGBA do grupo em `r`, com a cena reduzida `n` vezes à metade.
    pub fn compor(&self, c: &Cena, r: &Retangulo, n: u8) -> Vec<u8> {
        let p = c.projeto;
        // com a câmera parada no canvas, cada camada fica nos pontos dela
        let camera = if self.distancia.is_some() { Some(Pose::do_canvas(p.largura, p.altura)) } else { c.camera };
        let fundo = self.fundo;
        compor_reduzido(&Cena { so: Some(&self.camadas), camera, fundo, imagem_de_fundo: c.imagem_de_fundo.filter(|_| fundo), onion: None, fantasma: None, previa: None, levadas: None, ..*c }, r, n)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::simbolos::{multiplicar, por, varrer, Ret};
    use crate::compor;
    use clipbook_nucleo::{Celula, Cor, Fundo, Projeto, Sombra, Tween};
    use std::rc::Rc;

    /// Uma cabeça com cantos, um papel e `n` camadas Tweening girando, com uma comum no meio.
    fn cena(w: u32, h: u32, n: usize) -> Projeto {
        let mut p = Projeto::novo("t", w, h, 12);
        p.fundo_antigo = Some(Fundo::Cor { rgba: [250, 240, 230, 255] });
        let (w, h) = (w as i32, h as i32);
        let quadrado = |p: &mut Projeto, r: Retangulo, cor: [u8; 4]| {
            let mut d = p.desenho_vazio();
            d.editar(&r, |_, _, px| px.chunks_exact_mut(4).for_each(|q| q.copy_from_slice(&cor)));
            p.adicionar_desenho(d)
        };
        let a = quadrado(&mut p, Retangulo::novo(0, 0, w, h / 3), [90, 160, 220, 255]);
        let b = quadrado(&mut p, Retangulo::novo(w / 4, h / 4, w / 2, h * 3 / 4), [230, 90, 40, 255]);
        let c = quadrado(&mut p, Retangulo::novo(w / 3, 0, w / 3 + w / 12, h), [40, 120, 60, 180]);
        p.camadas[0].celulas = vec![Celula::com(a, 6)];
        let mut dentro = p.camadas[0].clone();
        dentro.celulas = vec![Celula::com(b, 6)];
        let s = p.adicionar_simbolo("x", vec![dentro]);
        let centro = p.centro_do_simbolo(s);
        for k in 0..n {
            if k == n / 2 {
                let m = p.nova_camada();
                p.camadas[m].celulas = vec![Celula::com(c, 6)];
                p.camadas[m].opacidade = 0.7;
            }
            let de = [w as f64 * (k as f64 + 1.0) / (n as f64 + 1.0), h as f64 * 0.4];
            let i = Instancia { p: de, opacidade: if k % 2 == 0 { 1.0 } else { 0.6 }, ..Instancia::nova(s, centro) };
            let topo = p.camadas.len() - 1;
            let t = p.nova_tweening(topo, i.clone(), 0.0);
            p.por_no_tween(t, 5.0, &Instancia { p: [de[0] + 9.0, de[1] + h as f64 * 0.2], rot: 80.0, sx: 0.8, sy: 1.3, ..i });
            p.camadas[t].tween.as_mut().unwrap().chaves[0].tween = Some(Tween::default());
        }
        p
    }

    /// Pinta as lâminas como a tela faz.
    fn montar(c: &Cena, cache: &Cache) -> Vec<u8> {
        let p = c.projeto;
        let tudo = p.canvas();
        let r: Ret = [0, 0, p.largura as i32, p.altura as i32];
        let mut out = vec![0u8; tudo.pixels() * 4];
        for l in laminas(c) {
            match l {
                Lamina::Grupo(g) => {
                    let mut px = g.compor(c, &tudo, 0);
                    multiplicar(&mut px);
                    if g.fundo {
                        out = px;
                    } else {
                        por(&mut out, &r, &Folha { x: 0, y: 0, w: r[2], h: r[3], px: Rc::new(px) }, 1.0, None, ModoMistura::Normal);
                    }
                }
                Lamina::Solta(ci) => {
                    let Some(s) = solto(c, ci) else { continue };
                    let f = s.folha(c, cache, 0);
                    let i = clipbook_nucleo::inv(&s.m).unwrap();
                    let m = [i[0], i[2], i[4] - f.x as f64 - 0.5, i[1], i[3], i[5] - f.y as f64 - 0.5, 0.0, 0.0, 1.0];
                    let mut px = vec![0u8; out.len()];
                    varrer(&f, &m, &mut px, &r);
                    por(&mut out, &r, &Folha { x: 0, y: 0, w: r[2], h: r[3], px: Rc::new(px) }, s.opacidade, None, ModoMistura::Normal);
                }
            }
        }
        out
    }

    fn diferenca(c: &Cena) -> f64 {
        let cache = Cache::default();
        let (a, b) = (compor(c), montar(c, &cache));
        a.iter().zip(&b).map(|(a, b)| a.abs_diff(*b) as f64).sum::<f64>() / a.len() as f64
    }

    #[test]
    fn as_laminas_dao_a_mesma_imagem() {
        let mut p = cena(160, 120, 4);
        let em = |p: &Projeto, t: f64| diferenca(&Cena { instante: t, exato: true, ..Cena::simples(p, t as u32) });
        for t in [0.0, 1.3, 3.5, 5.0] {
            assert!(em(&p, t) < 0.6, "{t}: {}", em(&p, t));
        }
        let quantas = |p: &Projeto| laminas(&Cena::simples(p, 0)).len();
        // papel, 2 symbols, a camada do meio e mais 2 symbols
        assert_eq!(quantas(&p), 6);
        // cor e sombra
        let chaves = &mut p.camadas.iter_mut().rfind(|c| c.tweening()).unwrap().tween.as_mut().unwrap().chaves;
        for k in chaves.iter_mut() {
            k.i.filtros.sombra = Sombra { ligada: true, ..Default::default() };
            k.i.cor = Cor { brilho: 0.3, ..Default::default() };
        }
        assert!(em(&p, 2.4) < 1.0, "{}", em(&p, 2.4));
        assert_eq!(quantas(&p), 6);
        // uma máscara em volta de um dos symbols: ele entra no grupo
        let t = p.camadas.iter().position(|c| c.tweening()).unwrap();
        p.usar_como_mascara(t + 1, true);
        assert!(mascara_de(&p.camadas, t).is_some());
        assert!(em(&p, 2.4) < 1.0, "{}", em(&p, 2.4));
        // multiplicar precisa do que está embaixo: tudo até ali fica no papel
        p.camadas.last_mut().unwrap().modo = ModoMistura::Multiplicar;
        assert_eq!(quantas(&p), 1);
        assert!(em(&p, 2.4) < 0.01);
    }

    #[test]
    fn a_chave_so_muda_com_o_desenho() {
        let p = cena(160, 120, 4);
        let c = |t: f64| Cena { instante: t, exato: true, ..Cena::simples(&p, t as u32) };
        let chaves = |t: f64| -> Vec<u64> {
            laminas(&c(t)).iter().map(|l| match l { Lamina::Grupo(g) => g.chave(&c(t)), Lamina::Solta(i) => solto(&c(t), *i).unwrap().chave(0) }).collect()
        };
        assert_eq!(chaves(0.0), chaves(3.7));
    }

    /// cargo test --release -p clipbook_render tempo_do_play -- --ignored --nocapture
    #[test]
    #[ignore]
    fn tempo_do_play() {
        for n in [1, 4, 8, 16] {
            let p = cena(1920, 1080, n);
            let cache = Cache::default();
            let c = |k: i32| Cena { instante: k as f64 / 12.0, exato: true, cache: Some(&cache), ..Cena::simples(&p, (k / 12) as u32) };
            let medir = |f: &mut dyn FnMut(&Cena)| {
                f(&c(0));
                let t = std::time::Instant::now();
                (1..31).for_each(|k| f(&c(k)));
                t.elapsed().as_secs_f64() / 30.0 * 1000.0
            };
            let antes = medir(&mut |c| drop(compor(c)));
            let depois = medir(&mut |c| {
                for l in laminas(c) {
                    match l {
                        Lamina::Grupo(g) => drop((g.chave(c), g.alcance(c))),
                        Lamina::Solta(i) => drop(solto(c, i).map(|s| (s.chave(0), s.folha(c, &cache, 0)))),
                    }
                }
            });
            eprintln!("{n} symbols: {antes:.1} ms por quadro antes, {depois:.3} ms agora");
        }
    }
}
