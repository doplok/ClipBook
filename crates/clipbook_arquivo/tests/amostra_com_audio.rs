//! `.fc` do FlipaClip (formato `data/`) com uma música.

#[test]
fn importa_o_audio() {
    let Ok(bytes) = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../amostras/com_audio.fc")) else { return eprintln!("sample not found, test skipped") };
    let (p, avisos) = clipbook_arquivo::abrir_arquivo(&bytes).unwrap();
    eprintln!("avisos: {avisos:?}");
    eprintln!("audios: {:?}", p.audios.iter().map(|f| (&f.nome, &f.arquivo, f.inicio, f.corte, f.duracao)).collect::<Vec<_>>());
    eprintln!("arquivos: {:?}", p.arquivos_audio.iter().map(|(k, v)| (k, v.len())).collect::<Vec<_>>());
    eprintln!("camadas: {:?}", p.camadas.iter().map(|c| (c.nome.clone(), c.celulas.iter().map(|x| x.exposicao).collect::<Vec<_>>())).collect::<Vec<_>>());
    assert_eq!(p.audios.len(), 1);
}

#[test]
fn audio_decodifica_e_sobrevive_a_pasta() {
    let Ok(bytes) = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../amostras/com_audio.fc")) else { return eprintln!("sample not found, test skipped") };
    let (p, _) = clipbook_arquivo::abrir_arquivo(&bytes).unwrap();
    let (nome, dados) = p.arquivos_audio.iter().next().unwrap();
    let som = clipbook_audio::decodificar(dados, Some(clipbook_audio::adivinhar_extensao(dados)));
    eprintln!("{nome}: ext={} {:?}", clipbook_audio::adivinhar_extensao(dados), som.as_ref().map(|s| s.duracao()));
    assert!(som.is_ok());
    let dir = std::env::temp_dir().join("clipbook_teste_audio_pasta");
    let _ = std::fs::remove_dir_all(&dir);
    clipbook_arquivo::salvar_pasta(&p, &dir, None).unwrap();
    let (q, avisos) = clipbook_arquivo::carregar_pasta(&dir).unwrap();
    eprintln!("depois de salvar: audios={} avisos={avisos:?}", q.audios.len());
    assert_eq!(q.audios.len(), 1);
}

#[test]
fn volume_da_gravacao() {
    let Ok(bytes) = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../amostras/com_audio.fc")) else { return eprintln!("sample not found, test skipped") };
    let (p, _) = clipbook_arquivo::abrir_arquivo(&bytes).unwrap();
    let dados = p.arquivos_audio.values().next().unwrap();
    let som = clipbook_audio::decodificar(dados, Some("m4a")).unwrap();
    let pico = som.amostras.iter().fold(0f32, |m, v| m.max(v.abs()));
    let rms = (som.amostras.iter().map(|v| v * v).sum::<f32>() / som.amostras.len() as f32).sqrt();
    eprintln!("pico={pico:.4} rms={rms:.4} taxa={}", som.taxa);
}
