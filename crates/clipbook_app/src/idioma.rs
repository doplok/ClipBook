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

    /// Os textos entre aspas de um arquivo: linha, texto e o código logo antes. Sem os comentários
    /// e sem os testes.
    fn textos(fonte: &str) -> Vec<(usize, String, String)> {
        let fonte = fonte.split("#[cfg(test)]\nmod ").next().unwrap();
        let s: Vec<char> = fonte.chars().collect();
        let (mut i, mut linha, mut codigo, mut v) = (0, 1, String::new(), Vec::new());
        while i < s.len() {
            let resto = |n: usize| s.get(i + n).copied().unwrap_or(' ');
            if s[i] == '/' && resto(1) == '/' {
                while i < s.len() && s[i] != '\n' {
                    i += 1;
                }
            } else if s[i] == '\'' && (resto(1) == '\\' || resto(2) == '\'') {
                // uma letra, como '"'
                i += if resto(1) == '\\' { 3 } else { 2 };
                while s[i] != '\'' {
                    i += 1;
                }
                i += 1;
            } else if s[i] == '"' {
                let bruto = codigo.ends_with('#') || codigo.ends_with('r');
                let cercas = codigo.chars().rev().take_while(|c| *c == '#').count();
                let (ini, na_linha) = (i + 1, linha);
                i += 1;
                while s[i] != '"' || (bruto && !s[i + 1..].iter().take(cercas).all(|c| *c == '#')) {
                    linha += (s[i] == '\n') as usize;
                    i += if s[i] == '\\' && !bruto { 2 } else { 1 };
                }
                let antes: String = codigo.chars().rev().filter(|c| !c.is_whitespace()).take(60).collect::<Vec<_>>().into_iter().rev().collect();
                v.push((na_linha, s[ini..i].iter().collect(), antes));
                codigo.push_str("\"\"");
                i += 1;
            } else {
                linha += (s[i] == '\n') as usize;
                codigo.push(s[i]);
                i += 1;
            }
        }
        v
    }

    /// Tem cara de português?
    fn portugues(t: &str) -> bool {
        const PALAVRAS: &str = " de do da dos das para com sem não um uma no na em os as ao que se é camada camadas tempo caminho fica novo nova escolha toque arraste desenho desenhos imagem arquivo cor texto giro sempre abrir fechar copiar colar mover salvar salvo apagar esconder ver ";
        let t = t.to_lowercase();
        t.contains(|c| "ãõçáéíóúâêôà".contains(c)) || t.split(|c: char| !c.is_alphabetic()).any(|p| !p.is_empty() && PALAVRAS.contains(&format!(" {p} ")))
    }

    fn fontes(pasta: std::path::PathBuf, v: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(pasta).unwrap() {
            let c = e.unwrap().path();
            if c.is_dir() {
                fontes(c, v);
            } else if c.extension().is_some_and(|e| e == "rs") && !c.ends_with("roteiro.rs") {
                v.push(c);
            }
        }
    }

    /// Nenhum texto que a pessoa lê escapa da tradução, em nenhuma parte do app.
    #[test]
    fn nenhum_texto_fica_sem_traducao() {
        const TRADUZEM: [&str; 4] = ["t!(", "tf!(", "duas!(", "escolher("];
        // quem lê é quem programa
        const DE_DENTRO: [&str; 14] = ["serializing_if=", "&if[", "min.y-0.5,", "expect(", "panic!(", "assert!(", "println!(", "info!(", "warn!(", "error!(", "unique((", "insert(", "strip_prefix(", "write!(f,"];
        const DESENHAM: [&str; 6] = ["RichText::new(", ".label(", ".button(", "Button::new(", "cheio(", "on_hover_text("];
        // iguais nas duas línguas, ou nome de coisa
        const IGUAIS: [&str; 1] = ["Robô"];
        let raiz = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut arquivos = Vec::new();
        for c in std::fs::read_dir(raiz.parent().unwrap()).unwrap() {
            fontes(c.unwrap().path().join("src"), &mut arquivos);
        }
        assert!(arquivos.len() > 40);
        let na_lista: BTreeSet<String> = crate::PARES.iter().map(|p| p.0.replace('\n', "\\n")).collect();
        let mut esquecidos = Vec::new();
        for a in arquivos {
            for (linha, t, antes) in textos(&std::fs::read_to_string(&a).unwrap()) {
                let acaba = |v: &[&str]| v.iter().any(|f| antes.ends_with(f));
                if acaba(&TRADUZEM) || acaba(&DE_DENTRO) || IGUAIS.contains(&&*t) {
                    continue;
                }
                let desenhado = acaba(&DESENHAM) && t.chars().filter(|c| c.is_alphabetic()).count() > 1;
                // os nomes internos são curtos e em minúsculas; uma frase começa com maiúscula ou tem um número no meio
                let frase = t.contains('{') || t.split_whitespace().count() > 4 || t.chars().next().is_some_and(char::is_uppercase);
                let palavra_da_frase = !antes.contains("insert(if") && !antes.contains("tw.prendendo") && (antes.ends_with("else{") || (antes.ends_with('{') && antes.contains("if")));
                // o segundo texto do duas! é o inglês
                let ingles = antes.contains("duas!(\"\",") || antes.contains("escolher(\"\",");
                if desenhado || (!ingles && portugues(&t) && !na_lista.contains(&t) && (frase || palavra_da_frase)) {
                    esquecidos.push(format!("{}:{linha}: {t}", a.display()));
                }
            }
        }
        assert!(esquecidos.is_empty(), "textos sem tradução (use t! ou tf!, e a lista em textos/en.tsv):\n{}", esquecidos.join("\n"));
    }

    /// Os nomes que vêm das outras partes do app: quem desenha traduz com `tr`.
    #[test]
    fn os_nomes_prontos_estao_na_lista() {
        let modos = clipbook_nucleo::ModoMistura::TODOS;
        let nomes = clipbook_nucleo::PRONTAS.into_iter().chain(modos.iter().flat_map(|m| [m.nome(), m.dica()]));
        for n in nomes {
            assert!(crate::PARES.iter().any(|p| p.0 == n), "sem tradução: {n}");
        }
    }

    /// Os avisos que o Android mostra passam todos por `texto(português, inglês)`.
    #[test]
    fn os_avisos_do_android_tem_as_duas_linguas() {
        let java = include_str!("../../../android/app/src/main/java/app/clipbook/MainActivity.java");
        let mut vistos = 0;
        for (n, l) in java.lines().enumerate().filter(|(_, l)| l.contains("Toast.makeText(") || l.contains("createChooser(")) {
            assert!(l.contains("texto(\""), "linha {}: {}", n + 1, l.trim());
            vistos += 1;
        }
        assert!(vistos > 5);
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
