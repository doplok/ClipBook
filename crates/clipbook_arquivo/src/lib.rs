//! Arquivos do ClipBook.
//!
//! - Pasta do projeto (enquanto está aberto): `projeto.json` + `desenhos/<id>.png`.
//!   Salvar só regrava os desenhos que mudaram.
//! - `.clipbook`: a mesma pasta dentro de um ZIP, para compartilhar.
//! - [`importador_fc`]: lê projetos `.fc` do FlipaClip (só leitura).

pub mod importador_fc;
pub mod importador_fc_meta;

use std::collections::BTreeSet;
use std::fs;
use std::io::{Cursor, Read, Write};
use std::fmt;
use std::path::Path;

use clipbook_nucleo::{duas, Desenho, DesenhoId, Projeto, CANVAS_PARA_O_LADO, VERSAO_FORMATO};

#[derive(Debug, thiserror::Error)]
pub enum Erro {
    #[error(fmt = erro_de_disco)]
    Io(#[from] std::io::Error),
    #[error(fmt = erro_de_json)]
    Json(#[from] serde_json::Error),
    #[error(fmt = erro_de_zip)]
    Zip(#[from] zip::result::ZipError),
    #[error(fmt = erro_de_png)]
    Png(String),
    #[error(fmt = erro_de_formato)]
    Formato(String),
}

// na língua do app
fn erro_de_disco(e: &std::io::Error, f: &mut fmt::Formatter) -> fmt::Result {
    f.write_str(&duas!("erro de disco: {e}", "storage error: {e}"))
}
fn erro_de_json(e: &serde_json::Error, f: &mut fmt::Formatter) -> fmt::Result {
    f.write_str(&duas!("projeto.json inválido: {e}", "invalid project.json: {e}"))
}
fn erro_de_zip(e: &zip::result::ZipError, f: &mut fmt::Formatter) -> fmt::Result {
    f.write_str(&duas!("ZIP inválido: {e}", "invalid ZIP: {e}"))
}
fn erro_de_png(e: &str, f: &mut fmt::Formatter) -> fmt::Result {
    f.write_str(&duas!("PNG inválido: {e}", "invalid PNG: {e}"))
}
fn erro_de_formato(e: &str, f: &mut fmt::Formatter) -> fmt::Result {
    f.write_str(&duas!("formato não suportado: {e}", "unsupported format: {e}"))
}

pub type Resultado<T> = Result<T, Erro>;

/// Aviso não fatal (algo foi ignorado ou ajustado ao abrir/importar).
pub type Aviso = String;

// ---------------------------------------------------------------- PNG

pub fn png_codificar(d: &Desenho) -> Resultado<Vec<u8>> {
    let mut v = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut v, d.largura, d.altura);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        let mut w = enc.write_header().map_err(|e| Erro::Png(e.to_string()))?;
        w.write_image_data(&d.px()).map_err(|e| Erro::Png(e.to_string()))?;
    }
    Ok(v)
}

pub fn png_decodificar(bytes: &[u8]) -> Resultado<Desenho> {
    let mut dec = png::Decoder::new(Cursor::new(bytes));
    dec.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut r = dec.read_info().map_err(|e| Erro::Png(e.to_string()))?;
    let mut buf = vec![0; r.output_buffer_size().ok_or_else(|| Erro::Png(duas!("tamanho", "size")))?];
    let info = r.next_frame(&mut buf).map_err(|e| Erro::Png(e.to_string()))?;
    buf.truncate(info.buffer_size());
    let px = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::GrayscaleAlpha => buf.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        outro => return Err(Erro::Png(duas!("cor {outro:?}", "color {outro:?}"))),
    };
    Ok(Desenho::de_px(info.width, info.height, &px))
}

/// PNG ou JPG?
pub fn parece_imagem(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n") || bytes.starts_with(&[0xFF, 0xD8, 0xFF])
}

