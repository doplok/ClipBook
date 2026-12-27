//! Núcleo do ClipBook: o modelo de dados da animação.
//!
//! Projeto → Camadas → Células. Cada célula aponta para um desenho (ou nenhum,
//! frame vazio) e tem uma **exposição**: quantos frames da animação ela fica na
//! tela. "Expandir" um frame é aumentar a exposição, nunca copiar o desenho.
//!
//! Este crate não depende de Android, GPU nem disco: é testado no PC com
//! `cargo test`.

mod aparencia;
pub mod nomes;
mod biblioteca;
mod camera;
mod clipe;
mod desenho;
mod frames;
mod historico;
mod mascara;
mod mover;
mod movimento;
mod prender;
mod simbolo;
mod trechos;
mod tween;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub use aparencia::{BrilhoEmVolta, Cor, Desfoque, Filtros, Sombra, MAX_DESFOQUE};
pub use biblioteca::{Pasta, Repetido};
pub use camera::{FOLGA_CHAVES, fps_liso, passo_do_giro, Camera, Chave, FpsDaCamera, Pose, CANVAS_PARA_O_LADO, VEL_CONSTANTE, ZOOM_MAX, ZOOM_MIN};
pub use desenho::{diferenca, misturar, misturar_modo, Desenho, ModoMistura, Retangulo, BLOCO, MAX_REDUCAO};
pub use frames::{FramesCopiados, Instantaneo, Laco, NoLaco, Passo};
pub use movimento::{
    adicionar_ponto, alternar_curva, andado, bezier, direcoes, mais_perto, posicoes, trechos, Movimento, PontoCaminho, MAX_FRAMES_MOVIMENTO, MAX_PONTOS,
};
pub use mascara::{mascara_de, ver as matriz_da_camera, Distancia, Mascara};
pub use prender::{aplicar, inv, mul, celula_viva, celula_viva_em, depende};
pub use tween::{degrau, no_caminho, ritmo, ChaveTween, Curva, Mexida, Parte, Pedaco, Tween, Tweening, MAX_TWEENINGS, PRONTAS, QUASE};
pub use simbolo::{cantos, entre, forma, homografia, sem_dobra, unir, Caixa, Formato, Giro, Instancia, Lado, ModoSimbolo, Simbolo, MALHA, MAX_NIVEIS};
pub use historico::{Efeito, Historico, Mudanca};
pub use trechos::{arquivos_usados, dividir_audio, lugar_livre, pode_dividir_audio, sobrepor, MAX_ARQUIVOS_AUDIO, MAX_TRECHOS, TRECHO_MIN};

/// Identificador estável de um desenho. Reordenar frames não muda ids.
pub type DesenhoId = u64;

/// Exposição máxima de uma célula (em frames).
pub const EXPOSICAO_MAX: u16 = 999;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Celula {
    /// `None` = frame vazio.
    pub desenho: Option<DesenhoId>,
    /// Quantos frames esta célula ocupa (>= 1).
    pub exposicao: u16,
    /// O desenho é dividido com outras células só para economizar memória (frames repetidos
    /// de uma importação). Ao mexer nesta célula ela ganha uma cópia só dela. Diferente do
    /// "vincular", em que mexer num muda todos.
    #[serde(default, skip_serializing_if = "nao")]
    pub copia: bool,
    /// A célula faz parte de um loop da camada (sempre com exposição 1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub laco: Option<NoLaco>,
    /// Quanto o desenho aparece deslocado (x, y), em pixels. Só em cópias (frames do Inbetween):
    /// ao desenhar na célula, ela ganha um desenho só dela, já no lugar.
    #[serde(default, skip_serializing_if = "parado")]
    pub desloc: [i32; 2],
    /// Frame criado por um [`Movimento`] da camada.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub movimento: Option<u64>,
    /// Symbols deste frame, de baixo para cima. Ficam por cima do desenho.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub simbolos: Vec<Instancia>,
    /// Só nos pedaços da camada Background: a cor e se o fundo aparece.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fundo: Option<PedacoFundo>,
}

/// Um pedaço da camada Background (o fundo entre dois cortes).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PedacoFundo {
    pub cor: [u8; 4],
    /// Desligado, o pedaço não tem fundo: o editor mostra o quadriculado, e o PNG sai transparente.
    pub visivel: bool,
}

impl Default for PedacoFundo {
    fn default() -> Self {
        Self { cor: COR_PAPEL, visivel: true }
    }
}

fn parado(d: &[i32; 2]) -> bool {
    *d == [0, 0]
}

fn nao(v: &bool) -> bool {
    !*v
}

