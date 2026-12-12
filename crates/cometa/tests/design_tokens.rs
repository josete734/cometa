//! Guardia del sistema de diseño: la escala tipográfica es cerrada y vive en
//! `theme.rs`. Un tamaño de fuente suelto en una pantalla es un bug de diseño
//! (se vieron 22 tamaños ad-hoc distintos), así que este test lo caza en vez de
//! confiar en que nadie lo repita.

const SOURCES: &[(&str, &str)] = &[
    ("menu", include_str!("../src/menu.rs")),
    ("deck", include_str!("../src/deck.rs")),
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

/// Los radios de esquina también son tokens: `RADIUS_SM` (barras), `RADIUS`
/// (controles), `RADIUS_PANEL` (tarjetas y modales). Había 7 radios distintos
/// para 3 significados y dos modales con esquinas diferentes.
#[test]
fn no_magic_corner_radii() {
    let mut offenders = Vec::new();
    for (name, src) in SOURCES {
        for (idx, _) in src.match_indices("CornerRadius::same(") {
            let rest = &src[idx + "CornerRadius::same(".len()..];
            if rest.starts_with(|c: char| c.is_ascii_digit()) {
                let snippet: String = rest.chars().take(12).collect();
                offenders.push(format!("{name}: {snippet}"));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "usa RADIUS_SM/RADIUS/RADIUS_PANEL: {offenders:?}"
    );
}

/// Localiza literales `Color32::from_rgb(` en una fuente, con su línea.
fn color_literals(src: &str) -> Vec<usize> {
    src.match_indices("Color32::from_rgb(")
        .map(|(idx, _)| src[..idx].matches('\n').count() + 1)
        .collect()
}

/// El color también es un token. Los literales en el pintor se quedaron con la
/// paleta anterior al cambiar de tema: había 13 `from_rgb` en `widgets.rs` solo.
/// Un literal fuera de `theme.rs` es un color que el siguiente cambio de tema
/// no va a actualizar.
#[test]
fn no_magic_colors_outside_theme() {
    let mut offenders = Vec::new();
    for (name, src) in SOURCES {
        for line in color_literals(src) {
            offenders.push(format!("{name}:{line}"));
        }
    }
    assert!(
        offenders.is_empty(),
        "define el color en theme.rs y úsalo como token; literales en: {offenders:?}"
    );
}

#[test]
fn color_detector_catches_a_literal() {
    // El detector debe fallar de verdad, no pasar por vacío.
    assert_eq!(color_literals("a\nb(Color32::from_rgb(1,2,3));"), vec![2]);
    assert!(color_literals("color(ACCENT)").is_empty());
}
