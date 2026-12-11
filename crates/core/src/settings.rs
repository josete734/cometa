//! Persistencia de ajustes de mando/seguridad en `settings.json`.
//! Port de `ally_neo/settings.py`, con las claves de YOLO (detect, detect_conf, avisos).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::detect::{DetectMode, FaunaModel};

/// Un perfil de vuelo: nombre + los campos de vuelo que rellena al aplicarse.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlightProfile {
    pub name: String,
    pub fields: FlightFields,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FlightFields {
    pub gain: f64,
    pub expo: f64,
    pub deadzone: f64,
    pub batt_land_soc: u8,
    pub geofence_alt_m: f64,
    pub geofence_dist_m: f64,
    pub geofence_land: bool,
    /// Gate GPS de despegue (F1.9): sats mínimos y ventana de estabilidad.
    pub gps_takeoff_min: u8,
    pub gps_stable_s: f64,
    pub detect: bool,
    pub detect_conf: f64,
}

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
    /// GPS mínimo para despegar (checklist F1.9: 12 sat estables).
    pub gps_takeoff_min: u8,
    /// Ventana de estabilidad GPS en segundos antes del despegue.
    pub gps_stable_s: f64,
    /// Permite despegar sin GPS ni home point tras una confirmación explícita.
    /// RTH y geocerca se desactivan cuando no hay home point. Solo de sesión:
    /// no se guarda (los drivers lo leen de aquí).
    #[serde(skip)]
    pub allow_no_gps_flight: bool,
    pub fast_render: bool,
    pub deadzone: f64,
    pub video_fill: bool,
    pub hud: bool,
    /// Buscar versión nueva en GitHub al arrancar (manda la IP a GitHub).
    pub check_updates: bool,
    pub capture_link: bool,
    /// FAUNA: detección en vivo (experimental), apagada por defecto.
    pub detect: bool,
    pub detect_conf: f64,
    pub detect_sound: bool,
    pub detect_vibration: bool,
    /// FAUNA: modelo de detección activo (YOLO propio, MegaDetector V6 MIT, RF-DETR).
    pub fauna_model: FaunaModel,
    /// FAUNA: modo de detección (qué busca el piloto). Va delante del motor.
    pub detect_mode: DetectMode,
    /// VISIÓN: ids de los motores activos (`m1-vigilancia`, `megadetector-mit`…).
    /// Varios a la vez: sus cajas se suman en el mismo lienzo. Vacío = el que
    /// elija el modo.
    pub vision_models: Vec<String>,
    /// Compatibilidad: primer modelo como id suelto (settings.json viejos).
    pub fauna_model_id: String,
    /// ASISTENTE LLM: proveedor (none por defecto).
    pub llm_provider: LlmProvider,
    /// ASISTENTE LLM: identificador del modelo ("gpt-5.5", "claude-sonnet-4-5", "llama4"…).
    pub llm_model: String,
    /// ASISTENTE LLM: NOMBRE de la env var con la API key (jamás la key en el disco).
    pub llm_api_key_env: String,
    /// Carpeta de datos de vuelo manual (REC, CSV, fotos, pcap); si se vacía vuelve
    /// a la detección automática (unidad extraíble → fallback local).
    pub flights_dir_override: Option<String>,
    /// DRIVER MAVLINK: endpoint del vehículo (formato del crate: udpin:ip:puerto,
    /// udpout/IP/puerto, serial:puerto:baud). Por defecto, SITL en localhost.
    pub mavlink_endpoint: String,
    /// DRIVER BETAFLIGHT: puerto serial del FC (COM4, /dev/ttyACM0…). Vacío =
    /// autodetección por VID:PID de la lista de FC conocidos.
    pub betaflight_serial: String,
    /// 2: ganancia 60 % + expo 20 % por defecto (antes 35 % sin expo).
    pub settings_v: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LlmProvider {
    #[default]
    None,
    Openai,
    Anthropic,
    Ollama,
    Qdiv0,
    Nan,
}

