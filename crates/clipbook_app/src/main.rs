//! ClipBook no PC (para desenvolver e testar sem celular).
//!
//! Uso: `cargo run -p clipbook_app --release [arquivo.fc|arquivo.clipbook]`

#[cfg(not(target_os = "android"))]
fn main() -> eframe::Result {
    let importar = std::env::args_os().nth(1).map(|c| std::fs::read(&c).unwrap_or_else(|e| panic!("não consegui ler {c:?}: {e}")));
    clipbook::executar_desktop(importar)
}

#[cfg(target_os = "android")]
fn main() {}
