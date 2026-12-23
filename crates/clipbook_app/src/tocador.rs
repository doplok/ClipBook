//! Tocador de áudio do editor (cpal: AAudio no Android, ALSA/Pulse no Linux).
//!
//! Enquanto toca, o relógio do áudio é o mestre: o editor lê [`Tocador::tempo`]
//! e escolhe o frame por ele, então imagem e som não se separam.

use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};

use clipbook_audio::{mixar, reamostrar, Som};
use clipbook_nucleo::FaixaAudio;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

#[derive(Default)]
struct Estado {
    tocando: bool,
    /// Posição atual em segundos
    t: f64,
    /// Duração da animação: ao passar dela, volta ao começo (loop)
    fim: f64,
    faixas: Vec<FaixaAudio>,
    sons: HashMap<String, Arc<Som>>,
    taxa: u32,
    mix: Vec<f32>,
    /// Pedacinho tocado ao deslizar a timeline: começo e fim (s). Fora disso, silêncio.
    trecho: Option<(f64, f64)>,
}

/// Duração da entrada/saída suave de um trecho (evita estalo).
const RAMPA: f64 = 0.006;

impl Estado {
    /// Preenche `n` quadros estéreo em `self.mix` e avança o tempo.
    fn preencher(&mut self, n: usize) {
        self.mix.resize(n * 2, 0.0);
        if !self.tocando {
            self.mix.fill(0.0);
            return;
        }
        let taxa = self.taxa.max(1);
        let mut feito = 0;
        while feito < n {
            // Corta no fim do loop para emendar com o começo.
            let ate_fim = if self.fim > 0.0 { (((self.fim - self.t) * taxa as f64).ceil() as usize).max(1) } else { n };
            let k = (n - feito).min(ate_fim);
            let mut parte = std::mem::take(&mut self.mix);
            mixar(&self.faixas, &self.sons, taxa, self.t, &mut parte[feito * 2..(feito + k) * 2]);
            self.mix = parte;
            if let Some((ini, fim)) = self.trecho {
                // volume em rampa no começo e no fim do pedacinho; depois, silêncio
                for q in 0..k {
                    let tq = self.t + q as f64 / taxa as f64;
                    let g = ((tq - ini) / RAMPA).min((fim - tq) / RAMPA).clamp(0.0, 1.0) as f32;
                    self.mix[(feito + q) * 2] *= g;
                    self.mix[(feito + q) * 2 + 1] *= g;
                }
            }
            self.t += k as f64 / taxa as f64;
            if let Some((_, fim)) = self.trecho {
                if self.t >= fim {
                    self.mix[(feito + k) * 2..].fill(0.0);
                    self.tocando = false;
                    self.trecho = None;
                    return;
                }
            } else if self.fim > 0.0 && self.t >= self.fim - 1e-9 {
                self.t = 0.0;
            }
            feito += k;
        }
    }
}

pub struct Tocador {
    estado: Arc<Mutex<Estado>>,
    stream: Option<cpal::Stream>,
    /// A saída está ligada. Pedir para ligar de novo é recusado pelo Android (`InvalidState`).
    ligado: bool,
    /// Desde quando está ligada sem tocar nada.
    parado_desde: Option<std::time::Instant>,
    /// Já tentou abrir a saída (para não insistir a cada play se não houver som)
    tentou: bool,
    pub erro: Option<String>,
    /// Sons já decodificados, na taxa da saída
    cache: HashMap<String, Arc<Som>>,
    /// Sons originais (taxa do arquivo), para forma de onda
    originais: HashMap<String, Arc<Som>>,
    pendentes: HashMap<String, Receiver<Result<Som, String>>>,
    pub falhas: HashMap<String, String>,
    /// Um som fora do projeto (a gravação sendo revisada) e se os do projeto ficam mudos.
    extra: Option<(FaixaAudio, Arc<Som>)>,
    so_extra: bool,
}

/// Nome do som extra (nunca é o de um arquivo do projeto).
const EXTRA: &str = "\u{0}gravacao";

impl Default for Tocador {
    fn default() -> Self {
        Self {
            estado: Arc::new(Mutex::new(Estado { taxa: 48000, ..Default::default() })),
            stream: None,
            ligado: false,
            parado_desde: None,
            tentou: false,
            erro: None,
            cache: HashMap::new(),
            originais: HashMap::new(),
            pendentes: HashMap::new(),
            falhas: HashMap::new(),
            extra: None,
            so_extra: false,
        }
    }
}

impl Tocador {
    fn abrir_saida(&mut self) {
        if self.tentou {
            return;
        }
        self.tentou = true;
        match self.criar_stream() {
            Ok(s) => self.stream = Some(s),
            Err(e) => {
                log::warn!("sem saída de áudio: {e}");
                self.erro = Some(e);
            }
        }
    }