impl LlmProvider {
    pub fn label(self) -> &'static str {
        match self {
            LlmProvider::None => "sin configurar",
            LlmProvider::Openai => "OpenAI",
            LlmProvider::Anthropic => "Anthropic",
            LlmProvider::Ollama => "Ollama (local)",
            LlmProvider::Qdiv0 => "QDivZero",
            LlmProvider::Nan => "NaN builders",
        }
    }

    /// ¿Sale algo del equipo al usar este proveedor? Ollama y «sin configurar»
    /// no; el resto manda la telemetría a un tercero (la UI lo avisa).
    pub fn uses_network(self) -> bool {
        !matches!(self, LlmProvider::None | LlmProvider::Ollama)
    }

    pub const ALL: [LlmProvider; 6] = [
        LlmProvider::None,
        LlmProvider::Openai,
        LlmProvider::Anthropic,
        LlmProvider::Ollama,
        LlmProvider::Qdiv0,
        LlmProvider::Nan,
    ];

    /// ¿Tiene lo necesario para arrancar? Ollama no pide key.
    pub fn configured(self, key_env: &str) -> bool {
        match self {
            LlmProvider::None => false,
            LlmProvider::Ollama => true,
            LlmProvider::Openai
            | LlmProvider::Anthropic
            | LlmProvider::Qdiv0
            | LlmProvider::Nan => {
                !key_env.trim().is_empty()
                    && std::env::var(key_env.trim()).is_ok_and(|k| !k.trim().is_empty())
            }
        }
    }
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
            gps_takeoff_min: 12,
            gps_stable_s: 10.0,
            allow_no_gps_flight: false,
            fast_render: false,
            deadzone: 0.08,
            video_fill: false,
            hud: true,
            check_updates: true,
            capture_link: false,
            detect: false,
            detect_conf: 0.25,
            detect_sound: true,
            detect_vibration: true,
            fauna_model: FaunaModel::default(),
            detect_mode: DetectMode::default(),
            vision_models: Vec::new(),
            fauna_model_id: String::new(),
            llm_provider: LlmProvider::default(),
            llm_model: String::new(),
            llm_api_key_env: String::new(),
            flights_dir_override: None,
            mavlink_endpoint: "udpin:127.0.0.1:14550".into(),
            betaflight_serial: String::new(),
            settings_v: 2,
        }
    }
}

impl Settings {
    /// Snapshot de los campos de vuelo, para guardar como perfil con nombre.
    pub fn flight_profile(&self) -> FlightProfile {
        FlightProfile {
            name: String::new(),
            fields: FlightFields {
                gain: self.gain,
                expo: self.expo,
                deadzone: self.deadzone,
                batt_land_soc: self.batt_land_soc,
                geofence_alt_m: self.geofence_alt_m,
                geofence_dist_m: self.geofence_dist_m,
                geofence_land: self.geofence_land,
                gps_takeoff_min: self.gps_takeoff_min,
                gps_stable_s: self.gps_stable_s,
                detect: self.detect,
                detect_conf: self.detect_conf,
            },
        }
    }

    /// Copia los campos de vuelo del perfil sobre estos ajustes (el resto no se toca).
    pub fn apply_flight_profile(&mut self, p: &FlightProfile) {
        let f = p.fields;
        self.gain = f.gain;
        self.expo = f.expo;
        self.deadzone = f.deadzone;
        self.batt_land_soc = f.batt_land_soc;
        self.geofence_alt_m = f.geofence_alt_m;
        self.geofence_dist_m = f.geofence_dist_m;
        self.geofence_land = f.geofence_land;
        self.gps_takeoff_min = f.gps_takeoff_min;
        self.gps_stable_s = f.gps_stable_s;
        self.detect = f.detect;
        self.detect_conf = f.detect_conf;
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
        let llm = match self.llm_provider {
            LlmProvider::None => "no".to_string(),
            p => format!(
                "{}/{}",
                p.label(),
                if self.llm_model.is_empty() {
                    "¿modelo?"
                } else {
                    &self.llm_model
                }
            ),
        };
        format!(
            "render rápido={} · vídeo a toda pantalla={} · HUD={} · YOLO={} (umbral {:.2}, {}) · asistente={} · ganancia={}% · expo={}% · zona muerta={}% · modo {} · invertidos: {}",
            yn(self.fast_render),
            yn(self.video_fill),
            yn(self.hud),
            yn(self.detect),
            self.detect_conf,
            self.fauna_model.label(),
            llm,
            (self.gain * 100.0).round() as i64,
            (self.expo * 100.0).round() as i64,
            (self.deadzone * 100.0).round() as i64,
            self.mode,
            if inverted.is_empty() { "ninguno".to_string() } else { inverted.join(", ") },
        )
    }
}

fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    if v.is_nan() {
        return lo;
    }
    v.clamp(lo, hi)
}

/// Parse tolerante del modo de detección.
fn parse_detect_mode(s: &str) -> Option<DetectMode> {
    let s = s.trim().to_lowercase();
    DetectMode::ALL
        .into_iter()
        .find(|m| m.label().to_lowercase() == s || format!("{m:?}").to_lowercase() == s)
}

/// Parse tolerante del modelo FAUNA (acepta el label corto y el id completo).
fn parse_fauna_model(s: &str) -> Option<FaunaModel> {
    let s = s.trim().to_lowercase();
    FaunaModel::ALL
        .into_iter()
        .find(|m| format!("{m:?}").to_lowercase() == s || m.full_label() == s || m.file_name() == s)
}

/// Parse tolerante del proveedor LLM (acepta "openai" y "Openai").
fn parse_llm_provider(s: &str) -> Option<LlmProvider> {
    let s = s.trim().to_lowercase();
    LlmProvider::ALL.into_iter().find(|p| match p {
        LlmProvider::None => s == "none" || s == "no",
        LlmProvider::Openai => s == "openai",
        LlmProvider::Anthropic => s == "anthropic",
        LlmProvider::Ollama => s == "ollama",
        LlmProvider::Qdiv0 => s == "qdiv0" || s == "zai" || s == "z.ai",
        LlmProvider::Nan => s == "nan" || s == "nanbuilders" || s == "nan.builders",
    })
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
        data.check_updates = getb("check_updates", true);
        data.capture_link = getb("capture_link", false);
        data.batt_land_soc = clamp(getf("batt_land_soc", 12.0), 5.0, 40.0) as u8;
        data.gps_takeoff_min = clamp(getf("gps_takeoff_min", 12.0), 0.0, 20.0) as u8;
        data.gps_stable_s = clamp(getf("gps_stable_s", 10.0), 0.0, 120.0);
        // VUELO SIN GPS es solo de sesión: se confirma en cada despegue y nunca
        // se lee del disco (un settings.json viejo con `true` arranca en false).
        data.allow_no_gps_flight = false;
        data.geofence_alt_m = clamp(getf("geofence_alt_m", 60.0), 10.0, 120.0);
        data.geofence_dist_m = clamp(getf("geofence_dist_m", 60.0), 10.0, 200.0);
        data.deadzone = clamp(getf("deadzone", 0.08), 0.03, 0.25);
        data.detect = getb("detect", false);
        data.detect_conf = clamp(getf("detect_conf", 0.25), 0.05, 0.95);
        data.detect_sound = getb("detect_sound", true);
        data.detect_vibration = getb("detect_vibration", true);
        data.vision_models = obj
            .get("vision_models")
            .and_then(|x| x.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str())
                    .map(|v| v.trim().to_string())
                    .filter(|v| !v.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        data.fauna_model_id = obj
            .get("fauna_model_id")
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .trim()
            .to_string();
        data.detect_mode = obj
            .get("detect_mode")
            .and_then(|x| x.as_str())
            .and_then(parse_detect_mode)
            .unwrap_or_default();
        data.fauna_model = obj
            .get("fauna_model")
            .and_then(|x| x.as_str())
            .and_then(parse_fauna_model)
            .unwrap_or_default();
        data.llm_provider = obj
            .get("llm_provider")
            .and_then(|x| x.as_str())
            .and_then(parse_llm_provider)
            .unwrap_or_default();
        data.llm_model = obj
            .get("llm_model")
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .trim()
            .to_string();
        data.llm_api_key_env = obj
            .get("llm_api_key_env")
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .trim()
            .to_string();
        data.flights_dir_override = obj
            .get("flights_dir_override")
            .and_then(|x| x.as_str())
            .map(str::to_string)
            .filter(|s| !s.trim().is_empty());
        data.mavlink_endpoint = obj
            .get("mavlink_endpoint")
            .and_then(|x| x.as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("udpin:127.0.0.1:14550")
            .trim()
            .to_string();
        data.betaflight_serial = obj
            .get("betaflight_serial")
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .trim()
            .to_string();
        data.settings_v = 2;
        data
    }

    pub fn save(&self, path: impl AsRef<Path>) -> std::io::Result<PathBuf> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))?
            + "\n";
        crate::cred::atomic_write_text(path, &text)?;
        Ok(path.to_path_buf())
    }
}

