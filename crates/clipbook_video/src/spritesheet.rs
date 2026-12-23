//! Spritesheet dos symbols (relatório 1.0, seção 14): uma imagem com os desenhos e um arquivo
//! que diz onde cada frame está, no formato Sparrow v2 (XML, o do Adobe Animate e do FNF) ou
//! no JSON do TexturePacker (o do HaxeFlixel).
//!
//! Sempre corta as sobras (Trim) e junta os frames iguais (Stack frames). Cada symbol vira uma
//! animação com o nome dele: `bicho idle0000`, `bicho idle0001`...

use std::collections::HashMap;

use clipbook_nucleo::{Projeto, Retangulo};
use clipbook_render::{compor_regiao, reduzir, Cache, Cena};

/// Espaço entre os desenhos, para um não vazar no outro (o arquivo do Boyfriend usa 2).
pub const ESPACO: u32 = 2;
/// Passando disso de lado, celulares mais fracos podem não abrir a imagem.
pub const LADO_SEGURO: u32 = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormatoFolha {
    /// PNG + XML.
    Sparrow,
    /// PNG + JSON.
    Json,
}

impl FormatoFolha {
    pub fn extensao(self) -> &'static str {
        match self {
            FormatoFolha::Sparrow => "xml",
            FormatoFolha::Json => "json",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OpcoesFolha {
    pub formato: FormatoFolha,
    /// A mesma caixa para todas as animações, em volta do pivô: o personagem não pula.
    pub alinhar: bool,
    /// Repete os frames para tocar certo a 24 fps (o arquivo não guarda a velocidade).
    pub para_24: bool,
    /// 1.0, 0.75 ou 0.5.
    pub escala: f32,
}

impl Default for OpcoesFolha {
    fn default() -> Self {
        Self { formato: FormatoFolha::Sparrow, alinhar: true, para_24: true, escala: 1.0 }
    }
}

/// Um frame no arquivo: de onde sai na imagem e onde fica na caixa da animação.
#[derive(Clone, Debug, PartialEq)]
pub struct Entrada {
    pub nome: String,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    /// Onde o pedaço fica dentro da caixa (frameX = -dx no Sparrow).
    pub dx: i32,
    pub dy: i32,
    pub fw: u32,
    pub fh: u32,
}

pub struct Folha {
    pub largura: u32,
    pub altura: u32,
    /// RGBA, sem pré-multiplicar.
    pub px: Vec<u8>,
    pub entradas: Vec<Entrada>,
    /// Quantos desenhos diferentes ficaram na imagem.
    pub unicos: usize,
    /// Nomes que o jogo confunde (um começa com o outro): (o curto, o comprido).
    pub confunde: Vec<(String, String)>,
}

impl Folha {
    pub fn grande_demais(&self) -> bool {
        self.largura.max(self.altura) > LADO_SEGURO
    }

    pub fn png(&self) -> Result<Vec<u8>, png::EncodingError> {
        let mut v = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut v, self.largura, self.altura);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header()?.write_image_data(&self.px)?;
        }
        Ok(v)
    }

    /// O arquivo de texto, com `imagem` (sem o .png) como nome da imagem.
    pub fn texto(&self, formato: FormatoFolha, imagem: &str, escala: f32) -> String {
        match formato {
            FormatoFolha::Sparrow => self.xml(imagem),
            FormatoFolha::Json => self.json(imagem, escala),
        }
    }

    fn xml(&self, imagem: &str) -> String {
        let mut s = format!("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<TextureAtlas imagePath=\"{}.png\">\n", esc_xml(imagem));
        for e in &self.entradas {
            s += &format!(
                "\t<SubTexture name=\"{}\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" frameX=\"{}\" frameY=\"{}\" frameWidth=\"{}\" frameHeight=\"{}\"/>\n",
                esc_xml(&e.nome),
                e.x,
                e.y,
                e.w,
                e.h,
                -e.dx,
                -e.dy,
                e.fw,
                e.fh
            );
        }
        s + "</TextureAtlas>\n"
    }

