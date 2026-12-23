//! Gravações do microfone: guardar em arquivo (AAC em ADTS ou WAV) e o rascunho que
//! salva o que já foi gravado enquanto a gravação ainda está acontecendo.

/// Índices de taxa do cabeçalho ADTS (ISO 14496-3).
const TAXAS_ADTS: [u32; 13] = [96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350];

/// Junta quadros AAC-LC crus num fluxo ADTS (o formato `.aac`, que o decodificador lê).
pub fn adts(quadros: &[Vec<u8>], taxa: u32, canais: u8) -> Option<Vec<u8>> {
    let indice = TAXAS_ADTS.iter().position(|&t| t == taxa)? as u8;
    let mut out = Vec::with_capacity(quadros.iter().map(|q| q.len() + 7).sum());
    for q in quadros {
        let tam = q.len() + 7;
        if tam >= 1 << 13 {
            return None;
        }
        // sem CRC; perfil 1 = AAC-LC
        out.extend_from_slice(&[
            0xFF,
            0xF1,
            (1 << 6) | (indice << 2) | ((canais >> 2) & 1),
            ((canais & 3) << 6) | ((tam >> 11) as u8 & 3),
            (tam >> 3) as u8,
            (((tam & 7) as u8) << 5) | 0x1F,
            0xFC,
        ]);
        out.extend_from_slice(q);
    }
    Some(out)
}

/// WAV de 16 bits, um canal (usado se não houver codificador AAC).
pub fn wav_mono(amostras: &[f32], taxa: u32) -> Vec<u8> {
    let dados = amostras.len() as u32 * 2;
    let mut w = Vec::with_capacity(44 + dados as usize);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + dados).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes()); // PCM
    w.extend_from_slice(&1u16.to_le_bytes()); // um canal
    w.extend_from_slice(&taxa.to_le_bytes());
    w.extend_from_slice(&(taxa * 2).to_le_bytes());
    w.extend_from_slice(&2u16.to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&dados.to_le_bytes());
    for v in amostras {
        w.extend_from_slice(&((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    w
}

/// Um canal em `taxa` → estéreo intercalado em 16 bits na taxa `para` (a entrada do AAC).
pub fn para_estereo_i16(amostras: &[f32], taxa: u32, para: u32) -> Vec<i16> {
    let som = crate::Som { taxa, amostras: amostras.iter().flat_map(|&v| [v, v]).collect() };
    crate::reamostrar(&som, para).amostras.iter().map(|v| (v.clamp(-1.0, 1.0) * 32767.0) as i16).collect()
}

/// Maior valor absoluto (0–1).
pub fn pico(amostras: &[f32]) -> f32 {
    amostras.iter().fold(0.0f32, |m, v| m.max(v.abs())).min(1.0)
}

// ------------------------------------------------------------ rascunho

const MARCA: &[u8; 8] = b"CBGRAV1\n";
/// Tamanho do cabeçalho do rascunho: marca, taxa, início (s), pista e 3 bytes livres.
pub const CABECALHO: usize = 24;

/// O que estava sendo gravado quando o app fechou.
#[derive(Clone, Debug, PartialEq)]
pub struct Rascunho {
    pub taxa: u32,
    pub inicio: f64,
    pub pista: u8,
    pub amostras: Vec<f32>,
}

/// Começo do arquivo de rascunho; as amostras (f32, um canal) vêm logo depois, aos poucos.
pub fn cabecalho_rascunho(taxa: u32, inicio: f64, pista: u8) -> Vec<u8> {
    let mut c = MARCA.to_vec();
    c.extend_from_slice(&taxa.to_le_bytes());
    c.extend_from_slice(&inicio.to_le_bytes());
    c.extend_from_slice(&[pista, 0, 0, 0]);
    c
}

/// Amostras em bytes, para juntar no fim do rascunho.
pub fn bytes_de_amostras(amostras: &[f32]) -> Vec<u8> {
    amostras.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// Lê um rascunho (um pedaço incompleto no fim é ignorado).
pub fn ler_rascunho(b: &[u8]) -> Option<Rascunho> {
    if b.len() < CABECALHO || &b[..8] != MARCA {
        return None;
    }
    let taxa = u32::from_le_bytes(b[8..12].try_into().ok()?);
    let inicio = f64::from_le_bytes(b[12..20].try_into().ok()?);
    if taxa == 0 || !inicio.is_finite() {
        return None;
    }
    let amostras = b[CABECALHO..].chunks_exact(4).map(|q| f32::from_le_bytes([q[0], q[1], q[2], q[3]])).collect();
    Some(Rascunho { taxa, inicio: inicio.max(0.0), pista: b[20], amostras })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn wav_mono_abre_de_novo() {
        let a: Vec<f32> = (0..8000).map(|i| (i as f32 * 0.05).sin() * 0.5).collect();
        let som = crate::decodificar(&wav_mono(&a, 16000), Some("wav")).unwrap();
        assert_eq!(som.taxa, 16000);
        assert!((som.duracao() - 0.5).abs() < 0.01);
    }

    #[test]
    fn rascunho_ida_e_volta() {
        let mut b = cabecalho_rascunho(48000, 1.25, 2);
        b.extend(bytes_de_amostras(&[0.5, -0.25, 1.0]));
        b.push(7); // pedaço incompleto: o app fechou no meio da escrita
        let r = ler_rascunho(&b).unwrap();
        assert_eq!(r, Rascunho { taxa: 48000, inicio: 1.25, pista: 2, amostras: vec![0.5, -0.25, 1.0] });
        assert!(ler_rascunho(b"qualquer coisa que nao e rascunho").is_none());
    }

    #[test]
    fn cabecalho_adts_tem_o_tamanho_certo() {
        let b = adts(&[vec![1, 2, 3], vec![4; 300]], 44100, 2).unwrap();
        assert_eq!(&b[..2], &[0xFF, 0xF1]);
        let tam = (((b[3] & 3) as usize) << 11) | ((b[4] as usize) << 3) | ((b[5] as usize) >> 5);
        assert_eq!(tam, 10);
        assert_eq!(b.len(), 10 + 307);
        assert!(adts(&[vec![0]], 12345, 2).is_none());
    }

    #[test]
    fn estereo_na_outra_taxa() {
        let v = para_estereo_i16(&[0.5; 480], 48000, 44100);
        assert!((v.len() as i32 - 441 * 2).abs() <= 2, "{}", v.len());
        assert!(v.iter().all(|&x| (x - 16383).abs() <= 1));
    }
}
