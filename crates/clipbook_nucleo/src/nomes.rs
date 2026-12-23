//! A língua do app, para quem não conhece a interface: os nomes que ele dá sozinho a coisas novas
//! ("Camada 2") e os avisos dos outros crates. O app avisa a língua; um nome já dado nunca muda.

use std::sync::atomic::{AtomicBool, Ordering};

static INGLES: AtomicBool = AtomicBool::new(false);

pub fn definir_ingles(sim: bool) {
    INGLES.store(sim, Ordering::Relaxed);
}

pub fn ingles() -> bool {
    INGLES.load(Ordering::Relaxed)
}

/// `duas!("em português {x}", "in English {x}")`: como `format!`, na língua do app.
#[macro_export]
macro_rules! duas {
    ($pt:literal, $en:literal $($r:tt)*) => {
        if $crate::nomes::ingles() { format!($en $($r)*) } else { format!($pt $($r)*) }
    };
}

pub fn camada(n: usize) -> String {
    duas!("Camada {n}", "Layer {n}")
}