/// Abre uma imagem PNG ou JPG como desenho RGBA.
pub fn imagem_decodificar(bytes: &[u8]) -> Resultado<Desenho> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        let mut dec = jpeg_decoder::Decoder::new(Cursor::new(bytes));
        let px = dec.decode().map_err(|e| Erro::Formato(format!("JPG: {e}")))?;
        let info = dec.info().ok_or_else(|| Erro::Formato(duas!("JPG sem cabeçalho", "JPG without a header")))?;
        let px: Vec<u8> = match info.pixel_format {
            jpeg_decoder::PixelFormat::RGB24 => px.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
            jpeg_decoder::PixelFormat::L8 => px.iter().flat_map(|&g| [g, g, g, 255]).collect(),
            jpeg_decoder::PixelFormat::L16 => px.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], 255]).collect(),
            jpeg_decoder::PixelFormat::CMYK32 => px
                .chunks_exact(4)
                .flat_map(|p| {
                    let k = 255 - p[3] as u16;
                    let c = |v: u8| ((255 - v as u16) * k / 255) as u8;
                    [c(p[0]), c(p[1]), c(p[2]), 255]
                })
                .collect(),
        };
        return Ok(Desenho::de_px(info.width as u32, info.height as u32, &px));
    }
    png_decodificar(bytes)
}

// ---------------------------------------------------------------- Pasta

fn gravar_seguro(caminho: &Path, dados: &[u8]) -> Resultado<()> {
    let tmp = caminho.with_extension("tmp");
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(dados)?;
        f.sync_all()?;
    }
    fs::rename(&tmp, caminho)?;
    Ok(())
}

fn desenhos_em_uso(p: &Projeto) -> BTreeSet<DesenhoId> {
    let mut s: BTreeSet<_> = p.camadas.iter().chain(p.simbolos.iter().flat_map(|s| &s.camadas)).flat_map(|c| c.desenhos_usados()).collect();
    if let Some(clipbook_nucleo::Fundo::Imagem { desenho }) = p.fundo_antigo {
        s.insert(desenho);
    }
    s
}

/// Um desenho vai para o disco em pedaços do tamanho do canvas: (coluna, linha, PNG). O (0, 0) é
/// o canvas, igual ao de um projeto sem câmera; os outros só existem se tiverem desenho.
fn partes(d: &Desenho) -> Resultado<Vec<((i32, i32), Vec<u8>)>> {
    let Some(c) = d.caixa() else { return Ok(Vec::new()) };
    let (w, h) = (d.largura.max(1) as i32, d.altura.max(1) as i32);
    let mut v = Vec::new();
    for j in c.y0.div_euclid(h)..=(c.y1 - 1).div_euclid(h) {
        for i in c.x0.div_euclid(w)..=(c.x1 - 1).div_euclid(w) {
            let r = d.ret_total().mover([i * w, j * h]);
            let parte = Desenho::de_px(d.largura, d.altura, &d.copiar_regiao(&r));
            if !parte.esta_vazio() {
                v.push(((i, j), png_codificar(&parte)?));
            }
        }
    }
    Ok(v)
}

fn nome_da_parte(id: DesenhoId, (i, j): (i32, i32)) -> String {
    if (i, j) == (0, 0) { format!("{id}.png") } else { format!("{id}_{i}_{j}.png") }
}

/// O contrário de [`nome_da_parte`].
fn parte_do_nome(nome: &str) -> Option<(DesenhoId, (i32, i32))> {
    let mut v = nome.strip_suffix(".png")?.split('_');
    let id = v.next()?.parse().ok()?;
    match (v.next(), v.next(), v.next()) {
        (None, ..) => Some((id, (0, 0))),
        (Some(i), Some(j), None) => Some((id, (i.parse().ok()?, j.parse().ok()?))),
        _ => None,
    }
}

