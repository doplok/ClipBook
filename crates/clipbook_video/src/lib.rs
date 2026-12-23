//! Exportação do ClipBook: GIF animado e vídeo MP4 (H.264 + AAC).
//!
//! O vídeo é codificado aqui mesmo (openh264, igual em todo aparelho). O áudio
//! AAC vem de fora, por [`CodificadorAac`]: no Android é o MediaCodec do
//! sistema; no PC, o `ffmpeg` (se existir).

pub mod spritesheet;

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::Arc;

use clipbook_audio::{decodificar, mixar, reamostrar, Som};
use clipbook_nucleo::{degrau, duas, fps_liso, DesenhoId, Instancia, ModoSimbolo, Pose, Projeto};
use clipbook_render::{filmar, Cache, Cena};

/// Recebe PCM estéreo intercalado (i16, [`TAXA_AUDIO`] Hz) e devolve os
/// quadros AAC-LC crus (sem ADTS), cada um com 1024 amostras por canal.
pub type CodificadorAac<'a> = &'a mut dyn FnMut(&[i16]) -> Result<Vec<Vec<u8>>, String>;

pub const TAXA_AUDIO: u32 = 44100;

/// Progresso de 0 a 1. Devolver `false` cancela.
pub type Progresso<'a> = &'a mut dyn FnMut(f32) -> bool;

#[derive(Debug)]
pub enum Erro {
    Cancelado,
    Outro(String),
}

impl std::fmt::Display for Erro {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Erro::Cancelado => f.write_str(&duas!("cancelado", "canceled")),
            Erro::Outro(e) => write!(f, "{e}"),
        }
    }
}

macro_rules! de_erro {
    ($($t:ty),*) => {$(
        impl From<$t> for Erro {
            fn from(e: $t) -> Self {
                Erro::Outro(e.to_string())
            }
        }
    )*};
}
de_erro!(openh264::Error, mp4::Error, gif::EncodingError, std::io::Error, png::EncodingError, zip::result::ZipError);

/// O desenho, os symbols e o que os Clipes de dentro de cada um mostram.
type NaCamada = (Option<(DesenhoId, [i32; 2])>, Vec<Instancia>, Vec<u64>);

/// O que aparece no instante `f`, em frames: o desenho e os symbols de cada camada visível.
/// Instantes com a mesma assinatura são idênticos (exposição).
fn assinatura(p: &Projeto, f: f64, exato: bool) -> Vec<NaCamada> {
    let da_camada = |k: usize| {
        let f = p.camadas[k].tween.as_ref().map_or(f, |t| if exato { f } else { degrau(f, p.fps, t.suavidade) });
        let (cel, t) = p.celula_viva_em(k, f)?;
        // a instância parada no frame de dentro que aparece agora
        let parada = |i: &Instancia| Instancia { modo: ModoSimbolo::Parado, ini: clipbook_render::quadro(p, i, t) as i32, volta: false, vel: 1.0, parar: false, base: None, ja: 0, pai: None, quem: 0, ..i.clone() };
        let clipes = cel.simbolos.iter().map(|i| clipbook_render::clipes(p, i, clipbook_render::quadro(p, i, t))).collect();
        Some((cel.imagem(), cel.simbolos.iter().map(parada).collect(), clipes))
    };
    p.camadas.iter().enumerate().map(|(k, c)| if c.visivel && (c.opacidade > 0.0 || c.mascara.is_some()) { da_camada(k) } else { None }.unwrap_or_default()).collect()
}

/// Tamanho de saída: cabe em `maximo` (lado maior) e é par (exigência do H.264).
pub fn tamanho_saida(p: &Projeto, maximo: u32) -> (u32, u32) {
    let (w, h) = (p.largura.max(1), p.altura.max(1));
    let escala = (maximo as f64 / w.max(h) as f64).min(1.0);
    let par = |v: f64| ((v.round() as u32).max(2) / 2) * 2;
    (par(w as f64 * escala), par(h as f64 * escala))
}

/// Um pedaço do vídeo em que nada muda.
#[derive(Clone, Debug, PartialEq)]
pub struct Trecho {
    pub frame: u32,
    /// Instante das camadas Tweening, de `frame` até antes do próximo.
    pub instante: f64,
    pub pose: Pose,
    /// Duração, em quadros do vídeo.
    pub dura: u32,
}

/// Alguma camada Tweening que aparece anda entre dois frames?
fn tem_tween_liso(p: &Projeto) -> bool {
    p.camadas.iter().any(|c| c.visivel && c.tween.as_ref().is_some_and(|t| t.anda_entre(0.0, p.duracao() as f64)))
}

/// Quadros por segundo do vídeo: os do projeto ou, com algo liso em algum trecho (a câmera ou uma
/// camada Tweening), perto de 60
/// (o GIF não chega lá: fica no dobro).
pub fn fps_do_video(p: &Projeto, gif: bool) -> u32 {
    let fps = p.fps.max(1) as u32;
    let lisa = p.camera_ligada().is_some_and(|c| c.tem_lisa(p.duracao())) || tem_tween_liso(p);
    match (lisa, gif) {
        (false, _) => fps,
        (true, true) => if fps <= 25 { fps * 2 } else { fps },
        (true, false) => fps_liso(p.fps),
    }
}

