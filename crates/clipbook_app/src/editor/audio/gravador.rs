//! Gravador de áudio (relatorio-gravador-1.0.md): grava pelo microfone direto no projeto,
//! com a animação tocando junto, contagem 3-2-1 e uma revisão antes de ir para a timeline.
//!
//! Enquanto o cartão está aberto ele fica no lugar da timeline, para o desenho continuar
//! inteiro à vista. O relógio da animação é o próprio microfone: o frame mostrado sai do
//! número de amostras que já chegaram, então voz e imagem não se separam.

use std::io::Write;
use std::sync::mpsc::{channel, Receiver};
use std::time::Instant;

use clipbook_audio::gravacao::{self as grav, Rascunho};
use clipbook_nucleo::lugar_livre;
use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, CornerRadius, FontId, Id, Rect, Sense, Stroke, StrokeKind, Ui};

use super::PISTAS_MAX;
use crate::editor::{AvisoAcao, Editor};
use crate::icones::{self, Icone};
use crate::microfone::Microfone;
use crate::tema::*;
use crate::teclado::InfoAudio;

/// Limite de uma gravação (s).
pub const LIMITE: f64 = 600.0;
/// Um pico da forma de onda a cada 50 ms.
const PICOS_POR_SEGUNDO: f64 = 20.0;
/// Vermelho do botão de gravar e da gravação na tela.
const VERMELHO_GRAVAR: Color32 = Color32::from_rgb(0xE5, 0x48, 0x4D);
const FUNDO_VERMELHO: Color32 = Color32::from_rgb(0x3B, 0x24, 0x26);
const NOME_RASCUNHO: &str = "gravacao.rascunho";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fase {
    /// Gravar com o microfone ou escolher um arquivo.
    Escolher,
    Permissao,
    Pronto,
    Contando,
    Gravando,
    Revisar,
    Confirmar,
    Salvando,
}

/// O que volta da thread que guarda a gravação.
struct Guardada {
    bytes: Vec<u8>,
    ext: &'static str,
    /// Silêncio que o codificador AAC põe no começo (s): o trecho começa depois dele.
    corte: f64,
    duracao: f64,
}

pub struct Gravador {
    pub fase: Option<Fase>,
    pista: Option<u8>,
    mic: Option<Microfone>,
    /// Sem microfone de verdade (roteiro de teste): uma voz inventada.
    falso: Option<Instant>,
    amostras: Vec<f32>,
    taxa: u32,
    atraso: f64,
    /// Frame em que a gravação começa, e o ajuste da Sincronia (em frames).
    frame0: u32,
    desloc: i32,
    pub anim: bool,
    pub conta: bool,
    pub outros: bool,
    picos: Vec<f32>,
    nivel: f32,
    alto_desde: Option<f64>,
    conta_desde: f64,
    ultimo_ui: Option<Instant>,
    amostras_no_ultimo_ui: usize,
    /// Ouvindo a gravação: desde quando (relógio do editor), para o caso de não haver saída de som.
    ouvindo: Option<f64>,
    pediu: bool,
    estado_em: f64,
    estado: String,
    info: Option<InfoAudio>,
    info_em: f64,
    fone_no_inicio: bool,
    avisou_fim: bool,
    salvando: Option<Receiver<Result<Guardada, String>>>,
    rascunho: Option<std::fs::File>,
    no_rascunho: usize,
    rascunho_em: f64,
    olhou_rascunho: bool,
    /// Altura do cartão no último quadro.
    pub altura: f32,
    pub nome: String,
    pub ultimo_nome: String,
}

impl Default for Gravador {
    fn default() -> Self {
        Self {
            fase: None,
            pista: None,
            mic: None,
            falso: None,
            amostras: Vec::new(),
            taxa: 48000,
            atraso: 0.0,
            frame0: 0,
            desloc: 0,
            anim: true,
            conta: true,
            outros: false,
            picos: Vec::new(),
            nivel: 0.0,
            alto_desde: None,
            conta_desde: 0.0,
            ultimo_ui: None,
            amostras_no_ultimo_ui: 0,
            ouvindo: None,
            pediu: false,
            estado_em: -1.0,
            estado: String::new(),
            info: None,
            info_em: -1.0,
            fone_no_inicio: false,
            avisou_fim: false,
            salvando: None,
            rascunho: None,
            no_rascunho: 0,
            rascunho_em: 0.0,
            olhou_rascunho: false,
            altura: 300.0,
            nome: String::new(),
            ultimo_nome: String::new(),
        }
    }
}

impl Gravador {
    pub fn aberto(&self) -> bool {
        self.fase.is_some()
    }

    /// Contando ou gravando: o resto do editor fica parado.
    pub fn ocupado(&self) -> bool {
        matches!(self.fase, Some(Fase::Contando | Fase::Gravando | Fase::Salvando))
    }

    fn segundos(&self) -> f64 {
        self.amostras.len() as f64 / self.taxa.max(1) as f64
    }

    /// As amostras que valem: sem o atraso do microfone no começo.
    fn finais(&self) -> &[f32] {
        let pular = ((self.atraso * self.taxa as f64) as usize).min(self.amostras.len());
        &self.amostras[pular..]
    }

    fn juntar(&mut self, novas: &[f32]) {
        let por_pico = (self.taxa as f64 / PICOS_POR_SEGUNDO) as usize;
        let ini = self.amostras.len();
        self.amostras.extend_from_slice(novas);
        // picos dos pedaços de 50 ms que ficaram completos
        let completos = self.amostras.len() / por_pico.max(1);
        while self.picos.len() < completos {
            let k = self.picos.len();
            self.picos.push(grav::pico(&self.amostras[k * por_pico..(k + 1) * por_pico]));
        }
        let ultimos = &self.amostras[ini.max(self.amostras.len().saturating_sub(por_pico))..];
        self.nivel = grav::pico(ultimos).max(self.nivel * 0.85);
    }

    fn limpar(&mut self) {
        self.amostras.clear();
        self.picos.clear();
        self.nivel = 0.0;
        self.desloc = 0;
        self.atraso = 0.0;
        self.avisou_fim = false;
        self.alto_desde = None;
        self.mic = None;
        self.falso = None;
        self.ouvindo = None;
    }
}

/// Uma voz inventada (sílabas com pausas), para testar sem microfone.
fn voz_falsa(i: usize, taxa: u32) -> f32 {
    let t = i as f32 / taxa as f32;
    let silaba = ((t * 9.3).sin() * 0.5 + 0.5).powi(2);
    let fala = if (t * 1.7).sin() > -0.55 { 1.0 } else { 0.05 };
    (t * 220.0 * std::f32::consts::TAU).sin() * 0.6 * silaba * fala
}

impl Editor {
    // ------------------------------------------------------------ abrir e fechar

    /// O "+" de uma pista (ou o botão de música): gravar ou escolher um arquivo.
    pub(in crate::editor) fn abrir_escolha_audio(&mut self, pista: Option<u8>) {
        self.parar_play();
        self.gravador.pista = pista;
        self.gravador.fase = Some(Fase::Escolher);
    }