/// O JSON do projeto, com a versão de formato que ele precisa: sem câmera nem desenho fora do
/// canvas, versões antigas do app continuam abrindo.
fn json_do_projeto(p: &Projeto) -> Resultado<String> {
    let canvas = p.canvas();
    let grande = p.camera.is_some() || desenhos_em_uso(p).iter().filter_map(|id| p.desenhos.get(id)).any(|d| d.passa_de(&canvas));
    let versao = match (grande, p.versao_formato) {
        _ if p.usa_formato_6() => VERSAO_FORMATO,
        _ if p.usa_formato_5() => 5,
        _ if p.usa_formato_4() => 4,
        (true, _) => 3,
        (false, 3..) => if p.simbolos.is_empty() { 1 } else { 2 },
        (false, v) => v,
    };
    let campo = |v: u32| format!("\"versao_formato\": {v}");
    let mut json = serde_json::to_value(p)?;
    // o fundo também no formato de antes: um ClipBook antigo abre o projeto e avisa que ele é mais novo
    if p.background().is_some() {
        json["fundo"] = serde_json::to_value(p.fundo_como_antes())?;
    }
    Ok(serde_json::to_string_pretty(&json)?.replacen(&campo(p.versao_formato), &campo(versao), 1))
}

/// Salva o projeto numa pasta. `sujos = None` regrava todos os desenhos.
/// Desenhos vazios e não usados não geram arquivo.
pub fn salvar_pasta(p: &Projeto, dir: &Path, sujos: Option<&BTreeSet<DesenhoId>>) -> Resultado<()> {
    let pasta_d = dir.join("desenhos");
    fs::create_dir_all(&pasta_d)?;
    let usados = desenhos_em_uso(p);
    let mut no_disco: BTreeSet<(DesenhoId, (i32, i32))> = BTreeSet::new();
    for e in fs::read_dir(&pasta_d)? {
        no_disco.extend(parte_do_nome(&e?.file_name().to_string_lossy()));
    }
    let gravados: BTreeSet<DesenhoId> = no_disco.iter().map(|k| k.0).collect();
    for &id in &usados {
        let Some(d) = p.desenhos.get(&id) else { continue };
        if sujos.is_none_or(|s| s.contains(&id)) || !gravados.contains(&id) {
            for (k, png) in partes(d)? {
                gravar_seguro(&pasta_d.join(nome_da_parte(id, k)), &png)?;
                no_disco.remove(&(id, k));
            }
        } else {
            no_disco.retain(|k| k.0 != id);
        }
    }
    // Sai o que sobrou: pedaços que ficaram vazios e desenhos que não são mais usados.
    for (id, k) in no_disco {
        let _ = fs::remove_file(pasta_d.join(nome_da_parte(id, k)));
    }
    // Áudios: grava os que faltam e apaga os que não são mais usados.
    let pasta_a = dir.join("audios");
    if !p.arquivos_audio.is_empty() || pasta_a.exists() {
        fs::create_dir_all(&pasta_a)?;
        let usados: BTreeSet<&str> = p.audios.iter().map(|a| a.arquivo.as_str()).collect();
        for (nome, bytes) in &p.arquivos_audio {
            let arq = pasta_a.join(nome);
            if usados.contains(nome.as_str()) && !arq.exists() {
                gravar_seguro(&arq, bytes)?;
            }
        }
        for e in fs::read_dir(&pasta_a)? {
            let e = e?;
            if !usados.contains(e.file_name().to_string_lossy().as_ref()) {
                let _ = fs::remove_file(e.path());
            }
        }
    }
    gravar_seguro(&dir.join("projeto.json"), json_do_projeto(p)?.as_bytes())?;
    Ok(())
}

