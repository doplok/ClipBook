//! As camadas umas sobre as outras, com as máscaras, e cada uma vista da distância dela.

use std::collections::HashMap;
use std::rc::Rc;

use clipbook_nucleo::{degrau, mascara_de, Camada, Celula, Distancia, ModoMistura, Pose, Retangulo, MAX_REDUCAO};

use crate::mundo::{reducao, regiao, Mundo};
use crate::simbolos::{em_faixas, multiplicar, por, varrer, Ctx, Folha, Ret};
use crate::{Cena, Previa};

/// Quanto aparece, na camada recortada em que se está, do que ficou fora da máscara.
const FANTASMA: f32 = 0.16;
/// Maior camada montada de uma vez, em pixels.
const LIMITE: usize = 24_000_000;

/// Percorre as camadas de baixo para cima. `pintar(out, quais)` põe por cima de `out` um grupo de
/// camadas seguidas; `forma(m)` diz quanto a máscara `m` cobre de cada pixel.
pub(crate) fn empilhar(camadas: &[Camada], out: &mut [u8], r: &Ret, vale: &dyn Fn(usize) -> bool, fantasma: Option<usize>, pintar: &mut dyn FnMut(&mut [u8], &[usize]), forma: &mut dyn FnMut(usize) -> Vec<u8>) {
    let pintadas: Vec<usize> = (0..camadas.len()).filter(|&c| camadas[c].visivel && camadas[c].mascara.is_none() && vale(c)).collect();
    let mascara = |c: usize| mascara_de(camadas, c).filter(|&m| camadas[m].visivel);
    let mut formas: HashMap<usize, Rc<Vec<u8>>> = HashMap::new();
    let mut k = 0;
    while k < pintadas.len() {
        let m = mascara(pintadas[k]);
        // as recortadas pela mesma máscara entram juntas: uma não aparece pela borda macia da outra
        let so = |c: usize| m.is_some() && fantasma == Some(c);
        let mut n = 1;
        while k + n < pintadas.len() && mascara(pintadas[k + n]) == m && !so(pintadas[k + n]) && !so(pintadas[k]) {
            n += 1;
        }
        let grupo = &pintadas[k..k + n];
        k += n;
        let Some(m) = m else {
            pintar(out, grupo);
            continue;
        };
        let antes = out.to_vec();
        pintar(out, grupo);
        let cobre = formas.entry(m).or_insert_with(|| Rc::new(forma(m))).clone();
        let fora = camadas[m].mascara.as_ref().is_some_and(|x| x.fora);
        let resto = if grupo == [fantasma.unwrap_or(usize::MAX)] { FANTASMA } else { 0.0 };
        // quanto do grupo aparece, para cada valor da máscara
        let tabela: [u32; 256] = std::array::from_fn(|a| {
            let v = if fora { 255 - a } else { a } as f32 / 255.0;
            ((v + (1.0 - v) * resto) * 256.0).round() as u32
        });
        juntar(out, &antes, &cobre, &tabela, r);
    }
}

/// `out` = antes·(1−m) + out·m. Nenhum dos dois tem as cores multiplicadas pela transparência.
fn juntar(out: &mut [u8], antes: &[u8], cobre: &[u8], tabela: &[u32; 256], r: &Ret) {
    let w = (r[2] - r[0]) as usize;
    em_faixas(out, r, |out, f| {
        let i = (f[1] - r[1]) as usize * w;
        for ((q, b), m) in out.chunks_exact_mut(4).zip(antes[i * 4..].chunks_exact(4)).zip(&cobre[i..]) {
            let m = tabela[*m as usize];
            if m == 256 || q == b {
                continue;
            }
            if m == 0 {
                q.copy_from_slice(b);
                continue;
            }
            let n = 256 - m;
            if q[3] == 255 && b[3] == 255 {
                (0..3).for_each(|c| q[c] = ((q[c] as u32 * m + b[c] as u32 * n + 128) >> 8) as u8);
                continue;
            }
            let (x, y) = (q[3] as u32 * m, b[3] as u32 * n);
            let a = x + y;
            if a > 0 {
                (0..3).for_each(|c| q[c] = ((q[c] as u32 * x + b[c] as u32 * y + a / 2) / a) as u8);
            }
            q[3] = ((a + 128) >> 8) as u8;
        }
    });
}