    fn escolher_arquivo(&mut self) {
        self.gravador.fase = None;
        self.audio.pista_pedida = self.gravador.pista;
        if !self.teclado.pedir_audio() {
            self.aviso_pendente = Some(t!("Arraste um arquivo de áudio para a janela do ClipBook.").into());
        }
    }

    fn ir_para_gravar(&mut self) {
        if let Some(a) = self.limite_audio(true) {
            self.gravador.fase = None;
            self.aviso_pendente = Some(a);
            return;
        }
        if (0..PISTAS_MAX).all(|k| self.audio.travadas[k]) {
            self.gravador.fase = None;
            self.aviso_pendente = Some(t!("Todas as camadas de áudio estão travadas.").into());
            return;
        }
        self.gravador.pediu = false;
        self.gravador.estado = self.teclado.estado_microfone();
        self.gravador.estado_em = self.agora;
        self.gravador.fase = Some(if self.gravador.estado == "ok" { Fase::Pronto } else { Fase::Permissao });
        self.gravador.nome = self.proximo_nome_de_gravacao();
    }

    /// "Gravação N", com N um a mais que a maior que já existe (em qualquer língua).
    fn proximo_nome_de_gravacao(&self) -> String {
        let n = self
            .projeto
            .audios
            .iter()
            .filter_map(|f| f.nome.strip_prefix("Gravação ").or_else(|| f.nome.strip_prefix("Recording ")))
            .filter_map(|n| n.trim().parse::<u32>().ok())
            .max()
            .unwrap_or(0);
        tf!("Gravação {}", n + 1)
    }

    pub(in crate::editor) fn fechar_gravador(&mut self) {
        self.parar_ouvir();
        self.tocador.parar();
        self.gravador.limpar();
        self.gravador.fase = None;
        self.apagar_rascunho();
    }

    /// X, tocar fora ou o voltar do celular.
    pub(in crate::editor) fn gravador_voltar(&mut self) {
        match self.gravador.fase {
            Some(Fase::Contando) => {
                self.gravador.limpar();
                self.gravador.fase = Some(Fase::Pronto);
            }
            Some(Fase::Gravando) => self.parar_gravacao(None),
            Some(Fase::Revisar) => {
                self.parar_ouvir();
                self.gravador.fase = Some(Fase::Confirmar);
            }
            Some(Fase::Confirmar) => self.gravador.fase = Some(Fase::Revisar),
            Some(Fase::Salvando) => {}
            _ => self.fechar_gravador(),
        }
    }

    // ------------------------------------------------------------ gravar

    fn comecar_gravacao(&mut self) {
        self.gravador.limpar();
        let falso = std::env::var("CLIPBOOK_MICROFONE_FALSO").is_ok();
        if falso {
            self.gravador.taxa = 48000;
        } else {
            match Microfone::abrir() {
                Ok(m) => {
                    self.gravador.taxa = m.taxa;
                    self.gravador.mic = Some(m);
                }
                Err(e) => {
                    self.aviso_pendente = Some(tf!("Não deu para usar o microfone: {e}", e = e));
                    return;
                }
            }
        }
        self.gravador.frame0 = self.frame;
        self.gravador.info = self.teclado.info_audio();
        self.gravador.info_em = self.agora;
        self.gravador.fone_no_inicio = self.gravador.info.is_some_and(|i| i.fone());
        if self.gravador.conta {
            self.gravador.conta_desde = self.agora;
            self.gravador.fase = Some(Fase::Contando);
        } else {
            self.passar_a_gravar();
        }
    }

    fn passar_a_gravar(&mut self) {
        let g = &mut self.gravador;
        if let Some(m) = &g.mic {
            let _ = m.tirar(); // o que entrou durante a contagem não vale
        }
        if std::env::var("CLIPBOOK_MICROFONE_FALSO").is_ok() {
            g.falso = Some(Instant::now());
        }
        g.fase = Some(Fase::Gravando);
        g.ultimo_ui = Some(Instant::now());
        g.amostras_no_ultimo_ui = 0;
        let inicio = g.frame0 as f64 / self.projeto.fps.max(1) as f64;
        // o rascunho: se o app fechar no meio, o que já foi gravado volta na próxima vez
        let cab = grav::cabecalho_rascunho(g.taxa, inicio, g.pista.unwrap_or(0));
        g.rascunho = std::fs::File::create(self.dir.join(NOME_RASCUNHO)).ok().and_then(|mut f| f.write_all(&cab).ok().map(|_| f));
        g.no_rascunho = 0;
        g.rascunho_em = self.agora;
        if g.outros {
            self.tocador.definir_extra(None, false);
            self.tocador.tocar(inicio, 0.0);
        }
    }

    fn escrever_rascunho(&mut self) {
        let g = &mut self.gravador;
        if let Some(f) = &mut g.rascunho {
            let novas = &g.amostras[g.no_rascunho.min(g.amostras.len())..];
            if f.write_all(&grav::bytes_de_amostras(novas)).is_ok() {
                let _ = f.flush();
                g.no_rascunho = g.amostras.len();
            }
        }
        g.rascunho_em = self.agora;
    }

    fn apagar_rascunho(&mut self) {
        self.gravador.rascunho = None;
        let _ = std::fs::remove_file(self.dir.join(NOME_RASCUNHO));
    }

    /// Para a gravação e vai para a revisão (`motivo`: o aviso de por que parou sozinha).
    fn parar_gravacao(&mut self, motivo: Option<String>) {
        if let Some(m) = self.gravador.mic.take() {
            let novas = m.tirar();
            self.gravador.atraso = m.atraso().unwrap_or(0.0);
            if motivo.is_none() {
                self.gravador.juntar(&novas);
            }
        }
        self.gravador.falso = None;
        self.tocador.parar();
        self.escrever_rascunho();
        self.gravador.rascunho = None; // fica no disco até Usar ou Jogar fora
        if self.gravador.finais().len() < (self.gravador.taxa / 10) as usize {
            // nada gravado de verdade
            self.gravador.limpar();
            self.apagar_rascunho();
            self.gravador.fase = Some(Fase::Pronto);
        } else {
            self.gravador.fase = Some(Fase::Revisar);
        }
        self.ir_para(self.gravador.frame0);
        if let Some(m) = motivo {
            self.aviso_pendente = Some(m);
        }
    }

    /// A cada quadro: busca o que o microfone gravou, anda com a animação e confere as
    /// interrupções (ligação, sair do app, fone tirado, limite).
    pub(in crate::editor) fn seguir_gravador(&mut self, ctx: &egui::Context) {
        if !self.gravador.olhou_rascunho {
            self.gravador.olhou_rascunho = true;
            self.recuperar_rascunho();
        }
        let agora = self.agora;
        match self.gravador.fase {
            Some(Fase::Permissao) => {
                if agora - self.gravador.estado_em > 0.25 {
                    self.gravador.estado = self.teclado.estado_microfone();
                    self.gravador.estado_em = agora;
                    if self.gravador.estado == "ok" {
                        self.gravador.fase = Some(Fase::Pronto);
                    }
                }
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
            }
            Some(Fase::Pronto) => {
                if agora - self.gravador.info_em > 1.0 {
                    self.gravador.info = self.teclado.info_audio();
                    self.gravador.info_em = agora;
                }
                ctx.request_repaint_after(std::time::Duration::from_millis(1000));
            }
            Some(Fase::Contando) => {
                if let Some(m) = &self.gravador.mic {
                    let _ = m.tirar();
                }
                if agora - self.gravador.conta_desde >= 3.0 {
                    self.passar_a_gravar();
                }
                ctx.request_repaint();
            }
            Some(Fase::Gravando) => self.seguir_gravando(ctx),
            Some(Fase::Revisar) => self.seguir_ouvindo(ctx),
            Some(Fase::Salvando) => self.seguir_salvando(ctx),
            _ => {}
        }
    }

