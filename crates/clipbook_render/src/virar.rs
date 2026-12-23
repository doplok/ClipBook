//! "Virar desenho": troca instâncias por pixels sem mudar o que aparece (o Break Apart do Animate).

use std::collections::BTreeSet;

use clipbook_nucleo::{Camada, Celula, DesenhoId, Instancia, ModoSimbolo, Projeto};

use crate::simbolos::{celula_em_desenho, clipes, quadro, Cache};

/// Um desenho já feito e do que ele foi feito (desenho de baixo, deslocamento, instâncias).
type Feito = (Option<DesenhoId>, [i32; 2], Vec<Instancia>, Vec<Mostra>, DesenhoId);
/// O frame de dentro e o que os Clipes dele mostram.
type Mostra = (u32, u64);

/// `escolhe(symbol em que a camada está, camada, célula, posição)` diz quais instâncias viram
/// pixels. Num loop, a escolha precisa ser a mesma em todas as voltas.
pub fn virar_desenho(p: &mut Projeto, cache: &Cache, escolhe: &dyn Fn(Option<u64>, usize, usize, usize, &Instancia) -> bool) {
    let donos: Vec<Option<u64>> = std::iter::once(None).chain(p.simbolos.iter().map(|s| Some(s.id))).collect();
    for (d, dono) in donos.into_iter().enumerate() {
        // uma camada Tweening escolhida vira frames antes de virar pixels
        p.nas_camadas_do(d.checked_sub(1), |p| {
            for c in 0..p.camadas.len() {
                if p.camadas[c].tween.as_ref().is_some_and(|t| escolhe(dono, c, 0, 0, &t.chaves[0].i)) {
                    p.tween_em_frames(c);
                }
            }
        });
        let camadas = match dono {
            None => p.camadas.clone(),
            Some(id) => p.simbolo(id).map(|s| s.camadas.clone()).unwrap_or_default(),
        };
        let mut novas: Vec<Option<Camada>> = Vec::new();
        for (c, cam) in camadas.iter().enumerate() {
            if !cam.tem_presos() || cam.tweening() {
                novas.push(da_camada(p, cache, cam, &|i, k, x| escolhe(dono, c, i, k, x)));
                continue;
            }
            // levada por outra camada: antes, cada pedaço passa a estar onde aparece
            let (solta, origem) = p.nas_camadas_do(d.checked_sub(1), |p| {
                let mut origem = Vec::new();
                for i in (0..cam.celulas.len()).rev() {
                    let algum = cam.celulas[i].simbolos.iter().enumerate().any(|(k, x)| escolhe(dono, c, i, k, x));
                    let fim = if algum { p.assar(c, i, i) } else { i };
                    origem.splice(0..0, std::iter::repeat_n(i, fim + 1 - i));
                }
                (std::mem::replace(&mut p.camadas[c], cam.clone()), origem)
            });
            novas.push(da_camada(p, cache, &solta, &|i, k, x| escolhe(dono, c, origem[i], k, x)));
        }
        let lista = match dono {
            None => &mut p.camadas,
            Some(id) => &mut p.simbolos.iter_mut().find(|s| s.id == id).unwrap().camadas,
        };
        for (velha, nova) in lista.iter_mut().zip(novas) {
            if let Some(n) = nova {
                *velha = n;
            }
        }
    }
}

