//! Importador de projetos `.fc` do FlipaClip (só leitura).
//!
//! Implementado apenas a partir da especificação em `docs/formato-fc.md`
//! (processo cleanroom). O que não for reconhecido vira [`Aviso`], nunca erro.

use std::collections::HashMap;
use std::io::{Cursor, Read};

use clipbook_nucleo::{duas, Camada, Celula, Desenho, DesenhoId, Fundo, Projeto, COR_PAPEL};
use serde_json::Value;

use crate::{Aviso, Erro, Resultado};

const ASSINATURA_FCD: &[u8; 8] = b"\x89FCD\r\n\x1a\n";

/// Um tile decodificado de um `.fcd`.
#[derive(Debug)]
pub struct TileFcd {
    pub x0: u16,
    pub y0: u16,
    pub x1: u16,
    pub y1: u16,
    /// RGBA8 com alfa **pré-multiplicado**, linha a linha.
    pub rgba_premult: Vec<u8>,
}

#[derive(Debug)]
pub struct Fcd {
    /// Tamanho da prancheta (normalmente 5120×5120).
    pub prancheta: (u16, u16),
    pub caixa: (u16, u16, u16, u16),
    pub tiles: Vec<TileFcd>,
}

fn u16be(b: &[u8], i: usize) -> Resultado<u16> {
    b.get(i..i + 2).map(|s| u16::from_be_bytes([s[0], s[1]])).ok_or_else(|| Erro::Formato(duas!(".fcd truncado", ".fcd cut short")))
}
fn u32be(b: &[u8], i: usize) -> Resultado<usize> {
    b.get(i..i + 4)
        .map(|s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]) as usize)
        .ok_or_else(|| Erro::Formato(duas!(".fcd truncado", ".fcd cut short")))
}

/// Lê um arquivo `.fcd` (desenho em tiles RGBA comprimidos com zstd).
pub fn ler_fcd(b: &[u8]) -> Resultado<Fcd> {
    if !b.starts_with(ASSINATURA_FCD) {
        return Err(Erro::Formato(duas!("não é um .fcd", "not an .fcd file")));
    }
    let cabecalho = *b.get(0x0A).unwrap_or(&0) as usize;
    if b.get(0x08) != Some(&1) || cabecalho != 0x24 {
        return Err(Erro::Formato(duas!(".fcd versão {:?}, cabeçalho {cabecalho}", ".fcd version {:?}, header {cabecalho}", b.get(0x08))));
    }
    let caixa = (u16be(b, 0x14)?, u16be(b, 0x16)?, u16be(b, 0x18)?, u16be(b, 0x1A)?);
    let prancheta = (u16be(b, 0x1C)?, u16be(b, 0x1E)?);
    let mut tiles = Vec::new();
    if b.len() >= 0x24 + 24 {
        let n = (u32be(b, 0x24 + 12)?.saturating_sub(0x24)) / 24;
        for k in 0..n {
            let e = 0x24 + k * 24;
            let (x0, y0, x1, y1) = (u16be(b, e)?, u16be(b, e + 2)?, u16be(b, e + 4)?, u16be(b, e + 6)?);
            let (ini, tam) = (u32be(b, e + 12)?, u32be(b, e + 16)?);
            let dados = b.get(ini..ini + tam).ok_or_else(|| Erro::Formato(duas!("tile fora do arquivo", "tile outside the file")))?;
            let mut rgba = Vec::new();
            ruzstd::decoding::StreamingDecoder::new(Cursor::new(dados))
                .map_err(|e| Erro::Formato(format!("zstd: {e}")))?
                .read_to_end(&mut rgba)?;
            let esperado = (x1.saturating_sub(x0) as usize) * (y1.saturating_sub(y0) as usize) * 4;
            if rgba.len() != esperado {
                return Err(Erro::Formato(duas!("tile com {} bytes, esperado {esperado}", "tile with {} bytes, expected {esperado}", rgba.len())));
            }
            tiles.push(TileFcd { x0, y0, x1, y1, rgba_premult: rgba });
        }
    }
    Ok(Fcd { prancheta, caixa, tiles })
}

