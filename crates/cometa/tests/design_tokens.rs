//! Guardia del sistema de diseño: la escala tipográfica es cerrada y vive en
//! `theme.rs`. Un tamaño de fuente suelto en una pantalla es un bug de diseño
//! (se vieron 22 tamaños ad-hoc distintos), así que este test lo caza en vez de
//! confiar en que nadie lo repita.

const SOURCES: &[(&str, &str)] = &[
    ("menu", include_str!("../src/menu.rs")),
    ("app", include_str!("../src/app.rs")),
    ("hud", include_str!("../src/hud.rs")),
    ("widgets", include_str!("../src/widgets.rs")),
];

/// Busca `proportional(12.0)`, `mono(9.0)`, `head(18.0)`, `medium(11.5)`…
fn font_literals(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    for fn_name in ["proportional", "mono", "head", "medium", "mono_bold"] {
        for (idx, _) in src.match_indices(fn_name) {
            let rest = &src[idx + fn_name.len()..];
            let Some(rest) = rest.strip_prefix('(') else {
                continue;
            };
            let num: String = rest
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect();
            if !num.is_empty() && num.chars().any(|c| c == '.') {
                out.push(format!("{fn_name}({num})"));
            }
        }
    }
    out
}

#[test]
fn no_magic_font_sizes_outside_theme() {
    let mut offenders = Vec::new();
    for (name, src) in SOURCES {
        for lit in font_literals(src) {
            offenders.push(format!("{name}: {lit}"));
        }
    }
    assert!(
        offenders.is_empty(),
        "usa los tokens de theme.rs (FONT_LABEL/FONT_SMALL/FONT_CAPTION/\
         FONT_MONO_DATA/FONT_BODY/FONT_SUB/FONT_TITLE/FONT_H1/FONT_KPI); tamaños sueltos: {offenders:?}"
    );
}

#[test]
fn detector_catches_a_literal() {
    // El detector debe fallar de verdad, no pasar por vacío.
    assert_eq!(
        font_literals("RichText::new(x).font(mono(9.0))"),
        vec!["mono(9.0)".to_string()]
    );
    assert!(font_literals("font(mono(FONT_SMALL))").is_empty());
}
