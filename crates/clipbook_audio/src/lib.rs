//! Áudio do ClipBook: decodificar, reamostrar, forma de onda e mixagem.
//!
//! Tudo em Rust puro (symphonia), igual no PC e no Android. O tocador (cpal)
//! fica no app; a exportação de vídeo usa a mesma [`mixar`].

pub mod gravacao;

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::Arc;

use clipbook_nucleo::{duas, FaixaAudio};
use symphonia::core::errors::Error as ErroSym;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::TrackType;
use symphonia::core::io::MediaSourceStream;

/// Som decodificado: estéreo intercalado (E, D, E, D...), em float.
#[derive(Clone, Debug, Default)]
pub struct Som {
    pub taxa: u32,
    pub amostras: Vec<f32>,
}

impl Som {
    /// Número de quadros (pares E/D).
    pub fn quadros(&self) -> usize {
        self.amostras.len() / 2
    }

    pub fn duracao(&self) -> f64 {
        self.quadros() as f64 / self.taxa.max(1) as f64
    }
}

fn sem_audio() -> String {
    duas!("o arquivo não tem áudio", "the file has no audio")
}

/// Decodifica m4a/aac, mp3, wav, ogg/vorbis ou flac.
pub fn decodificar(bytes: &[u8], extensao: Option<&str>) -> Result<Som, String> {
    let mss = MediaSourceStream::new(Box::new(Cursor::new(bytes.to_vec())), Default::default());
    let mut hint = Hint::new();
    if let Some(e) = extensao {
        hint.with_extension(e);
    }
    let mut formato = symphonia::default::get_probe()
        .probe(&hint, mss, Default::default(), Default::default())
        .map_err(|e| duas!("formato de áudio não reconhecido ({e})", "audio format not recognized ({e})"))?;
    let faixa = formato.default_track(TrackType::Audio).ok_or_else(sem_audio)?;
    let id = faixa.id;
    let params = faixa.codec_params.as_ref().and_then(|c| c.audio()).ok_or_else(sem_audio)?.clone();
    let mut decodificador = symphonia::default::get_codecs()
        .make_audio_decoder(&params, &Default::default())
        .map_err(|e| duas!("codec de áudio não suportado ({e})", "audio codec not supported ({e})"))?;

    let mut som = Som::default();
    let mut tmp: Vec<f32> = Vec::new();
    loop {
        let pacote = match formato.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(ErroSym::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(ErroSym::ResetRequired) => break,
            Err(e) => return Err(duas!("erro ao ler o áudio ({e})", "error reading the audio ({e})")),
        };
        if pacote.track_id != id {
            continue;
        }
        match decodificador.decode(&pacote) {
            Ok(buf) => {
                let canais = buf.spec().channels().count().max(1);
                som.taxa = buf.spec().rate();
                tmp.clear();
                buf.copy_to_vec_interleaved::<f32>(&mut tmp);
                for q in tmp.chunks_exact(canais) {
                    let (e, d) = if canais == 1 { (q[0], q[0]) } else { (q[0], q[1]) };
                    som.amostras.push(e);
                    som.amostras.push(d);
                }
            }
            // Pacote corrompido: pula e continua.
            Err(ErroSym::DecodeError(_)) => continue,
            Err(e) => return Err(duas!("erro ao decodificar ({e})", "error decoding ({e})")),
        }
    }
    if som.amostras.is_empty() || som.taxa == 0 {
        return Err(duas!("o áudio está vazio", "the audio is empty"));
    }
    Ok(som)
}

