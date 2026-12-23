//! Trechos de áudio numa pista: dividir, achar lugar e resolver sobreposição.

use crate::FaixaAudio;

/// Arquivos de áudio diferentes num projeto.
pub const MAX_ARQUIVOS_AUDIO: usize = 8;
/// Trechos (pedaços) num projeto.
pub const MAX_TRECHOS: usize = 64;
/// Um trecho não fica menor que isto (s).
pub const TRECHO_MIN: f64 = 0.05;
/// Espaço deixado entre um áudio novo e os vizinhos (s), arredondado para frames.
const DISTANCIA: f64 = 0.25;
const FOLGA: f64 = 1e-6;

/// Quantos arquivos diferentes os trechos usam.
pub fn arquivos_usados(faixas: &[FaixaAudio]) -> usize {
    faixas.iter().map(|f| f.arquivo.as_str()).collect::<std::collections::BTreeSet<_>>().len()
}

/// Dá para cortar o trecho `i` no tempo `t`?
pub fn pode_dividir_audio(faixas: &[FaixaAudio], i: usize, t: f64) -> bool {
    faixas.len() < MAX_TRECHOS && faixas.get(i).is_some_and(|f| t >= f.inicio + TRECHO_MIN && t <= f.fim() - TRECHO_MIN)
}

/// Corta o trecho `i` em `t`. Os dois pedaços juntos tocam igual a antes.
/// O segundo pedaço entra logo depois do primeiro na lista.
pub fn dividir_audio(faixas: &mut Vec<FaixaAudio>, i: usize, t: f64) -> bool {
    if !pode_dividir_audio(faixas, i, t) {
        return false;
    }
    let mut b = faixas[i].clone();
    let a = &mut faixas[i];
    let antes = t - a.inicio;
    b.corte += antes;
    b.duracao -= antes;
    b.inicio = t;
    a.duracao = antes;
    faixas.insert(i + 1, b);
    true
}

/// O trecho `i` fica com o espaço dele: o que estiver embaixo, na mesma pista, é aparado,
/// partido em dois ou sai. Devolve o novo índice do trecho.
pub fn sobrepor(faixas: &mut Vec<FaixaAudio>, i: usize) -> usize {
    let dono = faixas[i].clone();
    let (de, ate) = (dono.inicio, dono.fim());
    let (mut saida, mut novo) = (Vec::with_capacity(faixas.len() + 1), 0);
    for (k, f) in faixas.drain(..).enumerate() {
        if k == i {
            novo = saida.len();
            saida.push(f);
            continue;
        }
        if f.pista != dono.pista || f.fim() <= de + FOLGA || f.inicio >= ate - FOLGA {
            saida.push(f);
            continue;
        }
        if de - f.inicio >= TRECHO_MIN {
            saida.push(FaixaAudio { duracao: de - f.inicio, ..f.clone() });
        }
        if f.fim() - ate >= TRECHO_MIN {
            saida.push(FaixaAudio { inicio: ate, corte: f.corte + ate - f.inicio, duracao: f.fim() - ate, ..f });
        }
    }
    *faixas = saida;
    novo
}

/// Onde um áudio novo de `duracao` entra na pista, sem cobrir nada: em `t`, se couber;
/// senão, no primeiro espaço depois dali, longe dos vizinhos.
pub fn lugar_livre(faixas: &[FaixaAudio], pista: u8, t: f64, duracao: f64, fps: u32) -> f64 {
    let fps = fps.max(1) as f64;
    let mut da_pista: Vec<(f64, f64)> = faixas.iter().filter(|f| f.pista == pista).map(|f| (f.inicio, f.fim())).collect();
    da_pista.sort_by(|a, b| a.0.total_cmp(&b.0));
    let livre = |de: f64, ate: f64| da_pista.iter().all(|&(a, b)| b <= de + FOLGA || a >= ate - FOLGA);
    if livre(t, t + duracao) {
        return t;
    }
    let espaco = (DISTANCIA * fps - FOLGA).ceil() / fps;
    let depois = |fim: f64| (fim * fps - FOLGA).ceil() / fps + espaco;
    da_pista
        .iter()
        .filter(|&&(_, b)| b > t)
        .map(|&(_, b)| depois(b))
        .find(|&s| livre(s - espaco, s + duracao + espaco))
        .unwrap_or_else(|| depois(da_pista.iter().map(|p| p.1).fold(t, f64::max)))
}

