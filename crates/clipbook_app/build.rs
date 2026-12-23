//! Gera, a partir de `textos/en.tsv`, os macros `t!` e `tf!` (textos e frases com números) e a
//! tabela usada pelo `idioma::tr`. Um texto que não está na lista não compila.

use std::fmt::Write;

fn literal(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '"' => o.push_str("\\\""),
            '\n' => o.push_str("\\n"),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn main() {
    println!("cargo:rerun-if-changed=textos/en.tsv");
    let tsv = std::fs::read_to_string("textos/en.tsv").unwrap();
    let mut pares = Vec::new();
    for (n, l) in tsv.lines().enumerate() {
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let (pt, en) = l.split_once('\t').unwrap_or_else(|| panic!("en.tsv linha {}: falta o TAB", n + 1));
        // no arquivo, uma quebra de linha se escreve \n
        pares.push((pt.replace("\\n", "\n"), en.replace("\\n", "\n")));
    }
    let mut o = String::new();
    o.push_str("/// Gerado pelo build.rs a partir de textos/en.tsv.\npub(crate) static PARES: &[(&str, &str)] = &[\n");
    for (pt, en) in &pares {
        writeln!(o, "    ({}, {}),", literal(pt), literal(en)).unwrap();
    }
    o.push_str("];\n");
    // t!("texto"): o texto na língua do app
    o.push_str("#[allow(unused_macros)]\nmacro_rules! t {\n");
    for (pt, en) in pares.iter().filter(|(p, _)| !p.contains('{')) {
        writeln!(o, "    ({}) => {{ $crate::idioma::escolher({}, {}) }};", literal(pt), literal(pt), literal(en)).unwrap();
    }
    o.push_str("    ($l:literal) => { compile_error!(concat!(\"texto fora de textos/en.tsv: \", $l)) };\n}\n");
    // tf!("frase {}", x): como format!, na língua do app
    o.push_str("#[allow(unused_macros)]\nmacro_rules! tf {\n");
    for (pt, en) in pares.iter().filter(|(p, _)| p.contains('{')) {
        writeln!(
            o,
            "    ({} $($r:tt)*) => {{ if $crate::idioma::ingles() {{ format!({} $($r)*) }} else {{ format!({} $($r)*) }} }};",
            literal(pt),
            literal(en),
            literal(pt)
        )
        .unwrap();
    }
    o.push_str("    ($l:literal $($r:tt)*) => { compile_error!(concat!(\"frase fora de textos/en.tsv: \", $l)) };\n}\n");
    let saida = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("textos.rs");
    std::fs::write(saida, o).unwrap();
}