/// Muda a taxa de amostragem (interpolação linear: suficiente para trilha de animação).
pub fn reamostrar(som: &Som, taxa: u32) -> Som {
    if som.taxa == taxa || som.amostras.is_empty() {
        return Som { taxa, amostras: som.amostras.clone() };
    }
    let n = som.quadros();
    let razao = som.taxa as f64 / taxa as f64;
    let novos = ((n as f64) / razao).floor() as usize;
    let mut out = Vec::with_capacity(novos * 2);
    for i in 0..novos {
        let pos = i as f64 * razao;
        let a = pos.floor() as usize;
        let b = (a + 1).min(n - 1);
        let f = (pos - a as f64) as f32;
        for c in 0..2 {
            let va = som.amostras[a * 2 + c];
            let vb = som.amostras[b * 2 + c];
            out.push(va + (vb - va) * f);
        }
    }
    Som { taxa, amostras: out }
}

/// Picos (0–1) de `n` pedaços iguais entre `inicio` e `inicio + duracao` segundos.
pub fn picos(som: &Som, inicio: f64, duracao: f64, n: usize) -> Vec<f32> {
    let mut out = vec![0f32; n];
    if n == 0 || duracao <= 0.0 {
        return out;
    }
    let taxa = som.taxa as f64;
    for (k, pico) in out.iter_mut().enumerate() {
        let a = ((inicio + duracao * k as f64 / n as f64) * taxa).max(0.0) as usize;
        let b = (((inicio + duracao * (k + 1) as f64 / n as f64) * taxa) as usize).min(som.quadros());
        let mut m = 0f32;
        // amostra no máximo ~200 pontos por pedaço (rápido mesmo com músicas longas)
        let passo = ((b.saturating_sub(a)) / 200).max(1);
        let mut q = a;
        while q < b {
            m = m.max(som.amostras[q * 2].abs()).max(som.amostras[q * 2 + 1].abs());
            q += passo;
        }
        *pico = m.min(1.0);
    }
    out
}

/// Mixa as faixas em `saida` (estéreo intercalado na taxa `taxa`), começando no tempo `t0`.
/// Os sons em `sons` precisam já estar na mesma taxa (ver [`reamostrar`]).
pub fn mixar(faixas: &[FaixaAudio], sons: &HashMap<String, Arc<Som>>, taxa: u32, t0: f64, saida: &mut [f32]) {
    saida.fill(0.0);
    let n = (saida.len() / 2) as i64;
    let tx = taxa as f64;
    for f in faixas.iter().filter(|f| !f.mudo && f.volume > 0.0) {
        let Some(som) = sons.get(&f.arquivo).filter(|s| s.taxa == taxa) else { continue };
        // Dois pedaços do mesmo corte têm a mesma diferença corte − início e a mesma borda:
        // emendam amostra com amostra, sem buraco nem repetição.
        let desvio = ((f.corte - f.inicio + t0) * tx).round() as i64;
        let de = (((f.inicio - t0) * tx).round() as i64).max(0).max(-desvio);
        let ate = (((f.fim() - t0) * tx).round() as i64).min(n).min(som.quadros() as i64 - desvio);
        for i in de..ate {
            let q = (i + desvio) as usize;
            let o = i as usize * 2;
            saida[o] += som.amostras[q * 2] * f.volume;
            saida[o + 1] += som.amostras[q * 2 + 1] * f.volume;
        }
    }
    for s in saida.iter_mut() {
        *s = s.clamp(-1.0, 1.0);
    }
}