    fn criar_stream(&mut self) -> Result<cpal::Stream, String> {
        let host = cpal::default_host();
        let dispositivo = host.default_output_device().ok_or(t!("nenhuma saída de áudio"))?;
        let cfg = dispositivo.default_output_config().map_err(|e| e.to_string())?;
        let canais = cfg.channels() as usize;
        let taxa = cfg.sample_rate();
        {
            let mut e = self.estado.lock().unwrap();
            if e.taxa != taxa {
                e.taxa = taxa;
                e.sons.clear();
                self.cache.clear();
            }
        }
        let config = cfg.config();
        let erro = |e: cpal::Error| log::warn!("erro no áudio: {e}");
        macro_rules! stream {
            ($t:ty, $conv:expr) => {{
                let estado = self.estado.clone();
                dispositivo.build_output_stream::<$t, _, _>(
                    config,
                    move |buf: &mut [$t], _| {
                        let n = buf.len() / canais.max(1);
                        let mut e = estado.lock().unwrap();
                        e.preencher(n);
                        for (q, saida) in buf.chunks_exact_mut(canais.max(1)).enumerate() {
                            let (l, r) = (e.mix[q * 2], e.mix[q * 2 + 1]);
                            for (c, s) in saida.iter_mut().enumerate() {
                                let v = match (canais, c) {
                                    (1, _) => (l + r) * 0.5,
                                    (_, 0) => l,
                                    (_, 1) => r,
                                    _ => 0.0,
                                };
                                *s = $conv(v);
                            }
                        }
                    },
                    erro,
                    None,
                )
            }};
        }
        let s = match cfg.sample_format() {
            cpal::SampleFormat::F32 => stream!(f32, |v: f32| v),
            cpal::SampleFormat::I16 => stream!(i16, |v: f32| (v * 32767.0) as i16),
            cpal::SampleFormat::U16 => stream!(u16, |v: f32| ((v * 0.5 + 0.5) * 65535.0) as u16),
            cpal::SampleFormat::I32 => stream!(i32, |v: f32| (v as f64 * 2147483647.0) as i32),
            outro => return Err(tf!("formato de saída {outro:?} não suportado", outro = outro)),
        }
        .map_err(|e| e.to_string())?;
        s.pause().ok();
        Ok(s)
    }

