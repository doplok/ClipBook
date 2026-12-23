//! Importador do segundo formato de `.fc` do FlipaClip: `meta` + desenhos `FCI`.
//!
//! Implementado só a partir de `docs/formato-fc.md`, seção 3 (processo cleanroom,
//! a partir de arquivos exportados pelo próprio usuário). O que não for
//! reconhecido vira [`Aviso`], nunca erro.

use std::collections::BTreeSet;
use std::io::{Cursor, Read};

use clipbook_nucleo::{duas, Camada, Celula, Desenho, DesenhoId, Fundo, ModoMistura, Projeto, COR_PAPEL, EXPOSICAO_MAX};
use serde_json::Value;

use crate::{Aviso, Erro, Resultado};

const ASSINATURA_FCI: &[u8; 8] = b"\x89FCI\r\n\x1a\n";

/// Campos de camada que o ClipBook entende (ou sabe que pode ignorar sem perder o desenho).
const CAMPOS_CONHECIDOS: [&str; 9] =
    ["id", "name", "blendMode", "active", "glowAlpha", "glowChoke", "glowColor", "glowSize", "pixelatorSize"];

/// `blendMode` do FlipaClip segue a numeração do `SkBlendMode` do Skia.
pub fn modo_do_fc(valor: i64) -> Option<ModoMistura> {
    match valor {
        3 => Some(ModoMistura::Normal),
        12 => Some(ModoMistura::Adicionar),
        15 => Some(ModoMistura::Sobrepor),
        24 => Some(ModoMistura::Multiplicar),
        _ => None,
    }
}

/// Nome legível dos outros modos do Skia, para o aviso.
fn nome_skia(valor: i64) -> String {
    match valor {
        14 => duas!("Tela (screen)", "Screen"),
        16 => duas!("Escurecer (darken)", "Darken"),
        17 => duas!("Clarear (lighten)", "Lighten"),
        18 => duas!("Subexposição de cor (color dodge)", "Color Dodge"),
        19 => duas!("Superexposição de cor (color burn)", "Color Burn"),
        20 => duas!("Luz forte (hard light)", "Hard Light"),
        21 => duas!("Luz suave (soft light)", "Soft Light"),
        22 => duas!("Diferença", "Difference"),
        23 => duas!("Exclusão", "Exclusion"),
        25 => duas!("Matiz", "Hue"),
        26 => duas!("Saturação", "Saturation"),
        27 => duas!("Cor", "Color"),
        28 => duas!("Luminosidade", "Luminosity"),
        _ => duas!("desconhecido", "unknown"),
    }
}