    fn seguir_gravando(&mut self, ctx: &egui::Context) {
        let agora = self.agora;
        // o app ficou parado (foi para o fundo): o que veio depois disso não vale
        let parado = self.gravador.ultimo_ui.is_some_and(|t| t.elapsed().as_secs_f64() > 1.5);
        let corte = self.gravador.amostras_no_ultimo_ui;
        let novas = match (&self.gravador.mic, self.gravador.falso) {
            (Some(m), _) => m.tirar(),
            (None, Some(t0)) => {
                let taxa = self.gravador.taxa;
                let ate = (t0.elapsed().as_secs_f64() * taxa as f64) as usize;
                (self.gravador.amostras.len()..ate).map(|i| voz_falsa(i, taxa)).collect()
            }
            _ => Vec::new(),
        };
        self.gravador.juntar(&novas);
        if parado {
            self.gravador.amostras.truncate(corte);
            self.gravador.picos.truncate(corte / (self.gravador.taxa as f64 / PICOS_POR_SEGUNDO).max(1.0) as usize);
            self.parar_gravacao(Some(t!("A gravação parou porque você saiu do app. O que foi gravado ficou guardado.").into()));
            return;
        }
        self.gravador.ultimo_ui = Some(Instant::now());
        self.gravador.amostras_no_ultimo_ui = self.gravador.amostras.len();
        if agora - self.gravador.rascunho_em >= 1.0 {
            self.escrever_rascunho();
        }
        // interrupções
        let fora = ctx.input(|i| i.viewport().focused) == Some(false) && std::env::var("CLIPBOOK_MICROFONE_FALSO").is_err();
        if agora - self.gravador.info_em > 0.5 || fora {
            self.gravador.info = self.teclado.info_audio();
            self.gravador.info_em = agora;
        }
        let info = self.gravador.info;
        if info.is_some_and(|i| i.ligacao) {
            self.parar_gravacao(Some(t!("A gravação parou por causa da ligação. O que foi gravado ficou guardado.").into()));
            return;
        }
        if fora || self.gravador.mic.as_ref().is_some_and(|m| m.fechado()) {
            self.parar_gravacao(Some(t!("A gravação parou porque você saiu do app. O que foi gravado ficou guardado.").into()));
            return;
        }
        if self.gravador.fone_no_inicio && info.is_some_and(|i| !i.fone()) {
            self.parar_gravacao(Some(t!("A gravação parou porque o fone saiu. O que foi gravado ficou guardado.").into()));
            return;
        }
        if let Some(e) = self.gravador.mic.as_ref().and_then(|m| m.erro()) {
            self.parar_gravacao(Some(tf!("Não deu para usar o microfone: {e}", e = e)));
            return;
        }
        if self.gravador.segundos() >= LIMITE {
            let n = (LIMITE * self.gravador.taxa as f64) as usize;
            self.gravador.amostras.truncate(n);
            self.parar_gravacao(Some(t!("Chegou a 10 minutos, o limite de uma gravação.").into()));
            return;
        }
        // muito alto por um tempo
        if self.gravador.nivel > 0.95 {
            self.gravador.alto_desde.get_or_insert(agora);
        } else if self.gravador.nivel < 0.8 {
            self.gravador.alto_desde = None;
        }
        // a animação anda junto, pelo relógio do microfone
        if self.gravador.anim {
            let fps = self.projeto.fps.max(1) as f64;
            let total = self.projeto.duracao().max(1);
            let f = self.gravador.frame0 as f64 + self.gravador.segundos() * fps;
            if f >= total as f64 && !self.gravador.avisou_fim {
                self.gravador.avisou_fim = true;
                self.aviso_pendente = Some(t!("A animação acabou. O resto da fala só toca se você adicionar frames.").into());
            }
            let f = (f as u32).min(total - 1);
            if f != self.frame {
                self.frame = f;
                self.recompor = true;
                self.rolar_para_atual = true;
            }
        }
        ctx.request_repaint();
    }

    fn inicio_da_gravacao(&self) -> f64 {
        (self.gravador.frame0 as i64 + self.gravador.desloc as i64).max(0) as f64 / self.projeto.fps.max(1) as f64
    }

    // ------------------------------------------------------------ revisar

    fn ouvir(&mut self) {
        let inicio = self.inicio_da_gravacao();
        let taxa = self.gravador.taxa;
        let finais = self.gravador.finais().to_vec();
        self.tocador.definir_extra(Some((&finais, taxa, inicio)), !self.gravador.outros);
        self.tocador.preparar(&self.projeto.audios, &self.projeto.arquivos_audio);
        self.tocador.tocar(inicio, 0.0);
        self.gravador.ouvindo = Some(self.agora);
    }

    fn parar_ouvir(&mut self) {
        if self.gravador.ouvindo.take().is_some() {
            self.tocador.parar();
            self.tocador.definir_extra(None, false);
            let f = (self.inicio_da_gravacao() * self.projeto.fps.max(1) as f64).round() as u32;
            self.ir_para(f);
        }
    }

    fn seguir_ouvindo(&mut self, ctx: &egui::Context) {
        let Some(desde) = self.gravador.ouvindo else { return };
        let inicio = self.inicio_da_gravacao();
        let dur = self.gravador.finais().len() as f64 / self.gravador.taxa.max(1) as f64;
        let t = self.tocador.tempo().unwrap_or(inicio + (self.agora - desde));
        if t >= inicio + dur + 0.05 {
            self.parar_ouvir();
            return;
        }
        let total = self.projeto.duracao().max(1);
        let f = ((t * self.projeto.fps.max(1) as f64 + 1e-6) as u32).min(total - 1);
        if f != self.frame {
            self.frame = f;
            self.recompor = true;
            self.rolar_para_atual = true;
        }
        ctx.request_repaint();
    }

    fn mudar_sincronia(&mut self, k: i32) {
        if self.gravador.frame0 as i32 + self.gravador.desloc + k < 0 {
            return;
        }
        self.parar_ouvir();
        self.gravador.desloc += k;
        let f = (self.gravador.frame0 as i32 + self.gravador.desloc) as u32;
        self.ir_para(f);
    }

    // ------------------------------------------------------------ usar

