//! Codificador AAC para a exportação de vídeo.
//!
//! Android: o codificador do próprio sistema (MediaCodec), presente em todo
//! aparelho. PC: o `ffmpeg`, se estiver instalado (só para desenvolvimento).

#[cfg(not(target_os = "android"))]
pub fn codificar(pcm: &[i16]) -> Result<Vec<Vec<u8>>, String> {
    clipbook_video::aac_ffmpeg(pcm)
}

#[cfg(target_os = "android")]
pub fn codificar(pcm: &[i16]) -> Result<Vec<Vec<u8>>, String> {
    use std::time::Duration;

    use ndk::media::media_codec::{DequeuedInputBufferResult, DequeuedOutputBufferInfoResult, MediaCodec, MediaCodecDirection};
    use ndk::media::media_format::MediaFormat;

    const FIM: u32 = 4; // BUFFER_FLAG_END_OF_STREAM
    const CONFIG: u32 = 2; // BUFFER_FLAG_CODEC_CONFIG
    let erro = |e: ndk::media_error::MediaError| format!("MediaCodec: {e}");

    let codec = MediaCodec::from_encoder_type("audio/mp4a-latm").ok_or(t!("o aparelho não tem codificador AAC"))?;
    let mut f = MediaFormat::new();
    f.set_str("mime", "audio/mp4a-latm");
    f.set_i32("sample-rate", clipbook_video::TAXA_AUDIO as i32);
    f.set_i32("channel-count", 2);
    f.set_i32("bitrate", 128_000);
    f.set_i32("aac-profile", 2); // AAC-LC
    f.set_i32("max-input-size", 16 * 1024);
    codec.configure(&f, None, MediaCodecDirection::Encoder).map_err(erro)?;
    codec.start().map_err(erro)?;

    let bytes: Vec<u8> = pcm.iter().flat_map(|v| v.to_le_bytes()).collect();
    let mut pos = 0usize;
    let mut fim_enviado = false;
    let mut saida = Vec::new();
    let espera = Duration::from_millis(5);
    let inicio = std::time::Instant::now();
    loop {
        if inicio.elapsed() > Duration::from_secs(120) {
            let _ = codec.stop();
            return Err(t!("o codificador AAC travou").into());
        }
        if !fim_enviado {
            if let DequeuedInputBufferResult::Buffer(mut b) = codec.dequeue_input_buffer(espera).map_err(erro)? {
                let buf = b.buffer_mut();
                let n = (buf.len().min(bytes.len() - pos)) / 4 * 4;
                for (d, s) in buf[..n].iter_mut().zip(&bytes[pos..pos + n]) {
                    d.write(*s);
                }
                let t = (pos / 4) as u64 * 1_000_000 / clipbook_video::TAXA_AUDIO as u64;
                if n == 0 {
                    codec.queue_input_buffer(b, 0, 0, t, FIM).map_err(erro)?;
                    fim_enviado = true;
                } else {
                    codec.queue_input_buffer(b, 0, n, t, 0).map_err(erro)?;
                    pos += n;
                }
            }
        }
        match codec.dequeue_output_buffer(espera).map_err(erro)? {
            DequeuedOutputBufferInfoResult::Buffer(o) => {
                let info = *o.info();
                let (ini, tam) = (info.offset().max(0) as usize, info.size().max(0) as usize);
                if info.flags() & CONFIG == 0 && tam > 0 {
                    if let Some(q) = o.buffer().get(ini..ini + tam) {
                        saida.push(q.to_vec());
                    }
                }
                codec.release_output_buffer(o, false).map_err(erro)?;
                if info.flags() & FIM != 0 {
                    break;
                }
            }
            _ => {}
        }
    }
    let _ = codec.stop();
    if saida.is_empty() { Err(t!("o codificador AAC não gerou áudio").into()) } else { Ok(saida) }
}
