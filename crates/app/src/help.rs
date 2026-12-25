//! Ayuda integrada: las páginas son archivos Markdown de `docs/ayuda/` (se leen igual en GitHub)
//! que se incrustan en el programa y se muestran con widgets propios, sin navegador.

/// Tipos de línea que entiende la ventana de ayuda.
pub const PARAGRAPH: i32 = 0;
pub const TITLE: i32 = 1;
pub const SUBTITLE: i32 = 2;
pub const BULLET: i32 = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub kind: i32,
    pub text: String,
}

/// Páginas de ayuda, en orden.
pub const PAGES: &[&str] = &[
    include_str!("../../../docs/ayuda/01-primeros-pasos.md"),
    include_str!("../../../docs/ayuda/02-biblioteca-y-carpetas.md"),
    include_str!("../../../docs/ayuda/03-listas-de-reproduccion.md"),
    include_str!("../../../docs/ayuda/04-letras.md"),
    include_str!("../../../docs/ayuda/05-etiquetas-e-identificacion.md"),
    include_str!("../../../docs/ayuda/05b-renombrar-archivos.md"),
    include_str!("../../../docs/ayuda/06-reproduccion-y-audio.md"),
    include_str!("../../../docs/ayuda/07-solucion-de-problemas.md"),
    include_str!("../../../docs/ayuda/08-creditos-y-licencias.md"),
];

/// Título de una página: su primera línea «# …».
pub fn title_of(md: &str) -> String {
    md.lines()
        .find_map(|l| l.strip_prefix("# "))
        .map(|t| inline(t))
        .unwrap_or_else(|| "Ayuda".into())
}

/// Quita el formato en línea que no se dibuja: negritas, cursivas, código y enlaces.
fn inline(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '*' | '`' => {}
            '[' => {
                // [texto](dirección) → texto (dirección)
                let rest: String = chars[i..].iter().collect();
                if let (Some(close), true) = (rest.find("]("), true) {
                    if let Some(end) = rest[close..].find(')') {
                        let text = &rest[1..close];
                        let url = &rest[close + 2..close + end];
                        out.push_str(&format!("{text} ({url})"));
                        i += rest[..close + end + 1].chars().count();
                        continue;
                    }
                }
                out.push('[');
            }
            c => out.push(c),
        }
        i += 1;
    }
    out
}

/// Convierte el Markdown (títulos `#`/`##`, viñetas `-` y párrafos) en líneas para mostrar.
pub fn parse(md: &str) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    let mut par = String::new();
    let mut in_comment = false;

    fn flush(par: &mut String, lines: &mut Vec<Line>) {
        if !par.is_empty() {
            lines.push(Line { kind: PARAGRAPH, text: inline(par.trim()) });
            par.clear();
        }
    }

    for raw in md.lines() {
        let line = raw.trim_end();
        if in_comment {
            in_comment = !line.contains("-->");
            continue;
        }
        if line.trim_start().starts_with("<!--") {
            in_comment = !line.contains("-->");
            continue;
        }
        if let Some(t) = line.strip_prefix("# ") {
            flush(&mut par, &mut lines);
            lines.push(Line { kind: TITLE, text: inline(t) });
        } else if let Some(t) = line.strip_prefix("## ") {
            flush(&mut par, &mut lines);
            lines.push(Line { kind: SUBTITLE, text: inline(t) });
        } else if let Some(t) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            flush(&mut par, &mut lines);
            lines.push(Line { kind: BULLET, text: inline(t) });
        } else if line.starts_with("  ") && lines.last().map_or(false, |l| l.kind == BULLET) && par.is_empty() {
            // continuación de una viñeta
            let last = lines.last_mut().unwrap();
            last.text.push(' ');
            last.text.push_str(&inline(line.trim()));
        } else if line.trim().is_empty() {
            flush(&mut par, &mut lines);
        } else {
            if !par.is_empty() {
                par.push(' ');
            }
            par.push_str(line.trim());
        }
    }
    flush(&mut par, &mut lines);
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_basic_markdown() {
        let md = "# Título **uno**\n\nPrimera línea\nsegunda línea.\n\n## Sección\n\n- Viñeta con `código`\n  que continúa\n- Otra con [enlace](https://x.org) fin\n\n<!-- oculto\nvarias líneas -->\nFinal.";
        let l = parse(md);
        let kinds: Vec<i32> = l.iter().map(|x| x.kind).collect();
        assert_eq!(kinds, vec![TITLE, PARAGRAPH, SUBTITLE, BULLET, BULLET, PARAGRAPH]);
        assert_eq!(l[0].text, "Título uno");
        assert_eq!(l[1].text, "Primera línea segunda línea.");
        assert_eq!(l[3].text, "Viñeta con código que continúa");
        assert_eq!(l[4].text, "Otra con enlace (https://x.org) fin");
        assert_eq!(l[5].text, "Final.");
    }

    #[test]
    fn every_page_has_a_title_and_content() {
        assert_eq!(PAGES.len(), 9);
        for p in PAGES {
            let t = title_of(p);
            assert!(t != "Ayuda" && !t.is_empty(), "página sin título");
            assert!(parse(p).len() > 3, "página casi vacía: {t}");
        }
        // Que nada del formato se cuele en pantalla.
        for p in PAGES {
            for l in parse(p) {
                assert!(!l.text.contains("**") && !l.text.contains('`') && !l.text.contains("]("), "{}", l.text);
            }
        }
    }
}
