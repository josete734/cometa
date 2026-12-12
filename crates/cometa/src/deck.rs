//! Geometría e instrumentos de la cabina. Los datos se leen sobre el fondo.
//! El relieve se reserva a las zonas que responden al tacto.

use egui::{
    Align2, Color32, CornerRadius, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2,
};

use crate::theme::*;
use crate::widgets;

pub const WIDE_HEADER: f32 = 1160.0;

/// Marca, enlace, tiempo, GPS, modo, seguro, batería, registro y menú.
/// El enlace absorbe el espacio restante, incluso con la ventana a 960 px.
pub fn top_slots(rect: Rect) -> [Rect; 9] {
    let compact = rect.width() < WIDE_HEADER;
    let gap = if compact { SPACE_1 } else { SPACE_2 };
    let mut widths = if compact {
        [104.0, 0.0, 78.0, 62.0, 113.0, 97.0, 81.0, 101.0, 93.0]
    } else {
        [124.0, 0.0, 110.0, 83.0, 128.0, 110.0, 132.0, 122.0, 112.0]
    };
    widths[1] = rect.width() - 2.0 * SPACE_3 - widths.iter().sum::<f32>() - gap * 8.0;
    let mut x = rect.left() + SPACE_3;
    widths.map(|width| {
        let r = Rect::from_min_size(
            Pos2::new(x, rect.center().y - TOUCH_MIN * 0.5),
            Vec2::new(width, TOUCH_MIN),
        );
        x += width + gap;
        r
    })
}

pub fn readout(ui: &Ui, r: Rect, name: Option<&str>, text: &str, color: Color32) {
    let p = ui.painter_at(r);
    let offset = if name.is_some() { 21.0 } else { 0.0 };
    let galley = p.layout_no_wrap(text.into(), head(FONT_SMALL), color);
    let left = r.center().x - (galley.size().x + offset) * 0.5;
    if let Some(name) = name {
        widgets::icon(&p, name, Pos2::new(left + 8.0, r.center().y), 16.0, color);
    }
    p.galley(
        Pos2::new(left + offset, r.center().y - galley.size().y * 0.5),
        galley,
        color,
    );
}

pub fn tool(
    ui: &Ui,
    r: Rect,
    name: &str,
    text: &str,
    shortcut: &str,
    active: bool,
    warn: bool,
) -> Response {
    let resp = ui.interact(r, ui.scope_id().with(("tool", name)), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), text));
    let p = ui.painter_at(r);
    let focus = resp.hovered() || resp.has_focus();
    let (fill, line, fg) = if warn {
        Tone::Warn.colors()
    } else if active {
        (ACCENT_BG, ACCENT, TXT)
    } else if focus {
        (G4, LINE, TXT)
    } else {
        (G3, EDGE, TXT)
    };
    p.rect(
        r,
        CornerRadius::same(RADIUS),
        fill,
        Stroke::new(1.0, if resp.has_focus() { ACCENT } else { line }),
        StrokeKind::Inside,
    );
    let key = p.layout_no_wrap(
        shortcut.into(),
        mono(FONT_LABEL),
        if warn { AMB } else { MUT },
    );
    let label = p.layout_no_wrap(text.into(), head(FONT_SMALL), fg);
    let show_icon = label.size().x + key.size().x + 42.0 <= r.width();
    let inset = if show_icon { 21.0 } else { 0.0 };
    let x = r.center().x - (label.size().x + key.size().x + inset + SPACE_2) * 0.5;
    if show_icon {
        widgets::icon(&p, name, Pos2::new(x + 7.0, r.center().y), 15.0, fg);
    }
    let key_x = x + inset + label.size().x + SPACE_2;
    p.galley(
        Pos2::new(x + inset, r.center().y - label.size().y * 0.5),
        label,
        fg,
    );
    p.galley(Pos2::new(key_x, r.center().y - key.size().y * 0.5), key, fg);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn rail_header(ui: &mut Ui, title: &str) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
    let label = ui.painter().text(
        r.left_center() + Vec2::new(3.0, 0.0),
        Align2::LEFT_CENTER,
        title,
        medium(FONT_LABEL),
        MUT,
    );
    ui.painter().hline(
        label.right() + SPACE_2..=r.right() - 3.0,
        r.center().y,
        Stroke::new(1.0, G2),
    );
}

