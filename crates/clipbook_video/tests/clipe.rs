//! O Clipe (docs/relatorio-clipe-1.0.md): um symbol que toca dentro de outro, mesmo parado.

use clipbook_nucleo::*;
use clipbook_render::*;

const N: i32 = 4;

/// Uma boca de `n` frames: o frame `k` tem `k + 1` pixels acesos, a partir de `x`.
fn boca(p: &mut Projeto, n: i32, x: i32) -> u64 {
    let celulas: Vec<Celula> = (0..n)
        .map(|k| {
            let mut d = p.desenho_vazio();
            (0..=k).for_each(|y| d.por(x, 5 + y, [255, 0, 0, 255]));
            Celula::com(p.adicionar_desenho(d), 1)
        })
        .collect();
    let mut c = p.camada_de_um_frame(Celula::vazia(1));
    c[0].celulas = celulas;
    p.adicionar_simbolo("boca", c)
}

fn em(p: &Projeto, s: u64, modo: ModoSimbolo) -> Instancia {
    Instancia { modo, ..Instancia::nova(s, p.centro_do_simbolo(s)) }
}

fn com(v: &[Instancia], e: u16) -> Celula {
    Celula { simbolos: v.to_vec(), ..Celula::vazia(e) }
}

/// Um symbol com uma expressão por frame; `muda` ajusta cada boca.
fn rosto(p: &mut Projeto, bocas: &[u64], e: u16, muda: impl Fn(&mut Instancia)) -> u64 {
    let celulas = bocas
        .iter()
        .map(|&b| {
            let mut i = em(p, b, ModoSimbolo::Clipe);
            muda(&mut i);
            com(&[i], e)
        })
        .collect();
    let mut c = p.camada_de_um_frame(Celula::vazia(1));
    c[0].celulas = celulas;
    p.adicionar_simbolo("rosto", c)
}

fn novo() -> Projeto {
    let mut p = Projeto::novo("t", 40, 24, 12);
    p.camadas.truncate(1);
    p
}

fn acesos(px: &[u8], x: usize) -> usize {
    (0..24).filter(|y| px[(y * 40 + x) * 4 + 1] < 128).count()
}

/// O frame (1, 2…) da boca que está em `x` em cada frame da cena. 0 = não aparece.
fn ve(p: &Projeto, x: usize) -> Vec<usize> {
    (0..p.duracao()).map(|f| acesos(&compor(&Cena::simples(p, f)), x)).collect()
}

/// O vídeo mostra o mesmo que a tela, com e sem o que já estava guardado.
fn video_igual(p: &Projeto) {
    let cache = Cache::default();
    let mut f = 0;
    for t in clipbook_video::trechos(p, p.fps as u32) {
        let certo = compor(&Cena { cache: Some(&cache), ..Cena::simples(p, t.frame) });
        for _ in 0..t.dura {
            assert!(compor(&Cena::simples(p, f)) == certo, "frame {f}");
            f += 1;
        }
    }
    assert_eq!(f, p.duracao());
}

/// Rosto parado: `escolhas` = (expressão, quantos frames).
fn cena(p: &mut Projeto, r: u64, escolhas: &[(i32, u16)]) {
    let i = em(p, r, ModoSimbolo::Parado);
    p.camadas[0].celulas = escolhas.iter().map(|&(ini, e)| com(&[Instancia { ini, ..i.clone() }], e)).collect();
}

#[test]
fn a_tabela_do_relatorio() {
    for (parar, aberta) in [(false, [1, 2, 3, 1, 0, 0, 1]), (true, [1, 2, 3, 3, 0, 0, 1])] {
        let mut p = novo();
        let (a, b) = (boca(&mut p, 3, 5), boca(&mut p, 2, 20));
        let r = rosto(&mut p, &[a, b], 1, |i| i.parar = parar);
        cena(&mut p, r, &[(0, 4), (1, 2), (0, 1)]);
        assert_eq!(ve(&p, 5), aberta);
        assert_eq!(ve(&p, 20), [0, 0, 0, 0, 1, 2, 0]);
        video_igual(&p);
    }
}