    fn usar_gravacao(&mut self) {
        self.parar_ouvir();
        let (a, taxa) = (self.gravador.finais().to_vec(), self.gravador.taxa);
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(guardar(&a, taxa));
        });
        self.gravador.salvando = Some(rx);
        self.gravador.fase = Some(Fase::Salvando);
    }

    fn seguir_salvando(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.gravador.salvando else { return };
        let r = match rx.try_recv() {
            Ok(r) => r,
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(60));
                return;
            }
            Err(_) => Err("thread".into()),
        };
        self.gravador.salvando = None;
        match r {
            Ok(g) => match self.colocar_gravacao(g) {
                Ok(()) => {
                    self.gravador.ultimo_nome = self.gravador.nome.clone();
                    self.aviso_acao = Some((AvisoAcao::Gravacao, self.agora + 5.0));
                    self.fechar_gravador();
                }
                Err(e) => {
                    self.gravador.fase = Some(Fase::Revisar);
                    self.aviso_pendente = Some(e);
                }
            },
            Err(e) => {
                self.gravador.fase = Some(Fase::Revisar);
                self.aviso_pendente = Some(tf!("Não deu para salvar a gravação: {e}", e = e));
            }
        }
    }

    /// Põe a gravação guardada na timeline: um passo só do Desfazer.
    fn colocar_gravacao(&mut self, g: Guardada) -> Result<(), String> {
        while self.sair_do_simbolo() {}
        self.cancelar_inbetween();
        if let Some(a) = self.limite_audio(true) {
            return Err(a);
        }
        let fps = self.projeto.fps.max(1) as u32;
        let inicio = self.inicio_da_gravacao();
        let livre = |k: usize| !self.audio.travadas[k];
        let lugar = |k: u8| lugar_livre(&self.projeto.audios, k, inicio, g.duracao, fps);
        let pedida = self.gravador.pista.filter(|&k| livre(k as usize));
        let pista = pedida
            .filter(|&k| lugar(k) == inicio)
            .or_else(|| (0..PISTAS_MAX as u8).filter(|&k| livre(k as usize)).find(|&k| lugar(k) == inicio))
            .or(pedida)
            .or_else(|| (0..PISTAS_MAX as u8).find(|&k| livre(k as usize)))
            .ok_or_else(|| t!("Todas as camadas de áudio estão travadas.").to_string())?;
        let inicio = lugar(pista);
        let nome = self.gravador.nome.clone();
        let agora = self.agora;
        self.audio_sel = self.historico.audios(&mut self.projeto, |p| {
            let i = p.adicionar_audio(&nome, g.ext, g.bytes, inicio, g.duracao);
            p.audios[i].pista = pista;
            p.audios[i].corte = g.corte;
            i
        });
        self.mudou_estrutura(agora);
        Ok(())
    }

    /// Recupera o que estava sendo gravado quando o app fechou.
    fn recuperar_rascunho(&mut self) {
        let caminho = self.dir.join(NOME_RASCUNHO);
        let Ok(b) = std::fs::read(&caminho) else { return };
        match grav::ler_rascunho(&b) {
            Some(Rascunho { taxa, inicio, pista, amostras }) if amostras.len() > (taxa / 3) as usize => {
                let fps = self.projeto.fps.max(1) as f64;
                let nome = self.proximo_nome_de_gravacao();
                let ultimo = self.projeto.duracao().max(1) - 1;
                let g = &mut self.gravador;
                g.limpar();
                g.taxa = taxa;
                g.pista = Some(pista);
                g.frame0 = ((inicio * fps).round() as u32).min(ultimo);
                g.juntar(&amostras);
                g.fase = Some(Fase::Revisar);
                g.nome = nome;
                self.aviso_pendente = Some(t!("Uma gravação que não terminou foi recuperada.").into());
            }
            _ => {
                let _ = std::fs::remove_file(caminho);
            }
        }
    }

    // ------------------------------------------------------------ cartão

    /// O cartão, no lugar da timeline.
    pub(in crate::editor) fn cartao_gravador(&mut self, ui: &mut Ui) {
        let Some(fase) = self.gravador.fase else { return };
        let todo = ui.available_rect_before_wrap();
        let x0 = todo.min.x;
        let w = todo.width();
        let p = ui.painter().clone();
        let mut y = todo.min.y;
        p.rect_filled(todo, 0, PAINEL);

        // título e X
        let titulo = match fase {
            Fase::Escolher => t!("Áudio").to_string(),
            Fase::Permissao | Fase::Pronto | Fase::Contando | Fase::Gravando => t!("Gravar").to_string(),
            _ => self.gravador.nome.clone(),
        };
        p.text(pos2(x0 + 4.0, y + 22.0), Align2::LEFT_CENTER, titulo, FontId::proportional(17.0), TEXTO);
        let rx = Rect::from_center_size(pos2(todo.max.x - 20.0, y + 22.0), vec2(44.0, 44.0));
        if fase != Fase::Salvando {
            let (c, d) = (rx.center(), 7.0);
            p.line_segment([c - vec2(d, d), c + vec2(d, d)], Stroke::new(2.0, TEXTO));
            p.line_segment([c + vec2(-d, d), c + vec2(d, -d)], Stroke::new(2.0, TEXTO));
            if ui.interact(rx, Id::unique("grav_x"), Sense::click()).clicked() {
                self.gravador_voltar();
                return;
            }
        }
        y += 46.0;

        match fase {
            Fase::Escolher => {
                let lw = (w - 10.0) / 2.0;
                let ra = Rect::from_min_size(pos2(x0, y), vec2(lw, 112.0));
                let rb = Rect::from_min_size(pos2(x0 + lw + 10.0, y), vec2(lw, 112.0));
                for (r, fundo, icone, cor_icone, texto, id) in [
                    (ra, FUNDO_VERMELHO, Icone::Microfone, VERMELHO_GRAVAR, t!("Gravar com o microfone"), "grav_mic"),
                    (rb, PAINEL_MAIS, Icone::Arquivo, TEXTO, t!("Escolher um arquivo"), "grav_arq"),
                ] {
                    let resp = ui.interact(r, Id::unique(id), Sense::click());
                    p.rect_filled(r, 18, fundo.gamma_multiply(if resp.is_pointer_button_down_on() { 0.85 } else { 1.0 }));
                    icones::desenhar(&p, icones::area(pos2(r.center().x, r.min.y + 38.0), 34.0), icone, cor_icone);
                    texto_centrado(&p, pos2(r.center().x, r.min.y + 66.0), texto, 14.0, TEXTO, r.width() - 16.0);
                    if resp.clicked() {
                        if id == "grav_mic" {
                            self.ir_para_gravar();
                        } else {
                            self.escolher_arquivo();
                        }
                    }
                }
                y += 112.0 + 8.0;
            }
            Fase::Permissao => {
                let bloqueado = self.gravador.estado == "bloqueado";
                let c = pos2(todo.center().x, y + 32.0);
                p.circle_filled(c, 32.0, FUNDO_VERMELHO);
                icones::desenhar(&p, icones::area(c, 32.0), Icone::Microfone, VERMELHO_GRAVAR);
                y += 74.0;
                let texto = if bloqueado {
                    t!("O microfone está desligado para o ClipBook. Ligue nas configurações do app.")
                } else {
                    t!("O ClipBook usa o microfone só enquanto o botão vermelho estiver ligado.")
                };
                y += texto_centrado(&p, pos2(todo.center().x, y), texto, 15.0, TEXTO, w - 20.0) + 8.0;
                if self.gravador.pediu && self.gravador.estado == "negado" {
                    y += texto_centrado(&p, pos2(todo.center().x, y), t!("Sem o microfone, o resto do app continua igual."), 13.0, TEXTO_FRACO, w - 20.0) + 8.0;
                }
                let pedindo = self.gravador.estado == "pedindo";
                let principal = if bloqueado { t!("Abrir as configurações do app") } else { t!("Permitir") };
                if botao(ui, &p, Rect::from_min_size(pos2(x0, y), vec2(w, 50.0)), "grav_permitir", principal, BotaoCor::Principal, !pedindo) {
                    if bloqueado {
                        self.teclado.chamar_java("abrirConfiguracoesApp", "", "");
                    } else {
                        self.gravador.pediu = true;
                        self.gravador.estado = "pedindo".into();
                        self.teclado.chamar_java("pedirMicrofone", "", "");
                    }
                }
                y += 58.0;
                if botao(ui, &p, Rect::from_min_size(pos2(x0, y), vec2(w, 50.0)), "grav_agora_nao", t!("Agora não"), BotaoCor::Normal, true) {
                    self.fechar_gravador();
                    return;
                }
                y += 58.0;
            }
            Fase::Pronto | Fase::Contando | Fase::Gravando => y = self.cartao_gravando(ui, &p, x0, w, y, fase),
            Fase::Revisar | Fase::Confirmar | Fase::Salvando => y = self.cartao_revisar(ui, &p, x0, w, y, fase),
        }
        let altura = (y - todo.min.y + 6.0).ceil();
        if (altura - self.gravador.altura).abs() > 0.5 {
            self.gravador.altura = altura;
            ui.ctx().request_repaint();
        }
    }

    fn cartao_gravando(&mut self, ui: &mut Ui, p: &egui::Painter, x0: f32, w: f32, mut y: f32, fase: Fase) -> f32 {
        let g = &self.gravador;
        let gravando = fase != Fase::Pronto;
        // tempo e onde começa
        p.text(pos2(x0 + 2.0, y + 14.0), Align2::LEFT_CENTER, tempo_curto(g.segundos()), FontId::monospace(24.0), TEXTO);
        p.text(pos2(x0 + w - 2.0, y + 16.0), Align2::RIGHT_CENTER, tf!("começa no frame {}", if gravando { g.frame0 } else { self.frame } + 1), FontId::proportional(13.0), TEXTO_FRACO);
        y += 34.0;
        let onda = Rect::from_min_size(pos2(x0, y), vec2(w, 46.0));
        desenhar_onda(p, onda, &g.picos, VERMELHO, None);
        y += 52.0;
        let nivel = Rect::from_min_size(pos2(x0, y), vec2(w, 6.0));
        p.rect_filled(nivel, 3, Color32::from_gray(0x2B));
        let alto = g.nivel > 0.92;
        if fase == Fase::Gravando {
            p.rect_filled(Rect::from_min_size(nivel.min, vec2(w * g.nivel.min(1.0), 6.0)), 3, if alto { AMBAR } else { DESTAQUE });
        }
        y += 14.0;
        // o botão vermelho
        let c = pos2(x0 + w / 2.0, y + 33.0);
        let rb = Rect::from_center_size(c, vec2(66.0, 66.0));
        let resp = ui.interact(rb, Id::unique("grav_botao"), Sense::click());
        let k = if resp.is_pointer_button_down_on() { 0.94 } else { 1.0 };
        p.circle_stroke(c, 31.0 * k, Stroke::new(4.0, Color32::from_white_alpha(50)));
        if gravando {
            p.rect_filled(Rect::from_center_size(c, vec2(24.0, 24.0) * k), 7, VERMELHO_GRAVAR);
        } else {
            p.circle_filled(c, 22.0 * k, VERMELHO_GRAVAR);
        }
        if resp.clicked() {
            match fase {
                Fase::Pronto => self.comecar_gravacao(),
                Fase::Contando => {
                    self.gravador.limpar();
                    self.gravador.fase = Some(Fase::Pronto);
                }
                _ => self.parar_gravacao(None),
            }
        }
        y += 72.0;
        let g = &self.gravador;
        let muito_alto = fase == Fase::Gravando && g.alto_desde.is_some_and(|t| self.agora - t > 0.4);
        let dica = if muito_alto {
            t!("Muito alto: afaste um pouco o celular")
        } else if gravando {
            t!("Gravando… toque para parar")
        } else {
            t!("Toque no botão vermelho para gravar")
        };
        p.text(pos2(x0 + w / 2.0, y + 9.0), Align2::CENTER_CENTER, dica, FontId::proportional(13.0), if muito_alto { AMBAR } else { TEXTO_FRACO });
        y += 26.0;
        // as três chaves
        let lw = (w - 12.0) / 3.0;
        let chaves = [(t!("Tocar a animação junto"), g.anim), (t!("Contagem 3, 2, 1"), g.conta), (t!("Ouvir os outros áudios"), g.outros)];
        for (i, (nome, ligada)) in chaves.into_iter().enumerate() {
            let r = Rect::from_min_size(pos2(x0 + i as f32 * (lw + 6.0), y), vec2(lw, 44.0));
            let resp = ui.interact(r, Id::unique(("grav_chave", i)), if gravando { Sense::hover() } else { Sense::click() });
            let a = if gravando { 0.4 } else { 1.0 };
            p.rect_filled(r, 14, if ligada { TINTA } else { PAINEL_CLARO }.gamma_multiply(a));
            if ligada {
                p.rect_stroke(r, 14, Stroke::new(1.5, DESTAQUE.gamma_multiply(a)), StrokeKind::Inside);
            }
            let cor = if ligada { SOBRE_TINTA } else { TEXTO_FRACO };
            texto_centrado_meio(p, r.center(), nome, 11.5, cor.gamma_multiply(a), lw - 10.0);
            if resp.clicked() {
                let g = &mut self.gravador;
                match i {
                    0 => g.anim = !g.anim,
                    1 => g.conta = !g.conta,
                    _ => g.outros = !g.outros,
                }
            }
        }
        y += 50.0;
        let g = &self.gravador;
        let info = g.info;
        let aviso = if info.is_some_and(|i| i.bluetooth) {
            Some(t!("Fone Bluetooth atrasa o som: para dublar, o fone com fio é melhor."))
        } else if g.outros && !info.is_some_and(|i| i.fone()) {
            Some(t!("Sem fone, o microfone grava o som do celular e a voz fica com eco."))
        } else {
            None
        };
        if let Some(a) = aviso {
            y += texto_centrado(p, pos2(x0 + w / 2.0, y), a, 12.5, AMBAR, w - 8.0) + 4.0;
        }
        y
    }

    fn cartao_revisar(&mut self, ui: &mut Ui, p: &egui::Painter, x0: f32, w: f32, mut y: f32, fase: Fase) -> f32 {
        let inicio = self.inicio_da_gravacao();
        let fps = self.projeto.fps.max(1) as f64;
        let dur = self.gravador.finais().len() as f64 / self.gravador.taxa.max(1) as f64;
        p.text(pos2(x0 + 2.0, y + 14.0), Align2::LEFT_CENTER, tempo_curto(dur), FontId::monospace(24.0), TEXTO);
        p.text(pos2(x0 + w - 2.0, y + 16.0), Align2::RIGHT_CENTER, tf!("começa no frame {}", (inicio * fps).round() as u32 + 1), FontId::proportional(13.0), TEXTO_FRACO);
        y += 34.0;
        let onda = Rect::from_min_size(pos2(x0, y), vec2(w, 46.0));
        let agulha = self.gravador.ouvindo.map(|_| {
            let t = self.tocador.tempo().unwrap_or(inicio) - inicio;
            (t / dur.max(0.01)) as f32
        });
        desenhar_onda(p, onda, &self.gravador.picos, DESTAQUE, agulha);
        y += 56.0;
        match fase {
            Fase::Confirmar => {
                p.text(pos2(x0 + w / 2.0, y + 10.0), Align2::CENTER_CENTER, t!("Jogar fora esta gravação?"), FontId::proportional(15.0), TEXTO);
                y += 30.0;
                let lw = (w - 8.0) / 2.0;
                if botao(ui, p, Rect::from_min_size(pos2(x0, y), vec2(lw, 48.0)), "grav_cancelar", t!("Cancelar"), BotaoCor::Normal, true) {
                    self.gravador.fase = Some(Fase::Revisar);
                }
                if botao(ui, p, Rect::from_min_size(pos2(x0 + lw + 8.0, y), vec2(lw, 48.0)), "grav_jogar", t!("Jogar fora"), BotaoCor::Perigo, true) {
                    self.fechar_gravador();
                }
                y += 56.0;
            }
            Fase::Salvando => {
                p.text(pos2(x0 + w / 2.0, y + 14.0), Align2::CENTER_CENTER, t!("Salvando a gravação…"), FontId::proportional(15.0), TEXTO_FRACO);
                y += 40.0;
            }
            _ => {
                let lw = (w - 8.0) / 2.0;
                let ouvindo = self.gravador.ouvindo.is_some();
                let r = Rect::from_min_size(pos2(x0, y), vec2(lw, 48.0));
                if botao_icone(ui, p, r, "grav_ouvir", if ouvindo { Icone::Pausa } else { Icone::Play }, if ouvindo { t!("Parar") } else { t!("Ouvir") }) {
                    if ouvindo { self.parar_ouvir() } else { self.ouvir() }
                }
                let r = Rect::from_min_size(pos2(x0 + lw + 8.0, y), vec2(lw, 48.0));
                if botao_icone(ui, p, r, "grav_denovo", Icone::Loop, t!("Gravar de novo")) {
                    self.parar_ouvir();
                    self.apagar_rascunho();
                    self.gravador.limpar();
                    self.gravador.fase = Some(Fase::Pronto);
                    self.ir_para(self.gravador.frame0);
                }
                y += 56.0;
                // Sincronia: um frame para trás ou para a frente
                let r = Rect::from_min_size(pos2(x0, y), vec2(w, 48.0));
                p.rect_filled(r, 14, PAINEL_CLARO);
                p.text(pos2(r.min.x + 14.0, r.center().y), Align2::LEFT_CENTER, t!("Sincronia"), FontId::proportional(14.0), TEXTO_FRACO);
                let d = self.gravador.desloc;
                let rotulo = format!("{}{} {}", if d > 0 { "+" } else { "" }, d, if d.abs() == 1 { "frame" } else { "frames" });
                let mais = Rect::from_min_size(pos2(r.max.x - 46.0, r.min.y + 3.0), vec2(42.0, 42.0));
                let menos = Rect::from_min_size(pos2(r.max.x - 46.0 - 42.0 - 84.0, r.min.y + 3.0), vec2(42.0, 42.0));
                p.text(pos2((menos.max.x + mais.min.x) / 2.0, r.center().y), Align2::CENTER_CENTER, rotulo, FontId::proportional(14.0), TEXTO);
                for (b, k, s) in [(menos, -1, "‹"), (mais, 1, "›")] {
                    let resp = ui.interact(b, Id::unique(("grav_sinc", k)), Sense::click());
                    if resp.is_pointer_button_down_on() {
                        p.rect_filled(b, 10, PAINEL_MAIS);
                    }
                    p.text(b.center(), Align2::CENTER_CENTER, s, FontId::proportional(22.0), TEXTO);
                    if resp.clicked() {
                        self.mudar_sincronia(k);
                    }
                }
                y += 56.0;
                if botao(ui, p, Rect::from_min_size(pos2(x0, y), vec2(w, 50.0)), "grav_usar", t!("Usar"), BotaoCor::Principal, true) {
                    self.usar_gravacao();
                }
                y += 58.0;
            }
        }
        y
    }

    /// Por cima do resto da tela, enquanto conta ou grava: nada mais responde ao toque, e a
    /// contagem aparece no meio do desenho.
    pub(in crate::editor) fn veu_do_gravador(&mut self, ctx: &egui::Context, cartao: Rect) {
        if !self.gravador.ocupado() {
            return;
        }
        let tela = ctx.content_rect();
        let cima = Rect::from_min_max(tela.min, pos2(tela.max.x, cartao.min.y));
        let contando = (self.gravador.fase == Some(Fase::Contando)).then(|| self.agora - self.gravador.conta_desde);
        let centro = self.area_canvas.center();
        egui::Area::new(Id::unique("veu_gravador")).fixed_pos(cima.min).order(egui::Order::Foreground).show(ctx, |ui| {
            ui.allocate_exact_size(cima.size(), Sense::click_and_drag());
            if let Some(t) = contando {
                let p = ui.painter();
                let n = (3.0 - t).ceil().clamp(1.0, 3.0) as i32;
                let r = 52.0f32.min(self.area_canvas.height() / 2.0 - 6.0).max(20.0);
                p.circle_filled(centro, r, Color32::from_black_alpha(170));
                let fr = t.fract() as f32;
                let pontos: Vec<egui::Pos2> = (0..=40)
                    .map(|k| {
                        let a = -std::f32::consts::FRAC_PI_2 + fr * std::f32::consts::TAU * k as f32 / 40.0;
                        centro + vec2(a.cos(), a.sin()) * r
                    })
                    .collect();
                p.add(egui::Shape::line(pontos, Stroke::new(4.0, Color32::WHITE)));
                p.text(centro, Align2::CENTER_CENTER, n.to_string(), FontId::proportional(r * 0.9), Color32::WHITE);
            }
        });
    }

    /// Ganchos do roteiro de teste.
    pub fn gravador_teste(&mut self, fase: &str) {
        match fase {
            "escolher" => self.abrir_escolha_audio(Some(1)),
            "permissao" => {
                self.abrir_escolha_audio(Some(1));
                self.gravador.nome = self.proximo_nome_de_gravacao();
                self.gravador.estado = "pedir".into();
                self.gravador.estado_em = f64::INFINITY; // não pergunta ao sistema (no PC é sempre "ok")
                self.gravador.fase = Some(Fase::Permissao);
            }
            "gravar" => {
                self.abrir_escolha_audio(Some(1));
                self.ir_para_gravar();
                self.gravador.conta = false;
                self.comecar_gravacao();
            }
            "contar" => {
                self.abrir_escolha_audio(Some(1));
                self.ir_para_gravar();
                self.gravador.conta = true;
                self.comecar_gravacao();
            }
            "parar" => self.parar_gravacao(None),
            "usar" => self.usar_gravacao(),
            "fechar" => self.fechar_gravador(),
            _ => {}
        }
    }

    pub fn gravador_fase(&self) -> Option<Fase> {
        self.gravador.fase
    }
}

