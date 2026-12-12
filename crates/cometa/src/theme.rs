//! Cometa. Grafito cálido, selección blanca y color reservado al estado.
//! Los instrumentos sobre vídeo llevan su propio fondo para seguir siendo
//! legibles sobre una imagen clara o con mucho detalle.

use std::sync::Arc;

use egui::{Color32, FontFamily, FontId};

pub const G0: Color32 = Color32::from_rgb(0x0A, 0x0A, 0x09); // fondo de la app
pub const G1: Color32 = Color32::from_rgb(0x12, 0x12, 0x11); // paneles y tarjetas
pub const G2: Color32 = Color32::from_rgb(0x30, 0x2F, 0x2C); // filetes decorativos
pub const G3: Color32 = Color32::from_rgb(0x1C, 0x1B, 0x1A); // controles en reposo
pub const G4: Color32 = Color32::from_rgb(0x26, 0x25, 0x23); // hover/pulsado neutro
pub const LINE: Color32 = Color32::from_rgb(0x78, 0x75, 0x70); // borde de lo que se toca (3.5:1)
pub const TXT: Color32 = Color32::from_rgb(0xF7, 0xF7, 0xF7); // blanco roto principal (18.9:1)
pub const MUT: Color32 = Color32::from_rgb(0xBE, 0xBB, 0xB5); // secundario (8.7:1)
pub const DIM: Color32 = Color32::from_rgb(0x9E, 0x9B, 0x94); // terciario/inactivo (5.5:1)
pub const INK: Color32 = Color32::from_rgb(0x12, 0x11, 0x0F); // texto sobre relleno marfil

// ---- Acento: BLANCO ABSOLUTO. Selección, foco y marca. Nada más. ----
// Antes era un champán cálido; sobre el negro mineral el blanco puro lee más
// limpio y hace que lo seleccionado salte sin parecer «dorado de plantilla».
pub const ACCENT: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF); // 20.4:1 sobre G0
/// Relleno de selección: gris muy oscuro con un punto neutro, no cálido.
pub const ACCENT_BG: Color32 = Color32::from_rgb(0x2C, 0x2B, 0x29);
pub const ACCENT_LINE: Color32 = Color32::from_rgb(0x7C, 0x7A, 0x76); // 3.4:1 sobre ACCENT_BG

// ---- Color con significado ----
pub const GRN: Color32 = Color32::from_rgb(0x7F, 0xC4, 0xA4); // 9.7:1 sobre G0
pub const GRN_BG: Color32 = Color32::from_rgb(0x10, 0x22, 0x1B);
pub const GRN_LINE: Color32 = Color32::from_rgb(0x47, 0x7A, 0x62); // 3.3:1
pub const AMB: Color32 = Color32::from_rgb(0xE3, 0xA2, 0x4A); // naranja de aviso, 9.0:1
pub const AMB_BG: Color32 = Color32::from_rgb(0x2A, 0x1C, 0x0B);
pub const AMB_LINE: Color32 = Color32::from_rgb(0x96, 0x68, 0x2A); // 3.4:1
pub const RED: Color32 = Color32::from_rgb(0xE4, 0x7D, 0x77);
pub const RED_HI: Color32 = Color32::from_rgb(0xF0, 0x92, 0x8C); // 8.7:1
pub const RED_BG: Color32 = Color32::from_rgb(0x2A, 0x14, 0x14);
pub const RED_LINE: Color32 = Color32::from_rgb(0xA6, 0x50, 0x4B); // 3.2:1
/// Borde de un control APAGADO: visible sobre negro sin gritar.
pub const OFF_LINE: Color32 = Color32::from_rgb(0x65, 0x61, 0x58); // 3.2:1 sobre G0
/// Relleno de emergencia: rojo profundo con texto ALARM_TXT encima.
pub const RED_DEEP: Color32 = Color32::from_rgb(0x9E, 0x31, 0x2E);
/// Texto sobre RED_DEEP. Cálido y casi blanco: 6.8:1. No se usa INK aquí.
pub const ALARM_TXT: Color32 = Color32::from_rgb(0xFF, 0xF7, 0xF2);

// ---- Paleta del HUD (sobre el vídeo) ----
// El cromo es oscuro, pero el HUD se dibuja ENCIMA del vídeo: sobre cielo
// blanco, nieve o agua ningún texto oscuro se lee. Se queda claro con sombra
// dura, como un HUD de cámara. Sin champán decorativo.
pub const HUD_TXT: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
pub const HUD_MUT: Color32 = Color32::from_rgb(0xE5, 0xE4, 0xE2);
pub const HUD_PANEL: Color32 = Color32::from_rgba_premultiplied(8, 8, 7, 192);
pub const HUD_LINE: Color32 = Color32::from_rgba_premultiplied(66, 66, 66, 66);

