//! Teclado virtual do Android.
//!
//! O winit 0.30 só entrega ao app as teclas "físicas"; o texto digitado no
//! teclado do celular (Gboard etc.) chega por outro caminho e se perderia.
//! O GameActivity, porém, guarda o texto que o teclado está editando: aqui
//! abrimos o teclado com o texto atual e lemos esse estado a cada quadro.
//!
//! No PC tudo isto é vazio e o campo de texto do egui é usado normalmente.

use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
pub struct Teclado {
    #[cfg(target_os = "android")]
    app: Option<winit::platform::android::activity::AndroidApp>,
    /// Campo que está recebendo o texto do teclado agora
    ativo: Arc<Mutex<Option<eframe::egui::Id>>>,
}

impl Teclado {
    #[cfg(target_os = "android")]
    pub fn android(app: winit::platform::android::activity::AndroidApp) -> Self {
        Self { app: Some(app), ativo: Default::default() }
    }

    /// `true` quando o texto vem do teclado do sistema (e não do campo do egui).
    pub fn virtual_ativo(&self) -> bool {
        #[cfg(target_os = "android")]
        return self.app.is_some();
        #[cfg(not(target_os = "android"))]
        false
    }

    /// Mostra o teclado já com `texto` e o cursor no fim.
    pub fn abrir(&self, texto: &str) {
        #[cfg(target_os = "android")]
        if let Some(app) = &self.app {
            use winit::platform::android::activity::input::{TextInputState, TextSpan};
            let fim = texto.chars().count();
            app.set_text_input_state(TextInputState {
                text: texto.to_string(),
                selection: TextSpan { start: fim, end: fim },
                compose_region: None,
            });
            app.show_soft_input(true);
        }
        #[cfg(not(target_os = "android"))]
        let _ = texto;
    }

    pub fn fechar(&self) {
        *self.ativo.lock().unwrap() = None;
        #[cfg(target_os = "android")]
        if let Some(app) = &self.app {
            app.hide_soft_input(false);
        }
    }

    /// Abre o seletor de arquivos de áudio do Android. O arquivo escolhido chega
    /// pela pasta `entrada/` (a MainActivity copia). No PC devolve `false`.
    pub fn pedir_audio(&self) -> bool {
        #[cfg(target_os = "android")]
        if let Some(app) = &self.app {
            use jni::objects::JObject;
            use jni::{jni_sig, jni_str, Env, JavaVM};
            let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
            let atividade = app.activity_as_ptr();
            let r = vm.attach_current_thread(|env: &mut Env<'_>| -> jni::errors::Result<()> {
                let obj = unsafe { JObject::from_raw(env, atividade.cast()) };
                env.call_method(&obj, jni_str!("pedirAudio"), jni_sig!("()V"), &[])?;
                Ok(())
            });
            if let Err(e) = r {
                log::warn!("pedirAudio falhou: {e}");
                return false;
            }
            return true;
        }
        false
    }

    /// Chama `MainActivity.<metodo>(String, String)` (compartilhar, salvar na galeria).
    /// No PC devolve `false`.
    pub fn chamar_java(&self, metodo: &str, a: &str, b: &str) -> bool {
        #[cfg(target_os = "android")]
        if let Some(app) = &self.app {
            use jni::objects::JObject;
            use jni::strings::JNIString;
            use jni::{jni_sig, Env, JValue, JavaVM};
            let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
            let atividade = app.activity_as_ptr();
            let r = vm.attach_current_thread(|env: &mut Env<'_>| -> jni::errors::Result<()> {
                let obj = unsafe { JObject::from_raw(env, atividade.cast()) };
                let ja = env.new_string(a)?;
                let jb = env.new_string(b)?;
                env.call_method(
                    &obj,
                    JNIString::new(metodo),
                    jni_sig!("(Ljava/lang/String;Ljava/lang/String;)V"),
                    &[JValue::Object(&ja), JValue::Object(&jb)],
                )?;
                Ok(())
            });
            if let Err(e) = r {
                log::warn!("{metodo} falhou: {e}");
                return false;
            }
            return true;
        }
        let _ = (metodo, a, b);
        false
    }

    /// Os avisos que o Android mostra ("Salvo em…") saem na língua que o app está usando.
    pub fn avisar_lingua(&self) {
        self.chamar_java("definirLingua", if crate::idioma::ingles() { "en" } else { "pt" }, "");
    }

    /// Chama `MainActivity.<metodo>()`, que devolve um texto. No PC, `None`.
    pub fn texto_java(&self, metodo: &str) -> Option<String> {
        #[cfg(target_os = "android")]
        if let Some(app) = &self.app {
            use jni::objects::{JObject, JString};
            use jni::strings::JNIString;
            use jni::{jni_sig, Env, JavaVM};
            let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
            let atividade = app.activity_as_ptr();
            let r = vm.attach_current_thread(|env: &mut Env<'_>| -> jni::errors::Result<String> {
                let obj = unsafe { JObject::from_raw(env, atividade.cast()) };
                let v = env.call_method(&obj, JNIString::new(metodo), jni_sig!("()Ljava/lang/String;"), &[])?.l()?;
                let js = env.cast_local::<JString>(v)?;
                js.try_to_string(env)
            });
            match r {
                Ok(t) => return Some(t),
                Err(e) => log::warn!("{metodo} falhou: {e}"),
            }
        }
        let _ = metodo;
        None
    }

    /// O microfone pode ser usado? "ok", "pedir" (nunca pedido), "negado" (pode pedir de novo),
    /// "bloqueado" (o Android não mostra mais a pergunta) ou "pedindo". No PC, sempre "ok".
    pub fn estado_microfone(&self) -> String {
        if let Ok(e) = std::env::var("CLIPBOOK_MICROFONE") {
            return e; // roteiro de teste
        }
        self.texto_java("estadoMicrofone").unwrap_or_else(|| "ok".into())
    }

    /// Fone e ligação, no Android: "fone=fio|bluetooth|;ligacao=0|1". No PC, `None`.
    pub fn info_audio(&self) -> Option<InfoAudio> {
        self.texto_java("infoAudio").map(|t| InfoAudio::ler(&t))
    }

    /// O que o app precisa saber do celular: a escala das animações do Android (0 = "Remover
    /// animações") e o idioma. No PC, `None`.
    pub fn sistema(&self) -> Option<Sistema> {
        #[cfg(target_os = "android")]
        if let Some(app) = &self.app {
            use jni::objects::{JObject, JString};
            use jni::{jni_sig, jni_str, Env, JavaVM};
            let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
            let atividade = app.activity_as_ptr();
            let r = vm.attach_current_thread(|env: &mut Env<'_>| -> jni::errors::Result<String> {
                let obj = unsafe { JObject::from_raw(env, atividade.cast()) };
                let v = env.call_method(&obj, jni_str!("infoSistema"), jni_sig!("()Ljava/lang/String;"), &[])?.l()?;
                let js = env.cast_local::<JString>(v)?;
                js.try_to_string(env)
            });
            match r {
                Ok(t) => return Some(Sistema::ler(&t)),
                Err(e) => log::warn!("infoSistema falhou: {e}"),
            }
        }
        std::env::var("CLIPBOOK_SISTEMA").ok().map(|t| Sistema::ler(&t))
    }

    /// Texto atual no teclado do sistema (`None` no PC).
    pub fn ler(&self) -> Option<String> {
        #[cfg(target_os = "android")]
        if let Some(app) = &self.app {
            return Some(app.text_input_state().text);
        }
        None
    }
}