/// Guarda a gravação: AAC (cerca de 1 MB por minuto) ou, sem codificador, WAV.
///
/// O codificador AAC põe um pouco de silêncio no começo, e quanto muda de aparelho para
/// aparelho. Por isso o arquivo começa com uma marca (um "piu" curto e uma pausa): depois de
/// codificar, a marca é achada no resultado e o trecho começa logo depois dela.
fn guardar(a: &[f32], taxa: u32) -> Result<Guardada, String> {
    const TAXA_AAC: u32 = 44100;
    let duracao = a.len() as f64 / taxa.max(1) as f64;
    let marca = marca_aac(TAXA_AAC);
    let antes = (TAXA_AAC / 10) as usize; // marca + pausa: 0,1 s
    let mut pcm: Vec<i16> = Vec::with_capacity(antes * 2);
    for i in 0..antes {
        let v = (marca.get(i).copied().unwrap_or(0.0) * 32767.0) as i16;
        pcm.extend_from_slice(&[v, v]);
    }
    pcm.extend(grav::para_estereo_i16(a, taxa, TAXA_AAC));
    if let Some(bytes) = crate::aac::codificar(&pcm).ok().and_then(|q| grav::adts(&q, TAXA_AAC, 2)) {
        if let Ok(som) = clipbook_audio::decodificar(&bytes, Some("aac")) {
            let decodificado: Vec<f32> = clipbook_audio::reamostrar(&som, TAXA_AAC).amostras.iter().step_by(2).copied().collect();
            if let Some(onde) = achar(&marca, &decodificado, 8192) {
                let corte = (onde + antes) as f64 / TAXA_AAC as f64;
                let cabe = (decodificado.len() as f64 / TAXA_AAC as f64 - corte).max(0.0);
                return Ok(Guardada { bytes, ext: "aac", corte, duracao: duracao.min(cabe) });
            }
        }
    }
    Ok(Guardada { bytes: grav::wav_mono(a, taxa), ext: "wav", corte: 0.0, duracao })
}