    fn json(&self, imagem: &str, escala: f32) -> String {
        let mut s = String::from("{\n\t\"frames\": {");
        for (i, e) in self.entradas.iter().enumerate() {
            let cortado = e.w != e.fw || e.h != e.fh;
            s += &format!(
                "{}\n\t\t{}: {{\"frame\": {{\"x\": {}, \"y\": {}, \"w\": {}, \"h\": {}}}, \"rotated\": false, \"trimmed\": {}, \"spriteSourceSize\": {{\"x\": {}, \"y\": {}, \"w\": {}, \"h\": {}}}, \"sourceSize\": {{\"w\": {}, \"h\": {}}}}}",
                if i == 0 { "" } else { "," },
                esc_json(&e.nome),
                e.x,
                e.y,
                e.w,
                e.h,
                cortado,
                e.dx,
                e.dy,
                e.w,
                e.h,
                e.fw,
                e.fh
            );
        }
        s += &format!(
            "\n\t}},\n\t\"meta\": {{\"app\": \"ClipBook\", \"version\": \"1.0\", \"image\": {}, \"format\": \"RGBA8888\", \"size\": {{\"w\": {}, \"h\": {}}}, \"scale\": \"{}\"}}\n}}\n",
            esc_json(&format!("{imagem}.png")),
            self.largura,
            self.altura,
            escala
        );
        s
    }
}

fn esc_xml(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn esc_json(s: &str) -> String {
    serde_json_lite(s)
}

/// Uma string JSON, com aspas.
fn serde_json_lite(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o += "\\\"",
            '\\' => o += "\\\\",
            '\n' => o += "\\n",
            '\t' => o += "\\t",
            c if (c as u32) < 0x20 => o += &format!("\\u{:04x}", c as u32),
            c => o.push(c),
        }
    }
    o + "\""
}

/// Um desenho já cortado.
struct Pedaco {
    w: u32,
    h: u32,
    px: Vec<u8>,
    x: u32,
    y: u32,
}

/// Um frame de uma animação: qual pedaço, e onde a sobra começava (em relação ao pivô).
#[derive(Clone, Copy)]
struct Quadro {
    pedaco: Option<usize>,
    /// Caixa do que tem desenho, em relação ao pivô.
    caixa: [i32; 4],
}