/// Uma camada num instante, pronta para pintar.
pub(crate) struct Viva<'a> {
    pub cel: &'a Celula,
    pub andou: u32,
    pub opacidade: f32,
    pub tinta: Option<[u8; 3]>,
    pub modo: ModoMistura,
    pub previa: Option<(Previa<'a>, Option<Retangulo>)>,
}

type M = [f64; 6];

fn escala(m: &M) -> f64 {
    (m[0] * m[3] - m[1] * m[2]).abs().sqrt()
}

impl Ctx<'_> {
    /// Só a camada, transparente, numa folha que cobre `r` (nos pixels reduzidos desta conta).
    fn folha_da_camada(&self, v: &Viva, r: Retangulo) -> Folha {
        let q: Ret = [r.x0, r.y0, r.x1, r.y1];
        let mut px = vec![0u8; r.pixels() * 4];
        self.celula(&mut px, &q, v.cel, v.andou, 1.0, None, ModoMistura::Normal, v.previa);
        multiplicar(&mut px);
        Folha { x: r.x0, y: r.y0, w: r.largura() as i32, h: r.altura() as i32, px: Rc::new(px) }
    }

    /// Tudo onde a camada pode pintar, nos pixels dela.
    fn alcance(&self, v: &Viva) -> Option<Retangulo> {
        let c = self.p.caixa_pintada(v.cel).map(|c| Retangulo::novo(c[0].floor() as i32 - 1, c[1].floor() as i32 - 1, c[2].ceil() as i32 + 1, c[3].ceil() as i32 + 1));
        match v.previa {
            Some((_, None)) => None,
            Some((_, Some(p))) => Some(c.unwrap_or_default().uniao(&p)),
            None => Some(c.unwrap_or_default()),
        }
    }

    /// Como [`Ctx::celula`], com a camada levada por `t` até a cena.
    pub fn celula_levada(&self, out: &mut [u8], r: &Ret, v: &Viva, t: Option<M>) {
        let Some(t) = t else { return self.celula(out, r, v.cel, v.andou, v.opacidade, v.tinta, v.modo, v.previa) };
        let k = escala(&t).max(1e-6);
        let lado = (1u32 << self.red) as f64;
        // da cena para a camada, em pixels inteiros dos dois lados
        let d = t[0] * t[3] - t[1] * t[2];
        let i = [t[3] / d, -t[1] / d, -t[2] / d, t[0] / d, (t[2] * t[5] - t[3] * t[4]) / d, (t[1] * t[4] - t[0] * t[5]) / d];
        let em = |x: i32, y: i32| {
            let (x, y) = (x as f64 * lado, y as f64 * lado);
            [i[0] * x + i[2] * y + i[4], i[1] * x + i[3] * y + i[5]]
        };
        let q = [em(r[0], r[1]), em(r[2], r[1]), em(r[2], r[3]), em(r[0], r[3])];
        let l = |c: usize, f: fn(f64, f64) -> f64| q.iter().map(|p| p[c]).reduce(f).unwrap().clamp(-1e8, 1e8);
        let mut alvo = Retangulo::novo(l(0, f64::min).floor() as i32, l(1, f64::min).floor() as i32, l(0, f64::max).ceil() as i32, l(1, f64::max).ceil() as i32);
        if let Some(a) = self.alcance(v) {
            alvo = alvo.cortar(&a);
        }
        if alvo.vazio() {
            return;
        }
        let mut n = reducao(lado / k);
        while alvo.reduzido(n).pixels() > LIMITE && n < MAX_REDUCAO {
            n += 1;
        }
        let f = Ctx { red: n, ..*self }.folha_da_camada(v, alvo.reduzido(n).folga(1));
        let z = 1.0 / (1u32 << n) as f64;
        let m = [i[0] * lado * z, i[2] * lado * z, i[4] * z - f.x as f64 - 0.5, i[1] * lado * z, i[3] * lado * z, i[5] * z - f.y as f64 - 0.5, 0.0, 0.0, 1.0];
        let mut px = vec![0u8; out.len()];
        varrer(&f, &m, &mut px, r);
        por(out, r, &Folha { x: r[0], y: r[1], w: r[2] - r[0], h: r[3] - r[1], px: Rc::new(px) }, v.opacidade, v.tinta, v.modo);
    }
}