/// A marca do começo: 20 ms subindo de 1 kHz a 6 kHz, com as pontas suaves.
fn marca_aac(taxa: u32) -> Vec<f32> {
    let n = (taxa / 50) as usize;
    let (f0, f1, dur) = (1000.0f32, 6000.0f32, n as f32 / taxa as f32);
    (0..n)
        .map(|i| {
            let t = i as f32 / taxa as f32;
            let janela = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos();
            (std::f32::consts::TAU * (f0 * t + (f1 - f0) * t * t / (2.0 * dur))).sin() * 0.5 * janela
        })
        .collect()
}

/// Onde `modelo` aparece em `sinal` (procurando de 0 a `ate` amostras), se aparecer.
pub fn achar(modelo: &[f32], sinal: &[f32], ate: usize) -> Option<usize> {
    let energia: f32 = modelo.iter().map(|v| v * v).sum();
    let mut melhor = (0usize, 0.0f32);
    for lag in 0..=ate.min(sinal.len().saturating_sub(modelo.len())) {
        let s: f32 = modelo.iter().zip(&sinal[lag..]).map(|(a, b)| a * b).sum();
        if s > melhor.1 {
            melhor = (lag, s);
        }
    }
    (melhor.1 > energia * 0.3).then_some(melhor.0)
}

