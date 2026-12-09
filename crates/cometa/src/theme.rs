//! Estética «Cometa»: paleta Geist, fuentes embebidas y helpers de pintado.
//!
//! Paleta del rediseño C2 (diciembre 2026): neutros casi negros con un punto azul y
//! color solo cuando significa algo (azul = acción/selección, verde = en vivo,
//! ámbar = atención, rojo = peligro). Todo el texto va en Geist.

use std::sync::Arc;

use egui::{Color32, FontFamily, FontId};

// ---- Neutros · TEMA CLARO ----
// Rediseño de diciembre: claro, cálido, no blanco puro (menos deslumbramiento
// al sol que el FFFFFF puro). El HUD sobre vídeo NO usa estos grises: ver
// `hud.rs`, que pinta texto claro con sombra porque sobre cielo o nieve
// ningún texto oscuro se lee.
pub const G0: Color32 = Color32::from_rgb(0xF4, 0xF6, 0xF8); // fondo de la app
pub const G1: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF); // paneles y tarjetas
pub const G2: Color32 = Color32::from_rgb(0xD2, 0xDA, 0xE3); // bordes decorativos
pub const G3: Color32 = Color32::from_rgb(0xED, 0xF1, 0xF5); // botones en reposo
pub const G4: Color32 = Color32::from_rgb(0xE3, 0xE9, 0xF0); // pulsado / seleccionado
pub const LINE: Color32 = Color32::from_rgb(0x6B, 0x7B, 0x8B); // borde de lo que se toca (≥3:1)
pub const TXT: Color32 = Color32::from_rgb(0x0F, 0x17, 0x20); // texto principal (16:1)
pub const MUT: Color32 = Color32::from_rgb(0x4B, 0x59, 0x66); // secundario ≥4.7 sobre todos los fondos
pub const DIM: Color32 = Color32::from_rgb(0x5C, 0x69, 0x75); // terciario ≥4.5 sobre todos los fondos
pub const INK: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF); // texto sobre relleno oscuro

// ---- Color con significado (oscurecido para leerse sobre claro) ----
pub const BLU: Color32 = Color32::from_rgb(0x18, 0x5F, 0xCF); // ≥4.5 sobre blanco y sobre BLU_BG
pub const BLU_BG: Color32 = Color32::from_rgb(0xE8, 0xF1, 0xFE);
pub const BLU_LINE: Color32 = Color32::from_rgb(0x8F, 0xBC, 0xF8);
pub const GRN: Color32 = Color32::from_rgb(0x0F, 0x7B, 0x4F); // 5.3:1
pub const GRN_BG: Color32 = Color32::from_rgb(0xE6, 0xF6, 0xEE);
pub const GRN_LINE: Color32 = Color32::from_rgb(0x8D, 0xCE, 0xB0);
pub const AMB: Color32 = Color32::from_rgb(0x8A, 0x5A, 0x00); // 5.9:1
pub const AMB_BG: Color32 = Color32::from_rgb(0xFD, 0xF3, 0xDC);
pub const AMB_LINE: Color32 = Color32::from_rgb(0xE6, 0xC0, 0x74);
pub const RED: Color32 = Color32::from_rgb(0xB4, 0x23, 0x2A); // 6.5:1
pub const RED_HI: Color32 = Color32::from_rgb(0x8F, 0x1B, 0x21);
pub const RED_BG: Color32 = Color32::from_rgb(0xFC, 0xE9, 0xEA);
pub const RED_LINE: Color32 = Color32::from_rgb(0xEE, 0xA3, 0xA7);
/// Borde de un control APAGADO: visible sobre claro sin gritar.
pub const OFF_LINE: Color32 = Color32::from_rgb(0x7C, 0x8A, 0x99); // 3.3:1 sobre G0
/// Relleno de alarma: rojo profundo con texto BLANCO encima.
pub const RED_DEEP: Color32 = Color32::from_rgb(0xA8, 0x1E, 0x24);