/// O vídeo inteiro, em trechos iguais. `fps` é múltiplo do fps do projeto.
pub fn trechos(p: &Projeto, fps: u32) -> Vec<Trecho> {
    let passos = (fps / p.fps.max(1) as u32).max(1);
    let canvas = Pose::do_canvas(p.largura, p.altura);
    let mut out: Vec<Trecho> = Vec::new();
    let (exato, tween) = (fps != fps_liso(p.fps), p.camadas.iter().any(|c| c.tweening()));
    let mut ultima = None;
    let (mut frame, mut instante) = (0, 0.0);
    for f in 0..p.duracao() {
        for k in 0..passos {
            let t = f as f64 + k as f64 / passos as f64;
            // sem camada Tweening, os desenhos só mudam de um frame para o outro
            let mut igual = k > 0;
            if k == 0 || tween {
                let a = assinatura(p, t, exato);
                igual = ultima.as_ref() == Some(&a);
                ultima = Some(a);
            }
            if !igual {
                (frame, instante) = (f, t);
            }
            let pose = p.camera_ligada().map_or(canvas, |c| if exato { c.em(t) } else { c.no_ritmo(t, p.fps) });
            match out.last_mut().filter(|t| t.pose == pose && igual) {
                Some(t) => t.dura += 1,
                None => out.push(Trecho { frame, instante, pose, dura: 1 }),
            }
        }
    }
    out
}

/// Chama `f(duração, pixels)` em cada trecho. Os que mostram o mesmo frame de vários lugares saem
/// de uma cena montada uma vez só.
fn filme(p: &Projeto, exato: bool, lista: &[Trecho], w: u32, h: u32, f: &mut dyn FnMut(usize, u32, Vec<u8>) -> Result<(), Erro>) -> Result<(), Erro> {
    let cache = Cache::default();
    let mut i = 0;
    while i < lista.len() {
        let n = lista[i..].iter().take_while(|t| t.instante == lista[i].instante).count();
        let poses: Vec<Pose> = lista[i..i + n].iter().map(|t| t.pose).collect();
        let (mut k, mut r) = (i, Ok(()));
        filmar(&Cena { cache: Some(&cache), instante: lista[i].instante, exato, ..Cena::simples(p, lista[i].frame) }, &poses, w, h, &mut |px| {
            r = f(k, lista[k].dura, px);
            k += 1;
            r.is_ok()
        });
        r?;
        i += n;
    }
    Ok(())
}

// ------------------------------------------------------------------ GIF

/// GIF animado em loop. `maximo` é o lado maior em pixels (ex.: 480).
pub fn exportar_gif(p: &Projeto, maximo: u32, progresso: Progresso) -> Result<Vec<u8>, Erro> {
    let (w, h) = tamanho_saida(p, maximo);
    let mut saida = Vec::new();
    {
        let mut enc = gif::Encoder::new(&mut saida, w as u16, h as u16, &[])?;
        enc.set_repeat(gif::Repeat::Infinite)?;
        let fps = fps_do_video(p, true);
        let lista = trechos(p, fps);
        let n = lista.len().max(1);
        let mut t = 0u32;
        filme(p, fps != fps_liso(p.fps), &lista, w, h, &mut |i, dur, mut px| {
            if !progresso(i as f32 / n as f32) {
                return Err(Erro::Cancelado);
            }
            bordas_duras(&mut px);
            let mut fr = gif::Frame::from_rgba_speed(w as u16, h as u16, &mut px, 10);
            // quadros com partes transparentes trocam inteiros (senão o de antes aparece por baixo)
            fr.dispose = gif::DisposalMethod::Background;
            // Atraso em centésimos, arredondado pelo tempo acumulado (não deriva).
            let centesimos = |q: u32| (q as f64 / fps as f64 * 100.0).round() as i64;
            fr.delay = (centesimos(t + dur) - centesimos(t)).clamp(2, u16::MAX as i64) as u16;
            t += dur;
            Ok(enc.write_frame(&fr)?)
        })?;
    }
    progresso(1.0);
    Ok(saida)
}

/// O GIF só tem pixel inteiro ou transparente: o que é meio transparente vira um ou outro.
pub fn bordas_duras(px: &mut [u8]) {
    for c in px.chunks_exact_mut(4) {
        if c[3] < 128 {
            c.copy_from_slice(&[0, 0, 0, 0]);
        } else {
            c[3] = 255;
        }
    }
}

/// O MP4 não guarda transparência: o que não tem fundo sai branco.
pub fn sobre_branco(mut px: Vec<u8>) -> Vec<u8> {
    for c in px.chunks_exact_mut(4) {
        if c[3] < 255 {
            let a = c[3] as u32;
            for k in 0..3 {
                c[k] = ((c[k] as u32 * a + 255 * (255 - a) + 127) / 255) as u8;
            }
            c[3] = 255;
        }
    }
    px
}