/// Perfiles predefinidos. La UI los muestra tal cual; el usuario no los edita.
pub fn builtin_profiles() -> Vec<FlightProfile> {
    [
        (
            "primer-vuelo",
            FlightFields {
                gain: 0.35,
                expo: 0.2,
                deadzone: 0.12,
                batt_land_soc: 20,
                geofence_alt_m: 30.0,
                geofence_dist_m: 30.0,
                geofence_land: true,
                gps_takeoff_min: 12,
                gps_stable_s: 10.0,
                detect: false,
                detect_conf: 0.25,
            },
        ),
        (
            "fauna",
            FlightFields {
                gain: 0.5,
                expo: 0.3,
                deadzone: 0.1,
                batt_land_soc: 20,
                geofence_alt_m: 60.0,
                geofence_dist_m: 60.0,
                geofence_land: true,
                gps_takeoff_min: 12,
                gps_stable_s: 10.0,
                detect: true,
                detect_conf: 0.25,
            },
        ),
        (
            "bosque",
            FlightFields {
                gain: 0.5,
                expo: 0.3,
                deadzone: 0.1,
                batt_land_soc: 25,
                geofence_alt_m: 100.0,
                geofence_dist_m: 100.0,
                geofence_land: false,
                gps_takeoff_min: 12,
                gps_stable_s: 10.0,
                detect: false,
                detect_conf: 0.25,
            },
        ),
    ]
    .into_iter()
    .map(|(name, fields)| FlightProfile {
        name: name.to_string(),
        fields,
    })
    .collect()
}

const MAX_CUSTOM_PROFILES: usize = 8;

/// Lista de perfiles: predefinidos + los custom guardados en `perfiles.json` (junto a settings.json).
/// Un custom con el nombre de un predefinido lo sombrea; la dedupe va por nombre.
pub fn load_profiles(settings_path: impl AsRef<Path>) -> Vec<FlightProfile> {
    let mut out = builtin_profiles();
    let path = settings_path.as_ref().with_file_name("perfiles.json");
    if let Ok(raw) = std::fs::read_to_string(path) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
            let arr = v
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .filter_map(|x| serde_json::from_value::<FlightProfile>(x).ok())
                .filter(|p| !p.name.trim().is_empty());
            for p in arr {
                if let Some(f) = out.iter_mut().find(|x| x.name == p.name) {
                    f.fields = p.fields;
                } else {
                    out.push(p);
                }
            }
        }
    }
    out
}

