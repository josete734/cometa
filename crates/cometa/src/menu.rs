//! Menú de la cabina. Navegación y cabecera fijas, contenido por pestaña.
//! Los raíles permanecen visibles alrededor del panel central.

use cometa_core::llm::ChatRole;
use cometa_core::replay::load_csv;
use cometa_core::sticks::BUTTON_NAMES;
use cometa_core::video::RgbFrame;
use egui::{Align2, CornerRadius, Pos2, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui, Vec2};
use std::sync::{Arc, Mutex};

use crate::app::CometaApp;
use crate::controller::ConnectKind;
use crate::format;
use crate::theme::{space, *};
use crate::widgets::{self, lock, Kind};

/// ASISTENTE (AJUSTES): estado del listado remoto de modelos. El fetch corre
/// en un hilo con runtime tokio propio (mismo patrón que el chat): la UI solo
/// lee el Mutex y si falla cae al input manual — nunca un bloqueo duro.
#[derive(Default)]
pub struct LlmModelsState {
    /// Modelos ordenados del proveedor actual; vacío si no cargó o falló.
    pub models: Arc<Mutex<Vec<String>>>,
    /// Una petición en curso (evita lanzar hilos por frame).
    pub loading: Arc<std::sync::atomic::AtomicBool>,
    /// Proveedor del último intento (recargar solo al cambiar de proveedor).
    pub fetched_for: Arc<Mutex<Option<cometa_core::settings::LlmProvider>>>,
    /// Último error del listado ("no pude listar: comprueba la key").
    pub error: Arc<Mutex<Option<String>>>,
}

impl LlmModelsState {
    /// Lanza el listado si toca (proveedor nuevo o aún sin intento) y no hay
    /// otro en curso. El resultado llega al Mutex; la UI se entera por frame.
    pub fn ensure_fetched(&self, provider: cometa_core::settings::LlmProvider, key_env: &str) {
        if *lock(&self.fetched_for) == Some(provider)
            || self.loading.load(std::sync::atomic::Ordering::Relaxed)
        {
            return;
        }
        if self
            .loading
            .swap(true, std::sync::atomic::Ordering::Relaxed)
        {
            return;
        }
        let models = self.models.clone();
        let error = self.error.clone();
        let fetched_for = self.fetched_for.clone();
        let loading = self.loading.clone();
        let key_env = key_env.to_string();
        // Copias para el camino de error del spawn (las originales se mueven
        // al hilo). Sin esto `loading` se quedaba true para siempre.
        let loading_err = self.loading.clone();
        let error_err = self.error.clone();
        std::thread::Builder::new()
            .name("cometa-llm-models".into())
            .spawn(move || {
                let rt = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt,
                    Err(e) => {
                        *lock(&error) = Some(format!("No pude arrancar el listado: {e}"));
                        loading.store(false, std::sync::atomic::Ordering::Relaxed);
                        return;
                    }
                };
                let res = rt.block_on(cometa_core::llm::list_models(provider, &key_env));
                match res {
                    Ok(list) => {
                        *lock(&models) = list;
                        *lock(&error) = None;
                    }
                    Err(e) => {
                        lock(&models).clear();
                        *lock(&error) = Some(e);
                    }
                }
                *lock(&fetched_for) = Some(provider);
                loading.store(false, std::sync::atomic::Ordering::Relaxed);
            })
            .map_err(|e| {
                // Sin esto, `loading` se quedaba true y RECARGAR deshabilitado
                // para siempre ("listando modelos…" eterno).
                loading_err.store(false, std::sync::atomic::Ordering::Relaxed);
                *lock(&error_err) = Some(format!("No pude arrancar el listado: {e}"));
            })
            .ok();
    }

    /// Fuerza otra pasada (botón "recargar lista").
    pub fn refetch(&self, provider: cometa_core::settings::LlmProvider, key_env: &str) {
        *lock(&self.fetched_for) = None;
        self.ensure_fetched(provider, key_env);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Tab {
    #[default]
    Connection,
    Settings,
    Log,
    Replay,
    Pad,
    Fauna,
    Assistant,
}

impl Tab {
    #[allow(dead_code)] // la UI y las teclas usan NAV; ALL sobrevive por compatibilidad
    pub(crate) const ALL: [Tab; 7] = [
        Tab::Connection,
        Tab::Settings,
        Tab::Log,
        Tab::Replay,
        Tab::Pad,
        Tab::Fauna,
        Tab::Assistant,
    ];

    /// Fuente única del orden visual, la cruceta y los atajos F1…F7.
    pub(crate) const NAV: [Tab; 7] = [
        Tab::Connection,
        Tab::Fauna,
        Tab::Log,
        Tab::Replay,
        Tab::Pad,
        Tab::Settings,
        Tab::Assistant,
    ];

    fn label(self) -> &'static str {
        match self {
            Tab::Connection => "Conexión",
            Tab::Settings => "Ajustes",
            Tab::Log => "Registro",
            Tab::Replay => "Replay",
            Tab::Pad => "Mando",
            Tab::Fauna => "Visión",
            Tab::Assistant => "Asistente",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Connection => "link",
            Self::Fauna => "vision",
            Self::Log => "log",
            Self::Replay => "replay",
            Self::Pad => "pad",
            Self::Settings => "settings",
            Self::Assistant => "chat",
        }
    }

    fn detail(self) -> &'static str {
        match self {
            Self::Connection => "Elige cómo enlazar el dron",
            Self::Fauna => "Detección local sobre el vídeo",
            Self::Log => "Actividad de la sesión",
            Self::Replay => "Telemetría y avistamientos",
            Self::Pad => "Conexión y asignación de botones",
            Self::Assistant => "Consulta la sesión sin controlar el vuelo",
            Self::Settings => "",
        }
    }

    pub fn group(self) -> &'static str {
        match self {
            // OPERAR = lo que se toca EN VUELO. MANDO (ejes, inversiones) y
            // AJUSTES se configuran una vez: van a SISTEMA.
            Tab::Connection | Tab::Fauna => "Operar",
            Tab::Log | Tab::Replay => "Revisar",
            Tab::Pad | Tab::Settings | Tab::Assistant => "Sistema",
        }
    }

    pub fn next(self) -> Self {
        let i = Self::NAV.iter().position(|&t| t == self).unwrap_or(0);
        Self::NAV[(i + 1) % Self::NAV.len()]
    }

    pub fn prev(self) -> Self {
        let i = Self::NAV.iter().position(|&t| t == self).unwrap_or(0);
        Self::NAV[(i + Self::NAV.len() - 1) % Self::NAV.len()]
    }

    /// Tecla de función que abre esta pestaña (1..7); None = pestaña sin F-key.
    /// Tecla F de la pestaña = su POSICIÓN EN LA NAV VISUAL (`NAV`), no el
    /// orden del enum. Antes la nav se pintaba con `NAV` y las teclas salían
    /// de `ALL`: F5 abría REPLAY pero el botón de F5 era MANDO.
    pub fn fkey(self) -> Option<u8> {
        let i = Self::NAV.iter().position(|&t| t == self)?;
        Some((i + 1) as u8)
    }

    /// Pestaña que abre la tecla Fn (1..7), en el orden de la nav.
    pub fn from_fkey(n: u8) -> Self {
        Self::NAV
            .get((n.clamp(1, 7) - 1) as usize)
            .copied()
            .unwrap_or_default()
    }

    /// Subtítulo de la tabbar: la F-key a secas («F1»); todas las pestañas
    /// están en el ciclo de atajos, así que siempre hay una.
    pub fn hint_fkey(self) -> String {
        format!("F{}", self.fkey().unwrap_or_default())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LogFilter {
    #[default]
    All,
    Info,
    Warn,
    Error,
}

impl LogFilter {
    fn min_level(self) -> cometa_core::logbuf::Level {
        use cometa_core::logbuf::Level;
        match self {
            LogFilter::All => Level::Debug,
            LogFilter::Info => Level::Info,
            LogFilter::Warn => Level::Warn,
            LogFilter::Error => Level::Error,
        }
    }
}

pub struct ReplayView {
    pub name: String,
    pub data: cometa_core::replay::ReplayData,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SettingsPage {
    #[default]
    Flight,
    Safety,
    Video,
    Links,
    System,
    Keys,
}

impl SettingsPage {
    const PAGES: [(Self, &'static str); 6] = [
        (Self::Flight, "Vuelo"),
        (Self::Safety, "Seguridad"),
        (Self::Video, "Vídeo"),
        (Self::Links, "Enlaces"),
        (Self::System, "Sistema"),
        (Self::Keys, "Atajos"),
    ];
}

type SettingsGroup = (SettingsPage, &'static str, fn(&mut CometaApp, &mut Ui));

/// El degradado desaparece al llegar al final, también si se llega arrastrando.
fn has_hidden_content(content_h: f32, view_h: f32, offset: f32) -> bool {
    content_h - offset > view_h + SPACE_1
}

#[cfg(test)]
mod scroll_tests {
    use super::has_hidden_content;

    #[test]
    fn hint_only_when_something_is_actually_hidden() {
        assert!(!has_hidden_content(500.0, 500.0, 0.0));
        assert!(has_hidden_content(900.0, 500.0, 0.0));
        assert!(has_hidden_content(900.0, 500.0, 370.0));
        assert!(!has_hidden_content(900.0, 500.0, 399.5));
        assert!(!has_hidden_content(900.0, 500.0, 400.0));
    }
}

fn tab_button(ui: &mut Ui, current: &mut Tab, tab: Tab) -> egui::Response {
    let resp = widgets::nav_item(
        ui,
        tab.icon(),
        tab.label(),
        &tab.hint_fkey(),
        *current == tab,
    );
    if resp.clicked() {
        *current = tab;
    }
    resp
}

pub fn show(app: &mut CometaApp, ui: &mut Ui, rect: Rect) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::ZERO, G0);
    let area = rect.shrink(SPACE_2);
    let nav_w = (area.width() * 0.18).clamp(154.0, 184.0);
    let nav = Rect::from_min_size(area.min, Vec2::new(nav_w, area.height()));
    let body = Rect::from_min_max(Pos2::new(nav.right() + SPACE_2, area.top()), area.max);
    let close_rect = Rect::from_min_max(Pos2::new(nav.left(), nav.bottom() - TAB_ITEM_H), nav.max);
    let tabs_rect = Rect::from_min_max(nav.min, Pos2::new(nav.right(), close_rect.top() - SPACE_2));
    let compact = tabs_rect.height() < 450.0;
    let show_groups = tabs_rect.height() >= 380.0;
    let prev_id = ui.scope_id().with("menu_prev_tab");
    let prev_tab: Option<Tab> = ui.data(|d| d.get_temp(prev_id));
    let tab_changed = prev_tab != Some(app.menu_tab);
    ui.data_mut(|d| d.insert_temp(prev_id, app.menu_tab));
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(tabs_rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
        |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ScrollArea::vertical()
                .id_salt("menu_nav")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let mut group = "";
                    for tab in Tab::NAV {
                        if tab.group() != group {
                            if !group.is_empty() && !compact {
                                ui.add_space(SPACE_3);
                            }
                            group = tab.group();
                            if show_groups {
                                let (r, _) = ui.allocate_exact_size(
                                    Vec2::new(
                                        ui.available_width(),
                                        if compact { 22.0 } else { 28.0 },
                                    ),
                                    Sense::hover(),
                                );
                                ui.painter().text(
                                    r.left_center() + Vec2::new(SPACE_3, 0.0),
                                    Align2::LEFT_CENTER,
                                    group.to_uppercase(),
                                    medium(FONT_LABEL),
                                    DIM,
                                );
                            }
                        }
                        let resp = tab_button(ui, &mut app.menu_tab, tab);
                        if tab_changed && app.menu_tab == tab {
                            resp.scroll_to_me(None);
                        }
                    }
                });
        },
    );
    ui.scope_builder(egui::UiBuilder::new().max_rect(close_rect), |ui| {
        ui.painter().hline(
            close_rect.x_range(),
            close_rect.top() - SPACE_1,
            Stroke::new(1.0, G2),
        );
        if widgets::nav_item(ui, "close", "Cerrar", "Esc", false).clicked() {
            app.menu_open = false;
        }
    });
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(body)
            .layout(egui::Layout::top_down(egui::Align::Min)),
        |ui| {
            // Ancho fijo al hueco: sin esto el ScrollArea hereda un ancho
            // infinito y aparecía una barra horizontal que cortaba el contenido.
            ui.set_width(body.width());
            ui.set_height(body.height());
            egui::Frame::new()
                .fill(G1)
                .corner_radius(CornerRadius::same(RADIUS_PANEL))
                .inner_margin(egui::Margin::same(SPACE_3 as i8))
                .show(ui, |ui| {
                    let reset = menu_header(app, ui);
                    let mut scroll = ScrollArea::vertical().id_salt(("tab_body", app.menu_tab));
                    if reset || tab_changed {
                        scroll = scroll.vertical_scroll_offset(0.0);
                    }
                    let out = scroll
                        .auto_shrink([false, false])
                        .scroll_bar_visibility(
                            egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded,
                        )
                        .show(ui, |ui| {
                            ui.set_max_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = SPACE_3;
                            match app.menu_tab {
                                Tab::Connection => connection(app, ui),
                                Tab::Settings => settings(app, ui),
                                Tab::Log => log(app, ui),
                                Tab::Replay => replay(app, ui),
                                Tab::Pad => pad(app, ui),
                                Tab::Fauna => fauna(app, ui),
                                Tab::Assistant => assistant(app, ui),
                            }
                        });
                    if has_hidden_content(
                        out.content_size.y,
                        out.inner_rect.height(),
                        out.state.clamped_offset().y,
                    ) {
                        let r = out.inner_rect;
                        let band = Rect::from_min_max(
                            Pos2::new(r.left(), r.bottom() - 16.0),
                            r.right_bottom(),
                        );
                        let mut mesh = egui::Mesh::default();
                        let (top, bot) = (G1.gamma_multiply(0.0), G1);
                        let uv = egui::epaint::WHITE_UV;
                        for (p, c) in [
                            (band.left_top(), top),
                            (band.right_top(), top),
                            (band.right_bottom(), bot),
                            (band.left_bottom(), bot),
                        ] {
                            mesh.vertices.push(egui::epaint::Vertex {
                                pos: p,
                                uv,
                                color: c,
                            });
                        }
                        mesh.indices.extend([0, 1, 2, 0, 2, 3]);
                        ui.painter_at(r).add(egui::Shape::mesh(mesh));
                    }
                });
        },
    );
}

/// Cabecera fija. Devuelve si se ha cambiado de categoría o de búsqueda.
fn menu_header(app: &mut CometaApp, ui: &mut Ui) -> bool {
    let tab = app.menu_tab;
    let mut reset = false;
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(tab.label())
                .font(head(FONT_H1))
                .color(TXT),
        );
        ui.add_space(SPACE_1);
        match tab {
            Tab::Settings => {
                let clear = !app.settings_query.is_empty();
                let width = ui.available_width() - if clear { 78.0 + SPACE_2 } else { 0.0 };
                reset = widgets::text_field(
                    ui,
                    &mut app.settings_query,
                    "Buscar en todos los ajustes…",
                    width,
                )
                .changed();
                if clear
                    && widgets::touch(
                        ui,
                        Vec2::new(78.0, CONTROL_H),
                        "Limpiar",
                        "",
                        Kind::Normal,
                        FONT_SMALL,
                        0.0,
                        true,
                    )
                    .clicked()
                {
                    app.settings_query.clear();
                    reset = true;
                }
            }
            Tab::Log => {
                let (warns, errs) = app.log_counts;
                let filters = [
                    ("Todos".to_string(), LogFilter::All),
                    ("Info".to_string(), LogFilter::Info),
                    (format!("Avisos {warns}"), LogFilter::Warn),
                    (format!("Errores {errs}"), LogFilter::Error),
                ];
                let w = (ui.available_width() - 3.0 * SPACE_2) / 4.0;
                for (title, value) in filters {
                    if widgets::touch(
                        ui,
                        Vec2::new(w, CONTROL_H),
                        &title,
                        "",
                        if app.log_filter == value {
                            Kind::Selected
                        } else {
                            Kind::Normal
                        },
                        FONT_SMALL,
                        0.0,
                        true,
                    )
                    .clicked()
                    {
                        app.log_filter = value;
                    }
                }
            }
            _ => {
                ui.label(
                    egui::RichText::new(tab.detail())
                        .font(proportional(FONT_SMALL))
                        .color(MUT),
                );
            }
        }
    });
    if tab == Tab::Settings {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let w = ui.available_width() / SettingsPage::PAGES.len() as f32;
            for (page, label) in SettingsPage::PAGES {
                let selected = app.settings_query.trim().is_empty() && app.settings_page == page;
                let (r, resp) = ui.allocate_exact_size(Vec2::new(w, TOUCH_MIN), Sense::click());
                resp.widget_info(|| {
                    egui::WidgetInfo::selected(egui::Role::Tab, ui.is_enabled(), selected, label)
                });
                let p = ui.painter_at(r);
                if resp.hovered() || resp.has_focus() {
                    p.rect_filled(r, CornerRadius::same(RADIUS), G4);
                }
                p.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    label,
                    if selected {
                        head(FONT_BODY)
                    } else {
                        medium(FONT_SMALL)
                    },
                    if selected { ACCENT } else { MUT },
                );
                p.hline(
                    r.x_range(),
                    r.bottom() - 1.0,
                    if selected {
                        Stroke::new(2.0, ACCENT)
                    } else {
                        Stroke::new(1.0, G2)
                    },
                );
                if resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    app.settings_page = page;
                    app.settings_query.clear();
                    reset = true;
                }
            }
        });
    }
    ui.add_space(SPACE_1);
    reset
}