fn montar(
    json: &[u8],
    mut ler_png: impl FnMut(DesenhoId) -> Vec<((i32, i32), Vec<u8>)>,
    mut ler_audio: impl FnMut(&str) -> Option<Vec<u8>>,
) -> Resultado<(Projeto, Vec<Aviso>)> {
    let mut p: Projeto = serde_json::from_slice(json)?;
    let mut avisos = Vec::new();
    if p.versao_formato > VERSAO_FORMATO {
        avisos.push(duas!("projeto salvo por uma versão mais nova do ClipBook (formato {})", "project saved by a newer version of ClipBook (format {})", p.versao_formato));
    }
    let perdidos = p.arrumar_simbolos();
    if perdidos > 0 {
        avisos.push(if perdidos == 1 {
            duas!("1 symbol não pôde ser aberto e saiu dos frames", "1 symbol couldn't be opened and was removed from the frames")
        } else {
            duas!("{perdidos} symbols não puderam ser abertos e saíram dos frames", "{perdidos} symbols couldn't be opened and were removed from the frames")
        });
    }
    let tam = p.tamanho();
    if p.camera.as_mut().is_some_and(|c| !c.arrumar(tam)) {
        p.camera = None;
        avisos.push(duas!("a câmera não pôde ser aberta", "the camera couldn't be opened"));
    }
    for id in desenhos_em_uso(&p) {
        let mut d = p.desenho_vazio(); // desenho vazio não tem arquivo
        for ((i, j), bytes) in ler_png(id) {
            let lugar = p.canvas().mover([i.saturating_mul(p.largura as i32), j.saturating_mul(p.altura as i32)]);
            if i.abs().max(j.abs()) > CANVAS_PARA_O_LADO {
                continue;
            }
            match png_decodificar(&bytes) {
                Ok(q) if (q.largura, q.altura) == (p.largura, p.altura) => d.colar_regiao(&lugar, &q.px()),
                Ok(_) => avisos.push(duas!("desenho {id} com tamanho errado foi trocado por um vazio", "drawing {id} had the wrong size and was replaced with an empty one")),
                Err(e) => avisos.push(duas!("desenho {id} ilegível ({e})", "drawing {id} is unreadable ({e})")),
            }
        }
        p.desenhos.insert(id, d);
    }
    let nomes: Vec<String> = p.audios.iter().map(|a| a.arquivo.clone()).collect();
    for nome in nomes {
        if nome.contains('/') || nome.contains('\\') || nome.starts_with('.') {
            avisos.push(duas!("áudio com nome inválido ignorado ({nome})", "audio with an invalid name ignored ({nome})"));
            continue;
        }
        match ler_audio(&nome) {
            Some(b) => {
                p.arquivos_audio.insert(nome, std::sync::Arc::new(b));
            }
            None => avisos.push(duas!("arquivo de áudio {nome} não encontrado", "audio file {nome} not found")),
        }
    }
    p.audios.retain(|a| p.arquivos_audio.contains_key(&a.arquivo));
    let maior = p.desenhos.keys().max().copied().unwrap_or(0);
    let dos_simbolos = p.simbolos.iter().flat_map(|s| s.camadas.iter().map(|c| c.id).chain([s.id]));
    let maior_c = p.camadas.iter().map(|c| c.id).chain(dos_simbolos).max().unwrap_or(0);
    p.proximo_id = p.proximo_id.max(maior.max(maior_c) + 1);
    // o fundo de antes da 1.0 vira a camada Background
    p.garantir_background();
    Ok((p, avisos))
}

pub fn carregar_pasta(dir: &Path) -> Resultado<(Projeto, Vec<Aviso>)> {
    let json = fs::read(dir.join("projeto.json"))?;
    let pasta_d = dir.join("desenhos");
    let nomes: BTreeSet<_> = fs::read_dir(&pasta_d).into_iter().flatten().flatten().filter_map(|e| parte_do_nome(&e.file_name().to_string_lossy())).collect();
    let ler = |id| nomes.iter().filter(|k| k.0 == id).filter_map(|k| Some((k.1, fs::read(pasta_d.join(nome_da_parte(id, k.1))).ok()?))).collect();
    montar(&json, ler, |nome| fs::read(dir.join("audios").join(nome)).ok())
}

// ---------------------------------------------------------------- .clipbook

/// Empacota o projeto num `.clipbook` (ZIP; PNGs sem recompressão).
pub fn exportar_clipbook(p: &Projeto) -> Resultado<Vec<u8>> {
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let guardar = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let comprimir = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    z.start_file("projeto.json", comprimir)?;
    z.write_all(json_do_projeto(p)?.as_bytes())?;
    for id in desenhos_em_uso(p) {
        if let Some(d) = p.desenhos.get(&id).filter(|d| !d.esta_vazio()) {
            for (k, png) in partes(d)? {
                z.start_file(format!("desenhos/{}", nome_da_parte(id, k)), guardar)?;
                z.write_all(&png)?;
            }
        }
    }
    for a in &p.audios {
        if let Some(bytes) = p.arquivos_audio.get(&a.arquivo) {
            z.start_file(format!("audios/{}", a.arquivo), guardar)?;
            z.write_all(bytes)?;
        }
    }
    Ok(z.finish()?.into_inner())
}

