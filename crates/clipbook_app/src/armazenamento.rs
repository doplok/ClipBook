//! Onde os projetos ficam no aparelho e como a galeria os encontra.
//!
//! `<raiz>/projetos/<pasta>/projeto.json`, `desenhos/`, `miniaturas/capa.png`
//! `<raiz>/lixeira/<pasta>` (30 dias)
//! `<raiz>/exportados/` (.clipbook gerados pelo botão compartilhar)

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use clipbook_arquivo::{self as arquivo, Aviso, Resultado};
use clipbook_nucleo::{Desenho, Projeto};

pub const DIAS_NA_LIXEIRA: u64 = 30;

#[derive(Clone, Debug)]
pub struct InfoProjeto {
    pub dir: PathBuf,
    pub nome: String,
    pub fps: u16,
    pub frames: u32,
    pub modificado: SystemTime,
}

impl InfoProjeto {
    pub fn duracao_texto(&self) -> String {
        let s = self.frames / self.fps.max(1) as u32;
        format!("{}:{:02}", s / 60, s % 60)
    }
}

pub struct Armazenamento {
    pub raiz: PathBuf,
}

impl Armazenamento {
    /// Lê e remove os arquivos `*.bin` da pasta `entrada/` (os `.tmp` ainda estão sendo copiados).
    /// Arquivos que chegaram de fora (Android: "Abrir com", "Compartilhar", seletor).
    /// Cada `X.bin` pode vir com `X.nome` (nome original do arquivo).
    pub fn tirar_entrada(&self) -> Vec<(Option<String>, Vec<u8>)> {
        let Ok(ls) = std::fs::read_dir(self.raiz.join("entrada")) else { return Vec::new() };
        let mut caminhos: Vec<_> = ls.flatten().map(|e| e.path()).filter(|c| c.extension().is_some_and(|x| x == "bin")).collect();
        caminhos.sort();
        caminhos
            .into_iter()
            .filter_map(|c| {
                let b = std::fs::read(&c).ok();
                let _ = std::fs::remove_file(&c);
                let lateral = c.with_extension("nome");
                let nome = std::fs::read_to_string(&lateral).ok().map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
                let _ = std::fs::remove_file(&lateral);
                b.map(|b| (nome, b))
            })
            .collect()
    }

    pub fn new(raiz: PathBuf) -> Self {
        let a = Self { raiz };
        let _ = fs::create_dir_all(a.projetos());
        let _ = fs::create_dir_all(a.lixeira());
        let _ = fs::create_dir_all(a.exportados());
        a.limpar_lixeira();
        a
    }

    pub fn projetos(&self) -> PathBuf {
        self.raiz.join("projetos")
    }
    pub fn lixeira(&self) -> PathBuf {
        self.raiz.join("lixeira")
    }
    pub fn exportados(&self) -> PathBuf {
        self.raiz.join("exportados")
    }