/// Lê um desenho `FCI`: RGBA pré-multiplicado do tamanho do canvas, num quadro zstd.
/// Devolve o desenho já com alfa direto.
pub fn ler_fci(b: &[u8], largura: u32, altura: u32) -> Resultado<Desenho> {
    if !b.starts_with(ASSINATURA_FCI) {
        return Err(Erro::Formato(duas!("não é um FCI", "not an FCI")));
    }
    let versao = b.get(8).copied().unwrap_or(0);
    let cabecalho = b.get(9..11).map(|s| u16::from_be_bytes([s[0], s[1]]) as usize).unwrap_or(0);
    if versao != 1 || cabecalho < 12 || cabecalho > b.len() {
        return Err(Erro::Formato(duas!("FCI versão {versao}, cabeçalho {cabecalho}", "FCI version {versao}, header {cabecalho}")));
    }
    let mut rgba = Vec::with_capacity((largura * altura * 4) as usize);
    ruzstd::decoding::StreamingDecoder::new(Cursor::new(&b[cabecalho..]))
        .map_err(|e| Erro::Formato(format!("zstd: {e}")))?
        .read_to_end(&mut rgba)?;
    let esperado = (largura * altura * 4) as usize;
    if rgba.len() != esperado {
        return Err(Erro::Formato(duas!("FCI com {} bytes, esperado {esperado} ({largura}×{altura})", "FCI with {} bytes, expected {esperado} ({largura}×{altura})", rgba.len())));
    }
    // Despré-multiplica.
    for px in rgba.chunks_exact_mut(4) {
        let a = px[3] as u32;
        if a == 0 {
            px[..3].fill(0);
        } else if a < 255 {
            for c in px.iter_mut().take(3) {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    Ok(Desenho::de_px(largura, altura, &rgba))
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}
fn n(v: &Value, k: &str) -> Option<i64> {
    v.get(k).and_then(|x| x.as_i64().or_else(|| x.as_f64().map(|f| f as i64)))
}

/// Importa um `.fc` no formato `meta` + `FCI`.
pub fn importar(bytes: &[u8]) -> Resultado<(Projeto, Vec<Aviso>)> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes))?;
    let mut ler = |nome: &str| -> Option<Vec<u8>> {
        let mut v = Vec::new();
        zip.by_name(nome).ok()?.read_to_end(&mut v).ok()?;
        Some(v)
    };
    let mut avisos: Vec<Aviso> = Vec::new();

    let meta: Value = serde_json::from_slice(&ler("meta").ok_or_else(|| Erro::Formato(duas!("sem meta", "no meta")))?)?;
    if n(&meta, "format") != Some(1) || n(&meta, "version") != Some(7) {
        avisos.push(duas!(
            "formato {:?} versão {:?} ainda não testado; tentando mesmo assim",
            "format {:?} version {:?} not tested yet; trying anyway",
            n(&meta, "format"),
            n(&meta, "version")
        ));
    }
    let largura = n(&meta, "canvasWidth").unwrap_or(0).clamp(16, 8192) as u32;
    let altura = n(&meta, "canvasHeight").unwrap_or(0).clamp(16, 8192) as u32;
    let fps = n(&meta, "fps").unwrap_or(12).clamp(1, 60) as u16;
    let quadros = n(&meta, "frameCount").unwrap_or(1).clamp(1, 100_000) as u32;
    let nome = match s(&meta, "name") {
        "" => duas!("Importado do FlipaClip", "Imported from FlipaClip"),
        x => x.to_string(),
    };
    // `layersState` é uma string com JSON dentro (aceita também a lista direta).
    let camadas_fc: Vec<Value> = match meta.get("layersState") {
        Some(Value::String(t)) => serde_json::from_str(t)?,
        Some(Value::Array(a)) => a.clone(),
        _ => Vec::new(),
    };

    let mut p = Projeto::novo(nome, largura, altura, fps);
    p.camadas.clear();

    // Fundo
    match ler("bg").map(|b| ler_fci(&b, largura, altura)) {
        Some(Ok(d)) => {
            let id = p.adicionar_desenho(d);
            p.fundo_antigo = Some(Fundo::Imagem { desenho: id });
        }
        Some(Err(e)) => {
            avisos.push(duas!("imagem de fundo ilegível ({e}); usada a cor de papel", "unreadable background image ({e}); paper color used"));
            p.fundo_antigo = Some(Fundo::Cor { rgba: COR_PAPEL });
        }
        None => p.fundo_antigo = Some(Fundo::Cor { rgba: COR_PAPEL }),
    }

    // Camadas: a ordem da lista é de baixo para cima; a pasta `k` é a k-ésima camada.
    let mut usados: BTreeSet<String> = ["meta", "bg"].into_iter().map(String::from).collect();
    for (k, c) in camadas_fc.iter().enumerate() {
        let nome_camada = match s(c, "name") {
            "" => clipbook_nucleo::nomes::camada(k + 1),
            x => x.to_string(),
        };
        let id = p.novo_id();
        let mut camada = Camada::nova(id, &nome_camada);
        let valor = n(c, "blendMode").unwrap_or(3);
        camada.modo = modo_do_fc(valor).unwrap_or_else(|| {
            avisos.push(duas!("camada \"{nome_camada}\": modo {} ({valor}) não existe no ClipBook; ficou Normal", "layer \"{nome_camada}\": ClipBook has no {} mode ({valor}); set to Normal", nome_skia(valor)));
            ModoMistura::Normal
        });
        if n(c, "pixelatorSize").unwrap_or(1) > 1 {
            avisos.push(duas!("camada \"{nome_camada}\": efeito de pixelado ignorado", "layer \"{nome_camada}\": pixelated effect ignored"));
        }
        if let Some(obj) = c.as_object() {
            for chave in obj.keys().filter(|ch| !CAMPOS_CONHECIDOS.contains(&ch.as_str())) {
                avisos.push(duas!("camada \"{nome_camada}\": campo {chave} ignorado", "layer \"{nome_camada}\": field {chave} ignored"));
            }
        }

        // Quadro a quadro, todos (sem esticar). Sem arquivo = vazio; repetidos (bytes iguais)
        // dividem o desenho até serem editados.
        let mut anterior: Option<Vec<u8>> = None;
        let mut desenho_anterior: Option<DesenhoId> = None;
        for q in 0..quadros {
            let caminho = format!("{k}/{q}");
            let bytes = ler(&caminho);
            if bytes.is_some() {
                usados.insert(caminho.clone());
            }
            let igual = matches!((&bytes, &anterior), (Some(a), Some(b)) if a == b);
            let desenho = match &bytes {
                None => None,
                Some(_) if igual => desenho_anterior,
                Some(b) => match ler_fci(b, largura, altura) {
                    Ok(d) => Some(p.adicionar_desenho(d)),
                    Err(e) => {
                        avisos.push(duas!("camada \"{nome_camada}\", quadro {}: desenho ilegível ({e})", "layer \"{nome_camada}\", frame {}: unreadable drawing ({e})", q + 1));
                        None
                    }
                },
            };
            camada.celulas.push(match desenho {
                Some(d) => Celula::copia_de(d),
                None => Celula::vazia(1),
            });
            desenho_anterior = desenho;
            anterior = bytes;
        }
        crate::importador_fc::desmarcar_unicas(&mut camada);
        p.camadas.push(camada);
    }
    if p.camadas.is_empty() {
        let id = p.novo_id();
        let mut c = Camada::nova(id, clipbook_nucleo::nomes::camada(1));
        c.celulas.push(Celula::vazia(quadros.min(EXPOSICAO_MAX as u32) as u16));
        p.camadas.push(c);
    }

    let sobras: Vec<String> = zip
        .file_names()
        .filter_map(|f| f.ok().map(String::from))
        .filter(|f| !usados.contains(f) && !f.ends_with('/'))
        .collect();
    if !sobras.is_empty() {
        avisos.push(duas!("{} arquivo(s) do .fc não reconhecido(s) e ignorado(s) (ex.: {})", "{} file(s) in the .fc not recognized and ignored (e.g. {})", sobras.len(), sobras[0]));
    }
    avisos.dedup();
    Ok((p, avisos))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn mapeia_modos_do_skia() {
        assert_eq!(modo_do_fc(3), Some(ModoMistura::Normal));
        assert_eq!(modo_do_fc(15), Some(ModoMistura::Sobrepor));
        assert_eq!(modo_do_fc(24), Some(ModoMistura::Multiplicar));
        assert_eq!(modo_do_fc(12), Some(ModoMistura::Adicionar));
        assert_eq!(modo_do_fc(14), None);
    }

    #[test]
    fn rejeita_o_que_nao_e_fci() {
        assert!(ler_fci(b"\x89FCD\r\n\x1a\n\x01\x00\x18", 16, 16).is_err());
    }
}