impl Celula {
    pub fn vazia(exposicao: u16) -> Self {
        Self { desenho: None, exposicao: exposicao.max(1), copia: false, laco: None, desloc: [0, 0], movimento: None, simbolos: Vec::new(), fundo: None }
    }
    pub fn com(desenho: DesenhoId, exposicao: u16) -> Self {
        Self { desenho: Some(desenho), ..Self::vazia(exposicao) }
    }
    /// Tem desenho ou symbol?
    pub fn tem_conteudo(&self) -> bool {
        self.desenho.is_some() || !self.simbolos.is_empty()
    }
    /// O desenho e quanto ele aparece deslocado.
    pub fn imagem(&self) -> Option<(DesenhoId, [i32; 2])> {
        Some((self.desenho?, self.desloc))
    }
    /// Frame que divide o desenho até ser editado (ver [`Celula::copia`]).
    pub fn copia_de(desenho: DesenhoId) -> Self {
        Self { desenho: Some(desenho), copia: true, ..Self::vazia(1) }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Camada {
    pub id: u64,
    pub nome: String,
    pub visivel: bool,
    pub travada: bool,
    /// 0.0 a 1.0
    pub opacidade: f32,
    /// Como a camada se mistura com o que está embaixo. Projetos antigos não têm o campo: Normal.
    #[serde(default, skip_serializing_if = "ModoMistura::e_normal")]
    pub modo: ModoMistura,
    pub celulas: Vec<Celula>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lacos: Vec<Laco>,
    /// Caminhos do Inbetween, para reabrir e mudar.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub movimentos: Vec<Movimento>,
    /// Camada Tweening: o que aparece sai destes keyframes, e `celulas` fica vazia.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tween: Option<Tweening>,
    #[serde(default, skip_serializing_if = "Distancia::normal")]
    pub distancia: Distancia,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mascara: Option<Mascara>,
    /// A camada Background: sempre a de baixo, não sai, não muda de lugar e não conta no limite.
    /// Cada célula é um pedaço do fundo, e a última vai até o fim da animação.
    #[serde(default, skip_serializing_if = "nao")]
    pub background: bool,
}

impl Camada {
    pub fn nova(id: u64, nome: impl Into<String>) -> Self {
        Self { id, nome: nome.into(), visivel: true, travada: false, opacidade: 1.0, modo: ModoMistura::Normal, celulas: Vec::new(), lacos: Vec::new(), movimentos: Vec::new(), tween: None, distancia: Distancia::Normal, mascara: None, background: false }
    }

    /// A camada Background, com um pedaço só.
    pub fn nova_background(id: u64, fundo: PedacoFundo, desenho: Option<DesenhoId>) -> Self {
        Self { background: true, celulas: vec![Celula { desenho, fundo: Some(fundo), ..Celula::vazia(1) }], ..Self::nova(id, "Background") }
    }

    /// Total de frames que a camada ocupa (soma das exposições, ou até o último keyframe).
    pub fn duracao(&self) -> u32 {
        if let Some(t) = &self.tween {
            return t.duracao();
        }
        self.celulas.iter().map(|c| c.exposicao as u32).sum()
    }

    /// Frame em que a célula `indice` começa.
    pub fn inicio_da_celula(&self, indice: usize) -> u32 {
        self.celulas[..indice.min(self.celulas.len())].iter().map(|c| c.exposicao as u32).sum()
    }

    /// Índice da célula que aparece no `frame`, se houver.
    pub fn celula_no_frame(&self, frame: u32) -> Option<usize> {
        let mut inicio = 0u32;
        for (i, c) in self.celulas.iter().enumerate() {
            let fim = inicio + c.exposicao as u32;
            if frame < fim {
                return Some(i);
            }
            inicio = fim;
        }
        // o último pedaço do fundo vai até o fim da animação
        if self.background { self.celulas.len().checked_sub(1) } else { None }
    }

    /// A célula que aparece no `frame` e há quantos frames ela está na tela (para a animação de
    /// dentro dos symbols).
    pub fn celula_e_tempo(&self, frame: u32) -> Option<(usize, u32)> {
        let i = self.celula_no_frame(frame)?;
        let antes = if self.celulas[i].simbolos.is_empty() { 0 } else { self.decorrido(i) + frame - self.inicio_da_celula(i) };
        Some((i, antes))
    }

    /// Frames que a célula já estava na tela antes de começar: num loop de um frame só, a
    /// animação de dentro dos symbols continua de uma volta para a outra.
    pub fn decorrido(&self, celula: usize) -> u32 {
        match self.celulas[celula].laco {
            Some(no) if !self.celulas[celula].simbolos.is_empty() && self.laco(no.id).is_some_and(|l| l.ciclo.len() == 1) => (celula - self.bloco(celula).start) as u32,
            _ => 0,
        }
    }

    /// Desenho visível no `frame` (None se vazio ou fora da camada).
    pub fn desenho_no_frame(&self, frame: u32) -> Option<DesenhoId> {
        self.celula_no_frame(frame).and_then(|i| self.celulas[i].desenho)
    }

    /// Desenho visível no `frame` e o deslocamento dele.
    pub fn imagem_no_frame(&self, frame: u32) -> Option<(DesenhoId, [i32; 2])> {
        self.celula_no_frame(frame).and_then(|i| self.celulas[i].imagem())
    }

    /// Índices das células com desenho antes/depois de `indice`, mais perto primeiro.
    /// Conta **desenhos**, não frames — é o que o onion skin usa.
    pub fn vizinhos_com_desenho(&self, indice: usize, antes: usize, depois: usize) -> (Vec<usize>, Vec<usize>) {
        // num loop, o mesmo desenho aparece várias vezes: cada um conta uma vez só
        let pegar = |lista: &mut dyn Iterator<Item = usize>, quantos: usize| {
            let mut vistos = vec![self.celulas.get(indice).map(|c| (c.desenho, &c.simbolos))];
            let mut v = Vec::new();
            for i in lista {
                if v.len() == quantos {
                    break;
                }
                let c = &self.celulas[i];
                let este = Some((c.desenho, &c.simbolos));
                if !c.tem_conteudo() || (c.laco.is_some() && vistos.contains(&este)) {
                    continue;
                }
                vistos.push(este);
                v.push(i);
            }
            v
        };
        let a = pegar(&mut (0..indice.min(self.celulas.len())).rev(), antes);
        let d = pegar(&mut (indice + 1..self.celulas.len()), depois);
        (a, d)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Fundo {
    Cor { rgba: [u8; 4] },
    /// Imagem de fundo do tamanho do canvas.
    Imagem { desenho: DesenhoId },
}

/// Um trecho de áudio na timeline (tempos em segundos).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FaixaAudio {
    pub nome: String,
    /// Nome do arquivo em `audios/` dentro da pasta do projeto
    pub arquivo: String,
    /// Onde o som começa na animação
    pub inicio: f64,
    /// Quanto do começo do arquivo é pulado
    #[serde(default)]
    pub corte: f64,
    /// Quanto do arquivo toca (a partir do corte)
    pub duracao: f64,
    #[serde(default = "volume_padrao")]
    pub volume: f32,
    #[serde(default)]
    pub mudo: bool,
    /// Em qual pista (linha) do editor de áudio o trecho fica. Só organiza; todas tocam juntas.
    #[serde(default, skip_serializing_if = "e_zero")]
    pub pista: u8,
}

fn e_zero(v: &u8) -> bool {
    *v == 0
}

fn volume_padrao() -> f32 {
    1.0
}

impl FaixaAudio {
    pub fn fim(&self) -> f64 {
        self.inicio + self.duracao
    }
}

/// Um projeto de animação.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Projeto {
    pub versao_formato: u32,
    pub nome: String,
    pub largura: u32,
    pub altura: u32,
    pub fps: u16,
    /// O fundo dos projetos de antes da 1.0. Ao abrir, vira a camada Background
    /// ([`Projeto::garantir_background`]); ao salvar, o arquivo guarda o primeiro pedaço aqui, para
    /// um ClipBook antigo conseguir abrir e avisar que o projeto é mais novo.
    #[serde(rename = "fundo", default, skip_serializing_if = "Option::is_none")]
    pub fundo_antigo: Option<Fundo>,
    /// De baixo para cima: a camada 0 é desenhada primeiro.
    pub camadas: Vec<Camada>,
    /// A Biblioteca, do mais novo para o mais antigo.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub simbolos: Vec<Simbolo>,
    /// Pastas da Biblioteca, na ordem em que aparecem.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pastas: Vec<Pasta>,
    /// Sem ela, o vídeo mostra o canvas.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<Camera>,
    /// Os pixels ficam fora do JSON (em `desenhos/<id>.png`).
    #[serde(skip)]
    pub desenhos: BTreeMap<DesenhoId, Desenho>,
    pub proximo_id: u64,
    #[serde(default)]
    pub audios: Vec<FaixaAudio>,
    /// Bytes dos arquivos de áudio (ficam em `audios/<nome>`, fora do JSON)
    #[serde(skip)]
    pub arquivos_audio: BTreeMap<String, std::sync::Arc<Vec<u8>>>,
}

/// Formato mais novo que este app entende. 2 = com symbols; 3 = com câmera ou desenhos fora do
/// canvas; 4 = com cor, filtros e o resto da 0.9; 5 = com Tweening, symbols presos, máscara ou
/// camadas Longe e Presas na tela. Sem isso, o projeto continua no formato antigo e abre em versões
/// antigas do app.
/// 6 = com a camada Background.
pub const VERSAO_FORMATO: u32 = 6;
pub const COR_PAPEL: [u8; 4] = [250, 249, 246, 255];

impl Projeto {
    /// Índice da camada Background, se o projeto já tem uma (sempre a 0).
    pub fn background(&self) -> Option<usize> {
        self.camadas.first().is_some_and(|c| c.background).then_some(0)
    }

    /// Cria a camada Background com o fundo de antes (cor ou imagem), se ainda não existe. A
    /// aparência não muda: a cor fica embaixo e a imagem por cima dela, como antes.
    pub fn garantir_background(&mut self) -> usize {
        if let Some(b) = self.background() {
            self.fundo_antigo = None;
            return b;
        }
        let (cor, desenho) = match self.fundo_antigo.take() {
            Some(Fundo::Cor { rgba }) => (rgba, None),
            Some(Fundo::Imagem { desenho }) => (COR_PAPEL, Some(desenho)),
            None => (COR_PAPEL, None),
        };
        let id = self.novo_id();
        self.camadas.insert(0, Camada::nova_background(id, PedacoFundo { cor, visivel: true }, desenho));
        0
    }

    /// Troca o fundo inteiro por uma cor ou imagem (importar de outro app). Fica um pedaço só.
    pub fn por_fundo(&mut self, f: Fundo) {
        if let Some(b) = self.background() {
            self.camadas.remove(b);
        }
        self.fundo_antigo = Some(f);
        self.garantir_background();
    }

    /// O pedaço do fundo no `frame`: a cor (`None` se o pedaço está desligado) e o desenho dele.
    /// Sem camada Background, o papel.
    pub fn fundo_em(&self, frame: u32) -> (Option<[u8; 4]>, Option<DesenhoId>) {
        let Some(b) = self.background() else {
            // ainda sem a camada (projeto de antes da 1.0 que não passou pelo app): o fundo antigo
            return match self.fundo_antigo {
                Some(Fundo::Cor { rgba }) => (Some(rgba), None),
                Some(Fundo::Imagem { desenho }) => (Some(COR_PAPEL), Some(desenho)),
                None => (Some(COR_PAPEL), None),
            };
        };
        let c = &self.camadas[b];
        match c.celula_no_frame(frame).map(|i| &c.celulas[i]) {
            Some(x) => {
                let f = x.fundo.unwrap_or_default();
                if f.visivel { (Some(f.cor), x.desenho) } else { (None, None) }
            }
            None => (Some(COR_PAPEL), None),
        }
    }

    /// O primeiro pedaço do fundo como no formato de antes da 1.0.
    pub fn fundo_como_antes(&self) -> Fundo {
        match self.fundo_em(0) {
            (_, Some(desenho)) => Fundo::Imagem { desenho },
            (cor, None) => Fundo::Cor { rgba: cor.unwrap_or(COR_PAPEL) },
        }
    }

    /// Corta o pedaço do fundo que está no `frame`: os dois lados começam iguais, e o desenho do
    /// novo pedaço é uma cópia, para mudar um sem mudar o outro. Devolve o índice do pedaço novo.
    pub fn cortar_fundo(&mut self, frame: u32) -> Option<usize> {
        let b = self.background()?;
        let i = self.camadas[b].celula_no_frame(frame)?;
        let inicio = self.camadas[b].inicio_da_celula(i);
        let total = self.duracao();
        let c = &self.camadas[b].celulas[i];
        let ultimo = i + 1 == self.camadas[b].celulas.len();
        // o último pedaço "vai até o fim": o tamanho dele é o que falta da animação
        let tamanho = if ultimo { total.saturating_sub(inicio).max(c.exposicao as u32) } else { c.exposicao as u32 };
        if frame <= inicio || frame >= inicio + tamanho {
            return None;
        }
        let (a, depois) = ((frame - inicio) as u16, (inicio + tamanho - frame).min(EXPOSICAO_MAX as u32) as u16);
        let mut novo = Celula { exposicao: depois.max(1), ..c.clone() };
        if let Some(d) = c.desenho {
            let copia = self.desenhos.get(&d).cloned();
            novo.desenho = copia.map(|x| self.adicionar_desenho(x));
        }
        self.camadas[b].celulas[i].exposicao = a;
        self.camadas[b].celulas.insert(i + 1, novo);
        Some(i + 1)
    }

    /// Apaga um pedaço do fundo: o vizinho de antes ocupa o lugar (ou o de depois, se era o
    /// primeiro). O último pedaço que sobrou nunca sai.
    pub fn apagar_pedaco_do_fundo(&mut self, pedaco: usize) -> bool {
        let Some(b) = self.background() else { return false };
        let c = &mut self.camadas[b];
        if c.celulas.len() < 2 || pedaco >= c.celulas.len() {
            return false;
        }
        let saiu = c.celulas.remove(pedaco);
        let viz = if pedaco > 0 { pedaco - 1 } else { 0 };
        c.celulas[viz].exposicao = (c.celulas[viz].exposicao as u32 + saiu.exposicao as u32).min(EXPOSICAO_MAX as u32) as u16;
        true
    }

    /// Muda onde dois pedaços do fundo se encontram (a divisa entre `pedaco` e o seguinte).
    pub fn mover_divisa_do_fundo(&mut self, pedaco: usize, frame: u32) -> bool {
        let Some(b) = self.background() else { return false };
        let c = &mut self.camadas[b];
        if pedaco + 1 >= c.celulas.len() {
            return false;
        }
        let inicio = c.inicio_da_celula(pedaco);
        let fim = inicio + c.celulas[pedaco].exposicao as u32 + c.celulas[pedaco + 1].exposicao as u32;
        let ultimo = pedaco + 2 == c.celulas.len();
        let limite = if ultimo { u32::MAX } else { fim - 1 };
        let f = frame.clamp(inicio + 1, limite.max(inicio + 1));
        let a = (f - inicio).min(EXPOSICAO_MAX as u32);
        let resto = if ultimo { c.celulas[pedaco + 1].exposicao as u32 } else { fim - f };
        c.celulas[pedaco].exposicao = a as u16;
        c.celulas[pedaco + 1].exposicao = resto.clamp(1, EXPOSICAO_MAX as u32) as u16;
        true
    }

    /// Índice da primeira camada que não é o Background (as de cima dele).
    pub fn primeira_normal(&self) -> usize {
        self.background().map_or(0, |b| b + 1)
    }

    /// Usa algo que só existe desde a 1.0?
    pub fn usa_formato_6(&self) -> bool {
        self.background().is_some()
    }

    /// Usa algo que só existe desde a 0.9.5?
    pub fn usa_formato_5(&self) -> bool {
        self.camadas.iter().chain(self.simbolos.iter().flat_map(|s| &s.camadas)).any(|c| {
            c.tweening() || c.mascara.is_some() || !c.distancia.normal() || c.tem_presos()
        })
    }

    /// Usa algo que só existe desde a 0.9? Se não, o arquivo continua abrindo nas versões antigas.
    pub fn usa_formato_4(&self) -> bool {
        let camada = |c: &Camada| {
            let simbolos = c.celulas.iter().map(|x| &x.simbolos).chain(c.lacos.iter().flat_map(|l| &l.ciclo).map(|p| &p.simbolos)).flatten();
            c.movimentos.iter().any(|m| m.seguir || m.encolher || m.girar_mais != 0.0)
                || simbolos.into_iter().any(|i| i.modo == ModoSimbolo::Clipe || !i.cor.neutra() || !i.filtros.padrao())
        };
        !self.pastas.is_empty()
            || self.camera.as_ref().is_some_and(|c| c.chaves.iter().any(|k| k.frame.fract() != 0.0))
            || self.camadas.iter().chain(self.simbolos.iter().flat_map(|s| &s.camadas)).any(camada)
    }

    /// Projeto novo com uma camada e um frame vazio.
    pub fn novo(nome: impl Into<String>, largura: u32, altura: u32, fps: u16) -> Self {
        let mut p = Self {
            versao_formato: 1,
            nome: nome.into(),
            largura,
            altura,
            fps: fps.clamp(1, 60),
            fundo_antigo: None,
            camadas: Vec::new(),
            simbolos: Vec::new(),
            pastas: Vec::new(),
            camera: None,
            desenhos: BTreeMap::new(),
            proximo_id: 1,
            audios: Vec::new(),
            arquivos_audio: BTreeMap::new(),
        };
        let id = p.novo_id();
        let mut camada = Camada::nova(id, crate::nomes::camada(1));
        camada.celulas.push(Celula::vazia(1));
        p.camadas.push(camada);
        p
    }

    /// Guarda um arquivo de áudio e cria uma faixa começando em `inicio` (s).
    /// `duracao` é a do arquivo inteiro. Devolve o índice da faixa.
    pub fn adicionar_audio(&mut self, nome: &str, extensao: &str, bytes: Vec<u8>, inicio: f64, duracao: f64) -> usize {
        let ext: String = extensao.chars().filter(|c| c.is_ascii_alphanumeric()).take(5).collect::<String>().to_lowercase();
        let arquivo = format!("a{}.{}", self.novo_id(), if ext.is_empty() { "bin".into() } else { ext });
        self.arquivos_audio.insert(arquivo.clone(), std::sync::Arc::new(bytes));
        self.audios.push(FaixaAudio { nome: nome.to_string(), arquivo, inicio, corte: 0.0, duracao, volume: 1.0, mudo: false, pista: 0 });
        self.audios.len() - 1
    }

    /// Duração da animação em segundos.
    pub fn duracao_segundos(&self) -> f64 {
        self.duracao() as f64 / self.fps.max(1) as f64
    }

    pub fn novo_id(&mut self) -> u64 {
        let id = self.proximo_id;
        self.proximo_id += 1;
        id
    }

    /// Duração da animação em frames (a camada mais longa; no mínimo 1).
    pub fn duracao(&self) -> u32 {
        self.camadas.iter().filter(|c| !c.background).map(Camada::duracao).max().unwrap_or(0).max(1)
    }

    /// Guarda um desenho e devolve o id dele.
    pub fn adicionar_desenho(&mut self, d: Desenho) -> DesenhoId {
        let id = self.novo_id();
        self.desenhos.insert(id, d);
        id
    }

    /// O canvas.
    pub fn canvas(&self) -> Retangulo {
        Retangulo::novo(0, 0, self.largura as i32, self.altura as i32)
    }

    pub fn tamanho(&self) -> [f64; 2] {
        [self.largura as f64, self.altura as f64]
    }

    /// A câmera, se estiver ligada.
    pub fn camera_ligada(&self) -> Option<&Camera> {
        self.camera.as_ref().filter(|c| c.ligada)
    }

    /// Onde dá para desenhar: o canvas ou, com a câmera ligada, muito além dele.
    pub fn area(&self) -> Retangulo {
        let c = self.canvas();
        if self.camera_ligada().is_none() {
            return c;
        }
        let (w, h) = (c.x1 * CANVAS_PARA_O_LADO, c.y1 * CANVAS_PARA_O_LADO);
        Retangulo::novo(-w, -h, c.x1 + w, c.y1 + h)
    }

    /// O desenho no lugar em que ele aparece. Num projeto que nunca saiu do canvas, o que
    /// passaria da borda é cortado, e ele continua abrindo em versões antigas do app.
    pub(crate) fn no_lugar(&self, d: &Desenho, desloc: [i32; 2]) -> Desenho {
        let novo = d.deslocado(desloc);
        let canvas = self.canvas();
        if desloc == [0, 0] || self.camera.is_some() || d.caixa().is_none_or(|c| !canvas.cobre(&c)) { novo } else { novo.recortado(&canvas) }
    }

    pub fn desenho_vazio(&self) -> Desenho {
        Desenho::vazio(self.largura, self.altura)
    }

    /// Prepara o `frame` para receber um desenho novo e devolve (célula, id do desenho).
    ///
    /// - Célula com desenho: devolve o desenho dela (editar um hold edita todos os seus frames).
    /// - Célula vazia longa: divide em [vazio antes][1 frame novo][vazio depois], para que
    ///   desenhar num trecho vazio crie um desenho só naquele frame.
    /// - Frame depois do fim da camada: completa com vazio e cria a célula.
    pub fn preparar_para_desenhar(&mut self, camada: usize, frame: u32) -> (usize, DesenhoId) {
        let i = self.preparar_celula(camada, frame);
        match self.separar_copia(camada, i) {
            Some(id) => (i, id),
            None => (i, self.garantir_desenho(camada, i)),
        }
    }

    /// Como [`Self::preparar_para_desenhar`], mas sem criar o desenho (para colocar um symbol).
    pub fn preparar_celula(&mut self, camada: usize, frame: u32) -> usize {
        // no Background, o desenho é do pedaço inteiro
        if self.camadas[camada].background {
            return self.camadas[camada].celula_no_frame(frame).unwrap_or(0);
        }
        let c = &mut self.camadas[camada];
        let dur = c.duracao();
        if frame >= dur {
            if frame > dur {
                c.celulas.push(Celula::vazia((frame - dur).min(EXPOSICAO_MAX as u32) as u16));
            }
            c.celulas.push(Celula::vazia(1));
        }
        let i = self.camadas[camada].celula_no_frame(frame).expect("frame dentro da camada");
        let cel = &self.camadas[camada].celulas[i];
        if cel.tem_conteudo() || cel.laco.is_some() {
            return i;
        }
        let inicio = self.camadas[camada].inicio_da_celula(i);
        let exp = self.camadas[camada].celulas[i].exposicao as u32;
        let (antes, depois) = (frame - inicio, inicio + exp - frame - 1);
        let mut novas = Vec::new();
        if antes > 0 {
            novas.push(Celula::vazia(antes as u16));
        }
        let alvo = i + novas.len();
        novas.push(Celula::vazia(1));
        if depois > 0 {
            novas.push(Celula::vazia(depois as u16));
        }
        self.camadas[camada].celulas.splice(i..=i, novas);
        alvo
    }

    /// Garante que a célula tem um desenho (cria um em branco se estiver vazia). Num loop, o
    /// desenho novo aparece em todas as voltas.
    pub fn garantir_desenho(&mut self, camada: usize, celula: usize) -> DesenhoId {
        if let Some(id) = self.camadas[camada].celulas[celula].desenho {
            return id;
        }
        let id = self.adicionar_desenho(self.desenho_vazio());
        self.definir_desenho(camada, celula, id);
        id
    }

    /// Onde um desenho é usado (camada, célula). Mais de um lugar = desenho vinculado.
    pub fn usos_do_desenho(&self, id: DesenhoId) -> Vec<(usize, usize)> {
        let mut v = Vec::new();
        for (ci, c) in self.camadas.iter().enumerate() {
            for (i, cel) in c.celulas.iter().enumerate() {
                if cel.desenho == Some(id) {
                    v.push((ci, i));
                }
            }
        }
        v
    }

    // ---- Operações de timeline (todas mexem só em estrutura, nunca em pixels) ----

    /// Define a exposição de uma célula (expandir/encolher sem copiar).
    pub fn definir_exposicao(&mut self, camada: usize, celula: usize, exposicao: u16) {
        self.camadas[camada].celulas[celula].exposicao = exposicao.clamp(1, EXPOSICAO_MAX);
    }

    /// "Animar em 1s/2s/3s": mesma exposição para todas as células da camada.
    pub fn animar_em(&mut self, camada: usize, exposicao: u16) {
        for c in self.camadas[camada].celulas.iter_mut().filter(|c| c.laco.is_none()) {
            c.exposicao = exposicao.clamp(1, EXPOSICAO_MAX);
        }
    }

    /// Nova camada logo acima de `abaixo`, com o nome dado. Devolve o índice.
    pub fn nova_camada_acima(&mut self, abaixo: usize, nome: &str) -> usize {
        let i = self.nova_camada();
        let c = self.camadas.remove(i);
        let alvo = (abaixo + 1).min(self.camadas.len());
        self.camadas.insert(alvo, Camada { nome: nome.into(), ..c });
        alvo
    }

    /// Nova camada acima de todas. Devolve o índice.
    pub fn nova_camada(&mut self) -> usize {
        let id = self.novo_id();
        let normais = self.camadas.iter().filter(|c| !c.background).count();
        let mut c = Camada::nova(id, crate::nomes::camada(normais + 1));
        c.celulas.push(Celula::vazia(self.duracao().min(EXPOSICAO_MAX as u32) as u16));
        self.camadas.push(c);
        self.camadas.len() - 1
    }

    /// Apaga desenhos que nenhuma célula usa (antes de salvar).
    pub fn coletar_lixo(&mut self) -> usize {
        let mut usados: std::collections::BTreeSet<DesenhoId> =
            self.camadas.iter().chain(self.simbolos.iter().flat_map(|s| &s.camadas)).flat_map(Camada::desenhos_usados).collect();
        if let Some(Fundo::Imagem { desenho }) = self.fundo_antigo {
            usados.insert(desenho);
        }
        let antes = self.desenhos.len();
        self.desenhos.retain(|id, _| usados.contains(id));
        antes - self.desenhos.len()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn camada(exps: &[u16]) -> Camada {
        let mut c = Camada::nova(1, "t");
        for (i, &e) in exps.iter().enumerate() {
            c.celulas.push(Celula::com(i as u64 + 10, e));
        }
        c
    }

    #[test]
    fn frame_segue_as_exposicoes() {
        let c = camada(&[1, 3, 2]);
        assert_eq!(c.duracao(), 6);
        let esperado = [0, 1, 1, 1, 2, 2];
        for (f, &i) in esperado.iter().enumerate() {
            assert_eq!(c.celula_no_frame(f as u32), Some(i), "frame {f}");
        }
        assert_eq!(c.celula_no_frame(6), None);
        assert_eq!(c.inicio_da_celula(2), 4);
    }

    #[test]
    fn expandir_nao_copia_desenho() {
        let mut p = Projeto::novo("t", 64, 64, 12);
        let id = p.garantir_desenho(0, 0);
        let n = p.desenhos.len();
        p.definir_exposicao(0, 0, 3);
        assert_eq!(p.duracao(), 3);
        assert_eq!(p.desenhos.len(), n, "expandir não cria desenho novo");
        for f in 0..3 {
            assert_eq!(p.camadas[0].desenho_no_frame(f), Some(id));
        }
    }

    #[test]
    fn copia_de_importacao_se_separa_ao_desenhar() {
        let mut p = Projeto::novo("t", 4, 4, 12);
        let id = p.adicionar_desenho(p.desenho_vazio());
        p.camadas[0].celulas = vec![Celula::copia_de(id), Celula::copia_de(id), Celula::copia_de(id)];
        let (i, novo) = p.preparar_para_desenhar(0, 1);
        assert_eq!(i, 1);
        assert_ne!(novo, id, "o frame 2 ganhou um desenho só dele");
        assert_eq!(p.camadas[0].celulas[0].desenho, Some(id));
        assert_eq!(p.camadas[0].celulas[2].desenho, Some(id));
        assert!(!p.camadas[0].celulas[1].copia);
        // o último que sobrar com o desenho não copia à toa
        let (_, a) = p.preparar_para_desenhar(0, 0);
        assert_ne!(a, id);
        let (_, b) = p.preparar_para_desenhar(0, 2);
        assert_eq!(b, id);
    }

    #[test]
    fn onion_conta_desenhos_e_pula_vazios() {
        let mut c = camada(&[3, 1, 1, 2]);
        c.celulas[2].desenho = None;
        let (a, d) = c.vizinhos_com_desenho(1, 2, 2);
        assert_eq!(a, vec![0]);
        assert_eq!(d, vec![3]);
    }

    #[test]
    fn desenhar_em_trecho_vazio_divide_o_trecho() {
        let mut p = Projeto::novo("t", 8, 8, 12);
        p.definir_exposicao(0, 0, 10); // 10 frames vazios
        let (i, id) = p.preparar_para_desenhar(0, 4);
        let exps: Vec<_> = p.camadas[0].celulas.iter().map(|c| (c.desenho.is_some(), c.exposicao)).collect();
        assert_eq!(exps, [(false, 4), (true, 1), (false, 5)]);
        assert_eq!(i, 1);
        assert_eq!(p.camadas[0].desenho_no_frame(4), Some(id));
        assert_eq!(p.duracao(), 10);
        // Num hold com desenho, usa o mesmo desenho.
        p.definir_exposicao(0, 1, 3);
        assert_eq!(p.preparar_para_desenhar(0, 6), (1, id));
        // Depois do fim, completa a camada.
        let (j, _) = p.preparar_para_desenhar(0, 20);
        assert_eq!(p.camadas[0].inicio_da_celula(j), 20);
    }

    #[test]
    fn animar_em_dois() {
        let mut p = Projeto::novo("t", 8, 8, 12);
        p.inserir_vazio_em_todas(1);
        p.inserir_vazio_em_todas(2);
        p.animar_em(0, 2);
        assert_eq!(p.duracao(), 6);
    }

    /// Background: cortar, andar junto com os frames, apagar pedaço e mudar a divisa.
    #[test]
    fn background_corta_e_anda_com_a_animacao() {
        let mut p = Projeto::novo("t", 4, 4, 12);
        p.camadas[0].celulas[0].exposicao = 10;
        assert_eq!(p.garantir_background(), 0);
        assert_eq!((p.duracao(), p.primeira_normal(), p.camadas[1].nome.as_str()), (10, 1, "Camada 1"), "o fundo não muda a duração");
        let mut d = p.desenho_vazio();
        d.por(1, 1, [9, 9, 9, 255]);
        let id = p.adicionar_desenho(d);
        p.camadas[0].celulas[0].desenho = Some(id);
        // corte no frame 4: dois pedaços iguais, com desenhos separados
        assert_eq!(p.cortar_fundo(4), Some(1));
        assert_eq!(p.cortar_fundo(4), None, "já tem corte ali");
        let b = &p.camadas[0];
        assert_eq!((b.celulas[0].exposicao, b.celula_no_frame(3), b.celula_no_frame(4), b.celula_no_frame(500)), (4, Some(0), Some(1), Some(1)));
        let (a, c) = (b.celulas[0].desenho.unwrap(), b.celulas[1].desenho.unwrap());
        assert!(a != c && p.desenhos[&a] == p.desenhos[&c]);
        p.camadas[0].celulas[1].fundo = Some(PedacoFundo { cor: [1, 2, 3, 255], visivel: true });
        assert_eq!(p.fundo_em(2), (Some(COR_PAPEL), Some(a)));
        assert_eq!(p.fundo_em(7), (Some([1, 2, 3, 255]), Some(c)));
        // entrar e sair frames antes do corte leva o corte junto
        p.inserir_vazio_em_todas(1);
        assert_eq!(p.camadas[0].celulas[0].exposicao, 5);
        p.apagar_em_todas(0, 2).unwrap();
        assert_eq!(p.camadas[0].celulas[0].exposicao, 3);
        assert_eq!(p.duracao(), 9);
        // a divisa muda de lugar, e apagar um pedaço deixa o vizinho no lugar
        assert!(p.mover_divisa_do_fundo(0, 6));
        assert_eq!(p.camadas[0].celula_no_frame(5), Some(0));
        assert!(p.apagar_pedaco_do_fundo(1));
        assert!(!p.apagar_pedaco_do_fundo(0), "o último pedaço nunca sai");
        assert_eq!(p.fundo_em(8), (Some(COR_PAPEL), Some(a)));
        // pedaço desligado: sem fundo
        p.camadas[0].celulas[0].fundo = Some(PedacoFundo { visivel: false, ..Default::default() });
        assert_eq!(p.fundo_em(0), (None, None));
        assert!(p.usa_formato_6());
        p.coletar_lixo();
        assert!(p.desenhos.contains_key(&a) && !p.desenhos.contains_key(&c), "o desenho do pedaço apagado sai");
    }
}
