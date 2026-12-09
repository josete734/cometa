//! HUD sobre el vídeo: esquinas del visor, cinta de rumbo, horizonte artificial,
//! indicadores de sticks, avisos y mensajes de interbloqueo. Port de `_draw_hud`,
//! `_draw_heading` y `_draw_horizon` de `display.py`.

use cometa_core::session::Snapshot;
use cometa_core::telemetry::{compass_label, mode_label};
use egui::{Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2};

use crate::theme::*;

pub struct HudInfo<'a> {
    pub snap: Option<&'a Snapshot>,
    pub video_live: bool,
    pub fps: f32,
    pub video_res: (u32, u32),
    pub batt_land_soc: u8,
    /// Segundos desde que empezó la grabación (None = no grabando).
    pub rec_secs: Option<f64>,
    /// FAUNA: etiqueta del modelo activo (None = detección apagada).
    pub fauna_model: Option<&'a str>,
    pub hud_on: bool,
    pub sticks: [f64; 4],
    pub toast: Option<(&'a str, Tone)>,
    /// Última orden de despegue rechazada por la sesión.
    pub takeoff_refusal: &'a str,
}

fn hud_k(rect: Rect) -> f32 {
    (rect.height() / 600.0).clamp(0.6, 2.5)
}

fn shadow_text(
    painter: &Painter,
    pos: Pos2,
    align: Align2,
    text: &str,
    font: FontId,
    color: Color32,
) {
    for d in [
        Vec2::new(-1.0, -1.0),
        Vec2::new(1.0, -1.0),
        Vec2::new(-1.0, 1.0),
        Vec2::new(1.0, 1.0),
    ] {
        painter.text(pos + d, align, text, font.clone(), Color32::BLACK);
    }
    painter.text(pos, align, text, font, color);
}

fn line(painter: &Painter, pts: &[Pos2], color: Color32, width: f32) {
    painter.add(egui::Shape::line(
        pts.to_vec(),
        Stroke::new(width + 2.0, Color32::BLACK),
    ));
    painter.add(egui::Shape::line(pts.to_vec(), Stroke::new(width, color)));
}

fn boxed(painter: &Painter, rect: Rect, fill: Color32, outline: Color32) {
    painter.rect(
        rect,
        CornerRadius::same(RADIUS),
        fill,
        Stroke::new(1.0, outline),
        StrokeKind::Inside,
    );
}

fn rec_chip_rect(video: Rect, margin: f32, k: f32, galley: Vec2) -> Rect {
    let dot_r = 3.5 * k;
    let gap = 5.0 * k;
    let size = Vec2::new(16.0 * k + 2.0 * dot_r + gap + galley.x, galley.y + 12.0 * k);
    Rect::from_min_size(
        Pos2::new(
            video.right() - margin - 10.0 * k - size.x,
            video.top() + margin + 8.0 * k,
        ),
        size,
    )
}

fn chip_below(previous: Rect, gap: f32, size: Vec2) -> Rect {
    Rect::from_min_size(Pos2::new(previous.left(), previous.bottom() + gap), size)
}