#[test]
fn toca_em_todos_os_casos_do_rosto() {
    for fora in [ModoSimbolo::Parado, ModoSimbolo::Repetir, ModoSimbolo::UmaVez, ModoSimbolo::Clipe] {
        for e in [1, 4] {
            let mut p = novo();
            let (a, b) = (boca(&mut p, N, 5), boca(&mut p, N, 20));
            let r = rosto(&mut p, &[a, b], e, |_| ());
            p.camadas[0].celulas = vec![com(&[em(&p, r, fora)], 8)];
            let (x, y) = (ve(&p, 5), ve(&p, 20));
            let certo: ([usize; 8], [usize; 8]) = match (fora, e) {
                (ModoSimbolo::Parado, _) => ([1, 2, 3, 4, 1, 2, 3, 4], [0; 8]),
                (ModoSimbolo::UmaVez, 1) => ([1, 0, 0, 0, 0, 0, 0, 0], [0, 1, 2, 3, 4, 1, 2, 3]),
                (_, 1) => ([1, 0, 1, 0, 1, 0, 1, 0], [0, 1, 0, 1, 0, 1, 0, 1]),
                _ => ([1, 2, 3, 4, 0, 0, 0, 0], [0, 0, 0, 0, 1, 2, 3, 4]),
            };
            assert_eq!((&x[..], &y[..]), (&certo.0[..], &certo.1[..]), "{fora:?} {e}");
            video_igual(&p);
        }
    }
}

#[test]
fn velocidade_comeco_e_ao_contrario() {
    let ver = |muda: &dyn Fn(&mut Instancia)| {
        let mut p = novo();
        let a = boca(&mut p, N, 5);
        let r = rosto(&mut p, &[a], 1, muda);
        cena(&mut p, r, &[(0, 6)]);
        video_igual(&p);
        ve(&p, 5)
    };
    assert_eq!(ver(&|i| i.vel = 0.5), [1, 1, 2, 2, 3, 3]);
    assert_eq!(ver(&|i| i.vel = 2.0), [1, 3, 1, 3, 1, 3]);
    assert_eq!(ver(&|i| i.ini = 2), [3, 4, 1, 2, 3, 4]);
    assert_eq!(ver(&|i| (i.ini, i.volta) = (3, true)), [4, 3, 2, 1, 4, 3]);
    assert_eq!(ver(&|i| (i.ini, i.volta, i.parar) = (3, true, true)), [4, 3, 2, 1, 1, 1]);
    // um começo que já deu a volta não nasce parado
    assert_eq!(ver(&|i| (i.ini, i.parar) = (8, true)), [1, 2, 3, 4, 4, 4]);
    // os outros modos continuam seguindo quem está fora
    assert_eq!(ver(&|i| i.modo = ModoSimbolo::Repetir), [1; 6]);
    assert_eq!(ver(&|i| (i.modo, i.parar) = (ModoSimbolo::UmaVez, true)), [1; 6]);
}

