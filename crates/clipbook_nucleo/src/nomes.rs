//! Os nomes que o app dá sozinho a coisas novas ("Camada 2"). O app avisa a língua; um nome
//! já dado nunca muda.

use std::sync::atomic::{AtomicBool, Ordering};

static INGLES: AtomicBool = AtomicBool::new(false);

pub fn definir_ingles(sim: bool) {
    INGLES.store(sim, Ordering::Relaxed);
}

pub fn camada(n: usize) -> String {
    format!("{} {n}", if INGLES.load(Ordering::Relaxed) { "Layer" } else { "Camada" })
}