/// Os symbols `ids`, nesta ordem, numa folha só.
pub fn gerar(p: &Projeto, ids: &[u64], o: &OpcoesFolha) -> Folha {
    let cache = Cache::default();
    let mut pedacos: Vec<Pedaco> = Vec::new();
    let mut por_pixels: HashMap<u64, Vec<usize>> = HashMap::new();
    let mut animacoes: Vec<(String, Vec<Quadro>)> = Vec::new();
    let escala = o.escala.clamp(0.1, 1.0);
    for &id in ids {
        let Some(s) = p.simbolo(id) else { continue };
        // o symbol sozinho num projeto de mentira, sem fundo e sem câmera
        let mut q = p.clone();
        q.camadas = s.camadas.clone();
        q.camera = None;
        q.fundo_antigo = None;
        let centro = p.centro_do_simbolo(id);
        let caixa = p.caixa_do_simbolo(id).unwrap_or([0.0, 0.0, p.largura as f64, p.altura as f64]);
        // folga para filtros como o desfoque
        let r = Retangulo::novo(caixa[0].floor() as i32 - 8, caixa[1].floor() as i32 - 8, caixa[2].ceil() as i32 + 8, caixa[3].ceil() as i32 + 8);
        let (rw, rh) = (r.largura().max(1), r.altura().max(1));
        let (ew, eh) = (((rw as f32 * escala).round() as u32).max(1), ((rh as f32 * escala).round() as u32).max(1));
        let piv = [((centro[0] - r.x0 as f64) * escala as f64).round() as i32, ((centro[1] - r.y0 as f64) * escala as f64).round() as i32];
        let mut quadros = Vec::new();
        // uma volta completa, mesmo com loop
        for f in 0..s.duracao().max(1) {
            let mut px = compor_regiao(&Cena { cache: Some(&cache), fundo: false, ..Cena::simples(&q, f) }, &r);
            if escala < 1.0 {
                px = reduzir(&px, rw, rh, ew, eh);
            }
            let quadro = match aparado(&px, ew, eh) {
                None => Quadro { pedaco: None, caixa: [0; 4] },
                Some(b) => {
                    let (w, h) = (b[2] - b[0], b[3] - b[1]);
                    let mut corte = Vec::with_capacity((w * h * 4) as usize);
                    for y in b[1]..b[3] {
                        let i = ((y * ew + b[0]) * 4) as usize;
                        corte.extend_from_slice(&px[i..i + (w * 4) as usize]);
                    }
                    // frame repetido não ocupa espaço
                    let chave = hash(&corte, w, h);
                    let lista = por_pixels.entry(chave).or_default();
                    let k = match lista.iter().copied().find(|&k| pedacos[k].w == w && pedacos[k].h == h && pedacos[k].px == corte) {
                        Some(k) => k,
                        None => {
                            pedacos.push(Pedaco { w, h, px: corte, x: 0, y: 0 });
                            lista.push(pedacos.len() - 1);
                            pedacos.len() - 1
                        }
                    };
                    Quadro { pedaco: Some(k), caixa: [b[0] as i32 - piv[0], b[1] as i32 - piv[1], b[2] as i32 - piv[0], b[3] as i32 - piv[1]] }
                }
            };
            quadros.push(quadro);
        }
        animacoes.push((s.nome.clone(), quadros));
    }
    let (largura, altura) = empacotar(&mut pedacos);
    let mut px = vec![0u8; (largura * altura * 4) as usize];
    for k in &pedacos {
        for y in 0..k.h {
            let de = (y * k.w * 4) as usize;
            let para = (((k.y + y) * largura + k.x) * 4) as usize;
            px[para..para + (k.w * 4) as usize].copy_from_slice(&k.px[de..de + (k.w * 4) as usize]);
        }
    }
    let caixa_de = |l: &[&(String, Vec<Quadro>)]| {
        let mut r: Option<[i32; 4]> = None;
        for q in l.iter().flat_map(|a| &a.1).filter(|q| q.pedaco.is_some()) {
            let c = q.caixa;
            r = Some(match r {
                None => c,
                Some(r) => [r[0].min(c[0]), r[1].min(c[1]), r[2].max(c[2]), r[3].max(c[3])],
            });
        }
        r.unwrap_or([0, 0, 1, 1])
    };
    let todas: Vec<&(String, Vec<Quadro>)> = animacoes.iter().collect();
    let geral = caixa_de(&todas);
    let fps = p.fps.max(1) as usize;
    let mut entradas = Vec::new();
    for a in &animacoes {
        let c = if o.alinhar { geral } else { caixa_de(&[a]) };
        let n = if o.para_24 { ((a.1.len() * 24) as f64 / fps as f64).round().max(1.0) as usize } else { a.1.len() };
        for i in 0..n {
            let q = a.1[(if o.para_24 { i * fps / 24 } else { i }).min(a.1.len() - 1)];
            let (x, y, w, h) = q.pedaco.map_or((0, 0, 0, 0), |k| (pedacos[k].x, pedacos[k].y, pedacos[k].w, pedacos[k].h));
            let (dx, dy) = if q.pedaco.is_some() { (q.caixa[0] - c[0], q.caixa[1] - c[1]) } else { (0, 0) };
            entradas.push(Entrada { nome: format!("{}{:04}", a.0, i), x, y, w, h, dx, dy, fw: (c[2] - c[0]) as u32, fh: (c[3] - c[1]) as u32 });
        }
    }
    let nomes: Vec<&String> = animacoes.iter().map(|a| &a.0).collect();
    let mut confunde = Vec::new();
    for a in &nomes {
        if let Some(b) = nomes.iter().find(|b| *b != a && b.starts_with(a.as_str())) {
            confunde.push(((*a).clone(), (*b).clone()));
        }
    }
    Folha { largura, altura, px, entradas, unicos: pedacos.len(), confunde }
}

/// A caixa do que tem alfa: [x0, y0, x1, y1).
fn aparado(px: &[u8], w: u32, h: u32) -> Option<[u32; 4]> {
    let (mut a, mut b, mut c, mut d) = (w, h, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if px[((y * w + x) * 4 + 3) as usize] != 0 {
                (a, b, c, d) = (a.min(x), b.min(y), c.max(x + 1), d.max(y + 1));
            }
        }
    }
    (c > a).then_some([a, b, c, d])
}

fn hash(px: &[u8], w: u32, h: u32) -> u64 {
    // FNV-1a: só para achar os candidatos; a comparação é pixel a pixel
    let mut v: u64 = 0xcbf29ce484222325 ^ ((w as u64) << 32 | h as u64);
    for &b in px {
        v = (v ^ b as u64).wrapping_mul(0x100000001b3);
    }
    v
}