fn da_camada(p: &mut Projeto, cache: &Cache, cam: &Camada, escolhe: &dyn Fn(usize, usize, &Instancia) -> bool) -> Option<Camada> {
    let quais: Vec<Vec<usize>> = cam.celulas.iter().enumerate().map(|(i, cel)| com_os_de_baixo(p, cache, cel, &|k, x| escolhe(i, k, x))).collect();
    if quais.iter().all(|q| q.is_empty()) {
        return None;
    }
    // os frames de dentro que as escolhidas mostram
    let so_ela = std::slice::from_ref(cam);
    let vivas = |p: &Projeto, i: usize, t: u32| -> Vec<(Instancia, Mostra)> {
        let f = cam.inicio_da_celula(i) + t;
        // presas em alguém já foram soltas: aqui só interessa o tempo
        let passado = p.celula_viva_nas(so_ela, 0, f as f64);
        quais[i]
            .iter()
            .map(|&k| {
                let mut s = cam.celulas[i].simbolos[k].clone();
                s.ja = if s.modo == ModoSimbolo::Clipe { cam.ha_quanto_tempo(i, &s) as i32 - cam.decorrido(i) as i32 } else { 0 };
                if let Some((v, _)) = &passado {
                    s.passado = v.simbolos[k].passado.clone();
                }
                let q = quadro(p, &s, cam.decorrido(i) + t);
                let c = clipes(p, &s, q);
                (s, (q, c))
            })
            .collect()
    };
    let quadros = |p: &Projeto, i: usize, t: u32| -> Vec<Mostra> { vivas(p, i, t).into_iter().map(|v| v.1).collect() };
    // loop em que cada volta mostra uma coisa diferente: deixa de ser loop
    let mut desfeitos = BTreeSet::new();
    let mut por_passo = std::collections::HashMap::new();
    for (i, cel) in cam.celulas.iter().enumerate() {
        if let Some(no) = cel.laco.filter(|_| !quais[i].is_empty()) {
            let q = quadros(p, i, 0);
            if *por_passo.entry(no).or_insert_with(|| q.clone()) != q {
                desfeitos.insert(no.id);
            }
        }
    }
    let mut nova = cam.clone();
    nova.celulas.clear();
    let mut feitos: Vec<Feito> = Vec::new();
    for (i, cel) in cam.celulas.iter().enumerate() {
        let desfeito = cel.laco.is_some_and(|l| desfeitos.contains(&l.id));
        let t0 = cam.decorrido(i);
        if quais[i].is_empty() {
            let mut c = cel.clone();
            if desfeito {
                (c.laco, c.copia) = (None, c.desenho.is_some());
                c.simbolos.iter_mut().for_each(|s| s.avancar(t0));
            }
            nova.celulas.push(c);
            continue;
        }
        let mut k = 0;
        while k < cel.exposicao as u32 {
            let aqui = vivas(p, i, k);
            let q: Vec<Mostra> = aqui.iter().map(|v| v.1).collect();
            let mut n = 1;
            while k + n < cel.exposicao as u32 && quadros(p, i, k + n) == q {
                n += 1;
            }
            let paradas: Vec<Instancia> = aqui.into_iter().map(|(s, (f, _))| Instancia { modo: ModoSimbolo::Parado, ini: f as i32, volta: false, ja: 0, ..s }).collect();
            let velho = feitos.iter().find(|f| f.0 == cel.desenho && f.1 == cel.desloc && f.2 == paradas && f.3 == q).map(|f| f.4);
            let id = velho.unwrap_or_else(|| {
                let d = celula_em_desenho(p, cache, &Celula { simbolos: paradas.clone(), ..cel.clone() }, 0);
                let id = p.adicionar_desenho(d);
                feitos.push((cel.desenho, cel.desloc, paradas, q.clone(), id));
                id
            });
            let manter = cel.laco.filter(|_| !desfeito);
            let mut simbolos: Vec<Instancia> = cel.simbolos.iter().enumerate().filter(|(j, _)| !quais[i].contains(j)).map(|(_, s)| s.clone()).collect();
            if manter.is_none() {
                simbolos.iter_mut().for_each(|s| s.avancar(t0 + k));
            }
            if let Some(passo) = manter.and_then(|no| nova.lacos.iter_mut().find(|l| l.id == no.id)?.ciclo.get_mut(no.passo as usize)) {
                (passo.desenho, passo.simbolos) = (Some(id), simbolos.clone());
            }
            nova.celulas.push(Celula { desenho: Some(id), copia: if manter.is_some() { cel.copia } else { velho.is_some() }, laco: manter, simbolos, ..Celula::vazia(n as u16) });
            k += n;
        }
    }
    nova.lacos.retain(|l| !desfeitos.contains(&l.id));
    Some(nova)
}