    /// Caminho livre (sem extensão) para um arquivo exportado.
    pub fn caminho_exportado(&self, nome: &str) -> PathBuf {
        let base = self.exportados();
        let _ = fs::create_dir_all(&base);
        let limpo: String = nome.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).take(40).collect();
        let limpo = if limpo.trim_matches('_').is_empty() { "animacao".to_string() } else { limpo };
        let ocupado = |c: &Path| ["mp4", "gif", "clipbook"].iter().any(|e| c.with_extension(e).exists());
        let mut c = base.join(&limpo);
        let mut n = 2;
        while ocupado(&c) {
            c = base.join(format!("{limpo}_{n}"));
            n += 1;
        }
        c
    }

    /// Filmes e GIFs exportados, mais novos primeiro: (caminho, bytes).
    pub fn filmes(&self) -> Vec<(PathBuf, u64)> {
        let mut v: Vec<(PathBuf, u64, SystemTime)> = fs::read_dir(self.exportados())
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "mp4" || x == "gif"))
            .filter_map(|e| {
                let m = e.metadata().ok()?;
                Some((e.path(), m.len(), m.modified().ok()?))
            })
            .collect();
        v.sort_by(|a, b| b.2.cmp(&a.2));
        v.into_iter().map(|(c, t, _)| (c, t)).collect()
    }

    /// Projetos, editados por último primeiro.
    pub fn listar(&self) -> Vec<InfoProjeto> {
        listar_em(&self.projetos())
    }

    /// Cria a pasta de um projeto novo e salva.
    pub fn criar(&self, p: &Projeto) -> Resultado<PathBuf> {
        let dir = pasta_livre(&self.projetos(), &p.nome);
        arquivo::salvar_pasta(p, &dir, None)?;
        salvar_capa(p, &dir);
        Ok(dir)
    }

    /// Importa um `.fc` ou `.clipbook` como projeto novo.
    pub fn importar(&self, bytes: &[u8]) -> Resultado<(PathBuf, Projeto, Vec<Aviso>)> {
        let (p, avisos) = arquivo::abrir_arquivo(bytes)?;
        let dir = self.criar(&p)?;
        Ok((dir, p, avisos))
    }

    pub fn duplicar(&self, dir: &Path) -> Resultado<PathBuf> {
        let (mut p, _) = arquivo::carregar_pasta(dir)?;
        p.nome = tf!("{} (cópia)", p.nome);
        self.criar(&p)
    }

    pub fn renomear(&self, dir: &Path, nome: &str) -> Resultado<()> {
        let (mut p, _) = arquivo::carregar_pasta(dir)?;
        p.nome = nome.trim().to_string();
        arquivo::salvar_pasta(&p, dir, Some(&Default::default()))
    }

    /// Manda para a lixeira (recuperável por 30 dias).
    pub fn apagar(&self, dir: &Path) -> std::io::Result<()> {
        let nome = dir.file_name().map(|n| n.to_owned()).unwrap_or_default();
        fs::rename(dir, pasta_livre(&self.lixeira(), &nome.to_string_lossy()))
    }

    pub fn exportar_clipbook(&self, p: &Projeto) -> Resultado<PathBuf> {
        let caminho = pasta_livre(&self.exportados(), &p.nome).with_extension("clipbook");
        fs::write(&caminho, arquivo::exportar_clipbook(p)?)?;
        Ok(caminho)
    }

    fn limpar_lixeira(&self) {
        let limite = SystemTime::now() - Duration::from_secs(DIAS_NA_LIXEIRA * 24 * 3600);
        for e in fs::read_dir(self.lixeira()).into_iter().flatten().flatten() {
            let velho = e.metadata().and_then(|m| m.modified()).map(|t| t < limite).unwrap_or(false);
            if velho {
                let _ = fs::remove_dir_all(e.path());
            }
        }
    }
}

fn ler_info(dir: &Path) -> Option<InfoProjeto> {
    let json = dir.join("projeto.json");
    let meta = fs::metadata(&json).ok()?;
    let p: Projeto = serde_json_leve(&fs::read(&json).ok()?)?;
    Some(InfoProjeto { dir: dir.to_path_buf(), nome: p.nome.clone(), fps: p.fps, frames: p.duracao(), modificado: meta.modified().ok()? })
}

fn serde_json_leve(bytes: &[u8]) -> Option<Projeto> {
    // Só a estrutura (os pixels não são carregados para a galeria).
    clipbook_arquivo_json(bytes)
}

fn clipbook_arquivo_json(bytes: &[u8]) -> Option<Projeto> {
    serde_json::from_slice(bytes).ok()
}

/// Nome de pasta seguro e ainda não usado.
fn pasta_livre(base: &Path, nome: &str) -> PathBuf {
    let limpo: String = nome
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .take(40)
        .collect();
    let limpo = if limpo.trim_matches('_').is_empty() { "projeto".to_string() } else { limpo };
    let mut dir = base.join(&limpo);
    let mut n = 2;
    while dir.exists() || dir.with_extension("clipbook").exists() {
        dir = base.join(format!("{limpo}_{n}"));
        n += 1;
    }
    dir
}

/// Capa = primeiro frame com desenho, 320 px de largura.
/// Projetos de uma pasta, editados por último primeiro.
pub fn listar_em(pasta: &Path) -> Vec<InfoProjeto> {
    let mut v: Vec<InfoProjeto> = fs::read_dir(pasta).into_iter().flatten().flatten().filter_map(|e| ler_info(&e.path())).collect();
    v.sort_by(|a, b| b.modificado.cmp(&a.modificado));
    v
}

pub fn salvar_capa(p: &Projeto, dir: &Path) {
    let frame = (0..p.duracao())
        .find(|&f| (0..p.camadas.len()).any(|c| p.celula_viva(c, f).is_some_and(|(cel, _)| p.caixa_da_celula(&cel).is_some())))
        .unwrap_or(0);
    let (w, h, px) = clipbook_render::miniatura(p, frame, 320);
    let _ = fs::create_dir_all(dir.join("miniaturas"));
    if let Ok(png) = arquivo::png_codificar(&Desenho::de_px(w, h, &px)) {
        let _ = fs::write(dir.join("miniaturas").join("capa.png"), png);
    }
}

pub fn ler_capa(dir: &Path) -> Option<Desenho> {
    arquivo::png_decodificar(&fs::read(dir.join("miniaturas").join("capa.png")).ok()?).ok()
}