/// Prateleiras: tenta várias larguras e fica com a menor área, mais perto do quadrado.
fn empacotar(v: &mut [Pedaco]) -> (u32, u32) {
    if v.is_empty() {
        return (1, 1);
    }
    let mut ordem: Vec<usize> = (0..v.len()).collect();
    ordem.sort_by(|&a, &b| v[b].h.cmp(&v[a].h).then(v[b].w.cmp(&v[a].w)));
    let maior = v.iter().map(|k| k.w).max().unwrap_or(1) + ESPACO * 2;
    let mut melhor: Option<(f64, u32, u32, Vec<(u32, u32)>)> = None;
    let mut l = maior;
    loop {
        let (mut x, mut y, mut alt, mut lg) = (ESPACO, ESPACO, 0, 0);
        let pos: Vec<(u32, u32)> = ordem
            .iter()
            .map(|&i| {
                let k = &v[i];
                if x + k.w + ESPACO > l {
                    (x, y, alt) = (ESPACO, y + alt + ESPACO, 0);
                }
                let p = (x, y);
                x += k.w + ESPACO;
                alt = alt.max(k.h);
                lg = lg.max(x);
                p
            })
            .collect();
        let al = y + alt + ESPACO;
        let custo = lg as f64 * al as f64 * (1.0 + (lg as f64 / al as f64).ln().abs() * 0.08);
        if melhor.as_ref().is_none_or(|m| custo < m.0) {
            melhor = Some((custo, lg, al, pos));
        }
        if l >= LADO_SEGURO.max(maior) {
            break;
        }
        l = ((l as f64 * 1.15).ceil() as u32).min(LADO_SEGURO.max(maior));
    }
    let (_, lg, al, pos) = melhor.unwrap();
    for (n, &i) in ordem.iter().enumerate() {
        (v[i].x, v[i].y) = pos[n];
    }
    (lg, al)
}

/// Os dois arquivos, com o mesmo nome, num zip.
pub fn zip_da_folha(folha: &Folha, formato: FormatoFolha, nome: &str, escala: f32) -> Result<Vec<u8>, crate::Erro> {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let guardar = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    z.start_file(format!("{nome}.png"), guardar)?;
    std::io::Write::write_all(&mut z, &folha.png()?)?;
    z.start_file(format!("{nome}.{}", formato.extensao()), zip::write::SimpleFileOptions::default())?;
    std::io::Write::write_all(&mut z, folha.texto(formato, nome, escala).as_bytes())?;
    Ok(z.finish()?.into_inner())
}

#[cfg(test)]
mod testes {
    use super::*;
    use clipbook_nucleo::Celula;

    /// Um quadrado de `cor` em (x, y), num symbol de `n` frames que anda `passo` por frame.
    fn simbolo(p: &mut Projeto, nome: &str, n: u32, passo: i32, cor: [u8; 4]) -> u64 {
        let mut celulas = Vec::new();
        for f in 0..n as i32 {
            let mut d = p.desenho_vazio();
            for y in 10..20 {
                for x in 10 + f * passo..22 + f * passo {
                    d.por(x, y, cor);
                }
            }
            celulas.push(Celula::com(p.adicionar_desenho(d), 1));
        }
        let mut c = p.camada_de_um_frame(Celula::vazia(1));
        c[0].celulas = celulas;
        p.adicionar_simbolo(nome, c)
    }

    /// Remonta cada frame lendo só a folha e as medidas, como o jogo faz.
    fn remontar(f: &Folha, e: &Entrada) -> Vec<u8> {
        let mut out = vec![0u8; (e.fw * e.fh * 4) as usize];
        for y in 0..e.h {
            for x in 0..e.w {
                let de = (((e.y + y) * f.largura + e.x + x) * 4) as usize;
                let (px, py) = (x as i32 + e.dx, y as i32 + e.dy);
                let para = ((py as u32 * e.fw + px as u32) * 4) as usize;
                out[para..para + 4].copy_from_slice(&f.px[de..de + 4]);
            }
        }
        out
    }