/// Dibuja todo el HUD dentro de `rect` (el área de vídeo).
pub fn draw(painter: &Painter, rect: Rect, info: &HudInfo) {
    let k = hud_k(rect);
    let m = 14.0 * k;
    // Esquinas del visor: solo enmarcan.
    let arm = 24.0 * k;
    for (x, y, dx, dy) in [
        (rect.left() + m, rect.top() + m, 1.0, 1.0),
        (rect.right() - m, rect.top() + m, -1.0, 1.0),
        (rect.left() + m, rect.bottom() - m, 1.0, -1.0),
        (rect.right() - m, rect.bottom() - m, -1.0, -1.0),
    ] {
        let p0 = Pos2::new(x, y);
        line(
            painter,
            &[Pos2::new(x, y + dy * arm), p0, Pos2::new(x + dx * arm, y)],
            HUD_MUT,
            2.0,
        );
    }

    if info.video_live {
        let h = info.video_res.1;
        let (health_txt, _) = crate::format::link_health_line(
            info.snap.and_then(|s| s.link_health.as_ref()),
            info.fps,
        );
        let mut health_label = if h > 0 {
            format!("{h}p · {health_txt}")
        } else {
            health_txt
        };
        if crate::format::video_unstable(info.snap.and_then(|s| s.link_health.as_ref())) {
            health_label = format!("Aviso: {health_label}");
        }
        let health_font = mono(FONT_LABEL * k);
        let health_galley = painter.layout_no_wrap(health_label, health_font.clone(), HUD_TXT);
        let health_rect = Rect::from_min_size(
            Pos2::new(rect.left() + m + 10.0 * k, rect.top() + m + 8.0 * k),
            health_galley.size() + Vec2::new(16.0 * k, 12.0 * k),
        );
        boxed(painter, health_rect, HUD_PANEL, HUD_LINE);
        painter.galley(
            health_rect.min + Vec2::new(8.0 * k, 6.0 * k),
            health_galley,
            HUD_TXT,
        );

        if let Some(osd) = info.snap.and_then(|s| s.osd.as_ref()) {
            let label = mode_label(&osd.flyc_state_name(), 14);
            let warn = matches!(
                label.as_str(),
                "ATERRIZANDO" | "ATERR. FORZADO" | "VOLVIENDO" | "DESPEGANDO"
            );
            let (fill, outline, fg) = if warn {
                Tone::Warn.colors()
            } else {
                Tone::Quiet.colors()
            };
            let font = head(FONT_LABEL * k);
            let galley = painter.layout_no_wrap(label, font, fg);
            let r = chip_below(
                health_rect,
                4.0 * k,
                galley.size() + Vec2::new(16.0 * k, 10.0 * k),
            );
            painter.rect(
                r,
                CornerRadius::same(RADIUS),
                fill,
                Stroke::new(1.0, outline),
                StrokeKind::Inside,
            );
            painter.galley(r.min + Vec2::new(8.0 * k, 5.0 * k), galley, fg);
        }
        // F1.4: el sangrado crónico se confunde con «vídeo OK». El aviso va en
        // una BANDA (no un velo a pantalla completa: teñía todo de rojo y el
        // propio texto quedaba cruzado por el horizonte y los sticks).
        // `queue_drops` es acumulado de sesión: solo cuenta si el vídeo sigue
        // parado, o 9 cuadros tirados una vez dejarían el aviso para siempre.
        let stalled = info
            .snap
            .and_then(|s| s.link_health.as_ref())
            .map(|h| h.video_stall_s.map(|s| s > 1.5).unwrap_or(false))
            .unwrap_or(false);
        if stalled {
            let band = Rect::from_center_size(
                Pos2::new(rect.center().x, rect.center().y),
                Vec2::new((rect.width() - 32.0 * k).max(120.0), 48.0 * k),
            );
            let (fill, outline, fg) = Tone::Danger.colors();
            boxed(painter, band, fill, outline);
            painter.text(
                band.center(),
                Align2::CENTER_CENTER,
                "VÍDEO VIEJO — pulsa K (pedir keyframe)",
                FontId::proportional(FONT_SUB * k),
                fg,
            );
        }
    }
    let mut rec_rect = None;
    if let Some(secs) = info.rec_secs {
        let label = format!("REC {}", fmt_secs(secs));
        let font = mono_bold(FONT_LABEL * k);
        let galley = painter.layout_no_wrap(label.clone(), font.clone(), RED_HI);
        let dot_r = 3.5 * k;
        let gap = 5.0 * k;
        let r = rec_chip_rect(rect, m, k, galley.size());
        rec_rect = Some(r);
        boxed(painter, r, RED_BG, RED_LINE);
        let alpha = rec_dot_alpha(secs);
        painter.circle_filled(
            Pos2::new(r.min.x + 8.0 * k + dot_r, r.center().y),
            dot_r,
            Color32::from_rgba_unmultiplied(RED_HI.r(), RED_HI.g(), RED_HI.b(), alpha),
        );
        painter.galley(
            r.min + Vec2::new(8.0 * k + 2.0 * dot_r + gap, 6.0 * k),
            galley,
            RED_HI,
        );
    }

    // Badge FAUNA: bajo REC si existe, nunca solapado con él.
    if let Some(model) = info.fauna_model {
        let label = format!("FAUNA · {model}");
        let font = mono(FONT_LABEL * k);
        let galley = painter.layout_no_wrap(label.clone(), font.clone(), AMB);
        let size = galley.size() + Vec2::new(16.0 * k, 12.0 * k);
        let r = if let Some(rec) = rec_rect {
            let below = chip_below(rec, 4.0 * k, size);
            Rect::from_min_size(Pos2::new(rec.right() - size.x, below.top()), size)
        } else {
            Rect::from_min_size(
                Pos2::new(
                    rect.right() - m - 10.0 * k - size.x,
                    rect.top() + m + 8.0 * k,
                ),
                size,
            )
        };
        boxed(painter, r, HUD_PANEL, HUD_LINE);
        painter.galley(r.min + Vec2::new(8.0 * k, 6.0 * k), galley, AMB);
    }

    let Some(snap) = info.snap else {
        return;
    };
    if info.hud_on && info.video_live {
        if let Some(heading) = snap.heading_deg {
            draw_heading(painter, rect, heading, k);
        }
        if let Some(osd) = &snap.osd {
            draw_horizon(painter, rect, osd.pitch, osd.roll, k);
        }
        draw_sticks(painter, rect, info.sticks, k);
    }
    draw_flight_alerts(painter, rect, info);
    draw_toast(painter, rect, info.toast, k);
}