impl Cena<'_> {
    /// O instante que a camada mostra: as Tweening andam no ritmo delas.
    pub(crate) fn instante_de(&self, ci: usize) -> f64 {
        match &self.projeto.camadas[ci].tween {
            Some(_) if self.exato => self.instante,
            Some(t) => degrau(self.instante, self.projeto.fps, t.suavidade),
            None => self.frame as f64,
        }
    }

    /// A câmera que as camadas Longe e Presas na tela acompanham.
    pub(crate) fn pose_das_distancias(&self) -> Option<Pose> {
        let k = self.projeto.camera_das_distancias()?;
        Some(self.camera.unwrap_or_else(|| if self.exato { k.em(self.instante) } else { k.no_ritmo(self.instante, self.projeto.fps) }))
    }

    /// Como a camada chega à cena: a mexida de agora, e a distância dela da câmera.
    fn onde(&self, ci: usize, pose: &Option<Pose>) -> Option<M> {
        let p = self.projeto;
        let d = pose.and_then(|k| p.camadas[ci].distancia.na_cena(&k, p.tamanho()));
        match (d, self.levadas.filter(|(v, _)| v.contains(&ci)).map(|(_, m)| m)) {
            (Some(d), Some(m)) => Some(clipbook_nucleo::mul(&d, &m)),
            (d, m) => d.or(m),
        }
    }

    fn vale(&self, ci: usize) -> bool {
        let p = self.projeto;
        if p.camadas[ci].background {
            // o desenho do fundo: só com o fundo ligado, e quando a câmera não o repete em volta
            let (cor, desenho) = p.fundo_em(self.frame);
            return self.fundo && self.imagem_de_fundo.is_none() && cor.is_some() && (desenho.is_some() || self.previa.as_ref().is_some_and(|v| v.0 == ci)) && !crate::fundo_repete(p) && self.so.is_none_or(|s| s.contains(&ci));
        }
        self.so.is_none_or(|s| s.contains(&ci))
    }

    /// Chama `f` com tudo o que a camada pinta, na ordem: o onion dela e ela.
    fn cada_parte(&self, ci: usize, f: &mut dyn FnMut(&Viva)) {
        self.onion_dela(ci, f);
        let camada = &self.projeto.camadas[ci];
        self.parte_dela(ci, camada.opacidade, camada.modo, f);
    }

    /// Só os vizinhos da camada, tingidos, o mais longe primeiro.
    fn onion_dela(&self, ci: usize, f: &mut dyn FnMut(&Viva)) {
        let p = self.projeto;
        let camada = &p.camadas[ci];
        if let Some(o) = self.onion.filter(|o| o.ativo && (!o.so_ativa || ci == self.camada_ativa) && camada.mascara.is_none() && !camada.background) {
            // (instante, passo, depois?) de cada vizinho, o mais longe primeiro
            let mut vizinhos: Vec<(f64, usize, bool)> = Vec::new();
            if camada.tweening() {
                let onde = |t: f64| p.celula_viva_em(ci, t).map(|(c, _)| c.into_owned());
                let aqui = onde(self.frame as f64);
                for (n, sinal, depois) in [(o.antes, -1.0, false), (o.depois, 1.0, true)] {
                    for k in (1..=n as usize).rev() {
                        let t = self.frame as f64 + sinal * k as f64;
                        if t >= 0.0 && t < p.duracao() as f64 && onde(t) != aqui {
                            vizinhos.push((t, k - 1, depois));
                        }
                    }
                }
            } else if let Some(atual) = camada.celula_no_frame(self.frame) {
                let (mut antes, mut depois) = camada.vizinhos_com_desenho(atual, o.antes as usize, o.depois as usize);
                // emendar: o que falta antes vem do fim da animação, e o que falta depois, do começo
                let (mut vem_do_fim, mut vem_do_comeco) = (Vec::new(), Vec::new());
                if o.emendar && (antes.len() < o.antes as usize || depois.len() < o.depois as usize) {
                    let dur = p.duracao();
                    let com: Vec<usize> = (0..camada.celulas.len()).filter(|&i| camada.inicio_da_celula(i) < dur && camada.celulas[i].tem_conteudo()).collect();
                    let livre = |i: &usize, a: &[usize], b: &[usize]| *i != atual && !a.contains(i) && !b.contains(i);
                    for &i in com.iter().rev() {
                        if antes.len() + vem_do_fim.len() >= o.antes as usize {
                            break;
                        }
                        if livre(&i, &antes, &depois) && !vem_do_fim.contains(&i) {
                            vem_do_fim.push(i);
                        }
                    }
                    for &i in &com {
                        if depois.len() + vem_do_comeco.len() >= o.depois as usize {
                            break;
                        }
                        if livre(&i, &antes, &depois) && !vem_do_fim.contains(&i) && !vem_do_comeco.contains(&i) {
                            vem_do_comeco.push(i);
                        }
                    }
                }
                let n_antes = antes.len();
                let n_depois = depois.len();
                antes.extend(&vem_do_fim);
                depois.extend(&vem_do_comeco);
                for (lista, dep, n) in [(&antes, false, n_antes), (&depois, true, n_depois)] {
                    for (passo, &i) in lista.iter().enumerate().rev() {
                        // do symbol aparece o frame de dentro mais perto do atual (o que veio da
                        // outra ponta fica do lado de lá)
                        let lado_de_tras = if passo < n { i < atual } else { !dep };
                        let dur = p.duracao();
                        let fim = if lado_de_tras { (camada.celulas[i].exposicao as u32 - 1).min(dur.saturating_sub(1 + camada.inicio_da_celula(i))) } else { 0 };
                        vizinhos.push(((camada.inicio_da_celula(i) + fim) as f64, passo, dep));
                    }
                }
            }
            for (t, passo, depois) in vizinhos {
                let Some((cel, andou)) = p.celula_viva_em(ci, t) else { continue };
                f(&Viva { cel: &cel, andou, opacidade: o.opacidade * 0.5f32.powi(passo as i32), tinta: if depois { o.cor_depois } else { o.cor_antes }, modo: ModoMistura::Normal, previa: None });
            }
        }
    }

    fn parte_dela(&self, ci: usize, opacidade: f32, modo: ModoMistura, f: &mut dyn FnMut(&Viva)) {
        let vazia = Celula::vazia(1);
        let viva = self.projeto.celula_viva_em(ci, self.instante_de(ci));
        let (cel, andou) = viva.as_ref().map_or((&vazia, 0), |(cel, t)| (&**cel, *t));
        let previa = self.previa.as_ref().filter(|(pc, _)| *pc == ci).map(|(_, f)| (*f, self.previa_em));
        let cel = if previa.is_some() && self.so_previa { &vazia } else { cel };
        f(&Viva { cel, andou, opacidade, tinta: None, modo, previa });
    }

    /// Todas as camadas sobre `out`, que cobre `r` da cena.
    pub(crate) fn camadas_na_cena(&self, ctx: &Ctx, out: &mut [u8], r: &Ret) {
        let p = self.projeto;
        let pose = self.pose_das_distancias();
        let onde = |ci: usize| self.onde(ci, &pose);
        let mut pintar = |out: &mut [u8], quais: &[usize]| quais.iter().for_each(|&ci| self.cada_parte(ci, &mut |v| ctx.celula_levada(out, r, v, onde(ci))));
        let mut forma = |m: usize| {
            let mut px = vec![0u8; out_len(r)];
            self.parte_dela(m, 1.0, ModoMistura::Normal, &mut |v| ctx.celula_levada(&mut px, r, v, onde(m)));
            px.chunks_exact(4).map(|q| q[3]).collect()
        };
        empilhar(&p.camadas, out, r, &|c| self.vale(c), self.fantasma, &mut pintar, &mut forma);
    }

    /// O que a câmera vê em `pose`, com cada camada filmada da distância dela: nenhuma passa por
    /// duas reduções, então o que está preso na tela sai nítido.
    pub(crate) fn filmar_por_camadas(&self, ctx: &Ctx, pose: &Pose, w: u32, h: u32) -> Vec<u8> {
        let p = self.projeto;
        let tam = p.tamanho();
        let r: Ret = [0, 0, w as i32, h as i32];
        let fundo = Cena { so: Some(&[]), ..*self };
        let n = reducao(crate::passo(p, pose, w as f64));
        let mut out = Mundo::montar(&fundo, regiao(p, &[*pose], n), n).filmar(pose, tam, w, h);
        let filmar = |v: &[Viva], d: &Distancia| -> Folha {
            let k = d.camera(pose, tam);
            let mut n = reducao(crate::passo(p, &k, w as f64));
            let alcance = v.iter().fold(Some(Retangulo::default()), |r, v| Some(r?.uniao(&ctx.alcance(v)?)));
            let mut onde = regiao(p, &[k], 0);
            if let Some(a) = alcance {
                onde = onde.cortar(&a);
            }
            while onde.reduzido(n).pixels() > LIMITE && n < MAX_REDUCAO {
                n += 1;
            }
            let ret = onde.reduzido(n).folga(2);
            let vazio = Folha { x: 0, y: 0, w: 0, h: 0, px: Rc::new(Vec::new()) };
            if onde.vazio() {
                return vazio;
            }
            let ctx = Ctx { red: n, ..*ctx };
            let mut px = vec![0u8; ret.pixels() * 4];
            for v in v {
                ctx.celula(&mut px, &[ret.x0, ret.y0, ret.x1, ret.y1], v.cel, v.andou, if v.modo == ModoMistura::Normal { v.opacidade } else { 1.0 }, v.tinta, ModoMistura::Normal, v.previa);
            }
            multiplicar(&mut px);
            Folha { w: w as i32, h: h as i32, px: Rc::new(Mundo { n, ret, px }.filmar(&k, tam, w, h)), ..vazio }
        };
        let simples = |ci: usize| p.camadas[ci].modo == ModoMistura::Normal;
        let mut pintar = |out: &mut [u8], quais: &[usize]| {
            let mut i = 0;
            while i < quais.len() {
                // seguidas, à mesma distância e sem mistura especial: filmadas juntas
                let d = p.camadas[quais[i]].distancia;
                let n = if simples(quais[i]) { quais[i..].iter().take_while(|&&c| simples(c) && p.camadas[c].distancia == d).count() } else { 1 };
                let mut celulas: Vec<(Celula, u32, f32, ModoMistura)> = Vec::new();
                for &ci in &quais[i..i + n] {
                    self.parte_dela(ci, p.camadas[ci].opacidade, p.camadas[ci].modo, &mut |v| celulas.push((v.cel.clone(), v.andou, v.opacidade, v.modo)));
                }
                let vivas: Vec<Viva> = celulas.iter().map(|(cel, andou, opacidade, modo)| Viva { cel, andou: *andou, opacidade: *opacidade, tinta: None, modo: *modo, previa: None }).collect();
                let (o, modo) = if n == 1 && !simples(quais[i]) { (vivas[0].opacidade, vivas[0].modo) } else { (1.0, ModoMistura::Normal) };
                por(out, &r, &filmar(&vivas, &d), o, None, modo);
                i += n;
            }
        };
        let mut forma = |m: usize| {
            let mut a = Vec::new();
            self.parte_dela(m, 1.0, ModoMistura::Normal, &mut |v| {
                let f = filmar(&[Viva { cel: v.cel, andou: v.andou, opacidade: 1.0, tinta: None, modo: ModoMistura::Normal, previa: None }], &p.camadas[m].distancia);
                a = if f.px.is_empty() { vec![0; (w * h) as usize] } else { f.px.chunks_exact(4).map(|q| q[3]).collect() };
            });
            a
        };
        empilhar(&p.camadas, &mut out, &r, &|c| self.vale(c), None, &mut pintar, &mut forma);
        out
    }
}

