//! Helpers puros de telemetría para el HUD (sin UI ni sockets): velocidad, distancia, rumbo,
//! etiquetas en español y escritor CSV a 5 Hz. Port de `ally_neo/telemetry.py`.

use std::io::Write;
use std::path::{Path, PathBuf};

use crate::flight::{HomePoint, Osd};

pub const EARTH_RADIUS_M: f64 = 6_371_000.0;

/// Distancia de gran círculo en metros entre dos puntos WGS84 (grados).
pub fn haversine_m(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let (p1, p2) = (lat1.to_radians(), lat2.to_radians());
    let dp = p2 - p1;
    let dl = (lon2 - lon1).to_radians();
    let a = (dp / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    2.0 * EARTH_RADIUS_M * a.sqrt().min(1.0).asin()
}

/// Velocidad horizontal desde vgx/vgy del OSD (m/s).
pub fn horizontal_speed_ms(osd: Option<&Osd>) -> Option<f64> {
    osd.map(|o| o.vgx.hypot(o.vgy))
}

/// Positiva al subir: el `vgz` del OSD es NED (hacia abajo; pcap 2026-12-05, AutoTakeoff).
pub fn vertical_speed_ms(osd: Option<&Osd>) -> Option<f64> {
    osd.map(|o| -o.vgz)
}

/// Distancia al home point grabado; None si algún lado no es utilizable.
pub fn distance_to_home_m(osd: Option<&Osd>, home: Option<&HomePoint>) -> Option<f64> {
    let (o, h) = (osd?, home?);
    if !(-90.0..=90.0).contains(&o.lat) || !(-180.0..=180.0).contains(&o.lon) {
        return None;
    }
    if !(-90.0..=90.0).contains(&h.lat) || !(-180.0..=180.0).contains(&h.lon) {
        return None;
    }
    if o.lat.abs() < 1e-6 && o.lon.abs() < 1e-6 {
        return None; // sin fix
    }
    Some(haversine_m(o.lat, o.lon, h.lat, h.lon))
}

/// Yaw normalizado a 0..359.9 grados.
pub fn heading_deg(osd: Option<&Osd>) -> Option<f64> {
    osd.map(|o| o.yaw.rem_euclid(360.0))
}

pub fn compass_label(deg: Option<f64>) -> &'static str {
    let Some(deg) = deg else { return "—" };
    let names = ["N", "NE", "E", "SE", "S", "SO", "O", "NO"];
    let idx = ((deg.rem_euclid(360.0) / 45.0 + 0.5) as usize) % 8;
    names[idx]
}

/// Nombre corto en español de cada estado del controlador (≤ 13 letras).
pub fn mode_es(name: &str) -> Option<&'static str> {
    Some(match name {
        "Manual" => "MANUAL",
        "Atti" => "ATTI",
        "Atti_CL" => "ATTI CL",
        "Atti_Hover" => "ATTI FIJO",
        "Hover" => "ESTÁTICO",
        "GPS_Brake" => "GPS FRENO",
        "GPS_Atti" => "GPS",
        "GPS_CL" => "GPS CL",
        "GPS_HomeLock" => "GPS HOME",
        "GPS_HotPoint" => "ÓRBITA",
        "AssistedTakeoff" | "AutoTakeoff" => "DESPEGANDO",
        "AutoLanding" | "AttiLanding" => "ATERRIZANDO",
        "NaviGo" => "RUTA",
        "GoHome" => "VOLVIENDO",
        "ClickGo" => "IR A PUNTO",
        "Joystick" => "JOYSTICK",
        "FPV" => "FPV",
        "SPORT" => "SPORT",
        "NOVICE" => "PRINCIPIANTE",
        "FORCE_LANDING" => "ATERR. FORZADO",
        _ => return None,
    })
}

/// Estado del controlador para el chip: 'GoHome' → 'VOLVIENDO'; uno desconocido se trocea
/// ('GPS_NewMode' → 'GPS NEW MODE') y se corta por palabra si es largo.
pub fn mode_label(name: &str, limit: usize) -> String {
    if let Some(es) = mode_es(name) {
        return es.to_string();
    }
    // Inserta espacio en los bordes camelCase minúscula→MAYÚSCULA, como el regex del original.
    let mut spaced = String::new();
    let chars: Vec<char> = name.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if i > 0 && c.is_ascii_uppercase() && chars[i - 1].is_ascii_lowercase() {
            spaced.push(' ');
        }
        spaced.push(if c == '_' { ' ' } else { c });
    }
    let mut label = spaced.to_uppercase();
    if label.chars().count() > limit {
        let cut: String = label.chars().take(limit).collect();
        label = match cut.rfind(' ') {
            Some(pos) => cut[..pos].to_string(),
            None => cut,
        };
        label.push('…');
    }
    label
}

/// mm:ss (o h:mm:ss) para el tiempo de vuelo.
pub fn fmt_clock(seconds: Option<f64>) -> String {
    let Some(seconds) = seconds else {
        return "—".into();
    };
    if seconds < 0.0 {
        return "—".into();
    }
    let s = seconds as u64;
    let (h, m, sec) = (s / 3600, (s % 3600) / 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{sec:02}")
    } else {
        format!("{m:02}:{sec:02}")
    }
}