/// Avisos de vuelo (batería, enlace, neutro requerido, rechazo de despegue).
/// Se pintan también con el menú abierto: si el piloto abre AJUSTES en vuelo,
/// la alerta crítica no puede desaparecer.
pub fn draw_flight_alerts(painter: &Painter, rect: Rect, info: &HudInfo) {
    let k = hud_k(rect);
    let Some(snap) = info.snap else {
        return;
    };
    let (msg, tone, lost) = crate::format::warning_message(Some(snap), info.batt_land_soc);
    if !msg.is_empty() {
        draw_warning(painter, rect, &msg, tone, lost, k);
    } else if !info.takeoff_refusal.is_empty() {
        draw_warning(painter, rect, info.takeoff_refusal, Tone::Warn, false, k);
    }
    // El neutro requerido ya lo pinta `warning_message` dentro de
    // `draw_warning`: repetirlo aquí lo mostraba dos veces en pantalla.
}

fn draw_warning(painter: &Painter, rect: Rect, msg: &str, tone: Tone, lost: bool, k: f32) {
    let (fill, outline, fg) = tone.colors();
    let y = rect.top() + 104.0 * k;
    if lost {
        let band = Rect::from_min_max(
            Pos2::new(rect.left() + 16.0 * k, y - 24.0 * k),
            Pos2::new(rect.right() - 16.0 * k, y + 24.0 * k),
        );
        boxed(painter, band, fill, fg);
        painter.text(
            band.center(),
            Align2::CENTER_CENTER,
            msg,
            head(FONT_TITLE * k),
            fg,
        );
        return;
    }
    let font = head(FONT_BODY * k);
    let galley = painter.layout_no_wrap(msg.to_string(), font.clone(), fg);
    let half = (galley.size().x / 2.0 + 20.0 * k).min(rect.width() / 2.0 - 8.0 * k);
    let band = Rect::from_center_size(
        Pos2::new(rect.center().x, y),
        Vec2::new(half * 2.0, 36.0 * k),
    );
    boxed(painter, band, fill, outline);
    painter.galley(
        Pos2::new(
            rect.center().x - galley.size().x / 2.0,
            y - galley.size().y / 2.0,
        ),
        galley,
        fg,
    );
}

fn draw_toast(painter: &Painter, rect: Rect, toast: Option<(&str, Tone)>, k: f32) {
    if let Some((text, tone)) = toast {
        draw_toast_scaled(painter, rect, text, tone, k);
    }
}