fn out_len(r: &Ret) -> usize {
    (r[2] - r[0]).max(0) as usize * (r[3] - r[1]).max(0) as usize * 4
}

/// Só o onion da cena, sobre transparente: os vizinhos de cada camada visível.
pub fn onion_da_cena(c: &Cena, r: &Retangulo) -> Vec<u8> {
    let q: Ret = [r.x0, r.y0, r.x1, r.y1];
    let mut px = vec![0u8; r.pixels() * 4];
    let proprio = crate::Cache::default();
    let ctx = Ctx { p: c.projeto, cache: c.cache.unwrap_or(&proprio), nivel: 0, red: 0 };
    let pose = c.pose_das_distancias();
    for ci in (0..c.projeto.camadas.len()).filter(|&ci| c.projeto.camadas[ci].visivel && c.vale(ci)) {
        let t = c.onde(ci, &pose);
        c.onion_dela(ci, &mut |v| ctx.celula_levada(&mut px, &q, v, t));
    }
    px
}

/// A forma de uma camada (quanto ela cobre cada pixel) numa região da cena reduzida `n` vezes.
pub fn forma_da_camada(c: &Cena, ci: usize, r: &Retangulo, n: u8) -> Vec<u8> {
    let q: Ret = [r.x0, r.y0, r.x1, r.y1];
    let mut px = vec![0u8; r.pixels() * 4];
    let proprio = crate::Cache::default();
    let ctx = Ctx { p: c.projeto, cache: c.cache.unwrap_or(&proprio), nivel: 0, red: n };
    let t = c.onde(ci, &c.pose_das_distancias());
    c.parte_dela(ci, 1.0, ModoMistura::Normal, &mut |v| ctx.celula_levada(&mut px, &q, v, t));
    px.chunks_exact(4).map(|q| q[3]).collect()
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::{compor, compor_regiao, quadro_final, Cache, OpcoesOnion};
    use clipbook_nucleo::{Camera, Desenho, Fundo, Instancia, Projeto, Tween};

    fn quadro(p: &mut Projeto, r: Retangulo, cor: [u8; 4]) -> u64 {
        let mut d = p.desenho_vazio();
        d.editar(&r, |_, _, px| px.chunks_exact_mut(4).for_each(|q| q.copy_from_slice(&cor)));
        p.adicionar_desenho(d)
    }

    /// Papel branco, uma camada vermelha, uma azul e uma forma por cima, com a borda meio transparente.
    fn com_mascara() -> Projeto {
        let mut p = Projeto::novo("t", 60, 40, 12);
        p.fundo_antigo = Some(Fundo::Cor { rgba: [255, 255, 255, 255] });
        let a = quadro(&mut p, Retangulo::novo(0, 0, 60, 40), [255, 0, 0, 255]);
        let b = quadro(&mut p, Retangulo::novo(10, 10, 50, 30), [0, 0, 255, 255]);
        let m = quadro(&mut p, Retangulo::novo(20, 5, 40, 35), [9, 200, 9, 255]);
        p.desenhos.get_mut(&m).unwrap().editar(&Retangulo::novo(20, 5, 24, 35), |_, _, px| px.chunks_exact_mut(4).for_each(|q| q[3] = 128));
        p.camadas[0].celulas = vec![Celula::com(a, 3)];
        for d in [b, m] {
            let c = p.nova_camada();
            p.camadas[c].celulas = vec![Celula::com(d, 3)];
        }
        p
    }
    fn em(px: &[u8], x: usize, y: usize) -> [u8; 4] {
        let i = (y * 60 + x) * 4;
        px[i..i + 4].try_into().unwrap()
    }

    #[test]
    fn mascara_recorta_dentro_e_fora() {
        let mut p = com_mascara();
        p.usar_como_mascara(2, true);
        let ver = |p: &Projeto| compor(&Cena::simples(p, 0));
        let d = ver(&p);
        assert_eq!((em(&d, 15, 20), em(&d, 30, 20), em(&d, 30, 7)), ([255, 0, 0, 255], [0, 0, 255, 255], [255, 0, 0, 255]));
        // a borda macia deixa passar metade
        let m = em(&d, 22, 20);
        assert!(m[0].abs_diff(127) < 3 && m[2].abs_diff(128) < 3 && m[1] == 0);
        // com as duas recortadas, a de baixo não vaza na borda: só azul e papel
        p.recortar(2, 0, true);
        let d = ver(&p);
        assert_eq!((em(&d, 5, 5), em(&d, 30, 7)), ([255, 255, 255, 255], [255, 0, 0, 255]));
        let m = em(&d, 22, 20);
        assert!(m[0].abs_diff(127) < 3 && m[0] == m[1] && m[2] == 255, "{m:?}");
        // fora é o contrário
        p.camadas[2].mascara.as_mut().unwrap().fora = true;
        let f = ver(&p);
        assert_eq!((em(&f, 5, 5), em(&f, 30, 20)), ([255, 0, 0, 255], [255, 255, 255, 255]));
        // um frame vazio na máscara: com dentro, some; escondida, o recorte desliga
        p.camadas[2].mascara.as_mut().unwrap().fora = false;
        let guardada = p.camadas[2].celulas.clone();
        p.camadas[2].celulas = vec![Celula::vazia(3)];
        assert!(ver(&p).iter().all(|v| *v == 255));
        p.camadas[2].visivel = false;
        assert_eq!(em(&ver(&p), 15, 20), [0, 0, 255, 255]);
        (p.camadas[2].visivel, p.camadas[2].celulas) = (true, guardada);
        // por pedaços sai igual, e o fantasma só clareia o que estava escondido
        let inteiro = ver(&p);
        for r in [Retangulo::novo(0, 0, 25, 20), Retangulo::novo(18, 4, 47, 31)] {
            let q = compor_regiao(&Cena::simples(&p, 0), &r);
            for y in r.y0..r.y1 {
                for x in r.x0..r.x1 {
                    let i = (((y - r.y0) * (r.x1 - r.x0) + x - r.x0) * 4) as usize;
                    assert_eq!(q[i..i + 4], em(&inteiro, x as usize, y as usize));
                }
            }
        }
        let g = compor(&Cena { fantasma: Some(1), ..Cena::simples(&p, 0) });
        let q = em(&g, 15, 20);
        assert!(q[2] == 255 && q[0] < 225 && q[0] > 200, "{q:?}");
    }

    #[test]
    fn mascara_dentro_de_um_symbol_e_tweening() {
        let mut p = com_mascara();
        p.usar_como_mascara(2, true);
        p.recortar(2, 0, true);
        let certo = compor(&Cena::simples(&p, 0));
        let camadas = p.camadas.clone();
        let s = p.adicionar_simbolo("x", camadas);
        let i = Instancia::nova(s, p.centro_do_simbolo(s));
        p.camadas.truncate(1);
        p.camadas[0].mascara = None;
        p.camadas[0].celulas = vec![Celula { simbolos: vec![i.clone()], ..Celula::vazia(3) }];
        let d = compor(&Cena::simples(&p, 0)).iter().zip(&certo).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        assert!(d <= 2, "{d}");
        // a mesma coisa numa camada Tweening, e entre dois frames ela está no meio do caminho
        p.camadas[0].celulas = vec![Celula::vazia(3)];
        let t = p.nova_tweening(0, i.clone(), 0.0);
        let d = compor(&Cena::simples(&p, 0)).iter().zip(&certo).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        assert!(d <= 2, "{d}");
        p.por_no_tween(t, 2.0, &Instancia { p: [i.p[0] + 20.0, i.p[1]], ..i.clone() });
        p.camadas[t].tween.as_mut().unwrap().chaves[0].tween = Some(Tween::default());
        let anda = |inst: f64| {
            let px = compor(&Cena { instante: inst, ..Cena::simples(&p, inst as u32) });
            (0..60).position(|x| em(&px, x, 7)[1] < 50).unwrap()
        };
        assert_eq!([0.0, 0.5, 1.0, 1.4, 2.0].map(anda), [20, 24, 30, 34, 40].map(|x| x + 4), "a 60 por segundo, 0,5 ainda é o passo de 0,4");
    }

    #[test]
    fn longe_e_preso_na_tela() {
        let mut p = com_mascara();
        p.camera = Some(Camera::nova(60, 40));
        let parado = quadro_final(&Cena::simples(&p, 0), 60, 40);
        p.camadas[2].distancia = Distancia::Tela;
        p.camadas[1].distancia = Distancia::Longe(0.5);
        assert_eq!(quadro_final(&Cena::simples(&p, 0), 60, 40), parado, "com a câmera no lugar, nada muda");
        // a câmera anda 10 para a direita: a cena vai 10 para a esquerda, Longe vai 5, Tela fica
        p.camera.as_mut().unwrap().chaves[0].pose.c[0] += 10.0;
        let q = quadro_final(&Cena::simples(&p, 0), 60, 40);
        let verde = |x: usize| em(&q, x, 7)[1] > 150;
        assert!(!verde(23) && verde(25) && verde(39) && !verde(41));
        let azul = |x: usize| em(&q, x, 12) == [0, 0, 255, 255];
        assert!(!azul(4) && azul(6) && azul(15) && azul(43) && !azul(46));
        // na cena inteira, o retângulo da câmera mostra o mesmo
        let cena = compor_regiao(&Cena::simples(&p, 0), &Retangulo::novo(10, 0, 70, 40));
        let d: Vec<u8> = cena.chunks_exact(4).zip(q.chunks_exact(4)).enumerate().filter(|(i, _)| i % 60 < 49).map(|(_, (a, b))| (0..4).map(|c| a[c].abs_diff(b[c])).max().unwrap()).collect();
        assert!(d.iter().filter(|d| **d > 3).count() == 0, "{}", d.iter().max().unwrap());
        // zoom e giro, com máscara: os dois jeitos continuam dando quase a mesma imagem
        p.usar_como_mascara(2, true);
        (p.camera.as_mut().unwrap().chaves[0].pose.z, p.camera.as_mut().unwrap().chaves[0].pose.r) = (1.5, 20.0);
        let pose = p.camera.as_ref().unwrap().em(0.0);
        let direto = quadro_final(&Cena::simples(&p, 0), 240, 160);
        let cache = Cache::default();
        let mundo = Mundo::montar(&Cena { cache: Some(&cache), ..Cena::simples(&p, 0) }, regiao(&p, &[pose], 0), 0).filmar(&pose, p.tamanho(), 240, 160);
        let media = direto.iter().zip(&mundo).map(|(a, b)| a.abs_diff(*b) as f64).sum::<f64>() / direto.len() as f64;
        assert!(media < 4.0, "{media}");
    }

    #[test]
    fn onion_de_todas_fica_embaixo_da_propria_camada() {
        let mut p = Projeto::novo("t", 60, 40, 12);
        // um fundo pintado e, por cima, um quadrado que anda
        let f = quadro(&mut p, Retangulo::novo(0, 0, 60, 40), [10, 10, 10, 255]);
        p.camadas[0].celulas = vec![Celula::com(f, 3)];
        let c = p.nova_camada();
        p.camadas[c].celulas = (0..3).map(|k| { let d = quadro(&mut p, Retangulo::novo(k * 20, 0, k * 20 + 10, 40), [255, 255, 255, 255]); Celula::com(d, 1) }).collect();
        let o = OpcoesOnion::default();
        assert!(!o.so_ativa);
        let px = compor(&Cena { onion: Some(o), camada_ativa: 0, ..Cena::simples(&p, 1) });
        assert!(em(&px, 5, 5)[0] > 60 && em(&px, 45, 5)[1] > 40 && em(&px, 25, 5) == [255; 4] && em(&px, 15, 5) == [10, 10, 10, 255]);
        let d = Desenho::vazio(1, 1);
        assert!(d.esta_vazio());
    }
}