fn tempo_curto(t: f64) -> String {
    let cs = (t.max(0.0) * 100.0).floor() as i64;
    let virgula = if crate::idioma::ingles() { '.' } else { ',' };
    format!("{:02}:{:02}{virgula}{:02}", cs / 6000, (cs / 100) % 60, cs % 100)
}

/// Texto centrado em `topo` (quebra em linhas); devolve a altura usada.
fn texto_centrado(p: &egui::Painter, topo: egui::Pos2, texto: &str, tamanho: f32, cor: Color32, largura: f32) -> f32 {
    let mut job = egui::text::LayoutJob::simple(texto.to_string(), FontId::proportional(tamanho), cor, largura);
    job.halign = Align::Center;
    let g = p.layout_job(job);
    let h = g.size().y;
    p.galley(topo, g, cor);
    h
}

/// Texto centrado em `centro`, nas duas direções.
fn texto_centrado_meio(p: &egui::Painter, centro: egui::Pos2, texto: &str, tamanho: f32, cor: Color32, largura: f32) {
    let mut job = egui::text::LayoutJob::simple(texto.to_string(), FontId::proportional(tamanho), cor, largura);
    job.halign = Align::Center;
    let g = p.layout_job(job);
    let h = g.size().y;
    p.galley(pos2(centro.x, centro.y - h / 2.0), g, cor);
}

#[derive(Clone, Copy, PartialEq)]
enum BotaoCor {
    Principal,
    Normal,
    Perigo,
}

fn botao(ui: &mut Ui, p: &egui::Painter, r: Rect, id: &str, texto: &str, cor: BotaoCor, ativo: bool) -> bool {
    let resp = ui.interact(r, Id::unique(id), if ativo { Sense::click() } else { Sense::hover() });
    let k = if resp.is_pointer_button_down_on() { 0.85 } else { 1.0 };
    let (fundo, letra) = match cor {
        BotaoCor::Principal => (DESTAQUE, SOBRE_DESTAQUE),
        BotaoCor::Normal => (PAINEL_MAIS, TEXTO),
        BotaoCor::Perigo => (Color32::from_rgb(0x4A, 0x28, 0x25), VERMELHO),
    };
    p.rect_filled(r, CornerRadius::same(14), fundo.gamma_multiply(if ativo { k } else { 0.5 }));
    let fonte = if cor == BotaoCor::Principal { FontId::proportional(15.5) } else { FontId::proportional(15.0) };
    p.text(r.center(), Align2::CENTER_CENTER, texto, fonte, if ativo { letra } else { DESATIVADO });
    ativo && resp.clicked()
}

fn botao_icone(ui: &mut Ui, p: &egui::Painter, r: Rect, id: &str, icone: Icone, texto: &str) -> bool {
    let resp = ui.interact(r, Id::unique(id), Sense::click());
    p.rect_filled(r, 14, PAINEL_MAIS.gamma_multiply(if resp.is_pointer_button_down_on() { 0.85 } else { 1.0 }));
    let fonte = FontId::proportional(14.0);
    let largura_texto = p.layout_no_wrap(texto.to_string(), fonte.clone(), TEXTO).size().x;
    let x = r.center().x - (largura_texto + 26.0) / 2.0;
    icones::desenhar(p, Rect::from_min_size(pos2(x, r.center().y - 10.0), vec2(20.0, 20.0)), icone, TEXTO);
    p.text(pos2(x + 26.0, r.center().y), Align2::LEFT_CENTER, texto, fonte, TEXTO);
    resp.clicked()
}