// ---------------------------------------------------------------------------
// CONEXIÓN
// ---------------------------------------------------------------------------

fn connection(app: &mut CometaApp, ui: &mut Ui) {
    let (title, tone, text) = format::connection_summary(
        Some(&app.snapshot),
        &app.banner_stage,
        &app.banner_text,
        app.video_live,
        app.fps,
    );
    // Selector de enlace: cada marca lleva a SU panel. Cambiar de marca no
    // reconecta: solo cambia el panel visible.
    {
        // Cuatro enlaces en una fila o dos, sin cortar el estado del driver.
        let total = ui.available_width();
        let gap = SPACE_2;
        let cols = if (total - 3.0 * gap) / 4.0 >= 158.0 {
            4.0
        } else {
            2.0
        };
        let w = ((total - (cols - 1.0) * gap) / cols).max(96.0);
        ui.spacing_mut().item_spacing = Vec2::splat(gap);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().interact_size.y = 60.0;
            for (key, label, sub) in [
                ("dji", "DJI Neo", "Bluetooth y Wi-Fi"),
                ("betafpv", "ELRS", "CRSF experimental"),
                ("betaflight", "Betaflight", "En desarrollo"),
                ("mavlink", "MAVLink", "En desarrollo"),
            ] {
                let sel = app.connect_brand == key;
                let kind = if sel { Kind::Selected } else { Kind::Ghost };
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 60.0), Sense::click());
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                resp.widget_info(|| {
                    egui::WidgetInfo::selected(egui::Role::Tab, ui.is_enabled(), sel, label)
                });
                let (mut fill, line, fg) = widgets::kind_colors(kind);
                if !sel && (resp.hovered() || resp.has_focus() || resp.is_pointer_button_down_on())
                {
                    fill = G4;
                }
                let p = ui.painter_at(rect);
                p.rect(
                    rect,
                    CornerRadius::same(RADIUS),
                    fill,
                    Stroke::new(1.0, line),
                    StrokeKind::Inside,
                );
                widgets::brand(
                    &p,
                    key,
                    Pos2::new(rect.left() + 23.0, rect.center().y),
                    22.0,
                    fg,
                );
                p.text(
                    Pos2::new(rect.left() + 43.0, rect.center().y - 9.0),
                    Align2::LEFT_CENTER,
                    elide(ui, label, &head(FONT_CAPTION), rect.width() - 49.0),
                    head(FONT_CAPTION),
                    fg,
                );
                p.text(
                    Pos2::new(rect.left() + 43.0, rect.center().y + 9.0),
                    Align2::LEFT_CENTER,
                    elide(ui, sub, &proportional(FONT_LABEL), rect.width() - 49.0),
                    proportional(FONT_LABEL),
                    MUT,
                );
                if resp.clicked() && !sel {
                    app.connect_brand = key.to_string();
                }
            }
        });
    }
    ui.add_space(SPACE_3);
    if app.connect_brand == "betafpv" {
        settings_elrs(app, ui);
        ui.add_space(SPACE_3);
        settings_capture(app, ui);
        return;
    }
    if app.connect_brand == "betaflight" || app.connect_brand == "mavlink" {
        let betaflight = app.connect_brand == "betaflight";
        widgets::section(
            ui,
            if betaflight { "Betaflight" } else { "MAVLink" },
            |ui| {
                ui.label(
                    egui::RichText::new(if betaflight {
                        "El controlador MSP se ha probado en simulación. La conexión con Betaflight, incluidos los modelos BETAFPV que lo usan, aún está en desarrollo."
                    } else {
                        "El controlador MAVLink se ha probado en simulación. La conexión con ArduPilot y PX4 aún está en desarrollo."
                    }).font(proportional(FONT_BODY)).color(MUT),
                );
                ui.hyperlink_to(
                    "Ver compatibilidad y pruebas",
                    "https://github.com/josete734/cometa/blob/main/docs/COMPATIBILITY.md",
                );
            },
        );
        return;
    }
    // La simulación no permite iniciar por accidente una sesión física.
    if app.demo.is_some() {
        widgets::section(ui, "Sesión simulada", |ui| {
            ui.label(
                egui::RichText::new(
                    "Los datos son de ejemplo. Para conectar un dron, abre Cometa sin --demo.",
                )
                .font(proportional(FONT_BODY))
                .color(MUT),
            );
            widgets::checklist(
                ui,
                &format::checklist_items(Some(&app.snapshot), &app.banner_stage)[1..],
            );
        });
        return;
    }
    // Wi-Fi: la acción principal va primero, luego el estado y lo manual.
    widgets::section(ui, "Conectar", |ui| {
        if widgets::touch(
            ui,
            Vec2::new(ui.available_width(), CONTROL_H_LG),
            "CONECTAR POR BLUETOOTH",
            "empareja y lee la Wi-Fi del dron",
            Kind::Primary,
            13.0,
            0.0,
            true,
        )
        .clicked()
        {
            app.connect(ConnectKind::Ble);
        }
        ui.horizontal(|ui| {
            let w = (ui.available_width() - ui.spacing().item_spacing.x) * 0.5;
            if widgets::touch(
                ui,
                Vec2::new(w, CONTROL_H_LG),
                "DESCONECTAR",
                "",
                Kind::Ghost,
                12.0,
                0.0,
                true,
            )
            .clicked()
            {
                app.disconnect();
            }
            if widgets::touch(
                ui,
                Vec2::new(w, CONTROL_H_LG),
                "REEMPAREJAR",
                "pide el botón del Neo",
                Kind::Ghost,
                12.0,
                0.0,
                true,
            )
            .clicked()
            {
                app.repair_ble();
            }
        });
    });
    ui.add_space(SPACE_3);
    ui.label(
        egui::RichText::new(title)
            .font(head(FONT_TITLE))
            .color(tone.fg()),
    );
    ui.label(
        egui::RichText::new(text)
            .font(proportional(FONT_SMALL))
            .color(MUT),
    );
    ui.add_space(space(1));
    widgets::checklist(
        ui,
        &format::checklist_items(Some(&app.snapshot), &app.banner_stage),
    );
    ui.add_space(SPACE_3);
    widgets::dense(ui, |ui| {
        egui::CollapsingHeader::new("Conexión manual (Wi-Fi)")
            .default_open(false)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("SSID")
                            .font(proportional(FONT_LABEL))
                            .color(MUT),
                    );
                    widgets::text_field_ex(
                        ui,
                        &mut app.ssid,
                        "DJI-NEO-XXXX",
                        f32::INFINITY,
                        true,
                        false,
                    );
                });
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("CLAVE")
                            .font(proportional(FONT_LABEL))
                            .color(MUT),
                    );
                    widgets::text_field_ex(ui, &mut app.psk, "", f32::INFINITY, true, true);
                });
                ui.horizontal(|ui| {
                    let w = (ui.available_width() - ui.spacing().item_spacing.x) * 0.5;
                    if widgets::touch(
                        ui,
                        Vec2::new(w, 50.0),
                        "WI-FI + UDP",
                        "con SSID y clave",
                        Kind::Normal,
                        12.0,
                        0.0,
                        true,
                    )
                    .clicked()
                    {
                        app.connect(ConnectKind::Wifi {
                            ssid: app.ssid.trim().to_string(),
                            psk: app.psk.trim().to_string(),
                        });
                    }
                    if widgets::touch(
                        ui,
                        Vec2::new(w, 50.0),
                        "SOLO UDP",
                        "ya en su Wi-Fi",
                        Kind::Normal,
                        12.0,
                        0.0,
                        true,
                    )
                    .clicked()
                    {
                        app.connect(ConnectKind::Udp);
                    }
                });
            });
    });
}

// ---------------------------------------------------------------------------
// AJUSTES
// ---------------------------------------------------------------------------

fn settings(app: &mut CometaApp, ui: &mut Ui) {
    if app.is_elrs()
        && (matches!(
            app.settings_page,
            SettingsPage::Flight | SettingsPage::Safety
        ) || !app.settings_query.trim().is_empty())
    {
        ui.label(
            egui::RichText::new(
                "ELRS · Los ajustes de vuelo y seguridad no se aplican a la sesión en curso.",
            )
            .font(medium(FONT_SMALL))
            .color(AMB),
        );
    }
    let q = fold(app.settings_query.trim());
    let mut shown = 0;
    let demo = app.demo.is_some().then_some(&DEMO_SETTINGS);
    for &(page, keys, draw) in SETTINGS.iter().chain(demo) {
        let matches = if q.is_empty() {
            app.settings_page == page
        } else {
            matches_keys(&q, keys)
        };
        if !matches {
            continue;
        }
        if shown > 0 {
            ui.add_space(SPACE_3);
        }
        shown += 1;
        draw(app, ui);
    }
    if shown == 0 {
        ui.label(
            egui::RichText::new("Sin resultados")
                .font(head(FONT_TITLE))
                .color(TXT),
        );
        ui.label(
            egui::RichText::new(
                "Prueba con «batería», «captura» o «versión», o elige una categoría.",
            )
            .font(proportional(FONT_BODY))
            .color(MUT),
        );
    }
}

fn matches_keys(query: &str, keys: &str) -> bool {
    let keys = fold(keys);
    query.split_whitespace().all(|word| keys.contains(word))
}

const DEMO_SETTINGS: SettingsGroup = (
    SettingsPage::Video,
    "demo vídeo stock prueba simulada comprobar banco",
    settings_demo,
);
const SETTINGS: &[SettingsGroup] = &[
    (
        SettingsPage::Flight,
        "perfil perfiles vuelo presets primeros vuelos fauna visión bosque guardar perfil",
        settings_profiles,
    ),
    (
        SettingsPage::Flight,
        "sticks respuesta mando ganancia expo zona muerta modo invertir ejes throttle yaw pitch roll",
        settings_sticks,
    ),
    (
        SettingsPage::Safety,
        "seguridad batería geocerca seguro descenso aterrizar gps despegar rth volver casa satélites altura distancia estabilidad seguro solo vídeo",
        settings_safety,
    ),
    (
        SettingsPage::Video,
        "vídeo captura hud pcap telemetría csv grabar grabación render hevc fill pantalla completa pixelado rápido",
        settings_video,
    ),
    (
        SettingsPage::Links,
        "elrs crsf crossfire módulo enlace serie puerto arm betafpv externo canal baudios 400k 921k",
        settings_elrs,
    ),
    (
        SettingsPage::Links,
        "vídeo externo capturadora hdmi usb vrx p1 artlynk cámara tarjeta captura",
        settings_capture,
    ),
    (
        SettingsPage::System,
        "actualizar actualización actualizaciones versión nueva release github descargar instalar reiniciar sistema",
        settings_update,
    ),
    (
        SettingsPage::System,
        "acerca de versión novedades cambios changelog licencias créditos diagnóstico entorno dll modelos commit repo sistema",
        settings_about,
    ),
    (
        SettingsPage::Keys,
        "sesión administrar salir logs carpeta atajos teclado shortcuts teclas t l f r p k h m f11 tab despegar aterrizar foto keyframe sport hud menu pantalla completa",
        settings_shortcuts,
    ),
];

/// Minúsculas sin tildes, para buscar «video» y encontrar «vídeo».
fn fold(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' | 'ü' => 'u',
            'ñ' => 'n',
            c => c,
        })
        .collect()
}

/// PERFIL: presets y guardado del ajuste actual como perfil custom.
fn settings_profiles(app: &mut CometaApp, ui: &mut Ui) {
    widgets::section(ui, "Perfiles de vuelo", |ui| {
        // Selector y APLICAR en la MISMA línea: el botón debajo dejaba un hueco
        // muerto enorme y obligaba a recorrer la pantalla para usarlo.
        let mut aplicar = false;
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("perfil_actual")
                .selected_text(
                    app.profiles
                        .get(app.profile_sel)
                        .map(|p| p.name.as_str())
                        .unwrap_or("—"),
                )
                .width(180.0_f32.min(ui.available_width() * 0.28))
                .truncate()
                .show_ui(ui, |ui| {
                    for (i, p) in app.profiles.iter().enumerate() {
                        // Elegir y aplicar en el mismo gesto: dos pasos para algo
                        // reversible sobraba.
                        if ui
                            .selectable_value(&mut app.profile_sel, i, &p.name)
                            .clicked()
                        {
                            aplicar = true;
                        }
                    }
                });
            let name = app
                .profiles
                .get(app.profile_sel)
                .map(|p| p.name.clone())
                .unwrap_or_default();
            if widgets::touch(
                ui,
                Vec2::new(90.0, CONTROL_H),
                "Aplicar",
                "",
                Kind::Primary,
                11.0,
                0.0,
                !name.is_empty(),
            )
            .clicked()
            {
                aplicar = true;
            }
            let w = (ui.available_width() - 102.0).max(100.0);
            widgets::text_field(ui, &mut app.profile_name, "Nombre del perfil", w);
            let name = app.profile_name.trim().to_string();
            let ok = !name.is_empty();
            if widgets::touch(
                ui,
                Vec2::new(94.0, CONTROL_H_SM),
                "Guardar",
                "",
                Kind::Normal,
                11.0,
                0.0,
                ok,
            )
            .clicked()
            {
                match cometa_core::settings::save_custom_profile(
                    &app.settings,
                    &app.settings_path,
                    &name,
                ) {
                    Ok(profiles) => {
                        app.profiles = profiles;
                        app.profile_sel = app
                            .profiles
                            .iter()
                            .position(|p| p.name == name)
                            .unwrap_or(0);
                        app.profile_name.clear();
                        app.toast(format!("Perfil «{name}» guardado"), Tone::Ok);
                    }
                    Err(e) => app.toast(format!("No se pudo guardar: {e}"), Tone::Danger),
                }
            }
        });
        let sel = app.profiles.get(app.profile_sel).cloned();
        if let Some(p) = sel {
            let f = &p.fields;
            ui.add(egui::Label::new(
                egui::RichText::new(format!(
                    "ganancia {:.0} % · expo {:.0} % · zona muerta {:.0} % · batería {} % · geocerca \
                     {:.0}/{:.0} m {} · visión {}",
                    f.gain * 100.0,
                    f.expo * 100.0,
                    f.deadzone * 100.0,
                    f.batt_land_soc,
                    f.geofence_alt_m,
                    f.geofence_dist_m,
                    if f.geofence_land {
                        "desciende"
                    } else {
                        "aviso"
                    },
                    if f.detect {
                        format!("sí ({:.2})", f.detect_conf)
                    } else {
                        "no".into()
                    },
                ))
                .font(proportional(FONT_SMALL))
                .color(MUT),
            ).wrap());
            if aplicar {
                app.edit_settings(|s| s.apply_flight_profile(&p));
                // El perfil puede encender/apagar FAUNA: aplicar al detector real
                // (antes el switch decía ON y no detectaba nada — B5).
                if let Some(det) = &app.detection {
                    det.apply(app.settings.detect, app.settings.detect_conf);
                }
                app.toast(format!("Perfil «{}» aplicado", p.name), Tone::Ok);
            }
        }
    });
}

