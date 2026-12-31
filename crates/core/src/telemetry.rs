//! Helpers puros de telemetría (sin UI ni sockets): velocidad, distancia, rumbo y
//! escritor CSV a 5 Hz. Port de `ally_neo/telemetry.py`.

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

/// A recent video packet does not refresh the aircraft's motion sensors.
/// CRSF attitude, GPS and battery each have their own clock.
pub fn recording_age_s(s: &crate::session::Snapshot) -> Option<f64> {
    let osd = (!matches!(s.method.as_str(), "crsf" | "mavlink"))
        .then_some(s.osd_age_s)
        .flatten();
    [s.link_age_s, osd].into_iter().flatten().reduce(f64::max)
}

pub fn current_measurement(age_s: Option<f64>) -> bool {
    age_s.is_none_or(|age| (0.0..=crate::replay::STALE_MS / 1000.).contains(&age))
}

pub const CSV_HEADER: &str = concat!(
    "ts,alt_m,vgx,vgy,vgz,pitch,roll,yaw,sats,motor_on,batt_soc,batt_mv,",
    "lat,lon,speed_ms,dist_home_m,link_age_ms,video_decoded,",
    "stick_roll,stick_pitch,stick_thr,stick_yaw,flyc_state,vs,batt_ma,gimbal_pitch,gohome_state,osd_age_ms,alt_ref\n"
);

const LEGACY_OSD_CLOCK_HEADER: &str = concat!(
    "ts,alt_m,vgx,vgy,vgz,pitch,roll,yaw,sats,motor_on,batt_soc,batt_mv,",
    "lat,lon,speed_ms,dist_home_m,link_age_ms,video_decoded,",
    "stick_roll,stick_pitch,stick_thr,stick_yaw,flyc_state,vs,batt_ma,gimbal_pitch,gohome_state,osd_age_ms\n"
);