/// Guarda el snapshot actual como perfil custom (máx 8, se recicla el más viejo si repite nombre).
/// Devuelve la lista actualizada de perfiles.
pub fn save_custom_profile(
    settings: &Settings,
    settings_path: impl AsRef<Path>,
    name: &str,
) -> std::io::Result<Vec<FlightProfile>> {
    let name = name.trim();
    if name.is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "nombre vacío",
        ));
    }
    let path = settings_path.as_ref().with_file_name("perfiles.json");
    // Si el fichero existe pero no se puede leer entero, ABORTAR: antes se
    // reescribía solo con el perfil nuevo y borraba todos los personalizados.
    let mut custom: Vec<FlightProfile> = match std::fs::read_to_string(&path) {
        Ok(raw) => serde_json::from_str::<Vec<FlightProfile>>(&raw).unwrap_or_else(|e| {
            // Entrada inválida (p. ej. perfil viejo sin campos nuevos): se
            // descarta SOLO esa, no el fichero entero.
            let salvados: Vec<FlightProfile> = serde_json::from_str::<Vec<serde_json::Value>>(&raw)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|v| serde_json::from_value(v).ok())
                .collect();
            let _ = e;
            salvados
        }),
        Err(_) => Vec::new(),
    };
    custom.retain(|p| p.name != name);
    let mut profile = settings.flight_profile();
    profile.name = name.to_string();
    custom.push(profile);
    let overflow = custom.len().saturating_sub(MAX_CUSTOM_PROFILES);
    custom.drain(0..overflow);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let text = serde_json::to_string_pretty(&custom)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))?
        + "\n";
    crate::cred::atomic_write_text(&path, &text)?;
    Ok(load_profiles(settings_path))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// VUELO SIN GPS es solo de sesión: si sobreviviera al reinicio, el piloto
    /// despegaría sin RTH días después sin acordarse de haberlo activado.
    #[test]
    fn allow_no_gps_flight_is_session_only() {
        let dir = std::env::temp_dir().join(format!("cometa-nogps-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("settings.json");
        let mut s = Settings::default();
        assert!(!s.allow_no_gps_flight, "apagado por defecto");
        s.allow_no_gps_flight = true;
        s.save(&p).unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(!text.contains("allow_no_gps_flight"), "no se escribe");
        assert!(!Settings::load(&p).allow_no_gps_flight, "no sobrevive");
        // Un settings.json de antes de 0.4.1 con el modo activo arranca sin él.
        std::fs::write(&p, r#"{"allow_no_gps_flight": true}"#).unwrap();
        assert!(
            !Settings::load(&p).allow_no_gps_flight,
            "lo viejo se ignora"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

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
        assert_eq!(s.gps_takeoff_min, 12); // ausente → default
        assert_eq!(s.gps_stable_s, 10.0);
        std::fs::write(&p, r#"{"gps_takeoff_min": 99, "gps_stable_s": 500.0}"#).unwrap();
        let s = Settings::load(&p);
        assert_eq!(s.gps_takeoff_min, 20); // clamp superior
        assert_eq!(s.gps_stable_s, 120.0);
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
    fn flight_profiles_save_load_roundtrip() {
        let dir = std::env::temp_dir().join(format!("cometa-profiles-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let sp = dir.join("settings.json");
        // Snapshot actual como perfil custom y reaplicarlo: idempotente.
        let s = Settings {
            gain: 0.42,
            expo: 0.15,
            deadzone: 0.09,
            batt_land_soc: 18,
            geofence_alt_m: 45.0,
            geofence_dist_m: 55.0,
            geofence_land: true,
            detect: true,
            detect_conf: 0.3,
            hud: false,
            ..Default::default()
        };
        let profiles = save_custom_profile(&s, &sp, "mi-vuelo").unwrap();
        assert!(profiles.iter().any(|p| p.name == "mi-vuelo"));
        assert_eq!(profiles.iter().filter(|p| p.name == "fauna").count(), 1);
        // settings.yaml paralelo: settings.json no se toca al guardar perfiles.
        assert!(!sp.exists());
        let mut back = Settings::default();
        let p = profiles.iter().find(|p| p.name == "mi-vuelo").unwrap();
        back.apply_flight_profile(p);
        let r = save_custom_profile(&back, &sp, "mi-vuelo").unwrap();
        let p2 = r.iter().find(|p| p.name == "mi-vuelo").unwrap();
        assert_eq!(p.fields, p2.fields, "guardar y aplicar es idempotente");
        // HUD no se toca al aplicar: el perfil solo rellena campos de vuelo.
        assert!(back.hud);
        // Aplicar un predefinido deja exactamente sus campos.
        let mut s2 = Settings::default();
        let fauna = builtin_profiles()
            .into_iter()
            .find(|p| p.name == "fauna")
            .unwrap();
        s2.apply_flight_profile(&fauna);
        assert_eq!(
            (s2.gain, s2.expo, s2.deadzone, s2.detect),
            (0.5, 0.3, 0.1, true)
        );
        assert_eq!(
            (s2.geofence_alt_m, s2.geofence_dist_m, s2.geofence_land),
            (60.0, 60.0, true)
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn custom_profiles_cap_eight_and_replace() {
        let dir = std::env::temp_dir().join(format!("cometa-profiles-cap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let sp = dir.join("settings.json");
        for i in 0..10 {
            save_custom_profile(&Settings::default(), &sp, &format!("p{i}")).unwrap();
        }
        let profiles = save_custom_profile(&Settings::default(), &sp, "p10").unwrap();
        let custom = profiles
            .iter()
            .filter(|p| !builtin_profiles().iter().any(|b| b.name == p.name))
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(custom.len(), 8, "máximo 8 custom: {custom:?}");
        assert_eq!(custom.first(), Some(&"p3"), "recicla los más viejos");
        // Renombrar con el mismo nombre reemplaza en sitio.
        let profiles = save_custom_profile(&Settings::default(), &sp, "p5").unwrap();
        let custom = profiles
            .iter()
            .filter(|p| !builtin_profiles().iter().any(|b| b.name == p.name))
            .count();
        assert_eq!(custom, 8);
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