// ---- Variantes interactivas (hover/pulsado). Viven aquí, no en widgets.rs:
// había 13 colores literales en el pintor de botones y cambiar el tema dejaba
// estados con la paleta vieja. ----
/// Primario: relleno marfil. Hover y pulsado se oscurecen un paso, nunca cambian de familia.
pub const PRIMARY_HOVER: Color32 = Color32::from_rgb(0xE6, 0xE2, 0xD9);
pub const PRIMARY_PRESSED: Color32 = Color32::from_rgb(0xD4, 0xCF, 0xC3);
/// Relleno de selección al pasar por encima.
pub const ACCENT_BG_HOVER: Color32 = Color32::from_rgb(0x38, 0x37, 0x35);
/// Rellenos semánticos al pasar por encima.
pub const AMB_BG_HOVER: Color32 = Color32::from_rgb(0x30, 0x24, 0x12);
pub const RED_BG_HOVER: Color32 = Color32::from_rgb(0x36, 0x1A, 0x1A);
pub const RED_DEEP_HOVER: Color32 = Color32::from_rgb(0xB2, 0x39, 0x35);
pub const RED_DEEP_PRESSED: Color32 = Color32::from_rgb(0x86, 0x28, 0x25);
/// Texto secundario sobre relleno marfil (primario).
pub const INK_MUT: Color32 = Color32::from_rgb(0x3A, 0x36, 0x30);
/// Facetas oscuras del logo: grises cálidos, no azules.
pub const LOGO_SHADE_1: Color32 = Color32::from_rgb(0x76, 0x76, 0x76);
pub const LOGO_SHADE_2: Color32 = Color32::from_rgb(0x3E, 0x3E, 0x3E);

/// Filete interior de superficies elevadas y contornos del fondo en reposo.
pub const EDGE: Color32 = Color32::from_rgb(0x43, 0x42, 0x3F);
pub const CARTO: Color32 = Color32::from_rgb(0x37, 0x36, 0x32);
pub const RADIUS_SM: u8 = 2; // barras y progreso
pub const RADIUS: u8 = 6; // controles: botones, celdas, chips
pub const RADIUS_PANEL: u8 = 10; // tarjetas, menú, modales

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
pub const FONT_LABEL: f32 = 11.0; // etiquetas de sección/campo
pub const FONT_SMALL: f32 = 12.0; // texto secundario y notas
pub const FONT_CAPTION: f32 = 12.0; // texto de apoyo bajo un control
pub const FONT_DISPLAY: f32 = 30.0;
pub const FONT_H1: f32 = 20.0; // título de modal/tarjeta
pub const FONT_SUB: f32 = 14.0; // subtítulo de sección
pub const FONT_KPI: f32 = 24.0; // cifra grande (telemetría, KPI)
pub const FONT_MONO_DATA: f32 = 12.0; // datos numéricos en mono
pub const FONT_BODY: f32 = 13.0;
pub const FONT_TITLE: f32 = 16.0;
/// Altura de cada pestaña en la columna del menú (44 px también en ventanas compactas).
pub const TAB_ITEM_H: f32 = 44.0;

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
            Tone::Info => (G3, G2, TXT),
            Tone::Ok => (GRN_BG, GRN_LINE, GRN),
            Tone::Warn => (AMB_BG, AMB_LINE, AMB),
            Tone::Danger => (RED_BG, RED_LINE, RED_HI),
            Tone::Time => (G3, G2, TXT),
            Tone::TimeIdle => (G0, G2, DIM),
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
        .insert(egui::TextStyle::Monospace, mono(FONT_MONO_DATA));
    style.spacing.item_spacing = egui::vec2(SPACE_2, SPACE_2);
    style.spacing.button_padding = egui::vec2(10.0, 6.0);
    // Legion Go: nada táctil por debajo de 44 px de alto.
    style.spacing.interact_size.y = TOUCH_MIN;
    style.visuals = visuals();
    ctx.set_global_style(style);
}