// ------------------------------------------------------------------ imagens PNG

/// Uma imagem PNG por frame, num .zip (`nome_001.png`, `nome_002.png`…). O que não tem fundo
/// fica transparente, com as bordas macias.
pub fn exportar_png(p: &Projeto, maximo: u32, progresso: Progresso) -> Result<Vec<u8>, Erro> {
    let (w, h) = tamanho_saida_png(p, maximo);
    let canvas = Pose::do_canvas(p.largura, p.altura);
    let cache = Cache::default();
    let n = p.duracao().max(1);
    let casas = n.to_string().len().max(3);
    let nome = nome_de_arquivo(&p.nome);
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    // o PNG já vem comprimido
    let guardar = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for f in 0..n {
        if !progresso(f as f32 / n as f32) {
            return Err(Erro::Cancelado);
        }
        let pose = p.camera_ligada().map_or(canvas, |c| c.em(f as f64));
        let mut px = None;
        filmar(&Cena { cache: Some(&cache), ..Cena::simples(p, f) }, &[pose], w, h, &mut |q| {
            px = Some(q);
            true
        });
        let px = px.unwrap_or_else(|| vec![0; (w * h * 4) as usize]);
        let mut png = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut png, w, h);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header()?.write_image_data(&px)?;
        }
        z.start_file(format!("{nome}_{:0casas$}.png", f + 1), guardar)?;
        std::io::Write::write_all(&mut z, &png)?;
    }
    let bytes = z.finish()?.into_inner();
    progresso(1.0);
    Ok(bytes)
}

/// Como o do vídeo, mas sem precisar ser par.
pub fn tamanho_saida_png(p: &Projeto, maximo: u32) -> (u32, u32) {
    let (w, h) = (p.largura.max(1), p.altura.max(1));
    let escala = (maximo as f64 / w.max(h) as f64).min(1.0);
    (((w as f64 * escala).round() as u32).max(1), ((h as f64 * escala).round() as u32).max(1))
}

/// Nome do projeto que serve de nome de arquivo em qualquer sistema.
pub fn nome_de_arquivo(nome: &str) -> String {
    let s: String = nome.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    let s = s.trim_matches('_').to_string();
    if s.is_empty() { "frame".into() } else { s }
}

// ------------------------------------------------------------------ áudio

/// Mixa todas as faixas do projeto pela duração da animação (i16 estéreo, 44,1 kHz).
pub fn mixar_projeto(p: &Projeto) -> Option<Vec<i16>> {
    let faixas: Vec<_> = p.audios.iter().filter(|f| !f.mudo && f.volume > 0.0).cloned().collect();
    if faixas.is_empty() {
        return None;
    }
    let mut sons: HashMap<String, Arc<Som>> = HashMap::new();
    for f in &faixas {
        if sons.contains_key(&f.arquivo) {
            continue;
        }
        let bytes = p.arquivos_audio.get(&f.arquivo)?;
        let ext = f.arquivo.rsplit('.').next();
        if let Ok(s) = decodificar(bytes, ext) {
            sons.insert(f.arquivo.clone(), Arc::new(reamostrar(&s, TAXA_AUDIO)));
        }
    }
    if sons.is_empty() {
        return None;
    }
    let n = (p.duracao_segundos() * TAXA_AUDIO as f64).round() as usize;
    let mut mix = vec![0f32; n * 2];
    mixar(&faixas, &sons, TAXA_AUDIO, 0.0, &mut mix);
    Some(mix.iter().map(|v| (v * 32767.0) as i16).collect())
}

// ------------------------------------------------------------------ MP4

/// Divide um fluxo Annex B (00 00 01 / 00 00 00 01) em NALs.
fn nals(annexb: &[u8]) -> Vec<&[u8]> {
    let mut inicios = Vec::new();
    let mut i = 0;
    while i + 3 <= annexb.len() {
        if annexb[i] == 0 && annexb[i + 1] == 0 && annexb[i + 2] == 1 {
            inicios.push(i + 3);
            i += 3;
        } else {
            i += 1;
        }
    }
    let mut out = Vec::new();
    for (k, &ini) in inicios.iter().enumerate() {
        let mut fim = inicios.get(k + 1).map(|&p| p - 3).unwrap_or(annexb.len());
        while fim > ini && annexb[fim - 1] == 0 {
            fim -= 1; // zero extra do código de início de 4 bytes
        }
        if fim > ini {
            out.push(&annexb[ini..fim]);
        }
    }
    out
}