/// A forma de onda do cartão: um risco por pico, cabendo na largura (`agulha`: 0–1).
fn desenhar_onda(p: &egui::Painter, r: Rect, picos: &[f32], cor: Color32, agulha: Option<f32>) {
    p.rect_filled(r, 12, Color32::from_gray(0x17));
    let dentro = r.shrink2(vec2(6.0, 5.0));
    if picos.is_empty() {
        p.line_segment([pos2(dentro.min.x, r.center().y), pos2(dentro.max.x, r.center().y)], Stroke::new(1.0, Color32::from_gray(0x33)));
        return;
    }
    // no mínimo 3 s de largura: no começo a onda vai crescendo da esquerda
    let n = picos.len().max((3.0 * PICOS_POR_SEGUNDO) as usize);
    let colunas = (dentro.width() / 3.0) as usize;
    for c in 0..colunas {
        let a = c * n / colunas;
        let b = ((c + 1) * n / colunas).max(a + 1);
        if a >= picos.len() {
            break;
        }
        let v = picos[a..b.min(picos.len())].iter().copied().fold(0.0f32, f32::max);
        let h = (v.min(1.0) * dentro.height()).max(1.0);
        let x = dentro.min.x + c as f32 * 3.0 + 1.0;
        p.line_segment([pos2(x, r.center().y - h / 2.0), pos2(x, r.center().y + h / 2.0)], Stroke::new(2.0, cor));
    }
    if let Some(t) = agulha {
        let x = dentro.min.x + dentro.width() * (t * picos.len() as f32 / n as f32).clamp(0.0, 1.0);
        p.line_segment([pos2(x, r.min.y), pos2(x, r.max.y)], Stroke::new(2.0, Color32::WHITE));
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn acha_a_marca() {
        let marca = marca_aac(44100);
        let mut sinal = vec![0.0f32; 1500];
        sinal.extend(&marca);
        sinal.extend(vec![0.0; 5000]);
        assert_eq!(achar(&marca, &sinal, 8192), Some(1500));
        assert_eq!(achar(&marca, &[0.0; 10000], 8192), None);
    }

    #[test]
    fn guardar_abre_de_novo_no_lugar_certo() {
        // 0,2 s de silêncio, 0,1 s de chiado e silêncio: o chiado tem que continuar em 0,2 s
        let mut x = 12345u32;
        let mut chiado = Vec::new();
        for _ in 0..4800 {
            x = x.wrapping_mul(1664525).wrapping_add(1013904223);
            chiado.push((x >> 8) as f32 / (1u32 << 24) as f32 - 0.5);
        }
        let mut a = vec![0.0f32; 9600];
        a.extend(&chiado);
        a.extend(vec![0.0f32; 48000 - a.len()]);
        let g = guardar(&a, 48000).unwrap();
        let som = clipbook_audio::decodificar(&g.bytes, Some(g.ext)).unwrap();
        assert!((g.duracao - 1.0).abs() < 0.01, "{}", g.duracao);
        assert!(som.duracao() >= g.corte + g.duracao - 0.001);
        if std::process::Command::new("ffmpeg").arg("-version").output().is_ok() {
            assert_eq!(g.ext, "aac");
            assert!(g.bytes.len() < 40_000, "{} bytes por segundo", g.bytes.len());
            let dec: Vec<f32> = clipbook_audio::reamostrar(&som, 48000).amostras.iter().step_by(2).copied().collect();
            let pular = (g.corte * 48000.0).round() as usize;
            let onde = achar(&chiado, &dec[pular..], 12000).unwrap();
            assert!((onde as i64 - 9600).abs() <= 3, "o chiado foi para {onde}");
        }
    }

    fn editor(nome: &str) -> Editor {
        let dir = std::env::temp_dir().join(format!("clipbook_grav_{nome}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let pasta = dir.join("projetos").join("t");
        std::fs::create_dir_all(&pasta).unwrap();
        let mut p = clipbook_nucleo::Projeto::novo("t", 64, 48, 12);
        p.camadas[0].celulas[0].exposicao = 24;
        Editor::new(p, pasta)
    }

    #[test]
    fn usar_poe_na_timeline_e_desfazer_tira() {
        let mut ed = editor("usar");
        ed.gravador.fase = Some(Fase::Revisar);
        ed.gravador.taxa = 48000;
        ed.gravador.frame0 = 5;
        ed.gravador.desloc = 1;
        ed.gravador.pista = Some(2);
        ed.gravador.nome = ed.proximo_nome_de_gravacao();
        let a: Vec<f32> = (0..48000).map(|i| voz_falsa(i, 48000)).collect();
        ed.gravador.juntar(&a);
        assert_eq!(ed.gravador.picos.len(), 20);
        let g = guardar(ed.gravador.finais(), 48000).unwrap();
        ed.colocar_gravacao(g).unwrap();
        let f = &ed.projeto.audios[0];
        assert_eq!(f.nome, "Gravação 1");
        assert_eq!(f.pista, 2);
        assert!((f.inicio - 6.0 / 12.0).abs() < 1e-9);
        assert!((f.duracao - 1.0).abs() < 0.01);
        assert_eq!(ed.proximo_nome_de_gravacao(), "Gravação 2");
        ed.desfazer_agora();
        assert!(ed.projeto.audios.is_empty());
    }

    #[test]
    fn rascunho_volta_para_a_revisao() {
        let mut ed = editor("rascunho");
        let mut b = grav::cabecalho_rascunho(16000, 0.5, 1);
        b.extend(grav::bytes_de_amostras(&vec![0.3; 16000]));
        std::fs::write(ed.dir.join(NOME_RASCUNHO), b).unwrap();
        ed.recuperar_rascunho();
        assert_eq!(ed.gravador.fase, Some(Fase::Revisar));
        assert_eq!(ed.gravador.frame0, 6);
        assert_eq!(ed.gravador.pista, Some(1));
        assert!((ed.gravador.segundos() - 1.0).abs() < 1e-6);
        assert!(ed.aviso_pendente.is_some());
        // jogar fora apaga o rascunho
        ed.fechar_gravador();
        assert!(!ed.dir.join(NOME_RASCUNHO).exists());
    }

    #[test]
    fn voltar_passo_a_passo() {
        let mut ed = editor("voltar");
        ed.gravador.fase = Some(Fase::Revisar);
        ed.gravador_voltar();
        assert_eq!(ed.gravador.fase, Some(Fase::Confirmar));
        ed.gravador_voltar();
        assert_eq!(ed.gravador.fase, Some(Fase::Revisar));
        ed.gravador.fase = Some(Fase::Escolher);
        ed.gravador_voltar();
        assert_eq!(ed.gravador.fase, None);
    }

    #[test]
    fn tempo_com_virgula() {
        assert_eq!(tempo_curto(3.456), "00:03,45");
        assert_eq!(tempo_curto(61.0), "01:01,00");
    }
}