// ---- Paleta del HUD (sobre el vídeo) ----
// El cromo de la app es claro, pero el HUD se dibuja ENCIMA del vídeo: sobre
// cielo blanco, nieve o agua ningún texto oscuro se lee. Se queda claro con
// sombra dura, como un HUD de cámara.
pub const HUD_TXT: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
pub const HUD_MUT: Color32 = Color32::from_rgb(0xD9, 0xE2, 0xEA);
pub const HUD_PANEL: Color32 = Color32::from_rgba_premultiplied(8, 14, 20, 190);
pub const HUD_LINE: Color32 = Color32::from_rgba_premultiplied(255, 255, 255, 46);

pub const RADIUS_SM: u8 = 2; // barras y progreso
pub const RADIUS: u8 = 8; // controles: botones, celdas, chips
pub const RADIUS_PANEL: u8 = 12; // tarjetas, menú, modales

// ---- Tokens de diseño (UX/UI) ----
/// Escala de espacio (px lógicos): 4, 8, 12, 16, 24, 32.
pub const SPACE_1: f32 = 4.0;
pub const SPACE_2: f32 = 8.0;
pub const SPACE_3: f32 = 12.0;
pub const SPACE_4: f32 = 16.0;
pub const SPACE_5: f32 = 24.0;
pub const SPACE_6: f32 = 32.0;

/// Escala de espaciado de la UI: `space(n)` con n=1..6.
pub fn space(n: u8) -> f32 {
    match n {
        1 => SPACE_1,
        2 => SPACE_2,
        3 => SPACE_3,
        4 => SPACE_4,
        5 => SPACE_5,
        _ => SPACE_6,
    }
}
/// Objetivo táctil mínimo (Apple HIG / Material): 44 px.
pub const TOUCH_MIN: f32 = 44.0;
/// Alturas de control: una sola escala (toda altura suelta es un bug).
pub const CONTROL_H: f32 = 44.0; // botón/entrada estándar (target táctil)
pub const CONTROL_H_LG: f32 = 48.0; // acción principal de una sección
pub const CONTROL_H_SM: f32 = 44.0; // acción secundaria (nunca < TOUCH_MIN)
/// Tipografía: cuerpo, etiqueta, título, cifra grande.
/// Escala cerrada: cualquier tamaño fuera de esta lista es un bug de diseño.
pub const FONT_LABEL: f32 = 10.0; // etiquetas de sección/campo (mayúsculas)
pub const FONT_SMALL: f32 = 11.0; // texto secundario y notas
pub const FONT_CAPTION: f32 = 12.0; // texto de apoyo bajo un control
pub const FONT_H1: f32 = 20.0; // título de modal/tarjeta
pub const FONT_SUB: f32 = 14.0; // subtítulo de sección
pub const FONT_KPI: f32 = 24.0; // cifra grande (telemetría, KPI)
pub const FONT_MONO_DATA: f32 = 12.0; // datos numéricos en mono
pub const FONT_BODY: f32 = 13.0;
pub const FONT_TITLE: f32 = 16.0;
/// Altura de cada pestaña en la columna del menú (>44 px: legible a 2 m).
pub const TAB_ITEM_H: f32 = 52.0;

/// Tono de estado de chips y avisos: (relleno, borde, texto).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tone {
    #[default]
    Neutral,
    Quiet,
    Off,
    Info,
    Ok,
    Warn,
    Danger,
    Time,
    TimeIdle,
}

impl Tone {
    pub fn colors(self) -> (Color32, Color32, Color32) {
        match self {
            Tone::Neutral => (G1, G2, TXT),
            Tone::Quiet => (G3, G2, MUT),
            Tone::Off => (G0, OFF_LINE, DIM),
            Tone::Info => (BLU_BG, BLU_LINE, BLU),
            Tone::Ok => (GRN_BG, GRN_LINE, GRN),
            Tone::Warn => (AMB_BG, AMB_LINE, AMB),
            Tone::Danger => (RED_BG, RED_LINE, RED_HI),
            Tone::Time => (BLU_BG, BLU_LINE, BLU),
            Tone::TimeIdle => (G3, G2, MUT),
        }
    }