#[test]
fn a_mesma_expressao_continua_e_voltar_recomeca() {
    let mut p = novo();
    let (a, b) = (boca(&mut p, N, 5), boca(&mut p, N, 20));
    let r = rosto(&mut p, &[a, b], 1, |_| ());
    // o rosto ganha outro frame (muda a opacidade) com a mesma expressão: sem pulo
    cena(&mut p, r, &[(0, 2), (0, 3), (1, 1), (0, 2)]);
    p.camadas[0].celulas[1].simbolos[0].opacidade = 0.99;
    assert_eq!(ve(&p, 5), [1, 2, 3, 4, 1, 0, 1, 2]);
    // um buraco na cena: aparece de novo, começa de novo
    p.camadas[0].celulas[1] = Celula::vazia(3);
    assert_eq!(ve(&p, 5), [1, 2, 0, 0, 0, 0, 1, 2]);
    video_igual(&p);
    // o loop da cena: cada volta mostra outro pedaço da boca
    cena(&mut p, r, &[(0, 1), (0, 1)]);
    p.camadas[0].celulas[1].simbolos[0].opacidade = 0.99;
    let l = p.criar_laco(0, 0, 1);
    p.esticar_laco(0, l, 7);
    assert_eq!(ve(&p, 5), [1, 2, 3, 4, 1, 2, 3]);
    video_igual(&p);
    // separar em desenho desfaz o loop, e a imagem continua
    virar_desenho(&mut p, &Cache::default(), &|dono, _, _, _, _| dono.is_none());
    assert_eq!(ve(&p, 5), [1, 2, 3, 4, 1, 2, 3]);
}

/// Um trecho que começa no meio de um Clipe vira symbol sem mudar o que aparece.
#[test]
fn frames_viram_symbol_no_meio_do_clipe() {
    for parar in [false, true] {
        let mut p = novo();
        let a = boca(&mut p, N, 5);
        let i = Instancia { parar, ..em(&p, a, ModoSimbolo::Clipe) };
        p.camadas[0].celulas = vec![com(&[i.clone()], 3), com(&[Instancia { opacidade: 0.99, ..i.clone() }], 3), com(&[i], 2)];
        let antes = ve(&p, 5);
        assert_eq!(antes, if parar { [1, 2, 3, 4, 4, 4, 4, 4] } else { [1, 2, 3, 4, 1, 2, 3, 4] });
        p.frames_para_simbolo(0, 1, 2, "x");
        assert_eq!(ve(&p, 5), antes);
        video_igual(&p);
    }
}

#[test]
fn tres_niveis_e_duas_copias() {
    let mut p = novo();
    let (a, b) = (boca(&mut p, 3, 5), boca(&mut p, 3, 20));
    let r = rosto(&mut p, &[a, b], 1, |_| ());
    // o corpo, parado, com o rosto parado na segunda expressão
    let i = Instancia { ini: 1, ..em(&p, r, ModoSimbolo::Parado) };
    let c = p.camada_de_um_frame(com(&[i], 1));
    let corpo = p.adicionar_simbolo("corpo", c);
    cena(&mut p, corpo, &[(0, 7)]);
    assert_eq!(ve(&p, 20), [1, 2, 3, 1, 2, 3, 1]);
    assert_eq!(ve(&p, 5), [0; 7]);
    video_igual(&p);
    // duas cópias do rosto na mesma célula: cada uma segue a sua
    let i = em(&p, r, ModoSimbolo::Parado);
    let lado = |x: f64, ini| Instancia { p: [i.p[0] + x, i.p[1]], ini, ..i.clone() };
    p.camadas[0].celulas = vec![com(&[lado(0.0, 0), lado(10.0, 0)], 2), com(&[lado(0.0, 0), lado(10.0, 1)], 3)];
    assert_eq!(ve(&p, 5), [1, 2, 3, 1, 2]);
    assert_eq!((ve(&p, 15), ve(&p, 30)), (vec![1, 2, 0, 0, 0], vec![0, 0, 1, 2, 3]));
    video_igual(&p);
}