fn contours(rect: Rect) -> Vec<egui::Shape> {
    let mut lines = Vec::with_capacity(54);
    let scale = (rect.height() / 605.0).clamp(0.7, 1.4);
    for side in [-1.0, 1.0] {
        let c = rect.center() + Vec2::new(side * rect.width() * 0.53, side * rect.height() * 0.26);
        for i in 0..27 {
            let r = 34.0 + i as f32 * 13.0;
            let mut line = Vec::with_capacity(96);
            for j in 0..=96 {
                let t = -1.85 + j as f32 * 3.7 / 96.0;
                let wave = 0.12 * (3.0 * t + side).sin()
                    + 0.08 * (6.0 * t + r / 135.0).cos()
                    + 0.035 * (11.0 * t + side * 2.0).sin();
                let radius = r * (1.0 + wave);
                line.push(
                    c - Vec2::new(
                        side * (radius * t.cos() * 0.79 + 0.28 * radius * t.sin()),
                        radius * t.sin() * 1.23,
                    ) * scale,
                );
            }
            let strength = if i % 5 == 0 { 0.8 } else { 0.46 };
            let fade = (1.0 - (i as f32 / 27.0).powi(2)).max(0.0);
            lines.push(egui::Shape::line(
                line,
                Stroke::new(1.0, CARTO.gamma_multiply(fade * strength)),
            ));
        }
    }
    lines
}

/// Ilustración de reposo. Curvas de nivel sintéticas a los lados, sin
/// coordenadas ni marcas que se puedan confundir con telemetría.
pub fn standby(ui: &Ui, rect: Rect) {
    let p = ui.painter_at(rect);
    // Conserva una sola geometría hasta que cambie el tamaño de la cabina.
    let id = ui.scope_id().with("standby_contours");
    let lines = ui.data_mut(|data| {
        let cache = data.get_temp_mut_or_insert_with(id, || (rect, contours(rect)));
        if cache.0 != rect {
            *cache = (rect, contours(rect));
        }
        cache.1.clone()
    });
    p.extend(lines);
    let center = rect.center() - Vec2::new(0.0, 100.0);
    for (r, color) in [(56.0, G2), (42.0, EDGE)] {
        p.circle_stroke(center, r, Stroke::new(1.0, color));
    }
    for v in [Vec2::X, Vec2::Y, -Vec2::X, -Vec2::Y] {
        p.line_segment(
            [center + v * 52.0, center + v * 60.0],
            Stroke::new(1.0, LINE),
        );
    }
    widgets::logo(&p, center, 39.0);
    p.text(
        rect.center() - Vec2::new(0.0, 2.0),
        Align2::CENTER_CENTER,
        "Conecta tu dron",
        head(FONT_DISPLAY),
        TXT,
    );
    p.text(
        rect.center() + Vec2::new(0.0, 33.0),
        Align2::CENTER_CENTER,
        "Enciéndelo y espera a que termine el autochequeo.",
        proportional(FONT_SUB),
        MUT,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn header_fits_and_keeps_touch_targets_at_every_breakpoint() {
        for width in [
            960.0,
            1024.0,
            WIDE_HEADER - 1.0,
            WIDE_HEADER,
            1280.0,
            1440.0,
            1920.0,
        ] {
            let outer = Rect::from_min_size(Pos2::new(12.0, 8.0), Vec2::new(width, 62.0));
            let slots = top_slots(outer);
            assert!(slots.iter().all(|r| outer.contains_rect(*r)
                && r.width() >= TOUCH_MIN
                && r.height() >= TOUCH_MIN));
            assert!(slots
                .windows(2)
                .all(|pair| pair[0].right() < pair[1].left()));
            assert!(slots[1].width() >= 145.0);
            assert_eq!(slots[8].right(), outer.right() - SPACE_3);
        }
    }
}