fn settings_sticks(app: &mut CometaApp, ui: &mut Ui) {
    let s = app.settings.clone();
    widgets::section(ui, "Respuesta de los sticks", |ui| {
        if let Some(v) = widgets::stepper(
            ui,
            "Ganancia",
            "Cuánto responde el dron a los sticks",
            s.gain,
            0.1,
            1.0,
            0.05,
            &|v| format!("{:.0} %", v * 100.0),
        ) {
            app.edit_settings(|s| s.gain = v);
        }
        if let Some(v) = widgets::stepper(
            ui,
            "Expo",
            "Suaviza el centro del stick (precisión)",
            s.expo,
            0.0,
            0.6,
            0.05,
            &|v| format!("{:.0} %", v * 100.0),
        ) {
            app.edit_settings(|s| s.expo = v);
        }
        if let Some(v) = widgets::stepper(
            ui,
            "Zona muerta",
            "Súbela si el punto se mueve con los sticks sueltos",
            s.deadzone,
            0.03,
            0.25,
            0.01,
            &|v| format!("{:.0} %", v * 100.0),
        ) {
            app.edit_settings(|s| s.deadzone = v);
        }
        ui.label(
            egui::RichText::new("Modo de sticks")
                .font(medium(FONT_CAPTION))
                .color(TXT),
        );
        if let Some(v) = widgets::segmented(
            ui,
            &[("Modo 2".to_string(), 2u8), ("Modo 1".to_string(), 1u8)],
            s.mode,
        ) {
            app.edit_settings(|s| s.mode = v);
        }
        let (left, right) = stick_labels(app.settings.mode, &app.snapshot.method);
        ui.label(
            egui::RichText::new(format!("Izq.  {left}     Der.  {right}"))
                .font(mono(FONT_SMALL))
                .color(MUT),
        );
        ui.add_space(space(1));
        ui.label(
            egui::RichText::new("Invertir ejes")
                .font(medium(FONT_CAPTION))
                .color(TXT),
        );
        // Cuatro ejes independientes (no es "elige uno"): cada uno es su propio
        // interruptor, elegido con el componente de switch de la casa.
        for (label, desc, actual) in [
            (
                "Throttle",
                "El eje de gas hacia arriba empuja hacia abajo",
                s.invert_throttle,
            ),
            ("Yaw", "Gira al revés", s.invert_yaw),
            ("Pitch", "Cabeceo al revés", s.invert_pitch),
            ("Roll", "Alabeo al revés", s.invert_roll),
        ] {
            if let Some(v) = widgets::switch(ui, label, desc, actual) {
                app.edit_settings(|st| match label {
                    "Throttle" => st.invert_throttle = v,
                    "Yaw" => st.invert_yaw = v,
                    "Pitch" => st.invert_pitch = v,
                    _ => st.invert_roll = v,
                });
            }
        }
    });
}

fn settings_safety(app: &mut CometaApp, ui: &mut Ui) {
    let s = app.settings.clone();
    widgets::section(ui, "Seguridad", |ui| {
        if let Some(v) = widgets::stepper(
            ui,
            "Aterrizar con batería por debajo de",
            "Aterrizaje automático al llegar aquí",
            s.batt_land_soc as f64,
            5.0,
            40.0,
            1.0,
            &|v| format!("{v:.0} %"),
        ) {
            app.edit_settings(|s| s.batt_land_soc = v.round() as u8);
        }
        if let Some(v) = widgets::stepper(
            ui,
            "Geocerca · techo de altura",
            "",
            s.geofence_alt_m,
            10.0,
            120.0,
            5.0,
            &|v| format!("{v:.0} m"),
        ) {
            app.edit_settings(|s| s.geofence_alt_m = v);
        }
        if let Some(v) = widgets::stepper(
            ui,
            "Geocerca · distancia máxima",
            "Necesita GPS y home point",
            s.geofence_dist_m,
            10.0,
            200.0,
            5.0,
            &|v| format!("{v:.0} m"),
        ) {
            app.edit_settings(|s| s.geofence_dist_m = v);
        }
        if let Some(v) = widgets::stepper(
            ui,
            "Despegue GPS · satélites",
            "Mínimo de satélites para el despegue con GPS",
            s.gps_takeoff_min as f64,
            0.0,
            20.0,
            1.0,
            &|v| format!("{v:.0}"),
        ) {
            app.edit_settings(|s| s.gps_takeoff_min = v.round() as u8);
        }
        if let Some(v) = widgets::stepper(
            ui,
            "Despegue GPS · estabilidad",
            "Tiempo con el mínimo de satélites requerido",
            s.gps_stable_s,
            0.0,
            120.0,
            1.0,
            &|v| format!("{v:.0} s"),
        ) {
            app.edit_settings(|s| s.gps_stable_s = v);
        }
        if let Some(v) = widgets::switch(
            ui,
            "Descender fuera de la geocerca",
            "Baja solo si se pasa un 20 % del límite",
            s.geofence_land,
        ) {
            app.edit_settings(|s| s.geofence_land = v);
        }
        if app.is_elrs() {
            ui.label(
                egui::RichText::new(format!(
                    "ELRS · {} al conectar. Este valor permanece fijo durante la sesión.",
                    app.elrs_control_label()
                ))
                .font(medium(FONT_BODY))
                .color(AMB),
            );
        } else if let Some(v) = widgets::switch(
            ui,
            "Modo seguro (solo vídeo)",
            "Solo vídeo y telemetría. Activo al arrancar salvo en la demo.",
            app.dry,
        ) {
            app.request_dry(v);
        }
    });
}

fn settings_video(app: &mut CometaApp, ui: &mut Ui) {
    let s = app.settings.clone();
    widgets::section(ui, "Vídeo y grabación", |ui| {
        if let Some(v) = widgets::switch(
            ui,
            "HUD sobre el vídeo",
            "Horizonte y rumbo · H. Los avisos siguen visibles.",
            s.hud,
        ) {
            app.edit_settings(|s| s.hud = v);
        }
        if let Some(v) = widgets::switch(
            ui,
            "Vídeo a toda la pantalla",
            "Recorta los bordes en vez de dejar franjas",
            s.video_fill,
        ) {
            app.edit_settings(|s| s.video_fill = v);
        }
        if let Some(v) = widgets::switch(
            ui,
            "Render rápido",
            "Menos CPU y batería, pero el vídeo se ve pixelado",
            s.fast_render,
        ) {
            app.edit_settings(|s| s.fast_render = v);
        }
        if app.is_elrs() {
            ui.label(
                egui::RichText::new("Con ELRS no están disponibles la captura de red, la grabación HEVC ni la exportación CSV.")
                    .font(proportional(FONT_SMALL))
                    .color(MUT),
            );
            return;
        }
        if let Some(v) = widgets::switch(
            ui,
            "Registro de red (pcap)",
            "Todo el tráfico con el dron, para Wireshark",
            s.capture_link,
        ) {
            app.edit_settings(|s| s.capture_link = v);
        }
        let recording = app.snapshot.recording;
        if let Some(_v) = widgets::switch(
            ui,
            "Grabar vídeo HEVC",
            "Flujo crudo del dron · tecla R · botón X",
            recording,
        ) {
            app.toggle_record();
        }
        let csv = app.snapshot.csv_active;
        if let Some(_v) = widgets::switch(
            ui,
            "Telemetría CSV",
            "Cinco registros por segundo para el replay",
            csv,
        ) {
            app.toggle_csv();
        }
    });
}

/// Modo demo: vídeo de stock + sesión simulada para comprobar la app de un
/// vistazo sin dron. Solo aparece cuando ya hay una demo cargada.
fn settings_demo(app: &mut CometaApp, ui: &mut Ui) {
    widgets::section(ui, "Modo demo", |ui| {
        ui.label(
            egui::RichText::new("Vídeo en bucle con HUD, visión y grabación, sin hardware.")
                .font(proportional(FONT_LABEL))
                .color(MUT),
        );
        ui.horizontal(|ui| {
            let actual = app
                .demo
                .as_ref()
                .and_then(|d| d.video.as_ref().map(|v| v.path.clone()))
                .unwrap_or_default();
            let name_width =
                (ui.available_width() - 150.0 - 120.0 - 2.0 * ui.spacing().item_spacing.x)
                    .max(64.0);
            ui.add_sized(
                Vec2::new(name_width, CONTROL_H_SM),
                egui::Label::new(
                    egui::RichText::new(if actual.is_empty() {
                        "patrón animado".to_string()
                    } else {
                        std::path::Path::new(&actual)
                            .file_name()
                            .map_or(actual.clone(), |n| n.to_string_lossy().into_owned())
                    })
                    .font(mono(FONT_LABEL))
                    .color(MUT),
                )
                .truncate(),
            );
            if widgets::touch(
                ui,
                Vec2::new(150.0, CONTROL_H_SM),
                "ELEGIR VÍDEO…",
                "",
                Kind::Normal,
                11.0,
                0.0,
                true,
            )
            .clicked()
            {
                if let Some(p) = rfd::FileDialog::new()
                    .add_filter("vídeo", &["mp4", "mkv", "mov", "hevc", "webm"])
                    .pick_file()
                {
                    app.set_demo_video(p.display().to_string());
                }
            }
            if widgets::touch(
                ui,
                Vec2::new(120.0, CONTROL_H_SM),
                "QUITAR",
                "",
                Kind::Ghost,
                11.0,
                0.0,
                true,
            )
            .clicked()
            {
                app.set_demo_video(String::new());
            }
        });
    });
}

/// Versión instalada y actualización desde las releases de GitHub.
fn settings_update(app: &mut CometaApp, ui: &mut Ui) {
    use cometa_core::update::UpdateState;
    let state = app.updater.state();
    widgets::section(ui, "Actualizaciones", |ui| {
        let (status, color) = match &state {
            UpdateState::Idle => ("sin comprobar".to_string(), MUT),
            UpdateState::Checking => ("buscando en GitHub…".to_string(), MUT),
            UpdateState::UpToDate => ("es la última".to_string(), GRN),
            UpdateState::Available(r) => (format!("hay una nueva: {}", r.version), AMB),
            UpdateState::Installing(v) => (format!("descargando la {v}…"), MUT),
            UpdateState::Installed(v) => (format!("{v} instalada · reinicia para usarla"), GRN),
            UpdateState::Failed(e) => (format!("no se pudo: {e}"), AMB),
        };
        ui.label(
            egui::RichText::new(format!("Cometa {} · {status}", cometa_core::VERSION))
                .font(proportional(FONT_LABEL))
                .color(color),
        );
        if let UpdateState::Available(r) = &state {
            if !r.notes.trim().is_empty() {
                egui::CollapsingHeader::new(format!("Novedades de la {}", r.version))
                    .default_open(true)
                    .show(ui, |ui| markdown_lines(ui, &r.notes));
            }
        }
        let busy = matches!(
            state,
            UpdateState::Checking | UpdateState::Installing(_) | UpdateState::Installed(_)
        );
        let blocked = app.update_blocked();
        ui.horizontal(|ui| {
            if widgets::touch(
                ui,
                Vec2::new(120.0, CONTROL_H_SM),
                "BUSCAR",
                "",
                Kind::Ghost,
                11.0,
                0.0,
                !busy,
            )
            .clicked()
            {
                app.updater.check();
            }
            // Actualizar descarga y coloca el exe; reiniciar arranca el nuevo.
            let action = match &state {
                UpdateState::Available(r) if cfg!(windows) => {
                    Some((format!("ACTUALIZAR A {}", r.version), Some(r.clone())))
                }
                UpdateState::Installed(_) => Some(("REINICIAR AHORA".to_string(), None)),
                _ => None,
            };
            if let Some((label, rel)) = action {
                if widgets::touch(
                    ui,
                    Vec2::new(ui.available_width().min(260.0), CONTROL_H_SM),
                    &label,
                    "",
                    Kind::Primary,
                    11.0,
                    0.0,
                    !blocked,
                )
                .clicked()
                {
                    match rel {
                        Some(r) => app.updater.install(r),
                        None => app.restart_after_update(),
                    }
                }
            }
        });
        let note = if !cfg!(windows) {
            Some("Las releases traen el exe de Windows; aquí se compila desde el repo.")
        } else if blocked && matches!(state, UpdateState::Available(_) | UpdateState::Installed(_))
        {
            Some("Desconecta el dron para actualizar: el reinicio corta el enlace.")
        } else {
            None
        };
        if let Some(note) = note {
            ui.label(
                egui::RichText::new(note)
                    .font(proportional(FONT_SMALL))
                    .color(MUT),
            );
        }
        if let Some(v) = widgets::switch(
            ui,
            "Buscar al arrancar",
            "Consulta GitHub al abrir Cometa (GitHub ve tu IP). Apagado, solo con BUSCAR",
            app.settings.check_updates,
        ) {
            app.edit_settings(|s| s.check_updates = v);
        }
    });
}

const CHANGELOG: &str = include_str!("../../../CHANGELOG.md");
const THIRD_PARTY: &str = include_str!("../../../THIRD-PARTY.md");
const GEIST_OFL: &str = include_str!("../assets/fonts/OFL.txt");

/// CHANGELOG → (título, cuerpo) por versión, la más nueva primero.
/// «## [0.4.1] — 2026-12-11» se muestra como «0.4.1 · 2026-12-11».
fn changelog_sections(md: &str) -> Vec<(String, &str)> {
    let mut out = Vec::new();
    let mut rest = md;
    while let Some(i) = rest.find("\n## [") {
        let block = &rest[i + 1..];
        let end = block[3..].find("\n## ").map_or(block.len(), |j| j + 3);
        let (head, body) = block[..end].split_once('\n').unwrap_or((&block[..end], ""));
        // trim_end: un checkout de Windows con autocrlf deja «\r» al final.
        let title = head
            .trim_end()
            .trim_start_matches("## ")
            .replace(['[', ']'], "")
            .replace(" — ", " · ");
        out.push((title, body.trim()));
        rest = &block[end..];
    }
    out
}

/// Markdown mínimo de CHANGELOG y notas: «###» como subtítulo, sin negritas.
fn markdown_lines(ui: &mut Ui, md: &str) {
    for line in md.lines().filter(|l| !l.trim().is_empty()) {
        let (text, font, color) = match line.strip_prefix("### ") {
            Some(h) => (h.to_string(), medium(FONT_CAPTION), TXT),
            None => (
                line.replace("**", "").replace('`', ""),
                proportional(FONT_SMALL),
                MUT,
            ),
        };
        ui.add(egui::Label::new(egui::RichText::new(text).font(font).color(color)).wrap());
    }
}