/// 'ok' | 'warn' | 'crit' | 'unknown' para el color de la batería.
pub fn battery_state(soc: Option<u8>) -> &'static str {
    match soc {
        None => "unknown",
        Some(s) if s <= 15 => "crit",
        Some(s) if s <= 30 => "warn",
        Some(_) => "ok",
    }
}

pub const CSV_HEADER: &str = concat!(
    "ts,alt_m,vgx,vgy,vgz,pitch,roll,yaw,sats,motor_on,batt_soc,batt_mv,",
    "lat,lon,speed_ms,dist_home_m,link_age_ms,video_decoded,",
    "stick_roll,stick_pitch,stick_thr,stick_yaw,flyc_state,vs,batt_ma,gimbal_pitch,gohome_state\n"
);

fn num<T: std::fmt::Display>(v: Option<T>) -> String {
    match v {
        None => String::new(),
        Some(v) => v.to_string(),
    }
}

/// Escritor de telemetría a CSV (una fila por muestra, ~5 Hz).
pub struct TelemetryCsv {
    pub path: PathBuf,
    fh: std::fs::File,
}

impl TelemetryCsv {
    pub fn new(path: impl AsRef<Path>) -> std::io::Result<Self> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let new = !path.exists() || path.metadata().map(|m| m.len() == 0).unwrap_or(true);
        let mut fh = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)?;
        if new {
            fh.write_all(CSV_HEADER.as_bytes())?;
            fh.flush()?;
        }
        Ok(Self { path, fh })
    }

    /// Fila desde el snapshot de sesión (mismos campos y orden que el original).
    pub fn write(&mut self, snap: &crate::session::Snapshot) -> std::io::Result<()> {
        let osd = snap.osd.as_ref();
        let batt = snap.batt.as_ref();
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0);
        let row = [
            format!("{ts:.3}"),
            num(osd.map(|o| o.height_m)),
            num(osd.map(|o| o.vgx)),
            num(osd.map(|o| o.vgy)),
            num(osd.map(|o| o.vgz)),
            num(osd.map(|o| o.pitch)),
            num(osd.map(|o| o.roll)),
            num(osd.map(|o| o.yaw)),
            num(osd.map(|o| o.sats)),
            i32::from(osd.map(|o| o.motor_on).unwrap_or(false)).to_string(),
            num(batt.map(|b| b.soc)),
            num(batt.map(|b| b.voltage_mv)),
            num(osd.map(|o| o.lat)),
            num(osd.map(|o| o.lon)),
            num(snap.speed_ms),
            num(snap.dist_home_m),
            num(snap.link_age_s.map(|a| a * 1000.0)),
            snap.video_decoded.to_string(),
            // shortcut: canales enviados en el instante de la fila (CSV ~5 Hz, sticks 20 Hz), no el pico.
            snap.last_sticks[0].to_string(),
            snap.last_sticks[1].to_string(),
            snap.last_sticks[2].to_string(),
            snap.last_sticks[3].to_string(),
            osd.map(|o| o.flyc_state_name()).unwrap_or_default(),
            num(snap.vspeed_ms),
            num(batt.map(|b| b.current_ma)),
            num(snap.gimbal.map(|g| g.pitch)),
            num(osd.map(|o| o.gohome_state)),
        ];
        writeln!(self.fh, "{}", row.join(","))?;
        self.fh.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn haversine_known_distance() {
        // Madrid (40.4168, -3.7038) -> home (40.4172, -3.7040): ~48 m
        let d = haversine_m(40.4168, -3.7038, 40.4172, -3.7040);
        assert!((d - 48.0).abs() < 3.0, "d={d}");
        assert_eq!(haversine_m(0.0, 0.0, 0.0, 0.0), 0.0);
    }

    #[test]
    fn compass_labels() {
        assert_eq!(compass_label(Some(0.0)), "N");
        assert_eq!(compass_label(Some(275.0)), "O");
        assert_eq!(compass_label(Some(45.0)), "NE");
        assert_eq!(compass_label(Some(359.0)), "N");
        assert_eq!(compass_label(None), "—");
    }

    #[test]
    fn mode_labels() {
        assert_eq!(mode_label("GoHome", 14), "VOLVIENDO");
        assert_eq!(mode_label("GPS_NewMode", 14), "GPS NEW MODE");
        assert_eq!(mode_label("AssistedTakeoff", 14), "DESPEGANDO");
        let long = mode_label("SomeVeryLongUnknownModeName", 14);
        assert!(long.ends_with('…'));
        assert!(long.chars().count() <= 15);
    }

    #[test]
    fn clock_format() {
        assert_eq!(fmt_clock(Some(83.0)), "01:23");
        assert_eq!(fmt_clock(Some(3661.0)), "1:01:01");
        assert_eq!(fmt_clock(None), "—");
        assert_eq!(fmt_clock(Some(-1.0)), "—");
    }

    #[test]
    fn battery_states() {
        assert_eq!(battery_state(Some(62)), "ok");
        assert_eq!(battery_state(Some(30)), "warn");
        assert_eq!(battery_state(Some(15)), "crit");
        assert_eq!(battery_state(None), "unknown");
    }

    #[test]
    fn vertical_speed_sign() {
        let mut osd = crate::flight::decode_osd(&[0u8; 39]).unwrap();
        osd.vgz = -0.3;
        assert_eq!(vertical_speed_ms(Some(&osd)), Some(0.3));
    }
}