/// Vídeo MP4. `aac = None` gera o vídeo sem som.
/// Devolve os bytes e um aviso (se o som ficou de fora).
pub fn exportar_mp4(p: &Projeto, maximo: u32, aac: Option<CodificadorAac>, progresso: Progresso) -> Result<(Vec<u8>, Option<String>), Erro> {
    use openh264::encoder::{BitRate, Encoder, EncoderConfig, FrameRate, IntraFramePeriod, RateControlMode, UsageType};
    use openh264::formats::{RgbaSliceU8, YUVBuffer};
    use openh264::OpenH264API;

    let (w, h) = tamanho_saida(p, maximo);
    let fps = fps_do_video(p, false);
    // Quadros muito longos são repetidos a cada 1 s: os players e as redes
    // sociais lidam melhor, e dá para pular no vídeo.
    let lista: Vec<Trecho> = trechos(p, fps)
        .into_iter()
        .flat_map(|t| (0..t.dura).step_by(fps as usize).map(move |k| Trecho { dura: (t.dura - k).min(fps), ..t.clone() }))
        .collect();

    // Áudio primeiro (rápido), para saber se vai ter faixa.
    let mut aviso = None;
    let mut quadros_aac: Vec<Vec<u8>> = Vec::new();
    if let Some(pcm) = mixar_projeto(p) {
        match aac {
            Some(cod) => match cod(&pcm) {
                Ok(q) => quadros_aac = q,
                Err(e) => aviso = Some(duas!("o vídeo saiu sem som ({e})", "the video came out without sound ({e})")),
            },
            None => aviso = Some(duas!("o vídeo saiu sem som (não há codificador AAC neste aparelho)", "the video came out without sound (this device has no AAC encoder)")),
        }
    }

    // entre dois quadros da câmera lisa muda pouca coisa: não precisa de 5 vezes mais bits
    let ritmo = (p.fps.max(12) as f32).max(fps as f32 * 0.5);
    let maximo_bits = if fps > p.fps as u32 { 14_000_000.0 } else { 8_000_000.0 };
    let bits = ((w * h) as f32 * ritmo * 0.25).clamp(1_000_000.0, maximo_bits) as u32;
    let entre_chaves = if fps > p.fps as u32 { fps as usize } else { 24 };
    let cfg = EncoderConfig::new()
        .max_frame_rate(FrameRate::from_hz(fps as f32))
        .bitrate(BitRate::from_bps(bits))
        .rate_control_mode(RateControlMode::Quality)
        .usage_type(UsageType::ScreenContentRealTime)
        .skip_frames(false)
        .intra_frame_period(IntraFramePeriod::from_num_frames(fps * 2));
    let mut enc = Encoder::with_api_config(OpenH264API::from_source(), cfg)?;
    let mut yuv = YUVBuffer::new(w as usize, h as usize);

    // Codifica cada trecho de frames iguais uma vez só (duração = exposição).
    let mut amostras: Vec<(Vec<u8>, u32, bool)> = Vec::new();
    let (mut sps, mut pps) = (None::<Vec<u8>>, None::<Vec<u8>>);
    let n = lista.len().max(1);
    filme(p, false, &lista, w, h, &mut |i, dur, px| {
        if !progresso(i as f32 / n as f32 * 0.95) {
            return Err(Erro::Cancelado);
        }
        let px = sobre_branco(px);
        yuv.read_rgba8(RgbaSliceU8::new(&px, (w as usize, h as usize)));
        // Força um quadro-chave de tempos em tempos (para o vídeo poder ser pulado).
        if i % entre_chaves == 0 {
            enc.force_intra_frame();
        }
        let fluxo = enc.encode(&yuv)?.to_vec();
        let mut corpo = Vec::new();
        let mut chave = false;
        for nal in nals(&fluxo) {
            match nal[0] & 0x1F {
                7 => sps = Some(nal.to_vec()),
                8 => pps = Some(nal.to_vec()),
                9 => {}
                t => {
                    chave |= t == 5;
                    corpo.extend_from_slice(&(nal.len() as u32).to_be_bytes());
                    corpo.extend_from_slice(nal);
                }
            }
        }
        if corpo.is_empty() {
            // O codificador pulou o quadro: estica o anterior.
            if let Some(ult) = amostras.last_mut() {
                ult.1 += dur;
            }
            return Ok(());
        }
        amostras.push((corpo, dur, chave));
        Ok(())
    })?;
    let (Some(sps), Some(pps)) = (sps, pps) else { return Err(Erro::Outro(duas!("o codificador de vídeo não gerou cabeçalhos", "the video encoder produced no headers"))) };

    let cfg = mp4::Mp4Config {
        major_brand: "isom".parse()?,
        minor_version: 512,
        compatible_brands: vec!["isom".parse()?, "iso2".parse()?, "avc1".parse()?, "mp41".parse()?],
        timescale: 1000,
    };
    let mut mux = mp4::Mp4Writer::write_start(Cursor::new(Vec::new()), &cfg)?;
    mux.add_track(&mp4::TrackConfig {
        track_type: mp4::TrackType::Video,
        timescale: fps,
        language: "und".into(),
        media_conf: mp4::MediaConfig::AvcConfig(mp4::AvcConfig { width: w as u16, height: h as u16, seq_param_set: sps, pic_param_set: pps }),
    })?;
    let com_som = !quadros_aac.is_empty();
    if com_som {
        mux.add_track(&mp4::TrackConfig {
            track_type: mp4::TrackType::Audio,
            timescale: TAXA_AUDIO,
            language: "und".into(),
            media_conf: mp4::MediaConfig::AacConfig(mp4::AacConfig {
                bitrate: 128_000,
                profile: mp4::AudioObjectType::AacLowComplexity,
                freq_index: mp4::SampleFreqIndex::Freq44100,
                chan_conf: mp4::ChannelConfig::Stereo,
            }),
        })?;
    }
    let mut t = 0u64;
    for (bytes, dur, chave) in amostras {
        mux.write_sample(1, &mp4::Mp4Sample { start_time: t, duration: dur, rendering_offset: 0, is_sync: chave, bytes: bytes.into() })?;
        t += dur as u64;
    }
    if com_som {
        // Não deixa o som passar do fim do vídeo.
        let limite = (p.duracao_segundos() * TAXA_AUDIO as f64) as u64;
        let mut ta = 0u64;
        for q in quadros_aac {
            if ta >= limite {
                break;
            }
            mux.write_sample(2, &mp4::Mp4Sample { start_time: ta, duration: 1024, rendering_offset: 0, is_sync: true, bytes: q.into() })?;
            ta += 1024;
        }
    }
    mux.write_end()?;
    progresso(1.0);
    Ok((mux.into_writer().into_inner(), aviso))
}