/// ACERCA DE: versión, entorno, novedades de cada versión y licencias.
fn settings_about(app: &mut CometaApp, ui: &mut Ui) {
    widgets::section(ui, "Acerca de", |ui| {
        // Lee directorios: como mucho cada 5 s, no a 60 fps.
        static ENV: Mutex<Option<(std::time::Instant, Vec<String>)>> = Mutex::new(None);
        let env = {
            let mut cache = lock(&ENV);
            match &*cache {
                Some((t, v)) if t.elapsed() < std::time::Duration::from_secs(5) => v.clone(),
                _ => {
                    let v = crate::app::env_lines();
                    *cache = Some((std::time::Instant::now(), v.clone()));
                    v
                }
            }
        };
        ui.label(
            egui::RichText::new(&env[0])
                .font(medium(FONT_CAPTION))
                .color(TXT),
        );
        for line in &env[1..] {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(crate::app::redact_home(line))
                        .font(proportional(FONT_SMALL))
                        .color(MUT),
                )
                .wrap(),
            );
        }
        ui.hyperlink_to(
            egui::RichText::new("github.com/josete734/cometa").font(proportional(FONT_SMALL)),
            "https://github.com/josete734/cometa",
        );
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().interact_size.y = 18.0;
            if widgets::touch(
                ui,
                Vec2::new(200.0, CONTROL_H_SM),
                "COPIAR DIAGNÓSTICO",
                "",
                Kind::Normal,
                11.0,
                0.0,
                true,
            )
            .clicked()
            {
                app.copy_log(ui.ctx());
            }
            if widgets::touch(
                ui,
                Vec2::new(160.0, CONTROL_H_SM),
                "CARPETA DE DATOS",
                "",
                Kind::Ghost,
                11.0,
                0.0,
                true,
            )
            .clicked()
            {
                app.open_config_dir();
            }
        });
        ui.label(
            egui::RichText::new(
                "El diagnóstico lleva el registro de la sesión: revísalo antes de pegarlo en público.",
            )
            .font(proportional(FONT_SMALL))
            .color(MUT),
        );
        widgets::dense(ui, |ui| {
            egui::CollapsingHeader::new("Novedades de cada versión")
                .default_open(true)
                .show(ui, |ui| {
                    static SECS: std::sync::OnceLock<Vec<(String, &'static str)>> =
                        std::sync::OnceLock::new();
                    let secs = SECS.get_or_init(|| changelog_sections(CHANGELOG));
                    for (i, (title, body)) in secs.iter().enumerate() {
                        egui::CollapsingHeader::new(title.as_str())
                            .default_open(i == 0)
                            .show(ui, |ui| markdown_lines(ui, body));
                    }
                });
            egui::CollapsingHeader::new("Licencias")
                .default_open(false)
                .show(ui, |ui| {
                    markdown_lines(
                        ui,
                        THIRD_PARTY.trim_start_matches("# Licencias de terceros"),
                    );
                    egui::CollapsingHeader::new("Texto de la SIL Open Font License (Geist)")
                        .default_open(false)
                        .show(ui, |ui| markdown_lines(ui, GEIST_OFL));
                });
        });
    });
}

type DeviceList = Vec<(String, String)>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum DeviceKind {
    Serial,
    Video,
}

#[derive(Default)]
enum DeviceScan {
    #[default]
    Idle,
    Searching(std::thread::JoinHandle<DeviceList>),
    Ready(DeviceList),
    Failed,
}

/// Consultar los puertos o ejecutar FFmpeg puede tardar. Conserva también
/// una lista vacía hasta que el usuario solicite otra búsqueda.
#[derive(Default)]
pub struct DevicePicker {
    scan: DeviceScan,
    selected: String,
}

impl DevicePicker {
    fn start(&mut self, probe: fn() -> DeviceList) {
        self.scan = match std::thread::Builder::new()
            .name("cometa-devices".into())
            .spawn(probe)
        {
            Ok(worker) => DeviceScan::Searching(worker),
            Err(_) => DeviceScan::Failed,
        };
    }

    fn poll(&mut self, kind: DeviceKind) {
        if matches!(&self.scan, DeviceScan::Searching(worker) if worker.is_finished()) {
            let DeviceScan::Searching(worker) = std::mem::take(&mut self.scan) else {
                return;
            };
            self.scan = match worker.join() {
                Ok(items) => {
                    // Nunca sustituir una selección que acaba de desaparecer
                    // ni elegir el primer puerto de una lista con varios.
                    if kind == DeviceKind::Serial && self.selected.is_empty() && items.len() == 1 {
                        self.selected.clone_from(&items[0].0);
                    } else if !items.iter().any(|(id, _)| id == &self.selected) {
                        self.selected.clear();
                    }
                    DeviceScan::Ready(items)
                }
                Err(_) => DeviceScan::Failed,
            };
        }
    }

    fn selection(&self) -> Option<&str> {
        (matches!(self.scan, DeviceScan::Ready(_)) && !self.selected.is_empty())
            .then_some(self.selected.as_str())
    }

    fn show(&mut self, ui: &mut Ui, kind: DeviceKind) {
        let serial = kind == DeviceKind::Serial;
        let (id, prompt, empty, probe): (_, _, _, fn() -> DeviceList) = if serial {
            (
                "crsf_port",
                "Elige un puerto",
                "Sin puertos serie",
                cometa_core::drivers::crsf::candidates,
            )
        } else {
            (
                "capture_device",
                "Elige una capturadora",
                "Sin capturadoras",
                cometa_core::drivers::capture::candidates,
            )
        };
        if matches!(self.scan, DeviceScan::Idle) {
            self.start(probe);
        }
        self.poll(kind);
        ui.horizontal(|ui| {
            let width = ui.available_width() - 112.0 - ui.spacing().item_spacing.x;
            let (items, fallback): (&[(String, String)], _) = match &self.scan {
                DeviceScan::Ready(list) if list.is_empty() => (&[], empty),
                DeviceScan::Ready(list) => (list, prompt),
                DeviceScan::Failed => (&[], "Error de búsqueda"),
                _ => (&[], "Buscando…"),
            };
            let name = items.iter().find(|(key, _)| key == &self.selected).map_or(
                fallback,
                |(key, label)| {
                    if serial || label.is_empty() {
                        key
                    } else {
                        label
                    }
                },
            );
            ui.add_enabled_ui(!items.is_empty(), |ui| {
                egui::ComboBox::from_id_salt(id)
                    .selected_text(name)
                    .width(width)
                    .truncate()
                    .show_ui(ui, |ui| {
                        for (key, label) in items {
                            let text = if key == label || label.is_empty() {
                                key.clone()
                            } else {
                                format!("{key} · {label}")
                            };
                            ui.selectable_value(&mut self.selected, key.clone(), text);
                        }
                    });
            });
            if widgets::touch(
                ui,
                Vec2::new(112.0, CONTROL_H_SM),
                "Buscar",
                "",
                Kind::Normal,
                FONT_SMALL,
                0.0,
                !matches!(self.scan, DeviceScan::Searching(_)),
            )
            .clicked()
            {
                self.start(probe);
            }
        });
    }
}

/// Entrada HDMI-USB para el visor y la detección local.
fn settings_capture(app: &mut CometaApp, ui: &mut Ui) {
    if !cometa_core::drivers::capture::AVAILABLE {
        widgets::section(ui, "Capturadora HDMI", |ui| {
            ui.label(
                egui::RichText::new("Esta compilación necesita FFmpeg para abrir una capturadora.")
                    .font(proportional(FONT_SMALL))
                    .color(AMB),
            );
        });
        return;
    }
    widgets::section(ui, "Capturadora HDMI", |ui| {
        ui.label(
            egui::RichText::new(
                "Vídeo externo para el HUD y la detección. La capturadora USB introduce retardo. No uses esta vista para pilotar.",
            )
            .font(proportional(FONT_LABEL))
            .color(MUT),
        );
        app.capture_devices.show(ui, DeviceKind::Video);
        let on = app.capture.is_some();
        let (label, sub, kind) = if on {
            ("CERRAR VÍDEO EXTERNO", "vuelve al del dron", Kind::Ghost)
        } else {
            ("ABRIR VÍDEO EXTERNO", "capturadora USB", Kind::Normal)
        };
        if widgets::touch(
            ui,
            Vec2::new(ui.available_width(), CONTROL_H),
            label,
            sub,
            kind,
            12.0,
            0.0,
            on || app.capture_devices.selection().is_some(),
        )
        .clicked()
        {
            let dev = app
                .capture_devices
                .selection()
                .unwrap_or_default()
                .to_owned();
            app.toggle_capture(dev, !on);
        }
        if let Some(src) = &app.capture {
            let err = src.last_error();
            let txt = if err.is_empty() {
                format!("{} frames capturados", src.frames())
            } else {
                format!("sin señal · {err}")
            };
            ui.label(
                egui::RichText::new(txt)
                    .font(proportional(FONT_SMALL))
                    .color(if err.is_empty() { GRN } else { AMB }),
            );
        }
    });
}
/// Cada etiqueta permanece junto a sus opciones, incluso a 960 × 600.
fn elrs_choices<T: Copy + PartialEq>(
    ui: &mut Ui,
    label: &str,
    value: &mut T,
    options: &[(&str, T)],
) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            Vec2::new(132.0, CONTROL_H_SM),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.label(
                    egui::RichText::new(label)
                        .font(medium(FONT_CAPTION))
                        .color(TXT),
                );
            },
        );
        let gap = ui.spacing().item_spacing.x;
        let width = (ui.available_width() + gap) / options.len() as f32 - gap;
        for &(name, choice) in options {
            let kind = if *value == choice {
                Kind::Selected
            } else {
                Kind::Ghost
            };
            if widgets::touch(
                ui,
                Vec2::new(width, CONTROL_H_SM),
                name,
                "",
                kind,
                11.0,
                0.0,
                true,
            )
            .clicked()
            {
                *value = choice;
            }
        }
    });
}

fn settings_elrs(app: &mut CometaApp, ui: &mut Ui) {
    widgets::section(ui, "Enlace ELRS (módulo CRSF)", |ui| {
        if app.is_elrs() {
            app.elrs_status(ui);
            return;
        }
        ui.label(
            egui::RichText::new(
                "ELRS experimental. El estado de SEGURO y el perfil quedan fijos al conectar.",
            )
            .font(proportional(FONT_LABEL))
            .color(MUT),
        );
        if !app.dry && app.demo.is_none() {
            ui.label(
                egui::RichText::new("SEGURO desactivado · El control se iniciará activo.")
                    .font(medium(FONT_SMALL))
                    .color(AMB),
            );
        }
        app.crsf_ports.show(ui, DeviceKind::Serial);
        elrs_choices(
            ui,
            "Canal ARM",
            &mut app.crsf_arm_channel,
            &[("CH5", 5), ("CH6", 6), ("CH7", 7), ("CH8", 8)],
        );
        elrs_choices(
            ui,
            "Velocidad (baudios)",
            &mut app.crsf_baud,
            &[
                ("400k", cometa_core::crsf::BAUD_DEFAULT),
                ("921k", cometa_core::crsf::BAUD_FAST),
            ],
        );
        let port = app.crsf_ports.selection();
        let enabled = port.is_some() && app.demo.is_none();
        if widgets::touch(
            ui,
            Vec2::new(ui.available_width(), CONTROL_H_LG),
            "CONECTAR ELRS",
            if app.demo.is_some() {
                "abre Cometa sin --demo para conectar"
            } else if enabled {
                "módulo CRSF por serie"
            } else {
                "selecciona un puerto serie"
            },
            Kind::Normal,
            12.0,
            0.0,
            enabled,
        )
        .clicked()
        {
            app.connect(ConnectKind::Crsf {
                port: port.unwrap_or_default().to_owned(),
                baud: app.crsf_baud,
                arm_channel: app.crsf_arm_channel,
            });
        }
    });
}

/// Hoja de atajos: hasta ahora solo existían como subtítulos sueltos en los
/// botones y en la tira del pie, así que había que memorizarlos. Una tabla
/// consultable, buscable desde el buscador de AJUSTES.
fn settings_shortcuts(app: &mut CometaApp, ui: &mut Ui) {
    widgets::section(ui, "Atajos de teclado", |ui| {
        if app.is_elrs() {
            ui.label(egui::RichText::new("ELRS · L mantiene el gas al mínimo hasta cerrar la sesión. P guarda una foto si hay vídeo externo.").font(medium(FONT_SMALL)).color(AMB));
        }
        ui.spacing_mut().interact_size.y = 20.0;
        ui.spacing_mut().item_spacing.y = SPACE_1;
        for (grupo, filas) in [
            (
                "Vuelo",
                [
                    ("T", "Despegar"),
                    ("L", "Aterrizar"),
                    ("F", "Aterrizar ya (mantener 1 s)"),
                    ("R", "Grabar / parar"),
                    ("P", "Foto"),
                    ("K", "Solicitar un fotograma clave"),
                ]
                .as_slice(),
            ),
            (
                "Vista",
                [
                    ("H", "Mostrar / ocultar horizonte y rumbo"),
                    ("M", "Abrir / cerrar el menú"),
                    ("Tab", "SPORT / NORMAL"),
                    ("F11", "Pantalla completa"),
                ]
                .as_slice(),
            ),
            (
                "Menú",
                [
                    ("F1…F7", "Abrir cada pestaña"),
                    ("Esc", "Cerrar menú o diálogo"),
                ]
                .as_slice(),
            ),
            (
                "Teclado sin mando",
                [
                    ("W / S", "Stick izquierdo · vertical"),
                    ("A / D", "Stick izquierdo · horizontal"),
                    ("Flechas", "Stick derecho"),
                    ("Q / E", "Gimbal"),
                ]
                .as_slice(),
            ),
            (
                "Cruceta del mando",
                [
                    ("↑ ↓", "Pestaña anterior / siguiente"),
                    ("←", "Cerrar el menú"),
                ]
                .as_slice(),
            ),
        ] {
            if app.is_elrs() && grupo == "Vuelo" {
                continue;
            }
            ui.label(
                egui::RichText::new(grupo)
                    .font(medium(FONT_CAPTION))
                    .color(TXT),
            );
            for (tecla, accion) in filas {
                if app.is_elrs() && matches!(*tecla, "Tab" | "Q / E") {
                    continue;
                }
                ui.horizontal(|ui| {
                    ui.add_sized(
                        Vec2::new(88.0, 20.0),
                        egui::Label::new(
                            egui::RichText::new(*tecla)
                                .font(mono_bold(FONT_SMALL))
                                .color(ACCENT),
                        ),
                    );
                    ui.label(
                        egui::RichText::new(*accion)
                            .font(proportional(FONT_SMALL))
                            .color(MUT),
                    );
                });
            }
            ui.add_space(space(1));
        }
    });
    // Sesión fusionada aquí: antes era otra sección con dos botones que
    // alargaba el scroll de AJUSTES sin aportar.
    widgets::section(ui, "Sesión", |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().interact_size.y = 18.0;
            if widgets::touch(
                ui,
                Vec2::new(160.0, CONTROL_H_LG),
                "SALIR DE COMETA",
                "",
                Kind::Danger,
                11.0,
                0.0,
                true,
            )
            .clicked()
            {
                app.request_exit();
            }
            if widgets::touch(
                ui,
                Vec2::new(160.0, CONTROL_H_LG),
                "CARPETA DE LOGS",
                "ajustes y registro",
                Kind::Normal,
                11.0,
                0.0,
                true,
            )
            .clicked()
            {
                app.open_config_dir();
            }
        });
    });
}

// ---------------------------------------------------------------------------
// REGISTRO
// ---------------------------------------------------------------------------