    pub fn fg(self) -> Color32 {
        self.colors().2
    }
}

// ---- Fuentes Geist embebidas ----
const GEIST_REGULAR: &[u8] = include_bytes!("../assets/fonts/Geist-Regular.ttf");
const GEIST_MEDIUM: &[u8] = include_bytes!("../assets/fonts/Geist-Medium.ttf");
const GEIST_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/Geist-SemiBold.ttf");
const GEIST_BOLD: &[u8] = include_bytes!("../assets/fonts/Geist-Bold.ttf");
const GEIST_MONO: &[u8] = include_bytes!("../assets/fonts/GeistMono-Regular.ttf");
const GEIST_MONO_MEDIUM: &[u8] = include_bytes!("../assets/fonts/GeistMono-Medium.ttf");
const GEIST_MONO_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/GeistMono-SemiBold.ttf");

pub fn family(name: &str) -> FontFamily {
    FontFamily::Name(Arc::from(name))
}

pub fn proportional(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn medium(size: f32) -> FontId {
    FontId::new(size, family("GeistMedium"))
}

pub fn head(size: f32) -> FontId {
    FontId::new(size, family("GeistSemiBold"))
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

pub fn mono_bold(size: f32) -> FontId {
    FontId::new(size, family("GeistMonoSemiBold"))
}

/// Carga Geist y fija el estilo oscuro de Cometa. Se llama una vez al arrancar.
pub fn install(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for (name, data) in [
        ("geist-regular", GEIST_REGULAR),
        ("geist-medium", GEIST_MEDIUM),
        ("geist-semibold", GEIST_SEMIBOLD),
        ("geist-bold", GEIST_BOLD),
        ("geistmono-regular", GEIST_MONO),
        ("geistmono-medium", GEIST_MONO_MEDIUM),
        ("geistmono-semibold", GEIST_MONO_SEMIBOLD),
    ] {
        fonts.font_data.insert(
            name.to_string(),
            Arc::new(egui::FontData::from_static(data)),
        );
    }
    // Geist delante, pero conservando las fuentes de serie como respaldo: así no
    // desaparecen glifos que Geist no trae (≤, ✓, flechas, emoji).
    let prop_fallback = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mono_fallback = fonts
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();
    let mut prop = vec!["geist-regular".to_string()];
    prop.extend(prop_fallback.iter().cloned());
    fonts.families.insert(FontFamily::Proportional, prop);
    let mut mono_list = vec!["geistmono-regular".to_string()];
    mono_list.extend(mono_fallback.iter().cloned());
    fonts.families.insert(FontFamily::Monospace, mono_list);
    let custom = |first: &str, second: &str| -> Vec<String> {
        let mut list = vec![first.to_string(), second.to_string()];
        list.extend(prop_fallback.iter().cloned());
        list
    };
    fonts.families.insert(
        family("GeistMedium"),
        custom("geist-medium", "geist-regular"),
    );
    fonts.families.insert(
        family("GeistSemiBold"),
        custom("geist-semibold", "geist-medium"),
    );
    fonts
        .families
        .insert(family("GeistBold"), custom("geist-bold", "geist-semibold"));
    fonts.families.insert(family("GeistMonoSemiBold"), {
        let mut list = vec![
            "geistmono-semibold".to_string(),
            "geistmono-regular".to_string(),
        ];
        list.extend(mono_fallback.iter().cloned());
        list
    });
    ctx.set_fonts(fonts);

    ctx.set_theme(egui::Theme::Dark);
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    style
        .text_styles
        .insert(egui::TextStyle::Body, proportional(FONT_BODY));
    style
        .text_styles
        .insert(egui::TextStyle::Button, head(FONT_BODY));
    style
        .text_styles
        .insert(egui::TextStyle::Small, proportional(FONT_LABEL));
    style
        .text_styles
        .insert(egui::TextStyle::Heading, head(FONT_TITLE));
    style
        .text_styles
        .insert(egui::TextStyle::Monospace, mono(12.0));
    style.spacing.item_spacing = egui::vec2(SPACE_2, SPACE_2);
    style.spacing.button_padding = egui::vec2(10.0, 6.0);
    // Legion Go: nada táctil por debajo de 38 px de alto.
    style.spacing.interact_size.y = TOUCH_MIN;
    style.visuals = visuals();
    ctx.set_global_style(style);
}

fn visuals() -> egui::Visuals {
    // TEMA CLARO: los widgets nativos (combos, sliders, tooltips) deben seguir
    // la paleta de la app, no el gris de serie de egui.
    let mut v = egui::Visuals::light();
    v.panel_fill = G0;
    v.window_fill = G1;
    // Receso (fondo de campos de texto): claro, no blanco, para que el campo
    // se distinga del panel que lo contiene.
    v.extreme_bg_color = G3;
    v.faint_bg_color = G1;
    v.window_stroke = egui::Stroke::new(1.0, G2);
    v.window_corner_radius = egui::CornerRadius::same(RADIUS_PANEL);
    v.menu_corner_radius = egui::CornerRadius::same(RADIUS);
    v.selection.bg_fill = BLU_BG;
    v.selection.stroke = egui::Stroke::new(1.0, BLU);
    v.hyperlink_color = BLU;
    v.override_text_color = Some(TXT);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = G1;
    w.noninteractive.weak_bg_fill = G1;
    w.noninteractive.bg_stroke = egui::Stroke::new(1.0, G2);
    w.noninteractive.fg_stroke = egui::Stroke::new(1.0, TXT);
    w.noninteractive.corner_radius = egui::CornerRadius::same(RADIUS);
    w.inactive.bg_fill = G3;
    w.inactive.weak_bg_fill = G3;
    w.inactive.bg_stroke = egui::Stroke::new(1.0, LINE);
    w.inactive.fg_stroke = egui::Stroke::new(1.0, TXT);
    w.inactive.corner_radius = egui::CornerRadius::same(RADIUS);
    w.hovered.bg_fill = G4;
    w.hovered.weak_bg_fill = G4;
    w.hovered.bg_stroke = egui::Stroke::new(1.0, BLU_LINE);
    w.hovered.fg_stroke = egui::Stroke::new(1.0, TXT);
    w.hovered.corner_radius = egui::CornerRadius::same(RADIUS);
    w.active.bg_fill = BLU_BG;
    w.active.weak_bg_fill = BLU_BG;
    w.active.bg_stroke = egui::Stroke::new(1.0, BLU);
    w.active.fg_stroke = egui::Stroke::new(1.0, BLU);
    w.active.corner_radius = egui::CornerRadius::same(RADIUS);
    w.open.bg_fill = G1;
    w.open.bg_stroke = egui::Stroke::new(1.0, G2);
    w.open.fg_stroke = egui::Stroke::new(1.0, TXT);
    w.open.corner_radius = egui::CornerRadius::same(RADIUS);
    // Hover de elementos de lista/selectable: azul tenue, no el gris de serie.
    v.widgets.hovered.weak_bg_fill = BLU_BG;
    v
}

/// Parpadeo a 2 Hz del indicador crítico (batería < 15 %).
pub fn blink_crit(now: f64) -> bool {
    (now * 2.0) as i64 % 2 == 0
}

/// Texto con «…» si no cabe en `max_w` (el mismo recorte que el Tk original).
pub fn elide(ui: &egui::Ui, text: &str, font: &FontId, max_w: f32) -> String {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font.clone(), TXT);
    if galley.size().x <= max_w {
        return text.to_string();
    }
    let mut out = text.to_string();
    while !out.is_empty() {
        out.pop();
        let candidate = format!("{}…", out.trim_end());
        let g = ui
            .painter()
            .layout_no_wrap(candidate.clone(), font.clone(), TXT);
        if g.size().x <= max_w {
            return candidate;
        }
    }
    "…".into()
}

#[cfg(test)]
mod contrast {
    use super::*;

    fn lum(c: Color32) -> f64 {
        let f = |v: u8| {
            let x = v as f64 / 255.0;
            if x <= 0.03928 {
                x / 12.92
            } else {
                ((x + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
    }

    fn ratio(a: Color32, b: Color32) -> f64 {
        let (la, lb) = (lum(a), lum(b));
        let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    /// WCAG AA (4.5:1) para cada PAR texto/fondo que la app pinta de verdad:
    /// el texto de cada tono sobre su propio fondo, y el texto neutro sobre los
    /// fondos neutros. No se prueba cualquier color sobre cualquier fondo: un
    /// texto verde sobre fondo rojo nunca se usa, y un test que lo exija
    /// inventaría un requisito que no existe.
    #[test]
    fn real_text_pairs_meet_aa() {
        let mut pairs: Vec<(String, Color32, Color32)> = Vec::new();
        for tone in [
            Tone::Neutral,
            Tone::Quiet,
            Tone::Off,
            Tone::Info,
            Tone::Ok,
            Tone::Warn,
            Tone::Danger,
            Tone::Time,
            Tone::TimeIdle,
        ] {
            let (bg, _, fg) = tone.colors();
            pairs.push((format!("{tone:?}"), fg, bg));
        }
        for (name, bg) in [("G0", G0), ("G1", G1), ("G2", G2), ("G3", G3), ("G4", G4)] {
            pairs.push((format!("TXT/G0 on {name}"), TXT, bg));
            pairs.push((format!("MUT on {name}"), MUT, bg));
        }
        let mut bad = Vec::new();
        for (name, fg, bg) in pairs {
            let r = ratio(fg, bg);
            if r < 4.5 {
                bad.push(format!("{name} = {r:.2}"));
            }
        }
        assert!(bad.is_empty(), "contraste bajo AA: {bad:?}");
    }

    /// DIM es solo para lo deshabilitado/decorativo (WCAG exime los componentes
    /// inactivos), pero aun así debe distinguirse del fondo: ≥3:1.
    #[test]
    fn dim_is_still_visible() {
        for (name, bg) in [("G0", G0), ("G1", G1), ("G2", G2), ("G3", G3), ("G4", G4)] {
            let r = ratio(DIM, bg);
            assert!(r >= 3.0, "DIM sobre {name} = {r:.2}");
        }
    }

    /// WCAG 1.4.11: el borde de un control se distingue del fondo (3:1).
    #[test]
    fn control_borders_meet_3_to_1() {
        for (name, bg) in [("G0", G0), ("G1", G1), ("G3", G3)] {
            let r = ratio(LINE, bg);
            assert!(r >= 3.0, "borde LINE sobre {name} = {r:.2} (<3:1)");
        }
    }

    /// Un control APAGADO no puede parecer un panel vacío: su borde tiene que
    /// leerse (≥3:1 sobre el fondo) y distinguirse del tono Quiet, que antes
    /// compartía borde y solo cambiaba el relleno (1.07:1, indistinguible).
    #[test]
    fn off_tone_is_visible_and_distinct() {
        let (off_bg, off_line, _) = Tone::Off.colors();
        let (quiet_bg, quiet_line, _) = Tone::Quiet.colors();
        assert!(ratio(off_line, off_bg) >= 3.0, "borde Off sobre su fondo");
        assert_ne!(
            off_line, quiet_line,
            "Off y Quiet no pueden compartir borde"
        );
        assert_ne!(off_bg, quiet_bg);
    }

    /// La alarma es texto blanco sobre rojo profundo: antes era ilegible (3.5).
    #[test]
    fn alarm_is_legible() {
        // Sobre el rojo profundo va texto BLANCO (INK): con el tema claro, TXT
        // es negro y se quedaría en 2.5:1.
        let r = ratio(INK, RED_DEEP);
        assert!(r >= 4.5, "INK sobre RED_DEEP = {r:.2}");
    }
}
