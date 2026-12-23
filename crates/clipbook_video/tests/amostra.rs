//! Exporta a amostra do FlipaClip (144 frames, com áudio) para MP4 e GIF.

use std::time::Instant;

#[test]
fn exporta_bpav() {
    let Ok(bytes) = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../amostras/bpav_intro.fc")) else { return eprintln!("sample not found, test skipped") };
    let (p, _) = clipbook_arquivo::abrir_arquivo(&bytes).unwrap();
    let pasta = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));

    let t = Instant::now();
    let mut aac = clipbook_video::aac_ffmpeg;
    let (mp4, aviso) = clipbook_video::exportar_mp4(&p, 1280, Some(&mut aac), &mut |_| true).unwrap();
    println!("mp4: {} KB em {:?} (aviso: {aviso:?})", mp4.len() / 1024, t.elapsed());
    std::fs::write(pasta.join("bpav.mp4"), &mp4).unwrap();

    let t = Instant::now();
    let gif = clipbook_video::exportar_gif(&p, 480, &mut |_| true).unwrap();
    println!("gif: {} KB em {:?}", gif.len() / 1024, t.elapsed());
    std::fs::write(pasta.join("bpav.gif"), &gif).unwrap();
    println!("salvos em {}", pasta.display());
}
