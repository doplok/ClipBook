//! Importa as amostras do formato `meta` + `FCI` e confere modos, quadros e exposições.

use clipbook_arquivo::{abrir_arquivo, abrir_clipbook, exportar_clipbook, png_codificar};
use clipbook_nucleo::{Fundo, ModoMistura};
use clipbook_render::{compor, Cena};

fn amostra(nome: &str) -> Option<Vec<u8>> {
    std::fs::read(format!("{}/../../amostras/{nome}", env!("CARGO_MANIFEST_DIR"))).ok()
}

#[test]
fn importa_modos_de_mistura() {
    let Some(bytes) = amostra("modos_mistura.fc") else { return eprintln!("sample not found, test skipped") };
    let (p, avisos) = abrir_arquivo(&bytes).unwrap();
    assert!(avisos.is_empty(), "{avisos:?}");
    assert_eq!((p.largura, p.altura, p.fps, p.duracao()), (1280, 720, 12, 1));
    assert!(matches!(p.fundo_antigo, Some(Fundo::Imagem { .. })));
    let modos: Vec<_> = p.camadas.iter().map(|c| (c.nome.as_str(), c.modo)).collect();
    assert_eq!(
        modos,
        [("Camada 1", ModoMistura::Normal), ("Camada 2", ModoMistura::Sobrepor), ("Camada 3", ModoMistura::Multiplicar)]
    );
    // Os traços são vermelhos com alfa direto depois de despré-multiplicar.
    let d = &p.desenhos[&p.camadas[0].celulas[0].desenho.unwrap()];
    let px = d.px();
    let opaco = px.chunks_exact(4).find(|c| c[3] == 255).unwrap();
    assert_eq!(opaco, [255, 0, 0, 255]);

    // O modo sobrevive a salvar e abrir como .clipbook.
    let q = abrir_clipbook(&exportar_clipbook(&p).unwrap()).unwrap().0;
    assert_eq!(q.camadas[1..].iter().map(|c| c.modo).collect::<Vec<_>>(), p.camadas.iter().map(|c| c.modo).collect::<Vec<_>>());
    assert_eq!(compor(&Cena::simples(&q, 0)), compor(&Cena::simples(&p, 0)), "o fundo virou Background sem mudar a tela");

    let d = clipbook_nucleo::Desenho::de_px(1280, 720, &compor(&Cena::simples(&p, 0)));
    std::fs::write(std::env::temp_dir().join("clipbook_modos_fc.png"), png_codificar(&d).unwrap()).unwrap();
}

#[test]
fn importa_quadros_e_exposicoes() {
    let Some(bytes) = amostra("quadros_meta.fc") else { return eprintln!("sample not found, test skipped") };
    let (p, avisos) = abrir_arquivo(&bytes).unwrap();
    assert!(avisos.is_empty(), "{avisos:?}");
    assert_eq!(p.duracao(), 23);
    // Todos os frames, um por um; aqui agrupados de volta só para comparar com a
    // linha do tempo do docs/formato-fc.md, seção 3.
    let exp = |i: usize| {
        let mut v: Vec<(bool, u16)> = Vec::new();
        let mut ant = None;
        for c in &p.camadas[i].celulas {
            assert_eq!(c.exposicao, 1, "nenhum frame esticado");
            match v.last_mut() {
                Some(u) if ant == Some(c.desenho) => u.1 += 1,
                _ => v.push((c.desenho.is_some(), 1)),
            }
            ant = Some(c.desenho);
        }
        v
    };
    assert_eq!(exp(0), [(true, 6), (false, 11), (true, 6)]);
    assert_eq!(exp(1), [(true, 6), (false, 4), (true, 7), (false, 6)]);
    assert_eq!(exp(2), [(true, 10), (false, 13)]);
    assert_eq!(p.desenhos.len(), 6, "5 células com desenho + fundo");
}