/// Separa um fluxo ADTS em quadros AAC crus.
pub fn quadros_adts(mut b: &[u8]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    while b.len() >= 7 && b[0] == 0xFF && b[1] & 0xF0 == 0xF0 {
        let protecao_ausente = b[1] & 1 == 1;
        let cab = if protecao_ausente { 7 } else { 9 };
        let tam = (((b[3] & 0x03) as usize) << 11) | ((b[4] as usize) << 3) | ((b[5] as usize) >> 5);
        if tam < cab || tam > b.len() {
            break;
        }
        out.push(b[cab..tam].to_vec());
        b = &b[tam..];
    }
    out
}

/// Codificador AAC do PC: usa o `ffmpeg` instalado (só para desenvolvimento).
#[cfg(not(target_os = "android"))]
pub fn aac_ffmpeg(pcm: &[i16]) -> Result<Vec<Vec<u8>>, String> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut filho = Command::new("ffmpeg")
        .args(["-v", "error", "-f", "s16le", "-ar", "44100", "-ac", "2", "-i", "-", "-c:a", "aac", "-b:a", "128k", "-f", "adts", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| duas!("ffmpeg não encontrado", "ffmpeg not found"))?;
    let bytes: Vec<u8> = pcm.iter().flat_map(|v| v.to_le_bytes()).collect();
    let mut entrada = filho.stdin.take().unwrap();
    let escritor = std::thread::spawn(move || entrada.write_all(&bytes));
    let saida = filho.wait_with_output().map_err(|e| e.to_string())?;
    let _ = escritor.join();
    let q = quadros_adts(&saida.stdout);
    if q.is_empty() { Err(duas!("ffmpeg não gerou áudio", "ffmpeg produced no audio")) } else { Ok(q) }
}

#[cfg(test)]
mod testes {
    use super::*;
    use clipbook_nucleo::Projeto;

    fn projeto_teste() -> Projeto {
        let mut p = Projeto::novo("t", 64, 48, 12);
        p.camadas[0].celulas[0].exposicao = 3;
        let id = p.garantir_desenho(0, 0);
        let d = p.desenhos.get_mut(&id).unwrap();
        for k in 0..500 {
            d.por(k % 64, k / 64, [200, 30, 30, 255]);
        }
        p.camadas[0].celulas.push(clipbook_nucleo::Celula::vazia(2));
        p
    }

    /// Trechos sem a câmera: (frame, quantos).
    fn simples(p: &Projeto) -> Vec<(u32, u32)> {
        assert_eq!(fps_do_video(p, false), p.fps as u32);
        trechos(p, p.fps as u32).iter().map(|t| (t.frame, t.dura)).collect()
    }

    fn quadro(p: &Projeto, f: u32, w: u32, h: u32, cache: &Cache) -> Vec<u8> {
        clipbook_render::quadro_final(&Cena { cache: Some(cache), ..Cena::simples(p, f) }, w, h)
    }