    /// Começa a decodificar (em outra thread) os sons das faixas que ainda não estão prontos.
    /// Chamar a cada frame; é barato.
    pub fn preparar(&mut self, faixas: &[FaixaAudio], arquivos: &std::collections::BTreeMap<String, Arc<Vec<u8>>>) {
        let taxa = self.estado.lock().unwrap().taxa;
        // Resultados que chegaram
        let prontos: Vec<String> = self.pendentes.keys().cloned().collect();
        for nome in prontos {
            let r = self.pendentes[&nome].try_recv();
            match r {
                Ok(Ok(som)) => {
                    let som = Arc::new(som);
                    self.cache.insert(nome.clone(), Arc::new(reamostrar(&som, taxa)));
                    self.originais.insert(nome.clone(), som);
                    self.pendentes.remove(&nome);
                }
                Ok(Err(e)) => {
                    self.falhas.insert(nome.clone(), e);
                    self.pendentes.remove(&nome);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(_) => {
                    self.pendentes.remove(&nome);
                }
            }
        }
        for f in faixas {
            let nome = &f.arquivo;
            if self.cache.contains_key(nome) || self.pendentes.contains_key(nome) || self.falhas.contains_key(nome) {
                if let (Some(orig), false) = (self.originais.get(nome), self.cache.contains_key(nome)) {
                    self.cache.insert(nome.clone(), Arc::new(reamostrar(orig, taxa)));
                }
                continue;
            }
            let Some(bytes) = arquivos.get(nome).cloned() else { continue };
            let ext = nome.rsplit('.').next().map(str::to_string);
            let (tx, rx) = channel();
            std::thread::spawn(move || {
                let _ = tx.send(clipbook_audio::decodificar(&bytes, ext.as_deref()));
            });
            self.pendentes.insert(nome.clone(), rx);
        }
        let mut e = self.estado.lock().unwrap();
        e.faixas = if self.so_extra { Vec::new() } else { faixas.to_vec() };
        e.sons.remove(EXTRA);
        if let Some((f, s)) = &self.extra {
            let s = if s.taxa == taxa { s.clone() } else { Arc::new(reamostrar(s, taxa)) };
            e.faixas.push(f.clone());
            e.sons.insert(EXTRA.into(), s);
        }
        for f in faixas {
            if let Some(s) = self.cache.get(&f.arquivo) {
                e.sons.entry(f.arquivo.clone()).or_insert_with(|| s.clone());
            }
        }
    }

    /// Toca junto um som que não está no projeto (um canal em `taxa`), a partir de `inicio` (s);
    /// `so_ele` deixa os áudios do projeto mudos. `None` tira.
    pub fn definir_extra(&mut self, som: Option<(&[f32], u32, f64)>, so_ele: bool) {
        self.so_extra = so_ele;
        self.extra = som.map(|(a, taxa, inicio)| {
            let saida = self.estado.lock().unwrap().taxa;
            let s = reamostrar(&Som { taxa, amostras: a.iter().flat_map(|&v| [v, v]).collect() }, saida);
            let f = FaixaAudio { nome: String::new(), arquivo: EXTRA.into(), inicio, corte: 0.0, duracao: s.duracao(), volume: 1.0, mudo: false, pista: 0 };
            (f, Arc::new(s))
        });
    }

    /// Som original (para desenhar a forma de onda).
    pub fn som(&self, arquivo: &str) -> Option<Arc<Som>> {
        self.originais.get(arquivo).cloned()
    }

    /// Começa a tocar em `t` segundos, com loop em `fim`.
    /// Devolve `false` se não há saída de áudio (o editor usa o próprio relógio).
    pub fn tocar(&mut self, t: f64, fim: f64) -> bool {
        if !self.ligar() {
            return false;
        }
        let mut e = self.estado.lock().unwrap();
        e.t = t.max(0.0);
        e.fim = fim;
        e.tocando = true;
        e.trecho = None;
        true
    }

    /// Liga a saída de som, se ainda não estiver ligada.
    fn ligar(&mut self) -> bool {
        self.parado_desde = None;
        self.abrir_saida();
        if self.ligado {
            return true;
        }
        let Some(s) = &self.stream else { return false };
        match s.play() {
            Ok(()) => self.ligado = true,
            Err(err) => log::warn!("play do áudio falhou: {err}"),
        }
        self.ligado
    }

    fn desligar(&mut self) {
        self.parado_desde = None;
        if let (Some(s), true) = (&self.stream, self.ligado) {
            s.pause().ok();
        }
        self.ligado = false;
    }

    /// Desliga a saída um pouco depois do último pedacinho (bateria).
    /// `true` enquanto ainda é preciso chamar de novo.
    pub fn descansar(&mut self) -> bool {
        if !self.ligado {
            return false;
        }
        if self.estado.lock().unwrap().tocando {
            self.parado_desde = None;
        } else if self.parado_desde.get_or_insert_with(std::time::Instant::now).elapsed().as_secs_f32() > 1.5 {
            self.desligar();
        }
        self.ligado
    }

    /// Toca só o pedacinho `[t, t + dur]` (ao deslizar pela timeline).
    pub fn tocar_trecho(&mut self, t: f64, dur: f64) {
        if !self.ligar() {
            return;
        }
        let mut e = self.estado.lock().unwrap();
        if e.tocando && e.trecho.is_none() {
            return; // tocando a animação: não interrompe
        }
        let t = t.max(0.0);
        e.t = t;
        e.fim = 0.0;
        e.trecho = Some((t, t + dur));
        e.tocando = true;
    }

    /// Mistura de todas as faixas, `partes` picos por frame (forma de onda da timeline).
    /// `None` enquanto algum som ainda está sendo decodificado.
    pub fn picos_por_frame(&self, faixas: &[FaixaAudio], fps: u32, frames: u32, partes: usize) -> Option<Vec<f32>> {
        let (sons, taxa) = {
            let e = self.estado.lock().unwrap();
            (e.sons.clone(), e.taxa.max(1))
        };
        if faixas.iter().any(|f| !sons.contains_key(&f.arquivo) && !self.falhas.contains_key(&f.arquivo)) {
            return None;
        }
        let fps = fps.max(1) as f64;
        // uma amostra a cada 8 já basta para o desenho
        let passo = 8usize;
        let partes = partes.max(1);
        let n = ((taxa as f64 / fps) as usize / passo / partes).max(1);
        let mut buf = vec![0.0f32; 2];
        let mut picos = Vec::with_capacity(frames as usize * partes);
        for f in 0..frames {
            for parte in 0..partes {
                let mut pico = 0.0f32;
                for k in 0..n {
                    let t0 = (f as f64 + parte as f64 / partes as f64) / fps + (k * passo) as f64 / taxa as f64;
                    buf.fill(0.0);
                    mixar(faixas, &sons, taxa, t0, &mut buf);
                    pico = pico.max(buf[0].abs()).max(buf[1].abs());
                }
                picos.push(pico);
            }
        }
        Some(picos)
    }

    pub fn parar(&mut self) {
        {
            let mut e = self.estado.lock().unwrap();
            e.tocando = false;
            e.trecho = None;
        }
        self.desligar();
    }

    /// Tempo atual (s) se estiver tocando com saída de áudio.
    pub fn tempo(&self) -> Option<f64> {
        let e = self.estado.lock().unwrap();
        (e.tocando && e.trecho.is_none() && self.stream.is_some()).then_some(e.t)
    }

    pub fn ajustar_fim(&mut self, fim: f64) {
        self.estado.lock().unwrap().fim = fim;
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn loop_volta_ao_comeco() {
        let mut e = Estado { taxa: 10, fim: 1.0, tocando: true, ..Default::default() };
        e.preencher(25); // 2,5 s com loop de 1 s
        assert!((e.t - 0.5).abs() < 1e-9, "{}", e.t);
    }
}