fn num<T: std::fmt::Display>(v: Option<T>) -> String {
    match v {
        None => String::new(),
        Some(v) => v.to_string(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CsvLayout {
    /// Pre-alt_ref log without the OSD clock column.
    Legacy,
    /// Previous stable layout with osd_age_ms but no altitude reference.
    OsdClock,
    /// Current layout: osd_age_ms plus alt_ref.
    Full,
}

/// Escritor de telemetría a CSV (una fila por muestra, ~5 Hz).
pub struct TelemetryCsv {
    pub path: PathBuf,
    fh: crate::bgwriter::BgWriter,
    layout: CsvLayout,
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
        // When resuming an old log preserve its existing column count.
        let layout =
            if new || !path.exists() || path.metadata().map(|m| m.len() == 0).unwrap_or(true) {
                CsvLayout::Full
            } else {
                // Only the header prefix is needed: do not load a huge CSV in RAM.
                let mut prefix = [0u8; 512];
                let n = std::fs::File::open(&path)
                    .and_then(|mut f| std::io::Read::read(&mut f, &mut prefix))
                    .unwrap_or(0);
                let existing = &prefix[..n];
                if existing.starts_with(CSV_HEADER.as_bytes()) {
                    CsvLayout::Full
                } else if existing.starts_with(LEGACY_OSD_CLOCK_HEADER.as_bytes()) {
                    CsvLayout::OsdClock
                } else {
                    CsvLayout::Legacy
                }
            };
        // Rows go through a writer thread: the flight thread never waits for the disk.
        Ok(Self {
            path,
            fh: crate::bgwriter::BgWriter::new(fh, 256),
            layout,
        })
    }

    #[cfg(test)]
    pub(crate) fn with_sink(sink: impl Write + Send + 'static) -> Self {
        Self {
            path: PathBuf::new(),
            fh: crate::bgwriter::BgWriter::new(sink, 16),
            layout: CsvLayout::Full,
        }
    }

    /// Fila desde el snapshot de sesión (mismos campos y orden que el original).
    pub fn write(&mut self, snap: &crate::session::Snapshot) -> std::io::Result<()> {
        let current = current_measurement(recording_age_s(snap));
        let osd = snap.osd.as_ref().filter(|_| current);
        let batt = snap
            .batt
            .as_ref()
            .filter(|_| current && current_measurement(snap.battery_age_s));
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
            num(osd.map(|o| i32::from(o.motor_on))),
            num(batt.and_then(|b| b.percent())),
            num(batt.and_then(|b| b.measured_voltage_mv())),
            num(osd.filter(|o| o.gps_used && o.sats > 0).map(|o| o.lat)),
            num(osd.filter(|o| o.gps_used && o.sats > 0).map(|o| o.lon)),
            num(snap.speed_ms.filter(|_| current)),
            num(snap.dist_home_m.filter(|_| current)),
            num(snap.link_age_s.map(|a| a * 1000.0)),
            snap.video_decoded.to_string(),
            // shortcut: canales enviados en el instante de la fila (CSV ~5 Hz, sticks 20 Hz), no el pico.
            snap.last_sticks[0].to_string(),
            snap.last_sticks[1].to_string(),
            snap.last_sticks[2].to_string(),
            snap.last_sticks[3].to_string(),
            osd.map(|o| o.flyc_state_name()).unwrap_or_default(),
            num(snap.vspeed_ms.filter(|_| current)),
            num(batt.and_then(|b| b.measured_current_ma())),
            num(snap.gimbal.map(|g| g.pitch)),
            num(osd.map(|o| o.gohome_state)),
        ];
        let mut line = row.join(",");
        if self.layout != CsvLayout::Legacy {
            line.push(',');
            line.push_str(&num(snap.osd_age_s.map(|age| age * 1000.)));
        }
        if self.layout == CsvLayout::Full {
            line.push(',');
            line.push_str(osd.map(|o| o.height_ref.code()).unwrap_or(""));
        }
        self.fh.send(format!("{line}\n").into_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_preserves_both_clocks_and_blanks_expired_values() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = crate::demo::demo_snapshot();
        s.osd_age_s = Some(5.);
        s.link_age_s = Some(0.020);
        let legacy = LEGACY_OSD_CLOCK_HEADER.replace(",osd_age_ms", "");
        for header in [CSV_HEADER, LEGACY_OSD_CLOCK_HEADER, &legacy] {
            let path = dir.path().join("flight.csv");
            std::fs::write(&path, header).unwrap();
            let mut writer = TelemetryCsv::new(&path).unwrap();
            writer.write(&s).unwrap();
            let mut fresh = s.clone();
            fresh.osd_age_s = Some(0.02);
            for running in [false, true] {
                fresh.osd.as_mut().unwrap().motor_on = running;
                writer.write(&fresh).unwrap();
            }
            drop(writer);
            let text = std::fs::read_to_string(&path).unwrap();
            let mut lines = text.lines();
            let header = lines.next().unwrap();
            let fields: Vec<_> = lines.next().unwrap().split(',').collect();
            assert_eq!(header.split(',').count(), fields.len());
            assert_eq!(fields[9], "");
            assert_eq!(fields[16], "20");
            for expected in ["0", "1"] {
                assert_eq!(lines.next().unwrap().split(',').nth(9), Some(expected));
            }
            let row = crate::replay::load_csv(&path).samples[0];
            assert!(row.altitude.is_none() && row.speed.is_none() && row.gps.is_none());
            assert_eq!(
                row.link_age_ms,
                Some(if header.contains("osd_age_ms") {
                    5000.
                } else {
                    20.
                })
            );
            assert_eq!(row.altitude_ref, crate::flight::AltitudeReference::Unknown);
        }
    }

    #[test]
    fn haversine_known_distance() {
        // Madrid (40.4168, -3.7038) -> home (40.4172, -3.7040): ~48 m
        let d = haversine_m(40.4168, -3.7038, 40.4172, -3.7040);
        assert!((d - 48.0).abs() < 3.0, "d={d}");
        assert_eq!(haversine_m(0.0, 0.0, 0.0, 0.0), 0.0);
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