/// Toast suelto (lo pinta la ventana por encima del menú y las confirmaciones).
/// Con el menú abierto va ABAJO: arriba taparía el título de la pestaña.
pub fn draw_toast_overlay(
    painter: &Painter,
    rect: Rect,
    text: &str,
    tone: Tone,
    bottom: bool,
    bottom_inset: f32,
) {
    let k = (rect.height() / 600.0).clamp(0.6, 2.5);
    draw_toast_at(painter, rect, text, tone, k, bottom.then_some(bottom_inset));
}

fn draw_toast_scaled(painter: &Painter, rect: Rect, text: &str, tone: Tone, k: f32) {
    draw_toast_at(painter, rect, text, tone, k, None);
}

/// Alto que ocupará el toast en esta ventana, medido con el mismo galley que
/// lo dibuja. El menú reserva exactamente eso: así nunca queda corto.
pub fn toast_height(ui: &egui::Ui, rect: Rect, text: &str) -> f32 {
    let k = (rect.height() / 600.0).clamp(0.6, 2.5);
    let galley = ui.painter().layout(
        text.to_string(),
        proportional(FONT_BODY * k),
        HUD_TXT,
        (rect.width() - 120.0 * k).max(120.0),
    );
    galley.size().y + 14.0 * k
}

fn draw_toast_at(
    painter: &Painter,
    rect: Rect,
    text: &str,
    tone: Tone,
    k: f32,
    bottom_inset: Option<f32>,
) {
    let (fill, outline, fg) = tone.colors();
    let font = proportional(FONT_BODY * k);
    let galley = painter.layout(
        text.to_string(),
        font,
        fg,
        (rect.width() - 120.0 * k).max(120.0),
    );
    let size = galley.size() + Vec2::new(24.0 * k, 14.0 * k);
    // Con el menú cerrado va arriba (no tapa el bottom bar). Abierto se pone
    // sobre la barra de telemetría: arriba se comía el título de la pestaña y
    // al fondo, el último control del panel (LIMPIAR CHAT).
    let cy = if let Some(inset) = bottom_inset {
        // Justo encima de la barra de telemetría, fuera del panel del menú: sus
        // últimos controles llegan al borde y ahí tapaba LIMPIAR CHAT.
        // El menú ha cedido una franja de TOAST_BAND_H al pie: el toast se
        // centra en ella, no encima de ningún control.
        // `rect` ya excluye la telemetría y el menú le ha cedido una franja al
        // pie: el toast se centra ahí y no tapa ningún control.
        let _ = inset;
        let sobre_tele = rect.bottom() - size.y / 2.0 - SPACE_3;
        sobre_tele.max(rect.top() + 66.0 + size.y / 2.0)
    } else {
        (rect.top() + 56.0 * k).max(rect.top() + 66.0)
    };
    let center = Pos2::new(rect.center().x, cy);
    let r = Rect::from_center_size(
        center,
        size.min(Vec2::new(rect.width() - 24.0 * k, 80.0 * k)),
    );
    painter.rect(
        r,
        CornerRadius::same(RADIUS),
        fill,
        Stroke::new(1.0, outline),
        StrokeKind::Inside,
    );
    painter.galley(
        Pos2::new(r.left() + 12.0 * k, center.y - galley.size().y / 2.0),
        galley,
        fg,
    );
}