fn log(app: &mut CometaApp, ui: &mut Ui) {
    ui.horizontal(|ui| {
        let width = ui.available_width() - 100.0;
        widgets::text_field(ui, &mut app.log_query, "Buscar por hora o mensaje…", width);
        if widgets::touch(
            ui,
            Vec2::new(92.0, CONTROL_H),
            "Restablecer",
            "",
            Kind::Ghost,
            FONT_SMALL,
            0.0,
            !app.log_query.is_empty() || app.log_filter != LogFilter::All,
        )
        .clicked()
        {
            app.log_query.clear();
            app.log_filter = LogFilter::All;
        }
    });
    let query = fold(app.log_query.trim());
    // Fila de acciones (CONTROL_H) + 2 separaciones + margen del marco (2 × 6).
    let body_h = (ui.available_height()
        - (CONTROL_H + 2.0 * space(1) + 12.0 + 2.0 * ui.spacing().item_spacing.y))
        .max(120.0);
    let body = egui::Frame::new()
        .fill(G0)
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(egui::Margin::same(6));
    body.show(ui, |ui| {
        ui.set_min_height(body_h);
        ScrollArea::vertical()
            .stick_to_bottom(true)
            .auto_shrink([false, false])
            .max_height(body_h)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let mut lines = app
                    .log_lines
                    .iter()
                    .filter(|l| {
                        l.level >= app.log_filter.min_level()
                            && (query.is_empty()
                                || l.stamp.contains(&query)
                                || fold(&l.text).contains(&query))
                    })
                    .peekable();
                if lines.peek().is_none() {
                    ui.label(egui::RichText::new(if app.log_lines.is_empty() {
                        "La actividad de la sesión aparecerá aquí."
                    } else {
                        "Ningún mensaje coincide. Prueba otra búsqueda o restablece los filtros."
                    }).font(proportional(FONT_SMALL)).color(MUT));
                }
                for line in lines {
                    let color = match line.level {
                        cometa_core::logbuf::Level::Debug => MUT,
                        cometa_core::logbuf::Level::Info => TXT,
                        cometa_core::logbuf::Level::Warn => AMB,
                        _ => RED_HI,
                    };
                    let mut job = egui::text::LayoutJob::default();
                    job.wrap.max_width = ui.available_width();
                    job.append(
                        &format!("{}  ", line.stamp),
                        0.0,
                        egui::TextFormat::simple(mono(FONT_LABEL), MUT),
                    );
                    if line.level >= cometa_core::logbuf::Level::Warn {
                        job.append(
                            &format!("[{}] ", line.level.name()),
                            0.0,
                            egui::TextFormat::simple(mono_bold(FONT_LABEL), color),
                        );
                    }
                    job.append(
                        &crate::app::redact_home(&line.text),
                        0.0,
                        egui::TextFormat::simple(mono(FONT_SMALL), color),
                    );
                    ui.label(job);
                }
            });
    });
    ui.add_space(space(1));
    ui.horizontal(|ui| {
        let width = (ui.available_width() - 3.0 * ui.spacing().item_spacing.x) * 0.25;
        for (label, tip) in [
            (
                "COPIAR",
                "Copia el diagnóstico completo, sin aplicar filtros",
            ),
            (
                "GUARDAR",
                "Guarda el diagnóstico completo en un archivo de texto",
            ),
            ("CARPETA", "Abre la carpeta de ajustes y logs"),
            ("LIMPIAR", "Vacía la vista del registro"),
        ] {
            if widgets::touch(
                ui,
                Vec2::new(width, CONTROL_H),
                label,
                "",
                if label == "LIMPIAR" {
                    Kind::Ghost
                } else {
                    Kind::Normal
                },
                11.0,
                0.0,
                true,
            )
            .on_hover_text(tip)
            .clicked()
            {
                match label {
                    "COPIAR" => app.copy_log(ui.ctx()),
                    "GUARDAR" => app.save_diagnostics(),
                    "CARPETA" => app.open_config_dir(),
                    _ => app.clear_log(),
                }
            }
        }
    });
}

// ---------------------------------------------------------------------------
// REPLAY
// ---------------------------------------------------------------------------

fn replay(app: &mut CometaApp, ui: &mut Ui) {
    ui.horizontal(|ui| {
        if widgets::touch_icon(
            ui,
            Vec2::new(155.0, CONTROL_H),
            Some("replay"),
            "Abrir CSV…",
            "",
            if app.replay.is_some() {
                Kind::Normal
            } else {
                Kind::Primary
            },
            FONT_BODY,
            0.0,
            true,
        )
        .clicked()
        {
            app.pick_replay();
        }
        if let Some(view) = &app.replay {
            let xs = &view.data.ts;
            let duration = xs.last().unwrap_or(&0.0) - xs.first().unwrap_or(&0.0);
            let name_width = ui.available_width() - 96.0 - 2.0 * SPACE_2;
            ui.allocate_ui_with_layout(
                Vec2::new(name_width, CONTROL_H),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(name_width);
                    ui.spacing_mut().item_spacing.y = SPACE_1;
                    ui.add(
                        egui::Label::new(egui::RichText::new(&view.name).font(head(FONT_BODY)))
                            .truncate(),
                    )
                    .on_hover_text(&view.name);
                    ui.label(
                        egui::RichText::new(format!(
                            "{} · {} muestras",
                            cometa_core::telemetry::fmt_clock(Some(duration)),
                            xs.len()
                        ))
                        .font(mono(FONT_SMALL))
                        .color(MUT),
                    );
                },
            );
            if widgets::touch(
                ui,
                Vec2::new(96.0, CONTROL_H),
                "Cerrar CSV",
                "",
                Kind::Ghost,
                FONT_SMALL,
                0.0,
                true,
            )
            .clicked()
            {
                app.replay = None;
            }
        } else {
            ui.label(
                egui::RichText::new("Abre la telemetría de un vuelo para ver las gráficas.")
                    .font(proportional(FONT_SMALL))
                    .color(MUT),
            );
        }
    });
    ui.add_space(SPACE_1);
    // Las gráficas son opcionales: sin CSV la pestaña NO puede quedar muda ni
    // esconder los avistamientos (que no dependen de ningún fichero).
    match app.replay.as_ref() {
        None => {}
        Some(view) if view.data.is_empty() => {
            ui.label(
                egui::RichText::new("El CSV está vacío o no tiene el formato esperado.")
                    .font(proportional(FONT_SMALL))
                    .color(RED_HI),
            );
        }
        Some(view) => {
            let data = &view.data;
            let xs = &data.ts;
            plot_series(ui, "replay_alt", "Altitud (m)", xs, &data.alt_m);
            plot_series(ui, "replay_batt", "Batería (%)", xs, &data.batt_soc);
            plot_series(ui, "replay_link", "Enlace (ms)", xs, &data.link_age_ms);
        }
    }
    ui.add_space(space(2));
    // Vuelos guardados y avistamientos: se revisan aquí, con el vuelo. Antes
    // los avistamientos colgaban de FAUNA (volar, no archivar) y los vuelos
    // solo se podían ver saliendo al explorador del sistema.
    // El hueco sobrante se reparte entre los dos paneles en vez de dejar una
    // franja muerta fija: en 1024×768 sobraba casi media pantalla entre ellos.
    let restante = ui.available_height() - SPACE_2;
    let alto = (restante / 2.0 - 56.0).max(96.0);
    flights_panel(app, ui, alto);
    ui.add_space(space(2));
    sightings_panel(app, ui, alto);
}

fn series_range(ys: &[f64]) -> Option<(f64, f64)> {
    let mut values = ys.iter().copied().filter(|y| y.is_finite());
    let first = values.next()?;
    Some(values.fold((first, first), |(lo, hi), y| (lo.min(y), hi.max(y))))
}

fn plot_series(ui: &mut Ui, id: &str, title: &str, xs: &[f64], ys: &[f64]) {
    let Some((lo, hi)) = series_range(ys) else {
        ui.label(egui::RichText::new(format!("{title} · sin datos")).color(MUT));
        return;
    };
    let t0 = xs.first().copied().unwrap_or(0.0);
    let points: Vec<[f64; 2]> = xs
        .iter()
        .zip(ys)
        .filter(|(x, y)| x.is_finite() && y.is_finite())
        .map(|(x, y)| [x - t0, *y])
        .collect();
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = 18.0;
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(title)
                    .font(head(FONT_CAPTION))
                    .color(TXT),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(format!("máx {hi:.1} · mín {lo:.1}"))
                        .font(mono(FONT_LABEL))
                        .color(MUT),
                );
            });
        });
    });
    egui_plot::Plot::new(id)
        .height(if ui.available_width() < 580.0 {
            103.0
        } else {
            124.0
        })
        .link_cursor(ui.scope_id().with("replay_time"), [true, false])
        .x_axis_formatter(|tick, _| format!("{:.0} s", tick.value))
        .allow_drag(false)
        .allow_zoom(false)
        .allow_scroll(false)
        .show_axes([true, true])
        .show(ui, |plot_ui| {
            plot_ui.line(egui_plot::Line::new(title, points).color(ACCENT).width(1.8));
        });
    ui.add_space(space(1));
}

// ---------------------------------------------------------------------------
// MANDO
// ---------------------------------------------------------------------------

/// Refleja la asignación del enlace: en modo 1 CRSF intercambia los
/// canales verticales y el enlace Wi-Fi intercambia ambos sticks.
fn stick_labels(mode: u8, method: &str) -> (&'static str, &'static str) {
    match (mode, method) {
        (1, "crsf") => ("cabeceo ↕ · guiñada ↔", "gas ↕ · alabeo ↔"),
        (1, _) => ("cabeceo ↕ · alabeo ↔", "gas ↕ · guiñada ↔"),
        _ => ("gas ↕ · guiñada ↔", "cabeceo ↕ · alabeo ↔"),
    }
}

fn pad(app: &mut CometaApp, ui: &mut Ui) {
    let reading = app.pad_reading;
    let slot = reading.and_then(|p| p.slot);
    let other_slots: Vec<u8> = app
        .controller
        .gamepad
        .other_slots()
        .into_iter()
        .map(|(s, _)| s)
        .collect();
    ui.label(
        egui::RichText::new(match (reading, slot) {
            (Some(_), Some(slot)) => format!("Mando conectado · XInput {slot}"),
            (Some(_), None) => "Mando conectado".to_string(),
            (None, _) => "Sin mando".to_string(),
        })
        .font(head(FONT_BODY))
        .color(if reading.is_some() { GRN } else { AMB }),
    );
    widgets::dense(ui, |ui| {
        egui::CollapsingHeader::new("Diagnóstico")
        .default_open(false)
        .show(ui, |ui| {
        if !other_slots.is_empty() {
            ui.label(
                egui::RichText::new(format::pad_diagnostics(slot, &other_slots, &app.pad_hogs))
                    .font(mono(FONT_LABEL))
                    .color(MUT),
            );
        }
        if cfg!(windows) {
            ui.label(
                egui::RichText::new(format!(
                    "Legion HID: {} · movimiento reciente: {}",
                    cometa_core::legion_hid::status_text(),
                    if cometa_core::legion_hid::moved_recently(1.0) {
                        "sí"
                    } else {
                        "no"
                    }
                ))
                .font(mono(FONT_LABEL))
                .color(MUT),
            );
        }
        if let Some(p) = reading {
            ui.label(
                egui::RichText::new(format!(
                    "paquete {} · LT {:.2} · RT {:.2} · botones {:#06x}",
                    p.packet, p.lt, p.rt, p.buttons
                ))
                .font(mono(FONT_LABEL))
                .color(MUT),
            );
        }
        if let Some(snap) = app.controller.snapshot() {
            let [r, pch, t, y] = snap.last_sticks;
            ui.label(
                egui::RichText::new(format!(
                    "SALIDA · roll {r} · pitch {pch} · gas {t} · yaw {y}\n{} {:.0} % · expo {:.0} % · MODO {} · {}",
                    if snap.sport_mode { "SPORT" } else { "NORMAL" },
                    snap.gain * 100.0,
                    app.settings.expo * 100.0,
                    app.settings.mode,
                    if snap.awaiting_neutral {
                        "NEUTRO REQUERIDO"
                    } else {
                        "NEUTRO CORRECTO"
                    }
                ))
                .font(mono(FONT_LABEL))
                .color(MUT),
            );
        }
        });
    });
    if app
        .controller
        .snapshot()
        .is_some_and(|snap| snap.awaiting_neutral)
    {
        ui.label(
            egui::RichText::new("NEUTRO REQUERIDO: devuelve los sticks al centro.")
                .font(mono(FONT_LABEL))
                .color(AMB),
        );
    }
    // Sin mando no hay rejilla que dibujar: se muestra la guía como lista. Antes
    // se reservaba una caja de 185 px con cuatro renglones centrados dentro, y
    // en 960x600 se comía media pantalla para no decir nada más.
    if reading.is_none() {
        widgets::dense(ui, |ui| {
            egui::CollapsingHeader::new("Cómo conectar el mando")
            .default_open(true)
            .show(ui, |ui| {
                for line in [
                    "Mandos acoplados o encendidos (Legion L/R, 3 s); luz en verde fijo.",
                    "Modo X-input: mantén Legion L + RB 1 s; interruptor FPS del mando derecho en OFF.",
                    "Mientras tanto: teclado (W/S A/D, flechas).",
                ] {
                    widgets::dense(ui, |ui| {
                        ui.label(
                            egui::RichText::new(line)
                                .font(proportional(FONT_CAPTION))
                                .color(MUT),
                        );
                    });
                }
            });
        });
    }
    // Rejilla de prueba en vivo (solo con mando leído).
    let w = ui.available_width();
    // El contenido de la rejilla escala con k (hasta 1.4): el alto debe escalar
    // igual o los botones se salen del recuadro en panel ancho.
    let k_pre = (w / 440.0).min(1.4);
    let h = 290.0 * k_pre;
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(w, if reading.is_some() { h } else { 0.0 }),
        Sense::hover(),
    );
    let painter = ui.painter_at(rect);
    if reading.is_some() {
        painter.rect(
            rect,
            CornerRadius::same(RADIUS),
            G0,
            Stroke::new(1.0, G2),
            StrokeKind::Inside,
        );
    }
    let k = k_pre;
    if let Some(p) = reading {
        let dz = app.settings.deadzone as f32;
        let r = 70.0 * k;
        for (i, (sx, sy, name)) in [
            (p.lx as f32, p.ly as f32, "IZQ."),
            (p.rx as f32, p.ry as f32, "DER."),
        ]
        .into_iter()
        .enumerate()
        {
            let cx = rect.left() + (95.0 + i as f32 * 190.0) * k;
            let cy = rect.top() + 105.0 * k;
            painter.circle_stroke(Pos2::new(cx, cy), r, Stroke::new(2.0, G2));
            painter.line_segment(
                [Pos2::new(cx - r, cy), Pos2::new(cx + r, cy)],
                Stroke::new(1.0, G2),
            );
            painter.line_segment(
                [Pos2::new(cx, cy - r), Pos2::new(cx, cy + r)],
                Stroke::new(1.0, G2),
            );
            painter.rect_stroke(
                Rect::from_center_size(Pos2::new(cx, cy), Vec2::splat(2.0 * dz * r)),
                CornerRadius::ZERO,
                Stroke::new(1.0, DIM),
                StrokeKind::Inside,
            );
            let live = sx.abs() > dz || sy.abs() > dz;
            let px = cx + sx * r;
            let py = cy - sy * r;
            painter.circle_filled(Pos2::new(px, py), 9.0, if live { ACCENT } else { MUT });
            painter.text(
                Pos2::new(cx, cy + r + 14.0),
                Align2::CENTER_CENTER,
                format!("{name}  x {sx:+.2}  y {sy:+.2}"),
                mono(FONT_LABEL),
                TXT,
            );
        }
        for (i, (val, name)) in [(p.lt, "LT"), (p.rt, "RT")].into_iter().enumerate() {
            let x0 = rect.left() + (392.0 + i as f32 * 26.0) * k;
            let top = rect.top() + 35.0 * k;
            let bottom = rect.top() + 175.0 * k;
            painter.rect_stroke(
                Rect::from_min_max(Pos2::new(x0, top), Pos2::new(x0 + 16.0 * k, bottom)),
                CornerRadius::ZERO,
                Stroke::new(1.0, G2),
                StrokeKind::Inside,
            );
            let filled = (bottom - top) * val as f32;
            painter.rect_filled(
                Rect::from_min_max(
                    Pos2::new(x0, bottom - filled),
                    Pos2::new(x0 + 16.0 * k, bottom),
                ),
                CornerRadius::ZERO,
                ACCENT,
            );
            painter.text(
                Pos2::new(x0 + 8.0 * k, bottom + 12.0 * k),
                Align2::CENTER_CENTER,
                name,
                mono(FONT_LABEL),
                TXT,
            );
        }
        for (i, (mask, name)) in BUTTON_NAMES.iter().enumerate() {
            let on = p.buttons & mask != 0;
            let x = rect.left() + (10.0 + (i % 7) as f32 * 60.0) * k;
            let y = rect.top() + (206.0 + (i / 7) as f32 * 24.0) * k;
            let br = Rect::from_min_size(Pos2::new(x, y), Vec2::new(54.0 * k, 18.0 * k));
            painter.rect(
                br,
                CornerRadius::same(RADIUS_SM), // tecla del mando, compacta a propósito
                if on { ACCENT_BG } else { G1 },
                Stroke::new(1.0, if on { ACCENT } else { G2 }),
                StrokeKind::Inside,
            );
            painter.text(
                br.center(),
                Align2::CENTER_CENTER,
                *name,
                mono_bold(FONT_LABEL),
                if on { ACCENT } else { MUT },
            );
        }
        ui.add_space(SPACE_3);
        ui.horizontal(|ui| {
            if widgets::touch(
                ui,
                Vec2::new(170.0, CONTROL_H_LG),
                "PROBAR VIBRACIÓN",
                "",
                Kind::Ghost,
                11.0,
                0.0,
                true,
            )
            .clicked()
            {
                app.controller.gamepad.rumble(0.8, 300);
            }
        });
    }
    if cfg!(windows) {
        let hogs = app.pad_hogs.clone();
        if !hogs.is_empty() {
            ui.add_space(space(1));
            egui::Frame::new()
                .fill(AMB_BG)
                .stroke(Stroke::new(1.0, AMB_LINE))
                .corner_radius(CornerRadius::same(RADIUS))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "{} está abierto y puede quedarse el mando (Steam Input). \
                             Ciérralo para que XInput llegue a Cometa.",
                            hogs.join(", ")
                        ))
                        .font(proportional(FONT_SMALL))
                        .color(AMB),
                    );
                    if widgets::touch(
                        ui,
                        Vec2::new(170.0, CONTROL_H_LG),
                        "CERRAR STEAM",
                        "devuelve el mando",
                        Kind::Warn,
                        12.0,
                        0.0,
                        true,
                    )
                    .clicked()
                    {
                        app.confirm_steam();
                    }
                });
        }
    }
    ui.add_space(SPACE_3);
    let mode = if app.is_elrs() {
        app.controller
            .shared()
            .map(|shared| lock(&shared.controls).control_mode)
            .unwrap_or(app.settings.mode)
    } else {
        app.settings.mode
    };
    let (left, right) = stick_labels(mode, &app.snapshot.method);
    widgets::section(ui, &format!("Asignación · Modo {mode}"), |ui| {
        let entries = [
            ("Stick izq.", left),
            ("Stick der.", right),
            ("LT / LB", "gimbal abajo"),
            ("RT / RB", "gimbal arriba"),
            ("Y", "despegar"),
            ("B", "aterrizar"),
            ("Botón Vista", "aterrizar ya (mantener 1 s)"),
            ("Botón Menú", "modo sport"),
            ("A", "foto"),
            ("X", "grabar vídeo"),
            ("Cruceta ↑/↓", "cambiar de pestaña"),
        ];
        let entries = if app.is_elrs() {
            &entries[..2]
        } else {
            &entries[..]
        };
        let cols = if ui.available_width() > 560.0 { 4 } else { 2 };
        ui.spacing_mut().interact_size.y = 18.0;
        egui::Grid::new("mando_map")
            .num_columns(cols)
            .spacing([12.0, 3.0])
            .show(ui, |ui| {
                for (i, (key, action)) in entries.iter().enumerate() {
                    ui.label(
                        egui::RichText::new(*key)
                            .font(mono_bold(FONT_LABEL))
                            .color(TXT),
                    );
                    ui.label(
                        egui::RichText::new(*action)
                            .font(proportional(FONT_LABEL))
                            .color(MUT),
                    );
                    if (i + 1) % (cols / 2) == 0 {
                        ui.end_row();
                    }
                }
            });
        ui.add_space(space(1));
        ui.label(
            egui::RichText::new(
                "En SEGURO los sticks no se envían al dron. Botones traseros de la Legion \
                 (Y1–Y3, M2, M3) y la rueda no llegan por XInput: asígnalos a teclas en \
                 Legion Space.",
            )
            .font(proportional(FONT_LABEL))
            .color(MUT),
        );
    });
}