/// Converte um `.fcd` num desenho do tamanho do canvas.
/// `origem` = onde o canto (0,0) do canvas fica na prancheta.
/// Devolve também quantos pixels visíveis ficaram fora do canvas.
pub fn fcd_para_desenho(f: &Fcd, largura: u32, altura: u32, origem: (i64, i64)) -> (Desenho, usize) {
    let mut tela = vec![0u8; largura as usize * altura as usize * 4];
    let mut fora = 0;
    for t in &f.tiles {
        let tw = (t.x1 - t.x0) as usize;
        for (k, px) in t.rgba_premult.chunks_exact(4).enumerate() {
            let a = px[3];
            if a == 0 {
                continue;
            }
            let x = t.x0 as i64 + (k % tw) as i64 - origem.0;
            let y = t.y0 as i64 + (k / tw) as i64 - origem.1;
            if x < 0 || y < 0 || x >= largura as i64 || y >= altura as i64 {
                fora += 1;
                continue;
            }
            let i = (y as usize * largura as usize + x as usize) * 4;
            // Despré-multiplica.
            for c in 0..3 {
                tela[i + c] = ((px[c] as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8;
            }
            tela[i + 3] = a;
        }
    }
    (Desenho::de_px(largura, altura, &tela), fora)
}

// ------------------------------------------------------------------ JSON

struct Fc {
    zip: zip::ZipArchive<Cursor<Vec<u8>>>,
}

impl Fc {
    fn json(&mut self, nome: &str) -> Resultado<Value> {
        let mut v = Vec::new();
        self.zip.by_name(nome)?.read_to_end(&mut v)?;
        Ok(serde_json::from_slice(&v)?)
    }
    fn arquivo(&mut self, nome: &str) -> Resultado<Vec<u8>> {
        let mut v = Vec::new();
        self.zip.by_name(nome)?.read_to_end(&mut v)?;
        Ok(v)
    }
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}
fn n(v: &Value, k: &str) -> i64 {
    v.get(k).and_then(|x| x.as_i64().or_else(|| x.as_f64().map(|f| f as i64))).unwrap_or(0)
}
fn f(v: &Value, k: &str) -> f64 {
    v.get(k).and_then(Value::as_f64).unwrap_or(0.0)
}
fn b(v: &Value, k: &str) -> bool {
    v.get(k).and_then(Value::as_bool).unwrap_or(false)
}
fn lista(v: Value) -> Vec<Value> {
    match v {
        Value::Array(a) => a,
        _ => Vec::new(),
    }
}

/// Um trecho de timeline já "achatado": desenho (asset) e duração.
#[derive(Clone, Debug, PartialEq)]
struct Trecho {
    asset: Option<String>,
    dur: u32,
}

struct Contexto {
    tracks: Vec<Value>,
    itens: Vec<Value>,
    conteudos: HashMap<String, Value>,
    avisos: Vec<Aviso>,
}

impl Contexto {
    /// Trechos de uma track (com espaços vazios onde não há item).
    fn trechos_da_track(&mut self, track_id: &str, profundidade: u8) -> Vec<Trecho> {
        let mut itens: Vec<Value> =
            self.itens.iter().filter(|i| s(i, "track_id") == track_id && !b(i, "marked_for_delete")).cloned().collect();
        itens.sort_by_key(|i| n(i, "track_frame_position"));
        let mut out = Vec::new();
        let mut cursor = 0i64;
        for it in itens {
            let pos = n(&it, "track_frame_position");
            let dur = n(&it, "track_frame_duration").max(0) as u32;
            if pos > cursor {
                out.push(Trecho { asset: None, dur: (pos - cursor) as u32 });
            } else if pos < cursor {
                self.avisos.push(duas!("blocos sobrepostos numa camada; o de baixo foi encurtado", "overlapping blocks in a layer; the lower one was shortened"));
            }
            cursor = cursor.max(pos) + dur as i64;
            if dur == 0 {
                continue;
            }
            let Some(c) = self.conteudos.get(s(&it, "content_id")).cloned() else {
                self.avisos.push(duas!("bloco sem conteúdo ignorado", "empty block ignored"));
                out.push(Trecho { asset: None, dur });
                continue;
            };
            match n(&c, "content_type") {
                0 => {
                    let a = s(&c, "drawable_asset_id");
                    out.push(Trecho { asset: (!a.is_empty()).then(|| a.to_string()), dur });
                }
                3 if profundidade < 4 => {
                    // Grupo/Loop: a timeline interna repete até preencher `dur`.
                    if n(&it, "loop_behavior") != 0 {
                        self.avisos.push(duas!("tipo de loop {} tratado como repetição simples", "loop type {} treated as a simple loop", n(&it, "loop_behavior")));
                    }
                    let interno = self.trechos_do_grupo(s(&c, "group_multi_track_id"), profundidade + 1);
                    let offset = n(&it, "frame_offset").max(0) as u32;
                    out.extend(repetir(&interno, dur, offset));
                }
                outro => {
                    self.avisos.push(duas!("conteúdo tipo {outro} numa camada de desenho ignorado", "content type {outro} on a drawing layer ignored"));
                    out.push(Trecho { asset: None, dur });
                }
            }
        }
        out
    }

    fn trechos_do_grupo(&mut self, multi_id: &str, profundidade: u8) -> Vec<Trecho> {
        let mut tracks: Vec<Value> =
            self.tracks.iter().filter(|t| s(t, "multi_track_id") == multi_id && n(t, "type") == 1).cloned().collect();
        tracks.sort_by(|a, b| f(a, "position_key").total_cmp(&f(b, "position_key")));
        if tracks.len() > 1 {
            self.avisos.push(duas!("grupo com várias camadas: só a de cima foi importada", "group with several layers: only the top one was imported"));
        }
        match tracks.last() {
            Some(t) => self.trechos_da_track(&s(t, "id").to_string(), profundidade),
            None => Vec::new(),
        }
    }
}

/// Repete a sequência `seq` (a partir de `offset`) até somar `dur` frames.
fn repetir(seq: &[Trecho], dur: u32, offset: u32) -> Vec<Trecho> {
    let total: u32 = seq.iter().map(|t| t.dur).sum();
    if total == 0 {
        return vec![Trecho { asset: None, dur }];
    }
    let mut out = Vec::new();
    let mut falta = dur;
    let mut pular = offset % total;
    'fora: loop {
        for t in seq {
            if pular >= t.dur {
                pular -= t.dur;
                continue;
            }
            let d = (t.dur - pular).min(falta);
            pular = 0;
            out.push(Trecho { asset: t.asset.clone(), dur: d });
            falta -= d;
            if falta == 0 {
                break 'fora;
            }
        }
    }
    out
}

/// Importa um `.fc`. Devolve o projeto e os avisos do que não foi importado.
pub fn importar(bytes: &[u8]) -> Resultado<(Projeto, Vec<Aviso>)> {
    let mut fc = Fc { zip: zip::ZipArchive::new(Cursor::new(bytes.to_vec()))? };
    let mut avisos = Vec::new();

    if let Ok(m) = fc.json("manifest.json") {
        if s(&m, "format_type") != "fc2" || n(&m, "format_version") != 1 {
            avisos.push(duas!(
                "formato {} versão {} ainda não testado; tentando mesmo assim",
                "format {} version {} not tested yet; trying anyway",
                s(&m, "format_type"),
                n(&m, "format_version")
            ));
        }
    }
    let proj = fc.json("data/project.json")?;
    let largura = n(&proj, "canvas_width").clamp(16, 8192) as u32;
    let altura = n(&proj, "canvas_height").clamp(16, 8192) as u32;
    let fps = n(&proj, "fps").clamp(1, 60) as u16;
    let nome = match s(&proj, "name") {
        "" => duas!("Importado do FlipaClip", "Imported from FlipaClip"),
        x => x.to_string(),
    };

    let multis = lista(fc.json("data/multi_tracks.json")?);
    let raiz = multis.iter().find(|m| b(m, "is_root")).map(|m| s(m, "id").to_string()).ok_or_else(|| Erro::Formato(duas!("sem timeline raiz", "no root timeline")))?;
    let tracks = lista(fc.json("data/tracks.json")?);
    let itens = lista(fc.json("data/track_items.json")?);
    let conteudos: HashMap<String, Value> =
        lista(fc.json("data/track_item_contents.json")?).into_iter().map(|c| (s(&c, "id").to_string(), c)).collect();
    let assets: HashMap<String, String> =
        lista(fc.json("data/assets.json")?).into_iter().map(|a| (s(&a, "id").to_string(), s(&a, "file_path").to_string())).collect();
    for extra in ["effects", "key_frames", "interpolators", "video_drawable_edits"] {
        if let Ok(v) = fc.json(&format!("data/{extra}.json")) {
            if v.as_array().is_some_and(|a| !a.is_empty()) {
                avisos.push(duas!("{extra} ainda não é suportado e foi ignorado", "{extra} is not supported yet and was ignored"));
            }
        }
    }

    let mut p = Projeto::novo(nome, largura, altura, fps);
    p.camadas.clear();
    let mut ctx = Contexto { tracks: tracks.clone(), itens, conteudos, avisos: Vec::new() };
    let mut cache: HashMap<String, DesenhoId> = HashMap::new();
    let mut fora_total = 0usize;

    // Carrega um asset .fcd como desenho (com cache: mesmo asset = mesmo desenho, vinculado).
    let mut carregar = |fc: &mut Fc, p: &mut Projeto, asset: &str, e_fundo: bool, avisos: &mut Vec<Aviso>| -> Option<DesenhoId> {
        if let Some(&id) = cache.get(asset) {
            return Some(id);
        }
        let caminho = assets.get(asset)?;
        let r = fc.arquivo(caminho).and_then(|b| ler_fcd(&b));
        match r {
            Ok(fcd) => {
                let origem = if e_fundo {
                    (0, 0)
                } else {
                    ((fcd.prancheta.0 as i64 - largura as i64) / 2, (fcd.prancheta.1 as i64 - altura as i64) / 2)
                };
                let (d, fora) = fcd_para_desenho(&fcd, largura, altura, origem);
                fora_total += fora;
                let id = p.adicionar_desenho(d);
                cache.insert(asset.to_string(), id);
                Some(id)
            }
            Err(e) => {
                avisos.push(duas!("desenho {asset} não pôde ser lido: {e}", "drawing {asset} couldn't be read: {e}"));
                None
            }
        }
    };

    // Fundo
    let fundo_asset = s(&proj, "background_asset_id").to_string();
    let tipo_fundo = n(&proj, "background_type");
    if !fundo_asset.is_empty() {
        if let Some(id) = carregar(&mut fc, &mut p, &fundo_asset, true, &mut avisos) {
            p.fundo_antigo = Some(Fundo::Imagem { desenho: id });
        }
    } else {
        let argb = n(&proj, "background_color") as u32;
        p.fundo_antigo = Some(Fundo::Cor { rgba: if argb == 0 { COR_PAPEL } else { [(argb >> 16) as u8, (argb >> 8) as u8, argb as u8, 255] } });
        if tipo_fundo != 0 {
            avisos.push(duas!("tipo de fundo {tipo_fundo} sem imagem: usada a cor de fundo", "background type {tipo_fundo} without an image: background color used"));
        }
    }

    // Camadas da timeline raiz, de baixo (position_key menor) para cima.
    let mut camadas: Vec<Value> =
        tracks.iter().filter(|t| s(t, "multi_track_id") == raiz && !b(t, "marked_for_delete")).cloned().collect();
    camadas.sort_by(|a, b| f(a, "position_key").total_cmp(&f(b, "position_key")));
    for t in camadas {
        match n(&t, "type") {
            1 => {
                let trechos = ctx.trechos_da_track(s(&t, "id"), 0);
                let id = p.novo_id();
                let mut camada = Camada::nova(id, s(&t, "name"));
                camada.visivel = !b(&t, "hidden");
                camada.travada = b(&t, "locked");
                for flag in ["alpha_lock_enabled", "clipping_mask_enabled", "guide"] {
                    if b(&t, flag) {
                        avisos.push(duas!("camada \"{}\": {flag} ignorado na versão 1.0", "layer \"{}\": {flag} is not supported yet and was ignored", s(&t, "name")));
                    }
                }
                // Todos os frames, um por um (sem esticar): frames repetidos dividem o
                // desenho até serem editados (Celula::copia).
                for tr in trechos {
                    let desenho = tr.asset.as_deref().and_then(|a| carregar(&mut fc, &mut p, a, false, &mut avisos));
                    for _ in 0..tr.dur {
                        camada.celulas.push(match desenho {
                            Some(d) => Celula::copia_de(d),
                            None => Celula::vazia(1),
                        });
                    }
                }
                desmarcar_unicas(&mut camada);
                if camada.celulas.is_empty() {
                    camada.celulas.push(Celula::vazia(1));
                }
                p.camadas.push(camada);
            }
            2 => {
                // Faixa de áudio: cada item vira uma FaixaAudio (tempos em segundos).
                let itens: Vec<Value> =
                    ctx.itens.iter().filter(|i| s(i, "track_id") == s(&t, "id") && !b(i, "marked_for_delete")).cloned().collect();
                for it in itens {
                    let Some(c) = ctx.conteudos.get(s(&it, "content_id")).cloned() else { continue };
                    if n(&c, "content_type") != 1 {
                        avisos.push(duas!("conteúdo tipo {} numa faixa de áudio ignorado", "content type {} on an audio track ignored", n(&c, "content_type")));
                        continue;
                    }
                    let nome = if s(&it, "name").is_empty() { s(&t, "name") } else { s(&it, "name") }.to_string();
                    let Some(caminho) = assets.get(s(&c, "audio_asset_id")).cloned() else {
                        avisos.push(duas!("áudio \"{nome}\" sem arquivo", "audio \"{nome}\" has no file"));
                        continue;
                    };
                    match fc.arquivo(&caminho) {
                        Ok(bytes) => {
                            let ext = caminho.rsplit('.').next().unwrap_or("m4a");
                            let total = f(&c, "audio_time_duration");
                            let i = p.adicionar_audio(&nome, ext, bytes, f(&it, "track_time_position").max(0.0), total);
                            let fa = &mut p.audios[i];
                            fa.corte = f(&it, "time_offset").max(0.0);
                            let d = f(&it, "track_time_duration");
                            fa.duracao = if d > 0.0 { d } else { (total - fa.corte).max(0.0) };
                            fa.mudo = b(&t, "muted") || b(&it, "muted");
                        }
                        Err(e) => avisos.push(duas!("áudio \"{nome}\" ilegível ({e})", "audio \"{nome}\" is unreadable ({e})")),
                    }
                }
            }
            outro => avisos.push(duas!("faixa tipo {outro} ignorada", "track type {outro} ignored")),
        }
    }
    if p.camadas.is_empty() {
        let id = p.novo_id();
        let mut c = Camada::nova(id, clipbook_nucleo::nomes::camada(1));
        c.celulas.push(Celula::vazia(1));
        p.camadas.push(c);
    }
    if fora_total > 0 {
        avisos.push(duas!("traços fora da área do canvas foram cortados", "strokes outside the canvas were cut off"));
    }
    avisos.extend(ctx.avisos);
    avisos.dedup();
    Ok((p, avisos))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn repetir_preenche_e_corta() {
        let seq = vec![Trecho { asset: Some("a".into()), dur: 1 }, Trecho { asset: Some("b".into()), dur: 2 }];
        let r = repetir(&seq, 5, 0);
        let durs: Vec<_> = r.iter().map(|t| (t.asset.clone().unwrap(), t.dur)).collect();
        assert_eq!(durs, vec![("a".into(), 1), ("b".into(), 2), ("a".into(), 1), ("b".into(), 1)]);
        let r = repetir(&seq, 2, 1);
        assert_eq!(r[0].dur, 2);
        assert_eq!(r[0].asset.as_deref(), Some("b"));
    }

    #[test]
    fn rejeita_arquivo_que_nao_e_fcd() {
        assert!(ler_fcd(b"\x89PNG\r\n\x1a\n0000000000000000000000000000").is_err());
    }
}

/// Células com um desenho que só elas usam não precisam da marca de cópia.
pub(crate) fn desmarcar_unicas(camada: &mut Camada) {
    let mut usos: HashMap<DesenhoId, usize> = HashMap::new();
    for c in &camada.celulas {
        if let Some(d) = c.desenho {
            *usos.entry(d).or_default() += 1;
        }
    }
    for c in &mut camada.celulas {
        if c.desenho.is_some_and(|d| usos[&d] == 1) {
            c.copia = false;
        }
    }
}
