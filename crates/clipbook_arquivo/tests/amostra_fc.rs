//! Importa o projeto real `amostras/bpav_intro.fc` e confere a estrutura.

use clipbook_arquivo::{abrir_arquivo, exportar_clipbook, png_codificar};
use clipbook_nucleo::{Desenho, Fundo};
use clipbook_render::{compor, Cena};

fn amostra() -> Option<Vec<u8>> {
    std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../amostras/bpav_intro.fc")).ok()
}

#[test]
fn importa_bpav_intro() {
    let Some(bytes) = amostra() else { return eprintln!("sample not found, test skipped") };
    let (p, avisos) = abrir_arquivo(&bytes).unwrap();
    println!("avisos: {avisos:#?}");
    assert_eq!((p.largura, p.altura, p.fps), (1280, 720, 12));
    assert_eq!(p.nome, "Bpav intro");
    assert!(matches!(p.fundo_antigo, Some(Fundo::Imagem { .. })));

    let nomes: Vec<_> = p.camadas.iter().map(|c| c.nome.as_str()).collect();
    assert_eq!(nomes, ["Camada", "Camada 2"]);

    // Todos os frames, um por um (sem esticar). Frames repetidos dividem o desenho (cópia
    // preguiçosa): a memória não cresce.
    let grupos = |i: usize| {
        let mut v: Vec<(bool, u32)> = Vec::new();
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
    assert_eq!(grupos(0), [(true, 11), (true, 34), (true, 1), (true, 7), (true, 33), (true, 1), (true, 9), (true, 28), (true, 20)]);
    assert_eq!(grupos(1), [(false, 53), (true, 43), (true, 28), (true, 20)]);
    assert!(p.camadas[0].celulas[1].copia && !p.camadas[0].celulas[11].desenho.is_none());
    assert_eq!(p.duracao(), 144);
    assert_eq!(p.desenhos.len(), 13, "12 desenhos + fundo");
    // O áudio "Gravando 9" vem junto: começa em 0 s, pula 0,24 s do arquivo e dura ~12 s.
    assert!(!avisos.iter().any(|a| a.contains("áudio")), "{avisos:?}");
    assert_eq!(p.audios.len(), 1);
    let a = &p.audios[0];
    assert_eq!(a.nome, "Gravando 9");
    assert!(a.inicio.abs() < 1e-6 && (a.corte - 0.2418).abs() < 1e-3 && (a.duracao - 11.995).abs() < 1e-2, "{a:?}");
    assert!(a.arquivo.ends_with(".m4a"));
    assert!(p.arquivos_audio[&a.arquivo].len() > 100_000);

    // Frame 53: as duas camadas visíveis.
    let px = compor(&Cena::simples(&p, 53));
    let escuros = px.chunks_exact(4).filter(|c| c[0] < 60 && c[1] < 60 && c[2] < 60).count();
    assert!(escuros > 5_000, "frame 53 deveria ter traços pretos ({escuros})");
    let saida = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("bpav_frame53.png");
    std::fs::write(&saida, png_codificar(&Desenho::de_px(p.largura, p.altura, &px)).unwrap()).unwrap();
    println!("frame salvo em {}", saida.display());

    // E o projeto importado sobrevive a salvar/abrir como .clipbook.
    let (q, _) = abrir_arquivo(&exportar_clipbook(&p).unwrap()).unwrap();
    assert_eq!(q.audios, p.audios);
    assert_eq!(q.arquivos_audio, p.arquivos_audio);
    assert_eq!(&q.camadas[1..], &p.camadas[..], "o fundo importado virou a camada Background");
    assert!(q.camadas[0].background && q.camadas[0].celulas[0].desenho.is_some());
    assert_eq!(compor(&Cena::simples(&q, 53)), px, "e a tela fica igual");
}

#[test]
fn audio_do_fc_decodifica() {
    let Some(bytes) = amostra() else { return eprintln!("sample not found, test skipped") };
    let (p, _) = abrir_arquivo(&bytes).unwrap();
    let a = &p.audios[0];
    let som = clipbook_audio::decodificar(&p.arquivos_audio[&a.arquivo], Some("m4a")).unwrap();
    // "audio_time_duration": 12.237 s no .fc
    assert!((som.duracao() - 12.237).abs() < 0.1, "{}", som.duracao());
    assert!(clipbook_audio::picos(&som, 0.0, som.duracao(), 12).iter().any(|&v| v > 0.05));
}