#[test]
fn na_tweening_o_keyframe_nao_recomeca_e_a_escolha_sim() {
    let mut p = novo();
    let (a, b) = (boca(&mut p, N, 5), boca(&mut p, N, 20));
    let r = rosto(&mut p, &[a, b], 1, |_| ());
    let i = em(&p, r, ModoSimbolo::Parado);
    p.camadas[0].celulas = vec![Celula::vazia(9)];
    let t = p.nova_tweening(0, i.clone(), 0.0);
    p.por_no_tween(t, 3.0, &i);
    assert_eq!(ve(&p, 5)[..6], [1, 2, 3, 4, 1, 2], "o keyframe do 3 só leva o rosto");
    // no frame 5, outra expressão
    p.mexer_no_frame(t, 5.0, |v| v[0].ini = 1);
    assert_eq!(ve(&p, 5)[..6], [1, 2, 3, 4, 1, 0]);
    assert_eq!(ve(&p, 20)[4..9], [0, 1, 2, 3, 4]);
    // o play, em lâminas, mostra a mesma boca: a imagem muda com ela
    let chaves: Vec<u64> = (0..5).map(|f| palco::solto(&Cena::simples(&p, f), t).unwrap().chave(0)).collect();
    assert!((1..4).all(|f| chaves[f] != chaves[f - 1]) && chaves[4] == chaves[0]);
}

#[test]
fn separar_em_desenho_nao_muda_nada() {
    let mut p = novo();
    let (a, b) = (boca(&mut p, N, 5), boca(&mut p, 3, 20));
    let r = rosto(&mut p, &[a, b], 1, |_| ());
    cena(&mut p, r, &[(0, 3), (1, 5), (0, 2)]);
    let antes = (ve(&p, 5), ve(&p, 20));
    virar_desenho(&mut p, &Cache::default(), &|dono, _, _, _, _| dono.is_none());
    assert!(p.camadas[0].celulas.iter().all(|c| c.simbolos.is_empty()));
    assert_eq!((ve(&p, 5), ve(&p, 20)), antes);
}

/// Na spritesheet e na Biblioteca, o tempo conta do primeiro frame do symbol.
#[test]
fn spritesheet_e_miniatura_tocam_a_boca() {
    let mut p = novo();
    let a = boca(&mut p, N, 5);
    let r = rosto(&mut p, &[a], 4, |_| ());
    let f = clipbook_video::spritesheet::gerar(&p, &[r], &Default::default());
    assert_eq!(f.unicos, 4);
    let minis: Vec<Vec<u8>> = (0..4).map(|q| miniatura_do_simbolo(&p, &Cache::default(), r, q, 160)).collect();
    assert!((1..4).all(|k| minis[k] != minis[k - 1]));
}

/// Sem Clipe por dentro, guardar pelo frame continua bastando: a imagem é a de sempre.
#[test]
fn quem_nao_tem_clipe_nao_paga() {
    let mut p = novo();
    let a = boca(&mut p, N, 5);
    let r = rosto(&mut p, &[a], 1, |i| i.modo = ModoSimbolo::Repetir);
    cena(&mut p, r, &[(0, 3)]);
    let (c, _) = p.celula_viva(0, 2).unwrap();
    assert!(matches!(c, std::borrow::Cow::Borrowed(_)));
    assert_eq!(clipes(&p, &c.simbolos[0], 0), 0);
}

/// cargo test --release -p clipbook_video --test clipe tempo -- --ignored --nocapture
#[test]
#[ignore]
fn tempo() {
    for dentro in [ModoSimbolo::Repetir, ModoSimbolo::Clipe] {
        let mut p = novo();
        let bocas: Vec<u64> = (0..8).map(|k| boca(&mut p, 3, 5 + k)).collect();
        let r = rosto(&mut p, &bocas, 1, |i| i.modo = dentro);
        let v: Vec<(i32, u16)> = (0..1500).map(|k| (k % 8, 2)).collect();
        cena(&mut p, r, &v);
        let cache = Cache::default();
        let t = std::time::Instant::now();
        (2900..3000).for_each(|f| drop(compor(&Cena { cache: Some(&cache), ..Cena::simples(&p, f) })));
        println!("{dentro:?}: {:?} por quadro, no frame 3000", t.elapsed() / 100);
        let t = std::time::Instant::now();
        clipbook_video::trechos(&p, 12);
        println!("{dentro:?}: {:?} para dividir o vídeo de 3000 frames", t.elapsed());
    }
}