#[cfg(test)]
mod testes {
    use super::*;

    fn f(nome: &str, pista: u8, inicio: f64, duracao: f64) -> FaixaAudio {
        FaixaAudio { nome: nome.into(), arquivo: format!("{nome}.wav"), inicio, corte: 1.0, duracao, volume: 0.5, mudo: false, pista }
    }

    fn ver(v: &[FaixaAudio]) -> Vec<(String, f64, f64, f64)> {
        v.iter().map(|f| (f.nome.clone(), f.inicio, f.corte, f.duracao)).collect()
    }

    #[test]
    fn dividir_deixa_dois_pedacos_que_emendam() {
        let mut v = vec![f("a", 0, 2.0, 4.0)];
        assert!(!dividir_audio(&mut v, 0, 1.0) && !dividir_audio(&mut v, 0, 2.0) && !dividir_audio(&mut v, 0, 6.0));
        assert!(dividir_audio(&mut v, 0, 3.0));
        assert_eq!(ver(&v), [("a".into(), 2.0, 1.0, 1.0), ("a".into(), 3.0, 2.0, 3.0)]);
        assert_eq!(v[1].volume, 0.5);
        assert_eq!(arquivos_usados(&v), 1, "pedaços do mesmo arquivo contam uma vez");
        v.resize(MAX_TRECHOS, v[0].clone());
        assert!(!pode_dividir_audio(&v, 1, 4.0), "limite de trechos");
    }

    #[test]
    fn quem_fica_por_cima_vale() {
        // cobre o fim do "a", o meio do "b" e o "c" inteiro; outra pista não muda
        let mut v = vec![f("a", 0, 0.0, 3.0), f("c", 0, 2.5, 0.5), f("x", 0, 2.0, 2.0), f("d", 1, 0.0, 9.0), f("e", 0, 3.5, 2.0)];
        let i = sobrepor(&mut v, 2);
        assert_eq!(v[i].nome, "x");
        assert_eq!(ver(&v), [("a".into(), 0.0, 1.0, 2.0), ("x".into(), 2.0, 1.0, 2.0), ("d".into(), 0.0, 1.0, 9.0), ("e".into(), 4.0, 1.5, 1.5)]);
        let mut v = vec![f("b", 0, 0.0, 10.0), f("x", 0, 4.0, 1.0)];
        sobrepor(&mut v, 1);
        assert_eq!(ver(&v), [("b".into(), 0.0, 1.0, 4.0), ("b".into(), 5.0, 6.0, 5.0), ("x".into(), 4.0, 1.0, 1.0)]);
        // colados não se mexem
        let antes = vec![f("a", 0, 0.0, 2.0), f("x", 0, 2.0, 1.0), f("b", 0, 3.0, 1.0)];
        let mut v = antes.clone();
        sobrepor(&mut v, 1);
        assert_eq!(v, antes);
    }

    #[test]
    fn audio_novo_nunca_cobre() {
        let v = vec![f("a", 0, 1.0, 2.0), f("b", 0, 4.0, 2.0)];
        assert_eq!(lugar_livre(&v, 0, 0.0, 1.0, 12), 0.0, "cabe no triângulo");
        assert_eq!(lugar_livre(&v, 1, 1.5, 9.0, 12), 1.5, "outra pista está vazia");
        assert_eq!(lugar_livre(&v, 0, 1.5, 0.5, 12), 3.25, "depois do que está ali, com 0,25 s");
        assert_eq!(lugar_livre(&v, 0, 1.5, 0.6, 12), 6.25, "entre os dois não cabe com folga");
        assert_eq!(lugar_livre(&v, 0, 0.5, 5.0, 12), 6.25);
        for k in 0..60 {
            for d in 1..12 {
                let s = lugar_livre(&v, 0, k as f64 / 7.0, d as f64 / 3.0, 10);
                let mut w = v.clone();
                w.push(f("n", 0, s, d as f64 / 3.0));
                sobrepor(&mut w, 2);
                assert_eq!(w[..2], v[..], "nada foi coberto");
            }
        }
    }
}