    /// Uma imagem por frame; com o Background desligado, transparente com bordas macias.
    #[test]
    fn imagens_png_uma_por_frame_e_transparentes() {
        let mut p = projeto_teste();
        p.nome = "Meu filme!".into();
        p.garantir_background();
        p.camadas[0].celulas[0].fundo = Some(clipbook_nucleo::PedacoFundo { visivel: false, ..Default::default() });
        let zip = exportar_png(&p, 64, &mut |_| true).unwrap();
        let mut z = zip::ZipArchive::new(Cursor::new(zip)).unwrap();
        let nomes: Vec<String> = z.file_names().map(|n| n.unwrap().to_string()).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
        assert_eq!(nomes, ["Meu_filme_001.png", "Meu_filme_002.png", "Meu_filme_003.png", "Meu_filme_004.png", "Meu_filme_005.png"]);
        let mut png = Vec::new();
        std::io::Read::read_to_end(&mut z.by_name("Meu_filme_001.png").unwrap(), &mut png).unwrap();
        let mut dec = png::Decoder::new(Cursor::new(png)).read_info().unwrap();
        let mut px = vec![0; dec.output_buffer_size().unwrap()];
        dec.next_frame(&mut px).unwrap();
        assert_eq!(&px[..4], &[200, 30, 30, 255], "o desenho");
        assert_eq!(px[(47 * 64 + 63) * 4 + 3], 0, "onde não tem desenho, transparente");
        // o mesmo quadro no MP4 sai branco, e no GIF sem meio-termo
        let mut v = vec![10, 20, 30, 0, 0, 0, 0, 128];
        assert_eq!(sobre_branco(v.clone()), [255, 255, 255, 255, 127, 127, 127, 255]);
        bordas_duras(&mut v);
        assert_eq!(v, [0, 0, 0, 0, 0, 0, 0, 255]);
    }

    #[test]
    fn junta_frames_iguais() {
        assert_eq!(simples(&projeto_teste()), vec![(0, 3), (3, 2)]);
    }

    /// 12 desenhos por segundo, a câmera a 60, e nada sai do tempo.
    #[test]
    fn camera_lisa_sai_a_60_e_os_desenhos_continuam_a_12() {
        use clipbook_nucleo::{Camera, Celula, FpsDaCamera};
        let mut p = projeto_teste();
        // cada frame, um quadrado num lugar: o desenho muda a cada frame
        p.camadas[0].celulas.clear();
        for k in 0..6 {
            let mut d = p.desenho_vazio();
            (0..400).for_each(|i| d.por(20 + k * 4 + i % 20, 10 + i / 20, [200, 30, 30, 255]));
            let id = p.adicionar_desenho(d);
            p.camadas[0].celulas.push(Celula::com(id, 1));
        }
        let mut c = Camera { fps: FpsDaCamera::Sessenta, ..Camera::nova(64, 48) };
        let canvas = c.chaves[0].pose;
        c.por(4, Pose { c: [72.0, 24.0], ..canvas });
        p.camera = Some(c);
        assert_eq!((fps_do_video(&p, false), fps_do_video(&p, true)), (60, 24));
        let lista = trechos(&p, 60);
        assert_eq!(lista.iter().map(|t| t.dura).sum::<u32>(), 30, "meio segundo, como sem câmera");
        // os desenhos trocam nos mesmos instantes de antes; a câmera anda em todos os quadros
        let mut t = 0;
        for x in &lista {
            assert_eq!(x.frame, t / 5);
            assert!((x.pose.c[0] - (32.0 + (t as f64 * 2.0).min(40.0))).abs() < 1e-9);
            t += x.dura;
        }
        assert_eq!(lista.len(), 20 + 2, "depois do último keyframe, um trecho por desenho");
        // cada quadro mostra o que a câmera vê naquele lugar
        let cache = Cache::default();
        filme(&p, false, &lista, 64, 48, &mut |i, _, px| {
            let r = p.canvas().mover([lista[i].pose.c[0].round() as i32 - 32, 0]);
            let certo = clipbook_render::compor_regiao(&Cena { cache: Some(&cache), ..Cena::simples(&p, lista[i].frame) }, &r);
            assert!(px.iter().zip(&certo).all(|(a, b)| a.abs_diff(*b) <= 1), "quadro {i}");
            Ok(())
        })
        .unwrap();
        let (mp4, _) = exportar_mp4(&p, 480, None, &mut |_| true).unwrap();
        let leitor = mp4::Mp4Reader::read_header(Cursor::new(&mp4), mp4.len() as u64).unwrap();
        let faixa = leitor.tracks().values().next().unwrap();
        assert_eq!((faixa.timescale(), faixa.duration().as_millis()), (60, 500));
        assert!(exportar_gif(&p, 480, &mut |_| true).is_ok());
        // andando junto com os desenhos, ou desligada, o vídeo fica no fps do projeto
        p.camera.as_mut().unwrap().chaves[0].junto = true;
        assert_eq!((fps_do_video(&p, false), trechos(&p, 12).len()), (12, 6));
        p.camera.as_mut().unwrap().chaves[0].junto = false;
        // a 30, cada lugar dura dois quadros; no fps do projeto, ela só muda com os desenhos
        p.camera.as_mut().unwrap().fps = FpsDaCamera::Trinta;
        assert_eq!((fps_do_video(&p, false), fps_do_video(&p, true)), (60, 24));
        let lista = trechos(&p, 60);
        assert_eq!(lista.iter().map(|t| t.dura).sum::<u32>(), 30);
        let mut t = 0;
        for x in &lista {
            assert!((x.pose.c[0] - (32.0 + ((t / 2 * 2) as f64 * 2.0).min(40.0))).abs() < 1e-6, "{t}: {x:?}");
            t += x.dura;
        }
        p.camera.as_mut().unwrap().fps = FpsDaCamera::Projeto;
        assert_eq!((fps_do_video(&p, false), fps_do_video(&p, true), trechos(&p, 12).len()), (12, 12, 6));
        // mesmo num vídeo a 60 (por causa de uma camada Tweening), ela espera o desenho
        assert!(trechos(&p, 60).iter().all(|t| t.dura == 5));
        p.camera.as_mut().unwrap().fps = FpsDaCamera::Sessenta;
        p.camera.as_mut().unwrap().ligada = false;
        assert_eq!((fps_do_video(&p, false), trechos(&p, 12).len()), (12, 6));
    }