/// Carga un CSV en la vista de replay (ruta elegida con rfd).
pub fn load_replay(path: &std::path::Path) -> Option<ReplayView> {
    let data = load_csv(path);
    if data.is_empty() {
        return None;
    }
    Some(ReplayView {
        name: path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        data,
    })
}

/// La foto de la sesión, si la hay, para el fallback del botón FOTO.
pub fn _photo_fallback(frame: Option<&RgbFrame>) -> Option<RgbFrame> {
    frame.cloned()
}

/// FAUNA: detección YOLO experimental y avistamientos guardados en la sesión.
fn fauna(app: &mut CometaApp, ui: &mut Ui) {
    widgets::section(ui, "Detección", |ui| {
        if let Some(on) = widgets::switch(
            ui,
            "Activar detección",
            "Analiza cada frame del vídeo con los modelos elegidos",
            app.settings.detect,
        ) {
            app.edit_settings(|s| s.detect = on);
            if let Some(det) = &app.detection {
                det.apply(on, app.settings.detect_conf);
            }
            if on {
                app.toast("YOLO experimental: revisa cada aviso", Tone::Warn);
            }
        }
        if let Some(v) = widgets::switch(
            ui,
            "Vibración al avistar",
            "El mando vibra cuando se confirma un avistamiento",
            app.settings.detect_vibration,
        ) {
            app.edit_settings(|s| s.detect_vibration = v);
        }
        let cat = cometa_core::detect::Catalog::cached();
        // Selección MÚLTIPLE: varios modelos suman cajas en el mismo lienzo.
        let activos: Vec<String> = {
            let mut v = app.settings.vision_models.clone();
            if v.is_empty() {
                v.push(app.settings.fauna_model_id.clone());
            }
            v
        };
        ui.add_space(space(1));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().interact_size.y = 18.0;
            if let Some(det) = &app.detection {
                let reason = det.unavailable_reason();
                let estado = if !app.settings.detect {
                    "apagada".to_string()
                } else if app.demo.is_some() {
                    "detección simulada".to_string()
                } else if !reason.is_empty() {
                    format!("no disponible: {reason}")
                } else {
                    let (_, ts, fps) = det.latest();
                    if ts > 0.0 {
                        format!("activa · {fps:.1} por segundo")
                    } else {
                        "activa · esperando vídeo".into()
                    }
                };
                let nombres: Vec<&str> = cat
                    .models
                    .iter()
                    .filter(|d| activos.contains(&d.spec.id))
                    .map(|d| d.spec.display_name.as_str())
                    .collect();
                let modelos = if nombres.is_empty() || app.demo.is_some() {
                    String::new()
                } else {
                    format!("{} · ", nombres.join(" + "))
                };
                widgets::chip(
                    ui,
                    &format!("{estado} · {modelos}umbral {:.2}", app.settings.detect_conf),
                    if app.settings.detect && reason.is_empty() {
                        Tone::Ok
                    } else {
                        Tone::Quiet
                    },
                    24.0,
                    mono(FONT_SMALL),
                );
            }
            if app.settings.detect {
                widgets::chip(ui, "experimental", Tone::Warn, 24.0, mono(FONT_SMALL));
            }
            if widgets::touch(
                ui,
                Vec2::new(200.0, CONTROL_H),
                "MARCAR AVISTAMIENTO",
                "foto del frame actual",
                Kind::Normal,
                12.0,
                0.0,
                app.last_rgb.is_some(),
            )
            .on_disabled_hover_text("sin vídeo")
            .clicked()
            {
                app.mark_sighting();
            }
        });
        ui.add_space(space(1));
        // MODO primero (qué busca), motor detrás.
        ui.label(
            egui::RichText::new("Qué debe detectar")
                .font(medium(FONT_CAPTION))
                .color(TXT),
        );
        let modos: Vec<(String, cometa_core::detect::DetectMode)> =
            cometa_core::detect::DetectMode::ALL
                .into_iter()
                .map(|m| (m.label().to_string(), m))
                .collect();
        if let Some(m) = widgets::segmented_sized(
            ui,
            &modos,
            app.settings.detect_mode,
            (ui.available_width() - 2.0 * SPACE_2) / 3.0,
            CONTROL_H,
        ) {
            app.edit_settings(|st| st.detect_mode = m);
            // El modo elige el motor por defecto, pero solo si el suyo está.
            if let Some(d) = cat.by_id(m.default_model()).filter(|d| d.is_available()) {
                app.set_detector_spec(d.spec.clone(), d.path.clone());
            }
        }
        ui.label(
            egui::RichText::new(app.settings.detect_mode.hint())
                .font(proportional(FONT_LABEL))
                .color(MUT),
        );
        ui.add_space(space(1));

        ui.label(
            egui::RichText::new("Motor de detección")
                .font(medium(FONT_CAPTION))
                .color(TXT),
        );
        let mut elegidos = activos.clone();
        let mut cambio = false;
        // Último modelo pulsado: su detalle va en una línea bajo las tarjetas.
        let detail_id = ui.make_persistent_id("vision_detail_model");
        let mut detalle: String = ui
            .data(|d| d.get_temp(detail_id))
            .unwrap_or_else(|| activos.first().cloned().unwrap_or_default());
        let cols = if ui.available_width() >= 610.0 {
            3.0
        } else {
            2.0
        };
        let model_w = (ui.available_width() - (cols - 1.0) * SPACE_2) / cols;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().interact_size.y = CONTROL_H;
            for d in &cat.models {
                let sel = activos.contains(&d.spec.id);
                let kind = if sel { Kind::Selected } else { Kind::Normal };
                let sub = if d.is_available() {
                    format!(
                        "{} · {}px · {} clases",
                        d.spec.task.label(),
                        d.spec.imgsz,
                        d.spec.classes.len()
                    )
                } else {
                    d.available.reason()
                };
                // Marca visible de selección, no solo el color.
                let titulo = if sel {
                    format!("✓ {}", d.spec.display_name)
                } else {
                    d.spec.display_name.clone()
                };
                let resp = widgets::touch(
                    ui,
                    Vec2::new(model_w, CONTROL_H),
                    &titulo,
                    &sub,
                    kind,
                    FONT_SMALL,
                    0.0,
                    d.is_available(),
                );
                if resp.hovered() || resp.clicked() {
                    detalle = d.spec.id.clone();
                }
                if resp.clicked() && d.is_available() {
                    if sel {
                        elegidos.retain(|id| *id != d.spec.id);
                    } else {
                        elegidos.push(d.spec.id.clone());
                    }
                    cambio = true;
                }
            }
        });
        ui.data_mut(|d| d.insert_temp(detail_id, detalle.clone()));
        if let Some(d) = cat.models.iter().find(|d| d.spec.id == detalle) {
            let texto = if d.is_available() {
                format!(
                    "{} · licencia {} · {}",
                    d.spec.classes.join(", "),
                    d.spec.license.as_deref().unwrap_or("sin licencia"),
                    d.spec.file
                )
            } else {
                d.available.reason()
            };
            ui.add(
                egui::Label::new(
                    egui::RichText::new(texto)
                        .font(proportional(FONT_LABEL))
                        .color(MUT),
                )
                .truncate(),
            );
        }
        if cambio {
            // Sin ninguno marcado, se cae al modelo del modo: la visión
            // nunca se queda sin motor por desmarcar todo.
            if elegidos.is_empty() {
                elegidos.push(app.settings.detect_mode.default_model().to_string());
            }
            let specs: Vec<_> = cat
                .models
                .iter()
                .filter(|d| d.is_available() && elegidos.contains(&d.spec.id))
                .map(|d| (d.spec.clone(), d.path.clone()))
                .collect();
            let ids: Vec<String> = elegidos;
            app.set_vision_models(&ids, specs);
        }
        // Coste explícito: dos motores en una GPU no suman FPS.
        let disponibles = cat.models.iter().filter(|d| d.is_available()).count();
        if disponibles == 0 {
            ui.label(egui::RichText::new(if app.demo.is_some() {
                "La demo genera detecciones simuladas. Para analizar vídeo real, instala un modelo ONNX."
            } else {
                "El catálogo no ha encontrado modelos disponibles. Comprueba los archivos ONNX y sus dependencias."
            }).font(proportional(FONT_SMALL)).color(MUT));
            ui.hyperlink_to(
                "Guía de instalación de modelos",
                "https://github.com/josete734/cometa/blob/main/docs/vision.md",
            );
        } else if disponibles > 1 {
            ui.label(
                egui::RichText::new(format!(
                    "Con {disponibles} motores el análisis se reparte: en esta GPU no \
                     hay más análisis por segundo, solo menos de cada uno."
                ))
                .font(proportional(FONT_LABEL))
                .color(MUT),
            );
        }
        egui::CollapsingHeader::new("Avanzado · umbral")
            .default_open(false)
            .show(ui, |ui| {
                if !cat.warning.is_empty() {
                    ui.label(
                        egui::RichText::new(&cat.warning)
                            .font(proportional(FONT_LABEL))
                            .color(AMB),
                    );
                }
                if let Some(conf) = widgets::stepper(
                    ui,
                    "Umbral",
                    "Confianza mínima para contar una detección",
                    app.settings.detect_conf,
                    0.05,
                    0.95,
                    0.05,
                    &|v| format!("{v:.2}"),
                ) {
                    app.edit_settings(|s| s.detect_conf = conf);
                    if let Some(det) = &app.detection {
                        det.apply(app.settings.detect, conf);
                    }
                }
            });
        // Leyenda por clase: el mismo color que el overlay del vídeo.
        let clases = cometa_core::detect::DetectorClasses::current();
        if app.settings.detect && !clases.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().interact_size.y = 18.0;
                ui.label(
                    egui::RichText::new("Detecciones")
                        .font(proportional(FONT_LABEL))
                        .color(MUT),
                );
                for c in clases.iter() {
                    if !app.settings.detect_mode.shows(c) {
                        continue;
                    }
                    let (color, nombre) = match c.to_lowercase().as_str() {
                        "persona" | "person" => (ACCENT, c.as_str()),
                        "animal" | "copa" => (GRN, c.as_str()),
                        "fuego" | "fire" => (RED_HI, c.as_str()),
                        "humo" | "smoke" => (AMB, c.as_str()),
                        "vehiculo" | "vehicle" | "car" | "coche" => (TXT, "vehículo"),
                        _ => (MUT, c.as_str()),
                    };
                    ui.label(
                        egui::RichText::new(format!("● {nombre}"))
                            .font(mono(FONT_LABEL))
                            .color(color),
                    );
                }
            });
            let ocultas: Vec<&String> = clases
                .iter()
                .filter(|c| !app.settings.detect_mode.shows(c))
                .collect();
            if !ocultas.is_empty() {
                ui.label(
                    egui::RichText::new(format!(
                        "El modelo también detecta {}: no se muestran en este modo",
                        ocultas
                            .iter()
                            .map(|c| c.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    ))
                    .font(proportional(FONT_LABEL))
                    .color(DIM),
                );
            }
        }
    });
}