/// As escolhidas e as que estão embaixo delas: o desenho fica sob todos os symbols do frame, e
/// sem isto uma escolhida passaria para trás de outra.
fn com_os_de_baixo(p: &Projeto, cache: &Cache, cel: &Celula, escolhe: &dyn Fn(usize, &Instancia) -> bool) -> Vec<usize> {
    let caixa = |i: &Instancia| {
        let v = i.contorno(&cache.caixa(p, i.simbolo)?, 8);
        let lado = |c: usize, s: f64| v.iter().map(|q| q[c] * s).fold(f64::MAX, f64::min) * s;
        Some([lado(0, 1.0), lado(1, 1.0), lado(0, -1.0), lado(1, -1.0)])
    };
    let caixas: Vec<_> = cel.simbolos.iter().map(caixa).collect();
    let toca = |a: usize, b: usize| matches!((caixas[a], caixas[b]), (Some(a), Some(b)) if a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]);
    let mut v: Vec<usize> = Vec::new();
    for k in (0..cel.simbolos.len()).rev() {
        if escolhe(k, &cel.simbolos[k]) || v.iter().any(|&j| toca(k, j)) {
            v.insert(0, k);
        }
    }
    v
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Um braço que gira, com a mão presa nele, cor, sombra e um symbol que toca sozinho: virar
    /// desenho e guardar num symbol só não mudam nenhum pixel, e o vídeo da cena é o da tela.
    #[test]
    fn presos_com_filtros_continuam_iguais() {
        use clipbook_nucleo::{Cor, Filtros, Sombra};
        let mut p = Projeto::novo("t", 64, 48, 12);
        let mut dentro = p.camada_de_um_frame(Celula::vazia(1));
        dentro[0].celulas.clear();
        for k in 0..3 {
            let mut d = p.desenho_vazio();
            (0..80).for_each(|i| d.por(20 + i % 10, 20 + i / 10 + k, [90 * k as u8, 120, 60, 255]));
            let d = p.adicionar_desenho(d);
            dentro[0].celulas.push(Celula::com(d, 1));
        }
        let s = p.adicionar_simbolo("x", dentro);
        let braco = Instancia::nova(s, [24.0, 24.0]);
        let mao = Instancia {
            p: [40.0, 24.0],
            modo: ModoSimbolo::Clipe,
            vel: 0.5,
            cor: Cor { tinta: [0, 0, 255], forca: 0.5, ..Cor::default() },
            filtros: Filtros { sombra: Sombra { ligada: true, distancia: 6.0, suavidade: 1.5, ..Sombra::default() }, ..Filtros::default() },
            ..braco.clone()
        };
        p.nova_camada();
        p.camadas[0].celulas = (0..6).map(|k| Celula { simbolos: vec![Instancia { rot: 15.0 * k as f64, ..braco.clone() }], ..Celula::vazia(1) }).collect();
        p.camadas[1].celulas = [2, 4].map(|n| Celula { simbolos: vec![mao.clone()], ..Celula::vazia(n) }).to_vec();
        let braco = p.identificar(0, 0, 0);
        assert!(p.prender(1, 0, Some(braco), 0.0));
        let ver = |p: &Projeto| (0..6).map(|f| compor(&Cena::simples(p, f))).collect::<Vec<_>>();
        let antes = ver(&p);
        assert!(antes.windows(2).all(|w| w[0] != w[1]));
        let cache = Cache::default();
        let mut q = p.clone();
        virar_desenho(&mut q, &cache, &|_, c, _, _, _| c == 1);
        assert!(q.camadas[1].celulas.iter().all(|c| c.simbolos.is_empty()));
        for (a, b) in ver(&q).iter().zip(&antes) {
            assert!(a.iter().zip(b).all(|(x, y)| x.abs_diff(*y) <= 2));
        }
        for (de, ate) in [(0, 1), (1, 1)] {
            let mut q = p.clone();
            q.frames_para_simbolo(1, de, ate, "y");
            q.arrumar_presas(Some(&p.camadas), &[]);
            // a sombra passa por uma folha a mais: só o arredondamento muda
            let d = ver(&q).iter().zip(&antes).map(|(a, b)| a.iter().zip(b).map(|(x, y)| x.abs_diff(*y)).max().unwrap()).collect::<Vec<_>>();
            assert!(d.iter().all(|&d| d <= 2), "{de}..{ate}: {d:?}");
        }
    }

    use crate::{compor, Cena};
    use clipbook_nucleo::Desenho;

    #[test]
    fn nada_muda_na_tela() {
        let mut p = Projeto::novo("t", 40, 30, 12);
        let mut quadrado = |x0: i32, cor: u8| {
            let mut d = Desenho::vazio(40, 30);
            for y in 8..20 {
                for x in x0..x0 + 9 {
                    d.por(x, y, [cor, 90, 200 - cor, 255]);
                }
            }
            p.adicionar_desenho(d)
        };
        let ids = [quadrado(4, 20), quadrado(12, 110), quadrado(20, 190)];
        let mut camadas = p.camada_de_um_frame(Celula::com(ids[0], 1));
        camadas[0].celulas.push(Celula::com(ids[1], 2));
        let anda = p.adicionar_simbolo("anda", camadas);
        let camadas = p.camada_de_um_frame(Celula::com(ids[2], 1));
        let fixo = p.adicionar_simbolo("fixo", camadas);
        let i = |p: &Projeto, s: u64, rot: f64| Instancia { rot, ..Instancia::nova(s, p.centro_do_simbolo(s)) };
        let (a, b, c) = (i(&p, anda, 10.0), i(&p, fixo, 0.0), i(&p, anda, 60.0));
        // um hold, um loop de um frame e um loop de dois frames
        let cam = &mut p.camadas[0];
        cam.celulas = vec![
            Celula { desenho: Some(ids[2]), simbolos: vec![a.clone(), b.clone(), c.clone()], ..Celula::vazia(5) },
            Celula { simbolos: vec![c.clone()], ..Celula::vazia(1) },
            Celula { simbolos: vec![b.clone(), a.clone()], ..Celula::vazia(1) },
            Celula::com(ids[1], 1),
        ];
        let l = p.como_laco(0, 1);
        p.esticar_laco(0, l, 5);
        let n = p.camadas[0].celulas.len();
        let l = p.criar_laco(0, n - 2, n - 1);
        p.esticar_laco(0, l, 6);
        let filme = |p: &Projeto| (0..p.duracao()).map(|f| compor(&Cena::simples(p, f))).collect::<Vec<_>>();
        let antes = filme(&p);
        for alvo in [anda, fixo] {
            let mut q = p.clone();
            let cache = Cache::default();
            virar_desenho(&mut q, &cache, &|_, _, _, _, i| i.simbolo == alvo);
            q.apagar_simbolo(alvo);
            let depois = filme(&q);
            assert_eq!(depois.len(), antes.len());
            for (f, (a, b)) in antes.iter().zip(&depois).enumerate() {
                let d = a.iter().zip(b).map(|(x, y)| x.abs_diff(*y)).max().unwrap();
                assert!(d <= 2, "frame {f}: {d}");
            }
        }
        // o symbol fixo não estraga o loop de dois frames
        let mut q = p.clone();
        virar_desenho(&mut q, &Cache::default(), &|_, _, _, _, i| i.simbolo == fixo);
        assert!(q.camadas[0].lacos.iter().any(|l| l.ciclo.len() == 2));
    }
}