fn draw_heading(painter: &Painter, rect: Rect, heading: f64, k: f32) {
    let cx = rect.center().x;
    let cy = rect.top() + 30.0 * k;
    let half = (230.0 * k).min(rect.width() / 4.0);
    let ppd = half / 60.0;
    let base = heading.floor() as i64;
    for deg in (base - 60)..=(base + 60) {
        if deg % 5 != 0 {
            continue;
        }
        let dx = (deg as f64 - heading) * ppd as f64;
        if dx.abs() > (half - 8.0 * k) as f64 {
            continue;
        }
        let x = cx + dx as f32;
        let major = deg % 15 == 0;
        line(
            painter,
            &[
                Pos2::new(x, cy + 15.0 * k),
                Pos2::new(x, cy + if major { 5.0 } else { 10.0 } * k),
            ],
            if major { HUD_TXT } else { HUD_MUT },
            1.0,
        );
        if deg % 30 == 0 {
            let d = deg.rem_euclid(360);
            let label = match d {
                0 => "N".to_string(),
                90 => "E".to_string(),
                180 => "S".to_string(),
                270 => "O".to_string(),
                _ => format!("{d}"),
            };
            let cardinal = d % 90 == 0;
            shadow_text(
                painter,
                Pos2::new(x, cy - 5.0 * k),
                Align2::CENTER_CENTER,
                &label,
                if cardinal {
                    head(FONT_SMALL * k)
                } else {
                    mono(FONT_LABEL * k)
                },
                if cardinal { HUD_TXT } else { HUD_MUT },
            );
        }
    }
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(cx - 7.0 * k, cy + 17.0 * k),
            Pos2::new(cx + 7.0 * k, cy + 17.0 * k),
            Pos2::new(cx, cy + 7.0 * k),
        ],
        HUD_TXT,
        Stroke::new(1.0, Color32::BLACK),
    ));
    let label = format!("{heading:03.0}° {}", compass_label(Some(heading)));
    let font = mono_bold(FONT_LABEL * k);
    let galley = painter.layout_no_wrap(label, font, HUD_TXT);
    let r = Rect::from_center_size(
        Pos2::new(cx, cy + 31.0 * k),
        galley.size() + Vec2::new(20.0 * k, 12.0 * k),
    );
    boxed(painter, r, HUD_PANEL, HUD_LINE);
    painter.galley(r.center() - galley.size() / 2.0, galley, HUD_TXT);
}

fn draw_horizon(painter: &Painter, rect: Rect, pitch: f64, roll: f64, k: f32) {
    let cx = rect.center().x;
    let cy = rect.center().y;
    let rad = (-roll as f32).to_radians();
    let (cos, sin) = (rad.cos(), rad.sin());
    let ppd = rect.height() / 90.0;

    let seg = |offset: f64, x_in: f32, x_out: f32, width: f32, label: &str| {
        let dy = offset as f32 * ppd;
        if dy.abs() > rect.height() * 0.42 {
            return;
        }
        for sgn in [-1.0f32, 1.0] {
            let mut pts = Vec::new();
            for along in [x_in, x_out] {
                let a = sgn * along;
                pts.push(Pos2::new(cx + a * cos + dy * sin, cy + a * sin - dy * cos));
            }
            line(painter, &pts, HUD_TXT, width);
        }
        if !label.is_empty() {
            let a = x_out + 16.0 * k;
            shadow_text(
                painter,
                Pos2::new(cx + a * cos + dy * sin, cy + a * sin - dy * cos),
                Align2::CENTER_CENTER,
                label,
                mono(FONT_LABEL * k),
                HUD_TXT,
            );
        }
    };
    let length = (rect.width() * 0.22).min(230.0 * k);
    seg(-pitch, 60.0 * k, length, 2.0, "");
    for step in [-20.0, -10.0, 10.0, 20.0] {
        seg(
            step - pitch,
            34.0 * k,
            70.0 * k,
            2.0,
            &format!("{:.0}", step.abs()),
        );
    }
    // Retícula fija del dron.
    let (a, b, d) = (48.0 * k, 20.0 * k, 10.0 * k);
    let wings = [
        Pos2::new(cx - a, cy),
        Pos2::new(cx - b, cy),
        Pos2::new(cx - d, cy + d),
        Pos2::new(cx, cy),
        Pos2::new(cx + d, cy + d),
        Pos2::new(cx + b, cy),
        Pos2::new(cx + a, cy),
    ];
    line(painter, &wings, HUD_TXT, 2.0);
    let label = format!("R {roll:+.0}°  P {pitch:+.0}°").replace('-', "−");
    let font = mono(FONT_LABEL * k);
    let galley = painter.layout_no_wrap(label, font, HUD_TXT);
    let r = Rect::from_center_size(
        Pos2::new(cx, cy + 28.0 * k),
        galley.size() + Vec2::new(20.0 * k, 10.0 * k),
    );
    boxed(painter, r, HUD_PANEL, HUD_LINE);
    painter.galley(r.center() - galley.size() / 2.0, galley, HUD_TXT);
}