    /// Uma camada Tweening a 60 sai a 60; a 30, cada passo dura dois quadros; o GIF sai no dobro.
    #[test]
    fn tweening_sai_no_ritmo_dela() {
        use clipbook_nucleo::{Celula, Tween};
        let mut p = projeto_teste();
        let mut d = p.desenho_vazio();
        (0..100).for_each(|i| d.por(10 + i % 10, 10 + i / 10, [0, 0, 200, 255]));
        let d = p.adicionar_desenho(d);
        let camadas = p.camada_de_um_frame(Celula::com(d, 1));
        let s = p.adicionar_simbolo("x", camadas);
        let i = Instancia::nova(s, p.centro_do_simbolo(s));
        let t = p.nova_tweening(0, i.clone(), 0.0);
        assert_eq!(fps_do_video(&p, false), 12, "parada, nada muda");
        p.por_no_tween(t, 4.0, &Instancia { p: [i.p[0] + 40.0, i.p[1]], ..i });
        p.camadas[t].tween.as_mut().unwrap().chaves[0].tween = Some(Tween::default());
        assert_eq!((fps_do_video(&p, false), fps_do_video(&p, true)), (60, 24));
        let lista = trechos(&p, 60);
        assert_eq!(lista.iter().map(|t| t.dura).sum::<u32>(), p.duracao() * 5);
        assert!(lista[..20].iter().all(|t| t.dura == 1), "{lista:?}");
        assert_eq!(trechos(&p, 24).len(), 8 + 1);
        // o quadro é o mesmo que o play mostra naquele instante
        filme(&p, false, &lista, 64, 48, &mut |i, _, px| {
            let certo = clipbook_render::compor(&Cena { instante: lista[i].instante, ..Cena::simples(&p, lista[i].frame) });
            assert!(px == certo, "quadro {i}");
            Ok(())
        })
        .unwrap();
        p.camadas[t].tween.as_mut().unwrap().suavidade = 30;
        assert!(trechos(&p, 60).len() < lista.len());
        assert!(exportar_mp4(&p, 320, None, &mut |_| true).is_ok() && exportar_gif(&p, 320, &mut |_| true).is_ok());
    }

    #[test]
    fn gif_tem_dois_quadros_com_atrasos_certos() {
        let gif = exportar_gif(&projeto_teste(), 480, &mut |_| true).unwrap();
        let mut d = gif::DecodeOptions::new().read_info(Cursor::new(&gif)).unwrap();
        let mut atrasos = Vec::new();
        while let Some(f) = d.read_next_frame().unwrap() {
            atrasos.push(f.delay);
        }
        // 3 frames a 12 fps = 25 cs; 2 frames = 17 cs (arredondado pelo acumulado)
        assert_eq!(atrasos, vec![25, 17]);
    }

    #[test]
    fn mp4_sem_som() {
        let (mp4, aviso) = exportar_mp4(&projeto_teste(), 480, None, &mut |_| true).unwrap();
        assert!(aviso.is_none());
        let leitor = mp4::Mp4Reader::read_header(Cursor::new(&mp4), mp4.len() as u64).unwrap();
        let faixa = leitor.tracks().values().next().unwrap();
        assert_eq!((faixa.width(), faixa.height()), (64, 48));
        assert_eq!(faixa.sample_count(), 2);
    }