pub fn abrir_clipbook(bytes: &[u8]) -> Resultado<(Projeto, Vec<Aviso>)> {
    let mut z = zip::ZipArchive::new(Cursor::new(bytes))?;
    let mut json = Vec::new();
    z.by_name("projeto.json")?.read_to_end(&mut json)?;
    let nomes: BTreeSet<_> = z.file_names().filter_map(|n| n.ok()).filter_map(|n| parte_do_nome(n.strip_prefix("desenhos/")?)).collect();
    let z = std::cell::RefCell::new(z);
    montar(
        &json,
        |id| {
            let ler = |k| {
                let mut v = Vec::new();
                z.borrow_mut().by_name(&format!("desenhos/{}", nome_da_parte(id, k))).ok()?.read_to_end(&mut v).ok()?;
                Some((k, v))
            };
            nomes.iter().filter(|k| k.0 == id).filter_map(|k| ler(k.1)).collect()
        },
        |nome| {
            let mut v = Vec::new();
            z.borrow_mut().by_name(&format!("audios/{nome}")).ok()?.read_to_end(&mut v).ok()?;
            Some(v)
        },
    )
}

/// Abre qualquer arquivo suportado pelo conteúdo: `.clipbook` ou `.fc`.
pub fn abrir_arquivo(bytes: &[u8]) -> Resultado<(Projeto, Vec<Aviso>)> {
    let z = zip::ZipArchive::new(Cursor::new(bytes))?;
    let nomes: Vec<String> = z.file_names().filter_map(|n| n.ok().map(String::from)).collect();
    if nomes.iter().any(|n| n == "projeto.json") {
        abrir_clipbook(bytes)
    } else if nomes.iter().any(|n| n == "data/project.json") {
        importador_fc::importar(bytes)
    } else if nomes.iter().any(|n| n == "meta") {
        importador_fc_meta::importar(bytes)
    } else {
        Err(Erro::Formato(duas!("não é um .clipbook nem um .fc", "not a .clipbook or .fc file")))
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// As camadas de cima do Background (projetos sem ele ganham um ao abrir).
    fn normais(p: &Projeto) -> &[clipbook_nucleo::Camada] {
        &p.camadas[p.primeira_normal()..]
    }

    fn projeto_exemplo() -> Projeto {
        let mut p = Projeto::novo("teste", 16, 8, 12);
        let id = p.garantir_desenho(0, 0);
        let d = p.desenhos.get_mut(&id).unwrap();
        d.por(0, 0, [10, 20, 30, 255]);
        p.definir_exposicao(0, 0, 3);
        p.camadas[0].celulas.push(clipbook_nucleo::Celula::vazia(1));
        p
    }

    #[test]
    fn clipbook_ida_e_volta() {
        let p = projeto_exemplo();
        let z = exportar_clipbook(&p).unwrap();
        let (q, avisos) = abrir_arquivo(&z).unwrap();
        assert!(avisos.is_empty(), "{avisos:?}");
        assert_eq!(normais(&q), p.camadas);
        let id = normais(&q)[0].celulas[0].desenho.unwrap();
        assert_eq!(q.desenhos[&id].pixel(0, 0), [10, 20, 30, 255]);
        assert!(q.proximo_id > id);
    }

    /// Loop cortado no meio da volta: os passos que não aparecem também ficam guardados.
    #[test]
    fn loop_ida_e_volta() {
        let mut p = Projeto::novo("loop", 8, 8, 12);
        p.camadas[0].celulas = vec![clipbook_nucleo::Celula::vazia(1); 4];
        for i in 0..4 {
            let id = p.garantir_desenho(0, i);
            p.desenhos.get_mut(&id).unwrap().por(0, 0, [50 + i as u8, 0, 0, 255]);
        }
        let id = p.criar_laco(0, 0, 2);
        p.esticar_laco(0, id, 2);
        let (mut q, avisos) = abrir_arquivo(&exportar_clipbook(&p).unwrap()).unwrap();
        assert!(avisos.is_empty(), "{avisos:?}");
        assert_eq!(normais(&q), p.camadas);
        q.esticar_laco(1, id, 7);
        let tons: Vec<u8> = q.camadas[1].celulas.iter().map(|c| q.desenhos[&c.desenho.unwrap()].pixel(0, 0)[0]).collect();
        assert_eq!(tons, [50, 51, 52, 50, 51, 52, 50, 53]);
    }

    #[test]
    fn pasta_ida_e_volta_e_limpa_nao_usados() {
        let dir = std::env::temp_dir().join(format!("clipbook_teste_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut p = projeto_exemplo();
        salvar_pasta(&p, &dir, None).unwrap();
        let id = p.camadas[0].celulas[0].desenho.unwrap();
        assert!(dir.join(format!("desenhos/{id}.png")).exists());
        let (q, _) = carregar_pasta(&dir).unwrap();
        assert_eq!(q.desenhos[&id], p.desenhos[&id]);

        p.excluir_blocos(0, &[0]);
        salvar_pasta(&p, &dir, Some(&BTreeSet::new())).unwrap();
        assert!(!dir.join(format!("desenhos/{id}.png")).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn camera_e_desenho_fora_do_canvas_vao_e_voltam() {
        use clipbook_nucleo::{Camera, Pose};
        let mut p = projeto_exemplo();
        let id = p.garantir_desenho(0, 0);
        assert!(json_do_projeto(&p).unwrap().contains("\"versao_formato\": 1"), "sem câmera o arquivo é o de antes");
        let mut c = Camera::nova(p.largura, p.altura);
        c.por(7, Pose { c: [-20.0, 33.0], z: 2.5, r: 400.0 });
        c.chaves[0].velocidade = None;
        c.chaves[1].junto = true;
        p.camera = Some(c);
        let (w, h) = (p.largura as i32, p.altura as i32);
        for (k, (x, y)) in [(1, 1), (-1, 0), (-3 * w, 2 * h), (9 * w, h)].into_iter().enumerate() {
            p.desenhos.get_mut(&id).unwrap().por(x, y, [k as u8, 5, 6, 255]);
        }
        let dir = std::env::temp_dir().join(format!("cb_cam_{}", std::process::id()));
        salvar_pasta(&p, &dir, None).unwrap();
        for (q, avisos) in [carregar_pasta(&dir).unwrap(), abrir_clipbook(&exportar_clipbook(&p).unwrap()).unwrap()] {
            assert!(avisos.is_empty(), "{avisos:?}");
            assert_eq!((&q.camera, q.versao_formato), (&p.camera, 3));
            assert_eq!(q.desenhos[&id], p.desenhos[&id]);
        }
        // apagar o que está fora tira os arquivos; sem câmera, volta ao formato antigo
        let canvas = p.canvas();
        let so = p.desenhos[&id].recortado(&canvas);
        p.desenhos.insert(id, so);
        p.camera = None;
        salvar_pasta(&p, &dir, Some(&BTreeSet::from([id]))).unwrap();
        let sobrou = fs::read_dir(dir.join("desenhos")).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().starts_with(&format!("{id}_"))).count();
        assert_eq!(sobrou, 0);
        assert_eq!(carregar_pasta(&dir).unwrap().0.versao_formato, 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn tweening_mascara_e_distancia_vao_e_voltam() {
        use clipbook_nucleo::{Distancia, Instancia, Tween};
        let mut p = projeto_exemplo();
        assert!(!p.usa_formato_5());
        let dentro = p.camadas.clone();
        let s = p.adicionar_simbolo("boneco", dentro);
        let i = Instancia::nova(s, p.centro_do_simbolo(s));
        let t = p.nova_tweening(0, i.clone(), 0.0);
        p.por_no_tween(t, 1.5, &Instancia { p: [3.0, 2.0], rot: 33.0, ..i });
        let k = &mut p.camadas[t].tween.as_mut().unwrap().chaves;
        k[0].tween = Some(Tween { al: Some([[1.0, 2.0], [-1.0, 0.5]]), ..Default::default() });
        p.camadas[t].distancia = Distancia::Longe(0.4);
        let m = p.nova_camada();
        p.usar_como_mascara(m, true);
        p.recortar(m, t, true);
        assert!(p.usa_formato_5());
        let (q, avisos) = abrir_arquivo(&exportar_clipbook(&p).unwrap()).unwrap();
        assert!(avisos.is_empty(), "{avisos:?}");
        assert_eq!(q.versao_formato, 5);
        assert_eq!(normais(&q), p.camadas);
    }

    #[test]
    fn symbols_vao_e_voltam_do_arquivo() {
        use clipbook_nucleo::{Celula, Formato, Instancia};
        let mut p = projeto_exemplo();
        assert!(!serde_json::to_string(&p).unwrap().contains("simbolos"), "sem symbols o arquivo é o de antes");
        assert_eq!(p.versao_formato, 1);
        let mut d = p.desenho_vazio();
        d.por(0, 0, [0, 0, 0, 255]);
        let id = p.adicionar_desenho(d);
        let camadas = p.camada_de_um_frame(Celula::com(id, 1));
        let s = p.adicionar_simbolo("Robô", camadas);
        let i = Instancia { rot: 12.5, formato: Some(Formato::malha(&None, [0.0, 0.0, 4.0, 4.0])), ..Instancia::nova(s, [1.0, 1.0]) };
        p.camadas[0].celulas[0].simbolos = vec![i];
        let (q, avisos) = abrir_clipbook(&exportar_clipbook(&p).unwrap()).unwrap();
        assert!(avisos.is_empty(), "{avisos:?}");
        assert_eq!((normais(&q), &q.simbolos, q.versao_formato), (&p.camadas[..], &p.simbolos, 2));
        assert_eq!(q.desenhos[&id], p.desenhos[&id], "o desenho do symbol foi junto");
        // um symbol que sumiu do arquivo sai dos frames e avisa
        p.simbolos.clear();
        let (q, avisos) = abrir_clipbook(&exportar_clipbook(&p).unwrap()).unwrap();
        assert!(normais(&q)[0].celulas[0].simbolos.is_empty() && avisos.len() == 1);
    }

    /// Os projetos de antes da 1.0 ganham a camada Background ao abrir, e a tela fica igual.
    #[test]
    fn fundo_antigo_vira_background_e_volta_do_disco() {
        use clipbook_nucleo::Fundo;
        for antigo in [Fundo::Cor { rgba: [10, 200, 30, 255] }, Fundo::Imagem { desenho: 0 }] {
            let mut p = projeto_exemplo();
            let fundo = match antigo {
                Fundo::Imagem { .. } => {
                    let mut d = p.desenho_vazio();
                    d.por(3, 3, [1, 2, 3, 255]);
                    Fundo::Imagem { desenho: p.adicionar_desenho(d) }
                }
                f => f,
            };
            p.fundo_antigo = Some(fundo);
            let antes = clipbook_render::compor(&clipbook_render::Cena::simples(&p, 0));
            let dir = std::env::temp_dir().join(format!("cb_bg_{}_{}", std::process::id(), matches!(fundo, Fundo::Cor { .. })));
            let _ = fs::remove_dir_all(&dir);
            salvar_pasta(&p, &dir, None).unwrap();
            let (q, avisos) = carregar_pasta(&dir).unwrap();
            assert!(avisos.is_empty() && q.background() == Some(0) && q.camadas.len() == 2);
            assert_eq!(clipbook_render::compor(&clipbook_render::Cena::simples(&q, 0)), antes, "{fundo:?}: a tela fica igual");
            // salvo de novo: formato 6, com o fundo antigo junto para os apps de antes
            salvar_pasta(&q, &dir, None).unwrap();
            let json = fs::read_to_string(dir.join("projeto.json")).unwrap();
            assert!(json.contains("\"versao_formato\": 6") && json.contains("\"fundo\""), "{json}");
            let (r, _) = carregar_pasta(&dir).unwrap();
            assert_eq!(r.camadas, q.camadas, "o Background volta igual");
            assert_eq!(clipbook_render::compor(&clipbook_render::Cena::simples(&r, 0)), antes);
            let _ = fs::remove_dir_all(&dir);
        }
    }
}
