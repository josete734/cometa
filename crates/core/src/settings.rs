//! Persistencia de ajustes de mando/seguridad en `settings.json`.
//! Port de `ally_neo/settings.py`, con las claves de YOLO (detect, detect_conf, avisos).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub gain: f64,
    pub expo: f64,
    pub mode: u8,
    pub invert_throttle: bool,
    pub invert_yaw: bool,
    pub invert_pitch: bool,
    pub invert_roll: bool,
    pub batt_land_soc: u8,
    pub geofence_alt_m: f64,
    pub geofence_dist_m: f64,
    pub geofence_land: bool,
    pub fast_render: bool,
    pub deadzone: f64,
    pub video_fill: bool,
    pub hud: bool,
    pub capture_link: bool,
    /// FAUNA: detección YOLO en vivo (experimental), apagada por defecto.
    pub detect: bool,
    pub detect_conf: f64,
    pub detect_sound: bool,
    pub detect_vibration: bool,
    /// 2: ganancia 60 % + expo 20 % por defecto (antes 35 % sin expo).
    pub settings_v: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            gain: 0.6,
            expo: 0.2,
            mode: 2,
            invert_throttle: false,
            invert_yaw: false,
            invert_pitch: false,
            invert_roll: false,
            batt_land_soc: 12,
            geofence_alt_m: 60.0,
            geofence_dist_m: 60.0,
            geofence_land: false,
            fast_render: false,
            deadzone: 0.08,
            video_fill: false,
            hud: true,
            capture_link: false,
            detect: false,
            detect_conf: 0.25,
            detect_sound: true,
            detect_vibration: true,
            settings_v: 2,
        }
    }
}

fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    if v.is_nan() {
        return lo;
    }
    v.clamp(lo, hi)
}

impl Settings {
    /// Carga con clamps y migración v1→v2 (35 % sin expo iba "super lento": sube al perfil nuevo).
    pub fn load(path: impl AsRef<Path>) -> Self {
        let mut data = Self::default();
        let Ok(raw) = std::fs::read_to_string(path.as_ref()) else {
            return data;
        };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else {
            return data;
        };
        let Some(obj) = v.as_object() else {
            return data;
        };
        let getf = |k: &str, d: f64| {
            obj.get(k)
                .and_then(|x| x.as_f64())
                .filter(|x| x.is_finite())
                .unwrap_or(d)
        };
        let getb = |k: &str, d: bool| obj.get(k).and_then(|x| x.as_bool()).unwrap_or(d);
        data.gain = clamp(getf("gain", data.gain), 0.1, 1.0);
        data.expo = clamp(getf("expo", 0.2), 0.0, 0.6);
        let old_v = getf("settings_v", 1.0);
        if old_v < 2.0 && (data.gain - 0.35).abs() < 1e-6 && data.expo == 0.0 {
            data.gain = 0.6;
            data.expo = 0.2;
        }
        data.mode = if getf("mode", 2.0) as i64 == 1 { 1 } else { 2 };
        data.invert_throttle = getb("invert_throttle", false);
        data.invert_yaw = getb("invert_yaw", false);
        data.invert_pitch = getb("invert_pitch", false);
        data.invert_roll = getb("invert_roll", false);
        data.geofence_land = getb("geofence_land", false);
        data.fast_render = getb("fast_render", false);
        data.video_fill = getb("video_fill", false);
        data.hud = getb("hud", true);
        data.capture_link = getb("capture_link", false);
        data.batt_land_soc = clamp(getf("batt_land_soc", 12.0), 5.0, 40.0) as u8;
        data.geofence_alt_m = clamp(getf("geofence_alt_m", 60.0), 10.0, 120.0);
        data.geofence_dist_m = clamp(getf("geofence_dist_m", 60.0), 10.0, 200.0);
        data.deadzone = clamp(getf("deadzone", 0.08), 0.03, 0.25);
        data.detect = getb("detect", false);
        data.detect_conf = clamp(getf("detect_conf", 0.25), 0.05, 0.95);
        data.detect_sound = getb("detect_sound", true);
        data.detect_vibration = getb("detect_vibration", true);
        data.settings_v = 2;
        data
    }

    pub fn save(&self, path: impl AsRef<Path>) -> std::io::Result<PathBuf> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = serde_json::to_string_pretty(self).unwrap_or_default() + "\n";
        crate::cred::atomic_write_text(path, &text)?;
        Ok(path.to_path_buf())
    }

    /// Línea del registro de arranque: cómo se ve y cómo responde, sin datos privados.
    pub fn summary(&self) -> String {
        let yn = |b: bool| if b { "sí" } else { "no" };
        let mut inverted = Vec::new();
        for (name, on) in [
            ("throttle", self.invert_throttle),
            ("yaw", self.invert_yaw),
            ("pitch", self.invert_pitch),
            ("roll", self.invert_roll),
        ] {
            if on {
                inverted.push(name);
            }
        }
        format!(
            "render rápido={} · vídeo a toda pantalla={} · HUD={} · YOLO={} (umbral {:.2}) · ganancia={}% · expo={}% · zona muerta={}% · modo {} · invertidos: {}",
            yn(self.fast_render),
            yn(self.video_fill),
            yn(self.hud),
            yn(self.detect),
            self.detect_conf,
            (self.gain * 100.0).round() as i64,
            (self.expo * 100.0).round() as i64,
            (self.deadzone * 100.0).round() as i64,
            self.mode,
            if inverted.is_empty() { "ninguno".to_string() } else { inverted.join(", ") },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_clamps() {
        let s = Settings::default();
        assert_eq!((s.gain, s.expo, s.mode, s.batt_land_soc), (0.6, 0.2, 2, 12));
        let dir = std::env::temp_dir().join(format!("cometa-settings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("settings.json");
        std::fs::write(
            &p,
            r#"{"gain": 5.0, "expo": -1.0, "mode": 1, "batt_land_soc": 99}"#,
        )
        .unwrap();
        let s = Settings::load(&p);
        assert_eq!(s.gain, 1.0);
        assert_eq!(s.expo, 0.0);
        assert_eq!(s.mode, 1);
        assert_eq!(s.batt_land_soc, 40);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn v1_migration_upgrades_slow_profile() {
        let dir = std::env::temp_dir().join(format!("cometa-settings-v1-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("settings.json");
        std::fs::write(&p, r#"{"gain": 0.35, "expo": 0.0, "settings_v": 1}"#).unwrap();
        let s = Settings::load(&p);
        assert_eq!((s.gain, s.expo), (0.6, 0.2));
        // Uno elegido a mano se respeta.
        std::fs::write(&p, r#"{"gain": 0.5, "expo": 0.0, "settings_v": 1}"#).unwrap();
        let s = Settings::load(&p);
        assert_eq!(s.gain, 0.5);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn save_load_roundtrip() {
        let dir = std::env::temp_dir().join(format!("cometa-settings-rt-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("settings.json");
        let s = Settings {
            gain: 0.8,
            invert_yaw: true,
            ..Default::default()
        };
        s.save(&p).unwrap();
        let s2 = Settings::load(&p);
        assert_eq!(s2.gain, 0.8);
        assert!(s2.invert_yaw);
        // JSON corrupto o tipos erróneos caen a defaults sin pánico.
        std::fs::write(&p, r#"{"gain": "fast", "mode": 99, "deadzone": -5}"#).unwrap();
        let s3 = Settings::load(&p);
        assert_eq!(s3.gain, 0.6);
        assert_eq!(s3.mode, 2);
        assert_eq!(s3.deadzone, 0.03);
        std::fs::remove_dir_all(&dir).ok();
    }
}
