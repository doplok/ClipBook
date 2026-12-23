//! Português ou inglês (relatório 1.0, seção 8). Os textos estão em `textos/en.tsv`; o
//! build.rs transforma a lista nos macros `t!` e `tf!` e na tabela de [`tr`].
//!
//! O nome dos projetos, camadas e symbols da pessoa nunca passa por aqui.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

static INGLES: AtomicBool = AtomicBool::new(false);
#[cfg(test)]
thread_local! {
    /// Nos testes, cada um tem o seu idioma (eles rodam juntos).
    static INGLES_TESTE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn definir_ingles(sim: bool) {
    #[cfg(test)]
    INGLES_TESTE.with(|c| c.set(sim));
    #[cfg(not(test))]
    {
        INGLES.store(sim, Ordering::Relaxed);
        clipbook_nucleo::nomes::definir_ingles(sim);
    }
}

pub fn ingles() -> bool {
    #[cfg(test)]
    return INGLES_TESTE.with(|c| c.get());
    #[cfg(not(test))]
    INGLES.load(Ordering::Relaxed)
}

pub fn escolher(pt: &'static str, en: &'static str) -> &'static str {
    if ingles() { en } else { pt }
}

fn tabela() -> &'static HashMap<&'static str, &'static str> {
    static T: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    T.get_or_init(|| crate::PARES.iter().copied().collect())
}

/// Para os textos que chegam prontos (botões de uma lista, nomes de um enum): em inglês, a
/// tradução; o que não está na lista (como um nome que a pessoa deu) passa igual.
pub fn tr(texto: &str) -> &str {
    if !ingles() {
        return texto;
    }
    tabela().get(texto).copied().unwrap_or(texto)
}

/// O idioma que vale: o escolhido, ou o do celular ("pt" fica em português; o resto, inglês).
pub fn resolver(escolha: crate::configuracoes::Idioma, celular: &str) -> bool {
    use crate::configuracoes::Idioma::*;
    match escolha {
        Portugues => false,
        Ingles => true,
        Automatico => !celular.to_lowercase().starts_with("pt"),
    }
}

#[cfg(test)]
mod testes {
    use std::collections::BTreeSet;

    fn marcas(s: &str) -> BTreeSet<String> {
        let mut v = BTreeSet::new();
        let mut resto = s;
        while let Some(i) = resto.find('{') {
            let f = resto[i..].find('}').map_or(resto.len(), |f| i + f + 1);
            v.insert(resto[i..f].to_string());
            resto = &resto[f..];
        }
        v
    }

    #[test]
    fn cada_traducao_tem_as_mesmas_marcas() {
        for (pt, en) in crate::PARES {
            assert!(!en.trim().is_empty(), "sem tradução: {pt}");
            assert_eq!(marcas(pt), marcas(en), "marcas diferentes em: {pt}");
            assert_eq!(pt.matches("{}").count(), en.matches("{}").count(), "número de {{}} diferente em: {pt}");
        }
    }

    #[test]
    fn os_textos_mudam_com_o_idioma() {
        super::definir_ingles(true);
        assert_eq!(t!("Desfazer"), "Undo");
        assert_eq!(tf!("Frame {}", 3), "Frame 3");
        assert_eq!(super::tr("Camadas"), "Layers");
        assert_eq!(super::tr("Meu desenho"), "Meu desenho");
        super::definir_ingles(false);
        assert_eq!(t!("Desfazer"), "Desfazer");
        assert!(super::resolver(crate::configuracoes::Idioma::Automatico, "es"));
        assert!(!super::resolver(crate::configuracoes::Idioma::Automatico, "pt"));
    }
}