/// Extensão provável pelo conteúdo do arquivo (para ajudar o decodificador).
pub fn adivinhar_extensao(bytes: &[u8]) -> &'static str {
    match bytes {
        [_, _, _, _, b'f', b't', b'y', b'p', ..] => "m4a",
        [b'I', b'D', b'3', ..] | [0xFF, 0xFB | 0xF3 | 0xF2, ..] => "mp3",
        [b'R', b'I', b'F', b'F', ..] => "wav",
        [b'O', b'g', b'g', b'S', ..] => "ogg",
        [b'f', b'L', b'a', b'C', ..] => "flac",
        [0xFF, 0xF1 | 0xF9, ..] => "aac",
        _ => "bin",
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn wav_seno(taxa: u32, segundos: f32) -> Vec<u8> {
        let n = (taxa as f32 * segundos) as u32;
        let mut dados = Vec::new();
        for i in 0..n {
            let v = ((i as f32 / taxa as f32 * 440.0 * std::f32::consts::TAU).sin() * 16000.0) as i16;
            dados.extend_from_slice(&v.to_le_bytes());
        }
        let mut w = Vec::new();
        w.extend_from_slice(b"RIFF");
        w.extend_from_slice(&(36 + dados.len() as u32).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes()); // PCM
        w.extend_from_slice(&1u16.to_le_bytes()); // mono
        w.extend_from_slice(&taxa.to_le_bytes());
        w.extend_from_slice(&(taxa * 2).to_le_bytes());
        w.extend_from_slice(&2u16.to_le_bytes());
        w.extend_from_slice(&16u16.to_le_bytes());
        w.extend_from_slice(b"data");
        w.extend_from_slice(&(dados.len() as u32).to_le_bytes());
        w.extend_from_slice(&dados);
        w
    }

    #[test]
    fn decodifica_wav_e_reamostra() {
        let som = decodificar(&wav_seno(22050, 1.0), Some("wav")).unwrap();
        assert_eq!(som.taxa, 22050);
        assert!((som.duracao() - 1.0).abs() < 0.01);
        let r = reamostrar(&som, 48000);
        assert!((r.duracao() - 1.0).abs() < 0.01);
        let p = picos(&r, 0.0, 1.0, 10);
        assert!(p.iter().all(|&v| v > 0.4 && v <= 1.0), "{p:?}");
    }

    #[test]
    fn mixa_na_posicao_certa() {
        let som = Arc::new(Som { taxa: 10, amostras: vec![0.5; 40] }); // 2 s
        let mut sons = HashMap::new();
        sons.insert("a.wav".to_string(), som);
        let faixa = FaixaAudio { nome: "a".into(), arquivo: "a.wav".into(), inicio: 1.0, corte: 0.5, duracao: 1.0, volume: 1.0, mudo: false, pista: 0 };
        let mut out = vec![0f32; 60]; // 3 s
        mixar(&[faixa.clone()], &sons, 10, 0.0, &mut out);
        let ligados: Vec<usize> = (0..30).filter(|&i| out[i * 2] > 0.0).collect();
        assert_eq!(ligados.first(), Some(&10));
        assert_eq!(ligados.last(), Some(&19));
        mixar(&[FaixaAudio { mudo: true, ..faixa }], &sons, 10, 0.0, &mut out);
        assert!(out.iter().all(|&v| v == 0.0));
    }

    #[test]
    fn audio_dividido_toca_igual() {
        let som = reamostrar(&decodificar(&wav_seno(44100, 3.0), Some("wav")).unwrap(), 48000);
        let sons = HashMap::from([("a.wav".to_string(), Arc::new(som))]);
        let inteira = FaixaAudio { nome: "a".into(), arquivo: "a.wav".into(), inicio: 0.3333, corte: 0.1234, duracao: 2.5, volume: 0.8, mudo: false, pista: 0 };
        for fps in [12.0f64, 15.0, 24.0, 7.0] {
            let mut v = vec![inteira.clone()];
            for s in [0.8, 1.2, 2.1f64] {
                let i = v.len() - 1;
                assert!(clipbook_nucleo::dividir_audio(&mut v, i, (s * fps).round() / fps));
            }
            // em blocos, como a saída de som pede
            let (mut t, mut a, mut b) = (0.0, vec![0f32; 512 * 2], vec![0f32; 512 * 2]);
            while t < 3.0 {
                mixar(&[inteira.clone()], &sons, 48000, t, &mut a);
                mixar(&v, &sons, 48000, t, &mut b);
                assert!(a == b, "diferente em {t} s");
                t += 512.0 / 48000.0;
            }
        }
    }
}