    #[test]
    fn junta_os_iguais_e_cada_frame_volta_igual() {
        let mut p = Projeto::novo("t", 64, 48, 12);
        let parado = simbolo(&mut p, "bicho idle", 3, 0, [200, 30, 30, 255]);
        let anda = simbolo(&mut p, "bicho up", 2, 4, [30, 30, 200, 255]);
        let anda2 = simbolo(&mut p, "bicho up miss", 1, 0, [30, 200, 30, 255]);
        for alinhar in [true, false] {
            for para_24 in [true, false] {
                let o = OpcoesFolha { alinhar, para_24, ..Default::default() };
                let f = gerar(&p, &[parado, anda, anda2], &o);
                // 3 frames iguais do parado viram 1 pedaço; o que anda tem 2 iguais (só muda o lugar)
                assert_eq!(f.unicos, 3, "{o:?}");
                let n = |nome: &str| f.entradas.iter().filter(|e| e.nome.len() == nome.len() + 4 && e.nome.starts_with(nome)).count();
                assert_eq!((n("bicho idle"), n("bicho up")), if para_24 { (6, 4) } else { (3, 2) });
                // as caixas do mesmo symbol têm o mesmo tamanho; o pedaço anda dentro dela
                let ups: Vec<&Entrada> = f.entradas.iter().filter(|e| e.nome.starts_with("bicho up0")).collect();
                let a = remontar(&f, ups[0]);
                let b = remontar(&f, ups.last().unwrap());
                assert_ne!(a, b, "o desenho andou");
                assert!(ups.iter().all(|e| (e.fw, e.fh) == (ups[0].fw, ups[0].fh)));
                if alinhar {
                    assert!(f.entradas.iter().all(|e| (e.fw, e.fh) == (f.entradas[0].fw, f.entradas[0].fh)), "a mesma caixa para todas");
                }
                // o pivô fica no mesmo lugar: o quadrado parado aparece sempre no mesmo ponto
                let idle: Vec<Vec<u8>> = f.entradas.iter().filter(|e| e.nome.starts_with("bicho idle")).map(|e| remontar(&f, e)).collect();
                assert!(idle.windows(2).all(|w| w[0] == w[1]));
            }
        }
        let f = gerar(&p, &[parado, anda, anda2], &OpcoesFolha::default());
        assert_eq!(f.confunde, vec![("bicho up".to_string(), "bicho up miss".to_string())]);
        let xml = f.texto(FormatoFolha::Sparrow, "bicho", 1.0);
        assert!(xml.contains("<TextureAtlas imagePath=\"bicho.png\">") && xml.contains("name=\"bicho idle0000\"") && xml.contains("frameWidth="));
        let json: serde_json::Value = serde_json::from_str(&f.texto(FormatoFolha::Json, "bicho", 0.5)).unwrap();
        assert_eq!(json["meta"]["image"], "bicho.png");
        assert_eq!(json["frames"].as_object().unwrap().len(), f.entradas.len());
        // nenhum desenho encosta no outro: há 2 pontos entre eles
        let usados: std::collections::BTreeSet<(u32, u32, u32, u32)> = f.entradas.iter().filter(|e| e.w > 0).map(|e| (e.x, e.y, e.w, e.h)).collect();
        for a in &usados {
            for b in &usados {
                let longe = a.0 + a.2 + ESPACO <= b.0 || b.0 + b.2 + ESPACO <= a.0 || a.1 + a.3 + ESPACO <= b.1 || b.1 + b.3 + ESPACO <= a.1;
                assert!(a == b || longe, "{a:?} {b:?}");
            }
        }
        let z = zip_da_folha(&f, FormatoFolha::Json, "bicho", 1.0).unwrap();
        let ar = zip::ZipArchive::new(std::io::Cursor::new(z)).unwrap();
        let nomes: Vec<String> = ar.file_names().map(|n| n.unwrap().to_string()).collect();
        assert_eq!(nomes, ["bicho.png", "bicho.json"]);
    }

    #[test]
    fn metade_do_tamanho() {
        let mut p = Projeto::novo("t", 64, 48, 12);
        let s = simbolo(&mut p, "a", 1, 0, [9, 9, 9, 255]);
        let f = gerar(&p, &[s], &OpcoesFolha { escala: 0.5, ..Default::default() });
        assert_eq!((f.entradas[0].w, f.entradas[0].h), (6, 5));
    }
}