fn settings_assistant(app: &mut CometaApp, ui: &mut Ui) {
    let s = app.settings.clone();
    widgets::section(ui, "Proveedor y modelo", |ui| {
        use cometa_core::settings::LlmProvider;
        ui.label(
            egui::RichText::new("En este equipo")
                .font(medium(FONT_BODY))
                .color(TXT),
        );
        let local = [(LlmProvider::Ollama.label().to_string(), LlmProvider::Ollama)];
        let width = (ui.available_width() - SPACE_2) * 0.5;
        let mut pick = widgets::segmented_sized(ui, &local, s.llm_provider, width, CONTROL_H);
        ui.label(
            egui::RichText::new("Servicios externos")
                .font(medium(FONT_BODY))
                .color(TXT),
        );
        ui.label(egui::RichText::new("Al enviar una pregunta compartes telemetría, ubicación aproximada, avistamientos y datos del último informe con el proveedor.").font(proportional(FONT_SMALL)).color(MUT));
        let remote: Vec<_> = LlmProvider::ALL
            .into_iter()
            .filter(|p| p.uses_network())
            .map(|p| (p.label().to_string(), p))
            .collect();
        let remote_width = if ui.available_width() >= 624.0 {
            (ui.available_width() - 3.0 * SPACE_2) * 0.25
        } else {
            width
        };
        if let Some(provider) =
            widgets::segmented_sized(ui, &remote, s.llm_provider, remote_width, CONTROL_H)
        {
            pick = Some(provider);
        }
        if let Some(provider) = pick {
            if provider != s.llm_provider {
                app.edit_settings(|st| {
                    st.llm_provider = provider;
                    st.llm_model.clear(); // modelo de otro proveedor no vale
                });
                app.llm_model_input.clear();
                app.llm_model_synced_for = Some(provider);
                app.llm_key_input.clear();
                app.llm_key_saved_flash = None;
                *lock(&app.llm_models.error) = None;
                // La lista del proveedor anterior no puede seguir ofreciéndose.
                lock(&app.llm_models.models).clear();
                *lock(&app.llm_models.fetched_for) = None;
            }
        }
        if let cometa_core::settings::LlmProvider::None = s.llm_provider {
            ui.label(
                egui::RichText::new(
                    "Ollama funciona sin clave. Los servicios externos requieren una clave de API.",
                )
                .font(proportional(FONT_LABEL))
                .color(MUT),
            );
            return;
        }
        // Modelo: dropdown con el listado remoto (GET /models) + fallback
        // manual. Si el listado falla, el input libre sigue funcionando.
        let models = lock(&app.llm_models.models).clone();
        let models_err = lock(&app.llm_models.error).clone();
        let models_loading = app
            .llm_models
            .loading
            .load(std::sync::atomic::Ordering::Relaxed);
        // Al entrar a la pestaña o cambiar de proveedor: listar en un hilo.
        app.llm_models
            .ensure_fetched(s.llm_provider, &s.llm_api_key_env);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().interact_size.y = 18.0;
            ui.label(
                egui::RichText::new("MODELO")
                    .font(proportional(FONT_LABEL))
                    .color(MUT),
            );
            if models_loading {
                ui.label(
                    egui::RichText::new("· listando modelos…")
                        .font(proportional(FONT_SMALL))
                        .color(MUT),
                );
            } else if !models.is_empty() {
                let current = s.llm_model.clone();
                let mut sel = models.iter().position(|m| *m == current);
                egui::ComboBox::from_id_salt("llm_model_remote")
                    .selected_text(if current.is_empty() {
                        "elige un modelo…"
                    } else {
                        &current
                    })
                    .width(260.0)
                    .show_ui(ui, |ui| {
                        for m in &models {
                            ui.selectable_value(&mut sel, models.iter().position(|x| x == m), m);
                        }
                    });
                if let Some(i) = sel {
                    if let Some(m) = models.get(i) {
                        if *m != s.llm_model {
                            let m = m.clone();
                            app.llm_model_input.clone_from(&m);
                            app.edit_settings(|st| st.llm_model = m);
                        }
                    }
                }
            }
            if widgets::touch(
                ui,
                Vec2::new(120.0, CONTROL_H_SM),
                "RECARGAR",
                "",
                Kind::Ghost,
                10.0,
                0.0,
                !models_loading,
            )
            .clicked()
            {
                app.llm_models.refetch(s.llm_provider, &s.llm_api_key_env);
            }
        });
        if let Some(e) = &models_err {
            ui.label(
                egui::RichText::new(format!(
                    "No se pudo listar ({e}). Escribe el modelo a mano."
                ))
                .font(proportional(FONT_SMALL))
                .color(AMB),
            );
        }
        // Fallback manual: sigue operativo siempre (p. ej. modelo nuevo aún
        // no listado, o listado caído).
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("MANUAL")
                    .font(proportional(FONT_LABEL))
                    .color(MUT),
            );
            // Buffer en app state: un `settings.clone()` por frame reseteaba el
            // texto en cada frame y el usuario no podía escribir (bug raíz).
            // Sincroniza el buffer SOLO al entrar o cambiar de proveedor: con
            // `if is_empty()` el texto viejo reaparecía en cada frame al borrar.
            if app.llm_model_synced_for != Some(s.llm_provider) {
                app.llm_model_input = s.llm_model.clone();
                app.llm_model_synced_for = Some(s.llm_provider);
            }
            let hint = match s.llm_provider {
                cometa_core::settings::LlmProvider::Openai => "gpt-5.5",
                cometa_core::settings::LlmProvider::Anthropic => "claude-sonnet-4-5",
                cometa_core::settings::LlmProvider::Ollama => "llama4",
                _ => "escribe el id del modelo",
            };
            let resp =
                widgets::text_field_ex(ui, &mut app.llm_model_input, hint, 260.0, true, false);
            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (resp.lost_focus() || (enter && resp.has_focus()))
                && app.llm_model_input.trim() != s.llm_model
            {
                let m = app.llm_model_input.trim().to_string();
                app.edit_settings(|st| st.llm_model = m);
            }
        });
        // API KEY del proveedor: campo password → fichero 0600 en la carpeta
        // local (pegas una vez; la app la usa desde ahí). La env var queda como
        // override para scripting. Nada de la clave va a settings.json ni al repo.
        if cometa_core::llm::provider_needs_key(s.llm_provider) {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("API KEY")
                        .font(proportional(FONT_LABEL))
                        .color(MUT),
                );
                // El buffer vive en el App state: escribir el TextEdit sobre una
                // copia local lo reseteaba cada frame (misma clase de bug que el
                // modelo). Aquí se edita app.llm_key_input directamente.
                let key_hint = match s.llm_provider {
                    cometa_core::settings::LlmProvider::Qdiv0 => "pega tu API key de QDivZero",
                    cometa_core::settings::LlmProvider::Nan => "pega tu API key de NaN builders",
                    _ => "pega tu API key",
                };
                let resp = widgets::text_field_ex(
                    ui,
                    &mut app.llm_key_input,
                    key_hint,
                    (ui.available_width() - 118.0).max(100.0),
                    true,
                    true,
                );
                // NUNCA guardar en `changed()`: eso borraba el campo en cada
                // tecla y el usuario no podía escribir (bug real 8-dic). Se
                // guarda al pulsar Enter, al salir del campo con texto, o con
                // el botón GUARDAR.
                let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                let quiere_guardar = (!app.llm_key_input.trim().is_empty())
                    && (resp.lost_focus() || (enter && resp.has_focus()));
                let boton = widgets::touch(
                    ui,
                    Vec2::new(110.0, CONTROL_H_SM),
                    "GUARDAR",
                    "",
                    Kind::Primary,
                    10.0,
                    0.0,
                    !app.llm_key_input.trim().is_empty(),
                )
                .clicked();
                if quiere_guardar || boton {
                    let provider = s.llm_provider;
                    let k = app.llm_key_input.trim().to_string();
                    match cometa_core::llm::save_key_file(provider, &k) {
                        Ok(()) => {
                            app.llm_key_input.clear();
                            app.llm_key_saved_flash = Some(true);
                            app.llm_models.refetch(provider, &s.llm_api_key_env);
                        }
                        Err(e) => {
                            app.llm_key_saved_flash = Some(false);
                            app.toast(
                                format!("no se pudo guardar la clave: {e}"),
                                crate::theme::Tone::Danger,
                            );
                        }
                    }
                }
            });
            let ok = cometa_core::llm::has_key_file(s.llm_provider)
                || cometa_core::llm::provider_ready(s.llm_provider, &s.llm_api_key_env);
            // Solo se afirma que el campo está «más abajo» si de verdad lo está:
            // en el proveedor equivocado no hay campo y el texto mentía.
            let tiene_clave = ok || app.llm_key_saved_flash == Some(true);
            let msg = match (app.llm_key_saved_flash, ok) {
                (Some(true), _) => "Clave guardada. Elige el modelo para terminar.",
                (Some(false), _) => "No se pudo guardar la clave. Inténtalo otra vez.",
                (_, true) => "Clave lista (fichero local o variable de entorno).",
                (_, false) => "Pega la clave en el campo de arriba y pulsa GUARDAR.",
            };
            ui.label(
                egui::RichText::new(msg)
                    .font(proportional(FONT_SMALL))
                    .color(if tiene_clave { GRN } else { AMB }),
            );
            if tiene_clave && s.llm_model.trim().is_empty() {
                ui.label(
                    egui::RichText::new("Falta elegir el modelo: es el último paso.")
                        .font(proportional(FONT_LABEL))
                        .color(AMB),
                );
            }
        } else if s.llm_provider == cometa_core::settings::LlmProvider::Ollama {
            ui.label(
                egui::RichText::new("Ollama corre en localhost:11434; sin clave.")
                    .font(proportional(FONT_LABEL))
                    .color(MUT),
            );
            if s.llm_model.trim().is_empty() {
                ui.label(
                    egui::RichText::new("Falta el modelo: escribe el que tengas descargado.")
                        .font(proportional(FONT_LABEL))
                        .color(AMB),
                );
            }
        }
    });
}

/// Un fichero de un vuelo guardado: nombre, bytes y si es CSV de telemetría.
#[derive(Debug, Clone, PartialEq)]
pub struct FlightFile {
    pub name: String,
    pub bytes: u64,
    pub is_csv: bool,
    /// Fecha de modificación: es el único orden fiable. Los CSV llevan la fecha
    /// en el nombre, pero los vídeos DJI_* no, así que ordenar por nombre los
    /// mandaba al fondo aunque fueran de hoy.
    pub modified: Option<std::time::SystemTime>,
}

/// Lista los ficheros de vuelo de una carpeta, del más reciente al más viejo.
/// Separado de la UI para poder probarlo sin abrir una ventana: es lógica de
/// disco (qué cuenta como vuelo) y ahí es donde se cuelan los errores.
pub fn list_flights(dir: &std::path::Path) -> Vec<FlightFile> {
    let mut out: Vec<FlightFile> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let md = e.metadata().ok()?;
            if !md.is_file() {
                return None;
            }
            let name = e.file_name().to_string_lossy().to_string();
            let is_csv = name.starts_with("telemetria-") && name.ends_with(".csv");
            let is_video = name.starts_with("DJI_") || name.ends_with(".mp4");
            (is_csv || is_video).then_some(FlightFile {
                name,
                bytes: md.len(),
                is_csv,
                modified: md.modified().ok(),
            })
        })
        .collect();
    // Más reciente primero por fecha del fichero; el nombre desempata.
    out.sort_by(|a, b| b.modified.cmp(&a.modified).then(a.name.cmp(&b.name)));
    out
}

/// Vuelos guardados: lista de la carpeta de vuelos con fecha y tamaño, y
/// abrir un CSV directamente en REPLAY. Antes «CARPETA DE VUELOS» solo abría el
/// explorador del sistema: para ver un vuelo había que salir de la app.
fn flights_panel(app: &mut CometaApp, ui: &mut Ui, height: f32) {
    let dir = cometa_core::cred::flights_dir();
    let mut refresh = false;
    widgets::section(ui, "Vuelos guardados", |ui| {
        ui.horizontal(|ui| {
            let path = crate::app::redact_home(&dir.display().to_string());
            let shown = elide(ui, &path, &mono(FONT_SMALL), ui.available_width() - 160.0);
            ui.label(egui::RichText::new(shown).font(mono(FONT_SMALL)).color(MUT))
                .on_hover_text(path);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::touch(
                    ui,
                    Vec2::new(140.0, CONTROL_H_SM),
                    "ABRIR CARPETA",
                    "",
                    Kind::Ghost,
                    FONT_SMALL,
                    0.0,
                    true,
                )
                .clicked()
                {
                    app.open_flights_dir();
                    refresh = true;
                }
            });
        });
        ui.add_space(space(1));

        let stale = app
            .flights_cache_at
            .is_none_or(|t| t.elapsed().as_secs_f32() > 2.0)
            || app.flights_cache_dir != dir;
        if stale || refresh {
            app.flights_cache = list_flights(&dir);
            app.flights_cache_dir = dir.clone();
            app.flights_cache_at = Some(std::time::Instant::now());
        }
        let items = app.flights_cache.clone();
        if items.is_empty() {
            ui.horizontal(|ui| {
                if widgets::touch(
                    ui,
                    Vec2::new(155.0, CONTROL_H),
                    "Configurar CSV",
                    "",
                    Kind::Ghost,
                    FONT_SMALL,
                    0.0,
                    true,
                )
                .clicked()
                {
                    app.show_settings(SettingsPage::Video);
                }
                ui.add(
                    egui::Label::new(
                        egui::RichText::new("Activa «Telemetría CSV» para guardar tus vuelos.")
                            .font(proportional(FONT_SMALL))
                            .color(MUT),
                    )
                    .wrap(),
                );
            });
            return;
        }
        let abierto = app.replay.as_ref().map(|v| v.name.clone());
        egui::ScrollArea::vertical()
            .max_height(height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for f in items.iter().take(40) {
                    let (name, bytes, es_csv) = (&f.name, &f.bytes, &f.is_csv);
                    let activo = abierto.as_deref() == Some(name.as_str());
                    ui.allocate_ui_with_layout(
                        Vec2::new(ui.available_width(), CONTROL_H_SM),
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            if *es_csv
                                && widgets::touch(
                                    ui,
                                    Vec2::new(96.0, CONTROL_H_SM),
                                    "VER",
                                    "",
                                    Kind::Normal,
                                    FONT_SMALL,
                                    0.0,
                                    true,
                                )
                                .clicked()
                            {
                                match load_replay(&dir.join(name)) {
                                    Some(view) => {
                                        app.replay = Some(view);
                                        app.toast("Vuelo cargado en REPLAY", Tone::Ok);
                                    }
                                    None => app.toast(
                                        "El CSV está vacío o no tiene el formato esperado",
                                        Tone::Danger,
                                    ),
                                }
                            }
                            // Un CSV vacío o recién creado mide <1 KB: decir "0 KB"
                            // parece un fichero roto.
                            let tam = match *bytes {
                                0..=999 => format!("{bytes} B"),
                                b if b < 1024 * 1024 => format!("{:.0} KB", b as f64 / 1024.0),
                                _ => format!("{:.1} MB", *bytes as f64 / (1024.0 * 1024.0)),
                            };
                            ui.label(egui::RichText::new(tam).font(mono(FONT_SMALL)).color(MUT));
                            ui.with_layout(
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(name)
                                                .font(mono(FONT_SMALL))
                                                .color(if activo { ACCENT } else { TXT }),
                                        )
                                        .truncate(),
                                    );
                                },
                            );
                        },
                    );
                }
                if items.len() > 40 {
                    ui.label(
                        egui::RichText::new(format!("y {} más en la carpeta", items.len() - 40))
                            .font(proportional(FONT_SMALL))
                            .color(MUT),
                    );
                }
            });
    });
}

/// Avistamientos de la sesión: lista de lo marcado (foto, miniatura y JSON con
/// GPS). Vive en REVISAR, no en FAUNA: FAUNA es volar y marcar; esto es
/// revisar lo ya guardado.
fn sightings_panel(app: &mut CometaApp, ui: &mut Ui, height: f32) {
    widgets::section(ui, "Avistamientos de la sesión", |ui| {
        let Some(store) = &app.sightings else {
            ui.label(
                egui::RichText::new("Sin almacén de avistamientos disponible.")
                    .font(proportional(FONT_SMALL))
                    .color(MUT),
            );
            return;
        };
        let items = store.list();
        if !items.is_empty() {
            let path = crate::app::redact_home(&store.folder.display().to_string());
            ui.add(
                egui::Label::new(egui::RichText::new(&path).font(mono(FONT_SMALL)).color(MUT))
                    .truncate(),
            )
            .on_hover_text(path);
        }
        if items.is_empty() {
            ui.label(
                egui::RichText::new(
                    "Los avistamientos que marques en Visión (F2) aparecerán aquí.",
                )
                .font(proportional(FONT_SMALL))
                .color(MUT),
            );
            return;
        }
        egui::ScrollArea::vertical()
            .max_height(height)
            .show(ui, |ui| {
                for s in items.iter().rev() {
                    let gps = match (s.lat, s.lon) {
                        (Some(lat), Some(lon)) => format!("{lat:.6}, {lon:.6}"),
                        _ => "sin GPS".into(),
                    };
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(format!(
                                "#{:03} · {} · conf {:.2} · {gps} · {}",
                                s.id, s.ts, s.conf, s.source
                            ))
                            .font(mono(FONT_SMALL))
                            .color(TXT),
                        )
                        .wrap(),
                    );
                }
            });
    });
}