fn draw_sticks(painter: &Painter, rect: Rect, vals: [f64; 4], k: f32) {
    let pw = 65.0 * k;
    let ph = 62.0 * k;
    let inset = 8.0 * k;
    let knob = 9.0 * k;
    let y0 = rect.bottom() - ph - 22.0 * k;
    for i in 0..2 {
        let (sx, sy) = if i == 0 {
            (vals[0], vals[1])
        } else {
            (vals[2], vals[3])
        };
        let x0 = rect.left() + 18.0 * k + i as f32 * (pw + 10.0 * k);
        let r = Rect::from_min_size(Pos2::new(x0, y0), Vec2::new(pw, ph));
        painter.rect(
            r,
            CornerRadius::same(RADIUS),
            Color32::from_black_alpha(120),
            Stroke::new(1.0, HUD_LINE),
            StrokeKind::Inside,
        );
        let cx = r.center().x;
        let cy = r.center().y;
        painter.line_segment(
            [
                Pos2::new(r.left() + inset, cy),
                Pos2::new(r.right() - inset, cy),
            ],
            Stroke::new(1.0, HUD_LINE),
        );
        painter.line_segment(
            [
                Pos2::new(cx, r.top() + inset),
                Pos2::new(cx, r.bottom() - inset),
            ],
            Stroke::new(1.0, HUD_LINE),
        );
        let px = cx + (sx.clamp(-1.0, 1.0) as f32) * (pw / 2.0 - 12.0 * k);
        let py = cy - (sy.clamp(-1.0, 1.0) as f32) * (ph / 2.0 - 12.0 * k);
        let moved = sx.abs() > 0.05 || sy.abs() > 0.05;
        painter.circle_filled(
            Pos2::new(px, py),
            knob,
            if moved { ACCENT } else { HUD_MUT },
        );
    }
}

fn fmt_secs(seconds: f64) -> String {
    cometa_core::telemetry::fmt_clock(Some(seconds))
}

/// Alfa del punto REC: latido de ~0,8 Hz (400 ms encendido, 400 ms apagado).
fn rec_dot_alpha(secs: f64) -> u8 {
    if (secs * 2.5).floor() as i64 % 2 == 0 {
        255
    } else {
        60
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rec_chip_contains_label_and_dot() {
        let video = Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(800.0, 600.0));
        let k = 1.25;
        let galley = Vec2::new(86.0, 13.0);
        let chip = rec_chip_rect(video, 14.0 * k, k, galley);
        let text_right = chip.left() + 20.0 * k + galley.x;
        assert!(
            chip.right() >= text_right + 8.0 * k,
            "texto o dot fuera del chip: {chip:?}"
        );
    }

    #[test]
    fn stacked_chips_keep_a_visible_gap() {
        let first = Rect::from_min_size(Pos2::new(20.0, 30.0), Vec2::new(90.0, 24.0));
        let second = chip_below(first, 4.0, Vec2::new(50.0, 20.0));
        assert_eq!(second.left(), first.left());
        assert!(second.top() >= first.bottom() + 4.0);
    }

    #[test]
    fn rec_dot_blinks_on_and_off() {
        assert_eq!(rec_dot_alpha(0.0), 255);
        assert_eq!(rec_dot_alpha(0.2), 255); // primer ciclo encendido
        assert_eq!(rec_dot_alpha(0.5), 60); // segundo ciclo apagado
        assert_eq!(rec_dot_alpha(0.9), 255); // tercer ciclo encendido
        assert_eq!(rec_dot_alpha(1.2), 60); // cuarto ciclo apagado
                                            // Nunca desaparece del todo ni satura el fondo.
        for t in 0..200 {
            let a = rec_dot_alpha(t as f64 / 10.0);
            assert!(a == 255 || a == 60, "alfa imprevisto {a} en t={t}");
        }
    }
}