    /// O vídeo tem um quadro por frame do Inbetween e o som de um áudio dividido é igual ao inteiro.
    #[test]
    fn inbetween_e_audio_dividido_no_mp4() {
        use clipbook_nucleo::{dividir_audio, Movimento, PontoCaminho};
        let mut p = projeto_teste();
        let b = p.adicionar_desenho(p.desenhos[&p.camadas[0].celulas[0].desenho.unwrap()].deslocado([0, 20]));
        p.camadas[0].celulas.push(clipbook_nucleo::Celula::com(b, 1));
        let ponto = |p: &Projeto, i| PontoCaminho::em(p.centro_da_celula(0, i).unwrap());
        let m = Movimento { id: 99, pontos: vec![ponto(&p, 0), ponto(&p, 2)], velocidade: [0.42, 0.0, 0.58, 1.0], giro: Default::default(), ..Movimento::vazio() };
        p.criar_movimento(0, 0, 2, m, 4);
        assert_eq!(simples(&p), vec![(0, 3), (3, 1), (4, 1), (5, 1), (6, 1), (7, 1)]);
        let (mp4, _) = exportar_mp4(&p, 480, None, &mut |_| true).unwrap();
        let leitor = mp4::Mp4Reader::read_header(Cursor::new(&mp4), mp4.len() as u64).unwrap();
        assert_eq!(leitor.tracks().values().next().unwrap().sample_count(), 6);

        let pcm: Vec<u8> = (0..22050i32).flat_map(|i| (((i * 37) % 9000 - 4500) as i16).to_le_bytes()).collect();
        let mut wav = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
        wav[4..8].copy_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
        wav.extend(44100u32.to_le_bytes());
        wav.extend(88200u32.to_le_bytes());
        wav.extend([2, 0, 16, 0]);
        wav.extend(b"data");
        wav.extend((pcm.len() as u32).to_le_bytes());
        wav.extend(pcm);
        p.adicionar_audio("a", "wav", wav, 0.05, 0.5);
        let inteiro = mixar_projeto(&p).unwrap();
        assert!(inteiro.iter().any(|&v| v != 0));
        assert!(dividir_audio(&mut p.audios, 0, 3.0 / 12.0));
        assert!(mixar_projeto(&p).unwrap() == inteiro);
    }

    #[test]
    fn separa_adts() {
        let mut b = vec![0xFF, 0xF1, 0x50, 0x80, 0x01, 0x3F, 0xFC];
        b[3] = 0x80;
        // tamanho 10 (7 de cabeçalho + 3 de dados)
        b[4] = (10 >> 3) as u8;
        b[5] = ((10 & 7) << 5) as u8 | 0x1F;
        b.extend_from_slice(&[1, 2, 3]);
        assert_eq!(quadros_adts(&b), vec![vec![1, 2, 3]]);
    }

    #[test]
    fn animacao_de_dentro_do_symbol_vai_para_o_video() {
        let mut p = projeto_teste();
        let (w, h) = (p.largura, p.altura);
        let ids: Vec<_> = (0..2)
            .map(|k| {
                let mut d = clipbook_nucleo::Desenho::vazio(w, h);
                for y in 10..40 {
                    for x in 10 + k * 20..20 + k * 20 {
                        d.por(x.min(w as i32 - 1), y.min(h as i32 - 1), [255, 0, 0, 255]);
                    }
                }
                p.adicionar_desenho(d)
            })
            .collect();
        let mut camadas = p.camada_de_um_frame(clipbook_nucleo::Celula::com(ids[0], 1));
        camadas[0].celulas.push(clipbook_nucleo::Celula::com(ids[1], 1));
        let s = p.adicionar_simbolo("pisca", camadas);
        let i = Instancia { rot: 20.0, ..Instancia::nova(s, p.centro_do_simbolo(s)) };
        p.camadas.truncate(1);
        p.camadas[0].celulas = vec![clipbook_nucleo::Celula { simbolos: vec![i], ..clipbook_nucleo::Celula::vazia(6) }];
        p.camadas[0].lacos.clear();
        assert_eq!(simples(&p).len(), 6, "o frame é um só, mas por dentro anda");
        let cache = Cache::default();
        for f in 0..6 {
            assert_eq!(quadro(&p, f, w, h, &cache), clipbook_render::compor(&Cena::simples(&p, f)), "o vídeo é igual ao editor");
        }
        assert_ne!(quadro(&p, 0, w, h, &cache), quadro(&p, 1, w, h, &cache));
        // cor, filtros e presa em outra camada: o vídeo continua igual à tela
        let mut q = p.clone();
        let c = q.nova_camada();
        let mut pai = Instancia::nova(s, [30.0, 25.0]);
        (pai.cor.brilho, pai.cor.forca, pai.filtros.desfoque.ligado, pai.filtros.sombra.ligada) = (0.2, 0.5, true, true);
        q.camadas[c].celulas = vec![clipbook_nucleo::Celula { simbolos: vec![pai], ..clipbook_nucleo::Celula::vazia(6) }];
        let pai = q.identificar(c, 0, 0);
        assert!(q.prender(0, 0, Some(pai), 0.0));
        q.mexer_simbolos(c, 0, |v| v[0].rot = 40.0);
        q.camadas[0].celulas[0].simbolos[0].filtros.brilho.ligado = true;
        let cache = Cache::default();
        for f in 0..6 {
            assert_eq!(quadro(&q, f, w, h, &cache), clipbook_render::compor(&Cena::simples(&q, f)), "com filtros também");
        }
        p.camadas[0].celulas[0].simbolos[0].modo = ModoSimbolo::Parado;
        assert_eq!(simples(&p).len(), 1);
        assert!(exportar_mp4(&p, 320, None, &mut |_| true).is_ok());
    }
}