/// ASISTENTE: copiloto LLM (contexto de sesión + chat con streaming).
/// Restrictivo: solo informa y explica; nunca toca el vuelo.
fn assistant(app: &mut CometaApp, ui: &mut Ui) {
    let env = app.settings.llm_api_key_env.clone();
    let listo = crate::chat::ChatState::configured(app.settings.llm_provider, &env);
    // La configuración vive AQUÍ, no en AJUSTES: era una pantalla partida en dos
    // ("ve a AJUSTES → ASISTENTE"), con el estado en una pestaña y el ajuste en
    // otra. Ahora todo el copiloto está en una casa.
    if !listo {
        ui.add_space(space(1));
        settings_assistant(app, ui);
        return;
    }
    // Estado y privacidad en una sola línea: el piloto tiene que saber qué sale
    // del equipo (la posición se redondea a ~100 m).
    ui.label(
        egui::RichText::new(format!(
            "{} · {} · {}",
            app.settings.llm_provider.label(),
            if app.settings.llm_model.is_empty() {
                "modelo sin configurar"
            } else {
                &app.settings.llm_model
            },
            if app.settings.llm_provider.uses_network() {
                "envía telemetría, posición a ~100 m"
            } else {
                "local, no sale nada"
            }
        ))
        .font(head(FONT_CAPTION))
        .color(TXT),
    );
    // Cambiar de proveedor o de modelo sin salir del chat.
    ui.collapsing("Cambiar proveedor, clave o modelo", |ui| {
        settings_assistant(app, ui);
    });
    ui.add_space(space(1));
    // Historial + parcial de streaming.
    // Cuenta el margen del historial, el compositor y la fila de acciones.
    let body_h =
        (ui.available_height() - 2.0 * CONTROL_H - 2.0 * SPACE_3 - 22.0).clamp(96.0, 1400.0);
    egui::Frame::new()
        .fill(G0)
        .stroke(Stroke::new(1.0, G2))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.set_min_height(body_h);
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .stick_to_bottom(true)
                .max_height(body_h)
                .show(ui, |ui| {
                    if app.chat.history.is_empty() && !app.chat.streaming() {
                        ui.label(
                            egui::RichText::new(
                                "Pregunta por la telemetría, el último informe o los \
                                 avistamientos de la sesión.",
                            )
                            .font(proportional(FONT_SMALL))
                            .color(MUT),
                        );
                    }
                    for line in &app.chat.history {
                        chat_bubble(ui, line.role, &line.text);
                    }
                    if app.chat.streaming() {
                        let p = app.chat.partial();
                        if !p.is_empty() {
                            chat_bubble(ui, ChatRole::Assistant, &p);
                        } else {
                            ui.label(
                                egui::RichText::new("● Pensando…")
                                    .font(mono(FONT_SMALL))
                                    .color(MUT),
                            );
                        }
                    }
                    if let Some(err) = &app.chat.last_error {
                        ui.label(
                            egui::RichText::new(format!("Aviso: {err}"))
                                .font(mono(FONT_SMALL))
                                .color(AMB),
                        );
                    }
                });
        });
    // Entrada.
    ui.add_space(space(1));
    let busy = app.chat.streaming();
    let no_model = app.settings.llm_model.trim().is_empty();
    let can_send = !busy && !no_model && !app.chat.draft.trim().is_empty();
    ui.horizontal(|ui| {
        let resp = widgets::text_field(
            ui,
            &mut app.chat.draft,
            "Pregunta sobre esta sesión…",
            (ui.available_width() - if busy { 208.0 } else { 104.0 }).max(120.0),
        );
        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
        if widgets::touch(
            ui,
            Vec2::new(96.0, CONTROL_H),
            "ENVIAR",
            "",
            Kind::Primary,
            FONT_CAPTION,
            0.0,
            can_send,
        )
        .clicked()
            || (enter && (resp.has_focus() || resp.lost_focus()) && can_send)
        {
            let prompt = app.build_assistant_system_prompt();
            app.chat.send(
                prompt,
                app.settings.llm_provider,
                &app.settings.llm_model,
                &app.settings.llm_api_key_env,
            );
        }
        // PARAR: sin él, un proveedor colgado no tenía salida.
        if busy
            && widgets::touch(
                ui,
                Vec2::new(96.0, CONTROL_H),
                "PARAR",
                "",
                Kind::Danger,
                FONT_CAPTION,
                0.0,
                true,
            )
            .clicked()
        {
            app.chat.stop();
        }
    });
    ui.horizontal(|ui| {
        if widgets::touch(
            ui,
            Vec2::new(160.0, CONTROL_H_SM),
            "LIMPIAR CHAT",
            "",
            Kind::Ghost,
            11.0,
            0.0,
            // Mientras el asistente escribe, limpiar dejaría la respuesta
            // huérfana: se deshabilita (y `clear` también corta el stream).
            !app.chat.streaming()
                && (!app.chat.history.is_empty() || app.chat.last_error.is_some()),
        )
        .clicked()
        {
            app.chat.clear();
        }
        let (hint, color) = if no_model {
            (
                "Elige un modelo en «Cambiar proveedor, clave o modelo».",
                AMB,
            )
        } else if busy {
            ("Recibiendo la respuesta…", MUT)
        } else {
            ("Enter para enviar", MUT)
        };
        ui.label(
            egui::RichText::new(hint)
                .font(proportional(FONT_SMALL))
                .color(color),
        );
    });
}

/// Cada intervención conserva el nombre de quien habla.
fn chat_bubble(ui: &mut Ui, role: ChatRole, text: &str) {
    ui.add_space(space(1));
    let (label, color) = match role {
        ChatRole::User => ("TÚ", ACCENT),
        ChatRole::Assistant => ("ASISTENTE", GRN),
    };
    ui.label(
        egui::RichText::new(label)
            .font(mono_bold(FONT_LABEL))
            .color(color),
    );
    ui.label(
        egui::RichText::new(text)
            .font(proportional(FONT_CAPTION))
            .color(TXT),
    );
    ui.add_space(space(1));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tapping_each_tab_selects_the_same_panel_as_its_shortcut() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let mut current = Tab::Assistant;
        let mut frame = |events| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(154.0, 400.0))),
                events,
                ..Default::default()
            };
            let mut rows = [Rect::NOTHING; Tab::NAV.len()];
            let mut output = ctx.run_ui(input, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (i, tab) in Tab::NAV.into_iter().enumerate() {
                    rows[i] = tab_button(ui, &mut current, tab).rect;
                }
            });
            output.textures_delta.clear();
            (current, rows)
        };
        let (_, rows) = frame(vec![]);
        for (i, row) in rows.into_iter().enumerate() {
            assert!(row.height() >= TOUCH_MIN);
            let pos = row.center();
            let button = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            frame(vec![egui::Event::PointerMoved(pos), button(true)]);
            let (selected, _) = frame(vec![button(false)]);
            assert_eq!(selected, Tab::from_fkey(i as u8 + 1));
        }
    }

    #[test]
    fn device_picker_caches_empty_results_and_drops_stale_selections() {
        let mut picker = DevicePicker::default();
        let scan = |picker: &mut DevicePicker, probe| {
            picker.start(probe);
            assert!(picker.selection().is_none());
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
            while matches!(picker.scan, DeviceScan::Searching(_)) {
                picker.poll(DeviceKind::Serial);
                assert!(std::time::Instant::now() < deadline);
                std::thread::yield_now();
            }
        };
        scan(&mut picker, || {
            vec![
                ("A".into(), "módulo".into()),
                ("B".into(), "sistema".into()),
            ]
        });
        assert_eq!(picker.selection(), None);
        scan(&mut picker, || vec![("A".into(), "módulo".into())]);
        assert_eq!(picker.selection(), Some("A"));
        scan(&mut picker, || vec![("B".into(), "otro".into())]);
        assert_eq!(picker.selection(), None);
        scan(&mut picker, Vec::new);
        picker.poll(DeviceKind::Serial);
        assert!(matches!(picker.scan, DeviceScan::Ready(ref list) if list.is_empty()));
    }

    #[test]
    fn settings_search_accepts_words_in_any_order_and_without_accents() {
        let matches = |query: &str| {
            SETTINGS
                .iter()
                .filter(|(_, keys, _)| matches_keys(&fold(query), keys))
                .map(|(page, _, _)| *page)
                .collect::<Vec<_>>()
        };
        assert_eq!(matches("SATELITES  batería"), [SettingsPage::Safety]);
        assert_eq!(matches("version diagnostico"), [SettingsPage::System]);
        assert_eq!(matches("CSV  vídeo"), [SettingsPage::Video]);
        assert!(matches("csv batería").is_empty());
    }

    #[test]
    fn chart_range_ignores_missing_samples_and_preserves_a_flat_series() {
        assert_eq!(series_range(&[f64::NAN, f64::INFINITY]), None);
        assert_eq!(series_range(&[62.0, 62.0]), Some((62.0, 62.0)));
        assert_eq!(series_range(&[2.0, f64::NAN, -1.0, 4.0]), Some((-1.0, 4.0)));
    }

    #[test]
    fn stick_labels_follow_the_active_link() {
        let (left, right) = stick_labels(2, "wifi");
        assert_eq!(stick_labels(1, "ble"), (right, left));
        assert_eq!(stick_labels(2, "crsf"), (left, right));
        assert_eq!(
            stick_labels(1, "crsf"),
            ("cabeceo ↕ · guiñada ↔", "gas ↕ · alabeo ↔")
        );
    }

    #[test]
    fn changelog_starts_with_this_version() {
        let secs = changelog_sections(CHANGELOG);
        assert!(secs.len() >= 5, "una sección por versión");
        assert!(
            secs[0].0.starts_with(cometa_core::VERSION),
            "falta la entrada de {} en CHANGELOG.md: {}",
            cometa_core::VERSION,
            secs[0].0
        );
        assert!(secs.iter().all(|(t, b)| !t.contains('[') && !b.is_empty()));
        let two = changelog_sections("# C\n\n## [0.2.0] — hoy\n- b\n\n## [0.1.0]\n- a\n");
        assert_eq!(
            two,
            vec![
                ("0.2.0 · hoy".to_string(), "- b"),
                ("0.1.0".to_string(), "- a")
            ]
        );
    }

    #[test]
    fn fold_ignores_accents_and_case() {
        assert_eq!(fold("Batería vídeo"), "bateria video");
        assert!(fold("vídeo captura").contains(&fold("video")));
    }

    /// La tecla F de cada pestaña es su POSICIÓN EN LA NAV. Este test existe
    /// porque antes la nav se pintaba con NAV y las teclas salían de ALL:
    /// F5 abría REPLAY mientras el botón de F5 decía MANDO.
    #[test]
    fn fkeys_follow_the_visual_nav() {
        for (n, tab) in Tab::NAV.iter().enumerate() {
            assert_eq!(
                Tab::from_fkey((n + 1) as u8),
                *tab,
                "la posición {} de la nav debe ser F{}",
                n + 1,
                n + 1
            );
            assert_eq!(tab.fkey(), Some((n + 1) as u8));
        }
        assert_eq!(Tab::from_fkey(0), Tab::Connection);
        assert_eq!(Tab::from_fkey(42), Tab::Assistant);
        // Y ninguna pestaña se queda sin tecla.
        assert!(Tab::ALL.iter().all(|t| t.fkey().is_some()));
    }

    /// La nav agrupa por momento de vuelo y las F-keys la siguen: lo que el
    /// piloto ve y lo que pulsa no pueden discrepar.
    #[test]
    fn nav_and_fkeys_agree() {
        // Misma lista, otro orden: nada puede perderse ni duplicarse.
        let mut a = Tab::ALL.to_vec();
        let mut n = Tab::NAV.to_vec();
        a.sort_by_key(|t| format!("{t:?}"));
        n.sort_by_key(|t| format!("{t:?}"));
        assert_eq!(a, n, "NAV y ALL deben tener las mismas pestañas");
        // Las F-keys siguen el orden VISUAL de la nav: CONEXIÓN, FAUNA,
        // REGISTRO, REPLAY, MANDO, AJUSTES, ASISTENTE.
        assert_eq!(Tab::from_fkey(1), Tab::Connection);
        assert_eq!(Tab::from_fkey(2), Tab::Fauna);
        assert_eq!(Tab::from_fkey(3), Tab::Log);
        assert_eq!(Tab::from_fkey(4), Tab::Replay);
        assert_eq!(Tab::from_fkey(5), Tab::Pad);
        assert_eq!(Tab::from_fkey(7), Tab::Assistant);
        // Y los grupos aparecen en bloques contiguos en NAV (sin repetir cabecera).
        let mut last = "";
        let mut seen = Vec::new();
        for t in Tab::NAV {
            if t.group() != last {
                last = t.group();
                seen.push(last);
            }
        }
        let mut sorted = seen.clone();
        sorted.dedup();
        assert_eq!(seen, sorted, "un grupo no puede reaparecer: {seen:?}");
    }

    /// Todo atajo que `handle_keys` implementa debe estar en la hoja ATAJOS:
    /// si no, el piloto no tiene dónde consultarlo (era el hallazgo de IA).
    /// VUELOS: qué cuenta como vuelo y en qué orden. Es la lógica que decide
    /// si el piloto encuentra sus ficheros, así que se prueba con disco real.
    #[test]
    fn flights_list_filters_and_sorts() {
        let dir = std::env::temp_dir().join(format!("cometa-vuelos-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (name, body) in [
            ("telemetria-20260101-090000.csv", "a"),
            ("telemetria-20261209-180000.csv", "bb"),
            ("DJI_0001.mp4", "ccc"),
            ("notas.txt", "x"),      // no es un vuelo: fuera
            ("settings.json", "{}"), // tampoco
        ] {
            std::fs::write(dir.join(name), body).unwrap();
        }
        std::fs::create_dir_all(dir.join("subcarpeta")).unwrap(); // no es fichero

        let items = list_flights(&dir);
        let nombres: Vec<&str> = items.iter().map(|f| f.name.as_str()).collect();
        // Solo los ficheros de vuelo, y ninguno que no lo sea.
        assert_eq!(items.len(), 3, "{nombres:?}");
        assert!(!nombres.contains(&"notas.txt"));
        assert!(!nombres.contains(&"settings.json"));
        assert!(!nombres.contains(&"subcarpeta"));
        // Ordenado por fecha del fichero, no por nombre: el vídeo DJI_* se
        // escribió después, así que va delante de la telemetría vieja aunque
        // alfabéticamente «DJI» < «telemetria».
        let dji = nombres.iter().position(|n| *n == "DJI_0001.mp4").unwrap();
        let viejo = nombres
            .iter()
            .position(|n| *n == "telemetria-20260101-090000.csv")
            .unwrap();
        assert!(
            dji < viejo,
            "el vídeo de hoy debe ir antes que el vuelo viejo: {nombres:?}"
        );
        // Solo los CSV se pueden abrir en REPLAY.
        let csv = items
            .iter()
            .find(|f| f.name == "telemetria-20261209-180000.csv")
            .unwrap();
        assert!(csv.is_csv);
        assert!(
            !items
                .iter()
                .find(|f| f.name == "DJI_0001.mp4")
                .unwrap()
                .is_csv
        );
        // El tamaño se lee del disco.
        assert_eq!(
            items
                .iter()
                .find(|f| f.name == "DJI_0001.mp4")
                .unwrap()
                .bytes,
            3
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn every_shortcut_is_documented() {
        let hoja = include_str!("menu.rs");
        // Teclas físicas que la app atiende de verdad.
        // Las F1…F7 se documentan como rango («F1…F7»), no una por una.
        let reales = [
            "T", "L", "F", "R", "P", "K", "H", "M", "F1…F7", "F11", "Tab", "↑ ↓", "←", "Esc",
        ];
        for tecla in reales {
            assert!(
                hoja.contains(&format!("(\"{tecla}\",")),
                "el atajo «{tecla}» no aparece en la hoja ATAJOS"
            );
        }
    }

    #[test]
    fn hints_follow_the_nav_order() {
        // Orden de NAV: CONEXIÓN, FAUNA, REGISTRO, REPLAY, MANDO, AJUSTES, ASISTENTE
        assert_eq!(Tab::Connection.hint_fkey(), "F1");
        assert_eq!(Tab::Fauna.hint_fkey(), "F2");
        assert_eq!(Tab::Log.hint_fkey(), "F3");
        assert_eq!(Tab::Replay.hint_fkey(), "F4");
        assert_eq!(Tab::Pad.hint_fkey(), "F5");
        assert_eq!(Tab::Settings.hint_fkey(), "F6");
        assert_eq!(Tab::Assistant.hint_fkey(), "F7");
    }
}