impl Teclado {
    /// Campo de texto que funciona com o teclado do celular.
    ///
    /// No PC é um `TextEdit` comum. No Android é uma caixa que, ao ser tocada,
    /// abre o teclado do sistema e espelha o que for digitado.
    /// Devolve `true` se o texto mudou.
    pub fn campo(&self, ui: &mut eframe::egui::Ui, id: eframe::egui::Id, texto: &mut String, dica: &str, multilinha: bool, focar: bool) -> bool {
        use eframe::egui::{self, FontId, RichText, Sense, Stroke, TextEdit};
        if !self.virtual_ativo() {
            let te = if multilinha { TextEdit::multiline(texto).desired_rows(2) } else { TextEdit::singleline(texto) };
            let r = ui.add(te.id(id).hint_text(dica).desired_width(f32::INFINITY).font(FontId::proportional(18.0)));
            if focar {
                r.request_focus();
            }
            return r.changed();
        }
        let ativo = *self.ativo.lock().unwrap() == Some(id);
        let mut mudou = false;
        if ativo {
            if let Some(mut t) = self.ler() {
                if !multilinha {
                    t.retain(|c| c != '\n');
                }
                if t != *texto {
                    *texto = t;
                    mudou = true;
                }
            }
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }
        let borda = if ativo { Stroke::new(2.0, crate::tema::DESTAQUE) } else { Stroke::new(1.0, crate::tema::DESATIVADO) };
        let caixa = egui::Frame::NONE.fill(crate::tema::PAINEL_CLARO).stroke(borda).corner_radius(8).inner_margin(10).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            if texto.is_empty() && !ativo {
                ui.label(RichText::new(crate::idioma::tr(&dica)).color(crate::tema::TEXTO_FRACO).size(18.0));
            } else {
                let cursor = if ativo && (ui.input(|i| i.time) * 2.0) as i64 % 2 == 0 { "|" } else { " " };
                ui.label(RichText::new(format!("{texto}{cursor}")).size(18.0));
            }
        });
        let r = ui.interact(caixa.response.rect, id, Sense::click());
        if r.clicked() || focar {
            self.abrir(texto);
            *self.ativo.lock().unwrap() = Some(id);
        }
        mudou
    }
}

/// Informações do celular (veja [`Teclado::sistema`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Sistema {
    pub escala_animacoes: f32,
    /// Código do idioma do celular, como "pt" ou "en".
    pub idioma: String,
    /// Android 13+: o idioma escolhido só para o ClipBook ("" = segue o celular). `None` antes do 13.
    pub porapp: Option<String>,
}

impl Sistema {
    /// "escala=1.0;idioma=pt"
    pub fn ler(t: &str) -> Self {
        let mut s = Sistema { escala_animacoes: 1.0, idioma: String::new(), porapp: None };
        for parte in t.split(';') {
            match parte.split_once('=') {
                Some(("escala", v)) => s.escala_animacoes = v.trim().parse().unwrap_or(1.0),
                Some(("idioma", v)) => s.idioma = v.trim().to_lowercase(),
                Some(("porapp", v)) => s.porapp = Some(v.trim().to_lowercase()),
                _ => {}
            }
        }
        s
    }
}

/// Fone e ligação, para o gravador (veja [`Teclado::info_audio`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InfoAudio {
    pub fone_com_fio: bool,
    pub bluetooth: bool,
    pub ligacao: bool,
}

impl InfoAudio {
    pub fn ler(t: &str) -> Self {
        let mut s = InfoAudio::default();
        for parte in t.split(';') {
            match parte.split_once('=') {
                Some(("fone", v)) => {
                    s.fone_com_fio = v.trim() == "fio";
                    s.bluetooth = v.trim() == "bluetooth";
                }
                Some(("ligacao", v)) => s.ligacao = v.trim() == "1",
                _ => {}
            }
        }
        s
    }

    pub fn fone(&self) -> bool {
        self.fone_com_fio || self.bluetooth
    }
}