fn visuals() -> egui::Visuals {
    // TEMA OSCURO: los widgets nativos (combos, sliders, tooltips) deben seguir
    // la paleta de la app, no el gris de serie de egui.
    let mut v = egui::Visuals::dark();
    v.panel_fill = G0;
    v.window_fill = G1;
    // Receso (fondo de campos de texto): un tono por debajo del panel.
    v.extreme_bg_color = G3;
    v.faint_bg_color = G1;
    v.window_stroke = egui::Stroke::new(1.0, G2);
    v.window_corner_radius = egui::CornerRadius::same(RADIUS_PANEL);
    v.menu_corner_radius = egui::CornerRadius::same(RADIUS);
    v.selection.bg_fill = ACCENT_BG;
    v.selection.stroke = egui::Stroke::new(1.0, ACCENT);
    v.hyperlink_color = ACCENT;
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
    w.hovered.bg_stroke = egui::Stroke::new(1.0, ACCENT_LINE);
    w.hovered.fg_stroke = egui::Stroke::new(1.0, TXT);
    w.hovered.corner_radius = egui::CornerRadius::same(RADIUS);
    w.active.bg_fill = ACCENT_BG;
    w.active.weak_bg_fill = ACCENT_BG;
    w.active.bg_stroke = egui::Stroke::new(1.0, ACCENT);
    w.active.fg_stroke = egui::Stroke::new(1.0, ACCENT);
    w.active.corner_radius = egui::CornerRadius::same(RADIUS);
    w.open.bg_fill = G1;
    w.open.bg_stroke = egui::Stroke::new(1.0, G2);
    w.open.fg_stroke = egui::Stroke::new(1.0, TXT);
    w.open.corner_radius = egui::CornerRadius::same(RADIUS);
    // Hover de elementos de lista/selectable: relleno neutro, no el de serie.
    v.widgets.hovered.weak_bg_fill = G4;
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
    // Acota las mediciones de texto incluso con errores y rutas muy largos.
    // Los índices de char_indices nunca dividen una secuencia UTF-8.
    let boundaries: Vec<_> = text.char_indices().map(|(i, _)| i).collect();
    let fits = boundaries.partition_point(|&end| {
        let candidate = format!("{}…", text[..end].trim_end());
        ui.painter()
            .layout_no_wrap(candidate, font.clone(), TXT)
            .size()
            .x
            <= max_w
    });
    let end = boundaries.get(fits.saturating_sub(1)).copied().unwrap_or(0);
    format!("{}…", text[..end].trim_end())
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
        // Botón primario: marfil de relleno con texto INK.
        pairs.push(("primario".into(), INK, TXT));
        // Emergencia: texto cálido sobre rojo profundo.
        pairs.push(("emergencia".into(), ALARM_TXT, RED_DEEP));
        // Foco/selección: blanco sobre su relleno y sobre el fondo.
        pairs.push(("acento/G0".into(), ACCENT, G0));
        pairs.push(("acento/ACCENT_BG".into(), ACCENT, ACCENT_BG));
        // Texto sobre los recesos donde de verdad se escribe.
        pairs.push(("TXT/G3".into(), TXT, G3));
        pairs.push(("TXT/G4".into(), TXT, G4));
        pairs.push(("MUT/G3".into(), MUT, G3));
        pairs.push(("atajo".into(), MUT, ACCENT_BG));
        pairs.push(("descripción".into(), DIM, G1));
        pairs.push(("selector".into(), TXT, ACCENT_BG_HOVER));
        pairs.push(("interruptor".into(), INK, ACCENT));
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
        // Borde de selección sobre su propio relleno.
        let r = ratio(ACCENT_LINE, ACCENT_BG);
        assert!(r >= 3.0, "ACCENT_LINE sobre ACCENT_BG = {r:.2}");
    }

    /// Los bordes semánticos de cada tono deben separarse de su relleno, o el
    /// chip de estado se lee como una mancha.
    #[test]
    fn semantic_borders_meet_3_to_1() {
        for (name, line, bg) in [
            ("Ok", GRN_LINE, GRN_BG),
            ("Warn", AMB_LINE, AMB_BG),
            ("Danger", RED_LINE, RED_BG),
            ("Off", OFF_LINE, G0),
        ] {
            let r = ratio(line, bg);
            assert!(r >= 3.0, "borde {name} sobre su fondo = {r:.2}");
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

    /// La alarma es texto cálido sobre rojo profundo. Con el tema oscuro INK es
    /// casi negro y se quedaría en 2.2:1: por eso existe ALARM_TXT.
    #[test]
    fn alarm_is_legible() {
        let r = ratio(ALARM_TXT, RED_DEEP);
        assert!(r >= 4.5, "ALARM_TXT sobre RED_DEEP = {r:.2}");
        assert!(
            ratio(INK, RED_DEEP) < 4.5,
            "si INK pasara, el token ALARM_TXT sobraría"
        );
    }

    /// El cromo es negro cálido, no azul: el canal rojo debe ir por delante del
    /// azul en los neutros. Fue el defecto del oscuro anterior (#0C1217).
    #[test]
    fn neutrals_are_warm_not_blue() {
        for (name, c) in [("G0", G0), ("G1", G1), ("G2", G2), ("G3", G3), ("G4", G4)] {
            assert!(
                c.r() >= c.b(),
                "{name} tiene más azul que rojo: {:?}",
                (c.r(), c.g(), c.b())
            );
        }
    }

    /// Selección y aviso no pueden parecer el mismo color. Con el primer marfil
    /// saturado se confundían en FAUNA: un control elegido y uno en alerta.
    #[test]
    fn selection_and_warning_are_distinguishable() {
        let d = |a: Color32, b: Color32| {
            (a.r() as i32 - b.r() as i32).abs()
                + (a.g() as i32 - b.g() as i32).abs()
                + (a.b() as i32 - b.b() as i32).abs()
        };
        assert!(
            d(ACCENT, AMB) >= 120,
            "selección y aviso demasiado parecidos: {}",
            d(ACCENT, AMB)
        );
        assert!(d(ACCENT_BG, AMB_BG) >= 10, "fondos de selección y aviso");
    }
}
