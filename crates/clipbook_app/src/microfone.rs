//! O microfone (cpal: AAudio no Android, ALSA/Pulse no Linux).
//!
//! As amostras chegam em outra thread e ficam guardadas (um canal, em float) até
//! o editor buscar com [`Microfone::tirar`]. No Android o AAudio usa, por padrão,
//! a entrada própria para voz.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

/// O app foi para o fundo (o Android avisa pela MainActivity): o microfone fecha na hora,
/// sem esperar o app voltar a desenhar.
pub static EM_PAUSA: AtomicBool = AtomicBool::new(false);

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_clipbook_MainActivity_avisarPausa(_env: *mut std::ffi::c_void, _classe: *mut std::ffi::c_void, pausado: u8) {
    EM_PAUSA.store(pausado != 0, Ordering::SeqCst);
}

#[derive(Default)]
struct Captura {
    amostras: Vec<f32>,
    /// Atraso entre o som entrar no microfone e chegar aqui (s), medido na primeira entrega.
    atraso: Option<f64>,
    erro: Option<String>,
}

pub struct Microfone {
    stream: Arc<Mutex<Option<cpal::Stream>>>,
    captura: Arc<Mutex<Captura>>,
    pub taxa: u32,
}

impl Microfone {
    pub fn abrir() -> Result<Self, String> {
        let host = cpal::default_host();
        let dispositivo = host.default_input_device().ok_or_else(|| t!("nenhuma entrada de áudio").to_string())?;
        let cfg = dispositivo.default_input_config().map_err(|e| e.to_string())?;
        let canais = (cfg.channels() as usize).max(1);
        let taxa = cfg.sample_rate();
        let captura = Arc::new(Mutex::new(Captura::default()));
        let config = cfg.config();
        macro_rules! stream {
            ($t:ty, $conv:expr) => {{
                let c = captura.clone();
                let c_erro = captura.clone();
                dispositivo.build_input_stream::<$t, _, _>(
                    config,
                    move |buf: &[$t], info: &cpal::InputCallbackInfo| {
                        let mut c = c.lock().unwrap();
                        if c.atraso.is_none() {
                            let ts = info.timestamp();
                            c.atraso = Some(ts.callback.checked_duration_since(ts.capture).map_or(0.0, |d| d.as_secs_f64()));
                        }
                        for q in buf.chunks_exact(canais) {
                            let v: f32 = q.iter().map(|&s| $conv(s)).sum::<f32>() / canais as f32;
                            c.amostras.push(v);
                        }
                    },
                    move |e: cpal::Error| {
                        log::warn!("erro no microfone: {e}");
                        // perder o microfone no meio (fone tirado, outro app) para a gravação
                        if matches!(e.kind(), cpal::ErrorKind::DeviceNotAvailable | cpal::ErrorKind::StreamInvalidated | cpal::ErrorKind::PermissionDenied | cpal::ErrorKind::BackendError) {
                            c_erro.lock().unwrap().erro.get_or_insert(e.to_string());
                        }
                    },
                    None,
                )
            }};
        }
        let s = match cfg.sample_format() {
            cpal::SampleFormat::F32 => stream!(f32, |v: f32| v),
            cpal::SampleFormat::I16 => stream!(i16, |v: i16| v as f32 / 32768.0),
            cpal::SampleFormat::U16 => stream!(u16, |v: u16| (v as f32 - 32768.0) / 32768.0),
            cpal::SampleFormat::I32 => stream!(i32, |v: i32| v as f32 / 2147483648.0),
            outro => return Err(tf!("formato de entrada {outro:?} não suportado", outro = outro)),
        }
        .map_err(|e| e.to_string())?;
        s.play().map_err(|e| e.to_string())?;
        let stream = Arc::new(Mutex::new(Some(s)));
        // vigia: o app foi para o fundo → fecha o microfone já
        let fraco = Arc::downgrade(&stream);
        std::thread::spawn(move || loop {
            std::thread::sleep(std::time::Duration::from_millis(100));
            let Some(st) = fraco.upgrade() else { return };
            if EM_PAUSA.load(Ordering::SeqCst) {
                st.lock().unwrap().take();
                return;
            }
        });
        Ok(Self { stream, captura, taxa })
    }

    /// O microfone foi fechado porque o app foi para o fundo.
    pub fn fechado(&self) -> bool {
        self.stream.lock().unwrap().is_none()
    }

    /// As amostras que chegaram desde a última vez.
    pub fn tirar(&self) -> Vec<f32> {
        std::mem::take(&mut self.captura.lock().unwrap().amostras)
    }

    /// Atraso do microfone (s), quando já se sabe; limitado para um valor estranho não estragar.
    pub fn atraso(&self) -> Option<f64> {
        self.captura.lock().unwrap().atraso.map(|a| a.clamp(0.0, 0.25))
    }

    pub fn erro(&self) -> Option<String> {
        self.captura.lock().unwrap().erro.clone()
    }
}
