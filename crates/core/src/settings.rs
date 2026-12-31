//! Persistencia de ajustes de mando/seguridad en `settings.json`.
//! Port de `ally_neo/settings.py`, con las claves de YOLO (detect, detect_conf, avisos).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::detect::{DetectMode, FaunaModel, RATE_HZ};

/// Mid-stick setting for Betaflight over MSP. CRSF uses manual rate control.
pub const HOVER_THROTTLE_DEFAULT: f64 = 0.35;
pub const HOVER_THROTTLE_MIN: f64 = 0.15;
pub const HOVER_THROTTLE_MAX: f64 = 0.70;

/// SITL en cualquier interfaz: lo que ofrece la interfaz como primer enlace MAVLink.
pub const DEFAULT_MAVLINK_ENDPOINT: &str = "udpin:0.0.0.0:14550";
/// Velocidades de ELRS que ofrece la interfaz; cualquier otra se descarta al cargar.
pub const CRSF_BAUDS: [u32; 3] = [crate::crsf::BAUD_DEFAULT, 115_200, crate::crsf::BAUD_ALT];

/// Lowest, highest and step of every number a person can change. The same for a
/// file edited by hand, for a flight profile and for the interface.
pub const LIMITS: [(&str, [f64; 3]); 12] = [
    ("gain", [0.1, 1.0, 0.05]),
    ("expo", [0.0, 0.6, 0.05]),
    ("deadzone", [0.03, 0.25, 0.01]),
    (
        "hover_throttle",
        [HOVER_THROTTLE_MIN, HOVER_THROTTLE_MAX, 0.01],
    ),
    ("batt_land_soc", [5.0, 40.0, 1.0]),
    ("geofence_alt_m", [10.0, 120.0, 5.0]),
    ("geofence_dist_m", [10.0, 200.0, 5.0]),
    ("gps_takeoff_min", [0.0, 20.0, 1.0]),
    ("gps_stable_s", [0.0, 120.0, 5.0]),
    ("detect_conf", [0.05, 0.95, 0.05]),
    ("sound_volume", [0.0, 1.0, 0.05]),
    ("ui_zoom", [1.0, 2.0, 0.1]),
];

fn within(key: &str, value: f64) -> f64 {
    let (_, [lo, hi, _]) = LIMITS
        .iter()
        .find(|(name, _)| *name == key)
        .expect("a setting with limits");
    clamp(value, *lo, *hi)
}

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
    /// Fuente de control elegida (Mando o Teclado); se cambia solo en tierra.
    pub input_source: InputSource,
    /// What weighs more: battery life or speed.
    pub performance: Performance,
    pub fast_render: bool,
    pub deadzone: f64,
    /// Gas que manda un stick de gas con muelle al soltarlo (0..1), solo en
    /// Betaflight por MSP: abajo del todo = 0 %, suelto = esto, arriba = 100 %.
    pub hover_throttle: f64,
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
    /// Alertas sonoras de vuelo (despegue, aterrizaje, batería baja, pérdida de enlace).
    pub alert_sound: bool,
    /// Volumen maestro de alertas sonoras (0.0..=1.0).
    pub sound_volume: f32,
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
    /// IP del puente DroneBridge del último enlace MAVLink con éxito.
    pub dronebridge_host: String,
    /// Velocidad del módulo ELRS (CRSF) del último enlace con éxito.
    pub crsf_baud: u32,
    /// Canal AUX de armado del módulo ELRS (5..=16).
    pub crsf_arm_channel: u8,
    #[serde(default)]
    pub last_transport: String,
    /// DRIVER BETAFLIGHT: puerto serial del FC (COM4, /dev/ttyACM0…). Vacío =
    /// autodetección por VID:PID de la lista de FC conocidos.
    pub betaflight_serial: String,
    /// POSICIÓN DEL PILOTO: puerto del receptor GNSS USB. Vacío = solo receptores
    /// reconocibles por USB (u-blox, Septentrio, NovAtel).
    pub pilot_gnss_port: String,
    /// POSICIÓN DEL PILOTO: ubicación de Windows si no hay receptor (opcional).
    pub pilot_windows_location: bool,
    /// POSICIÓN DEL PILOTO: respaldo aproximado por IP si no hay GPS ni Windows.
    pub pilot_ip_location: bool,
    /// Zonas UAS de ENAIRE en el mapa (datos oficiales descargados por el piloto).
    pub enaire_show: bool,
    pub enaire_aero: bool,
    pub enaire_urbano: bool,
    pub enaire_infra: bool,
    /// METEOROLOGÍA (opt-in): consulta Open-Meteo. Apagado por defecto.
    pub weather_enabled: bool,
    /// METEOROLOGÍA: segundo interruptor de bloqueo de despegue con viento en límite.
    pub weather_block_takeoff: bool,
    /// ADS-B (opt-in). Apagado: no hay consulta de red.
    pub traffic_enabled: bool,
    /// URL del receptor local o de adsb.lol. Nunca guarda una clave.
    pub traffic_url: String,
    /// Permite adsb.lol. La clave se lee de `traffic.key`, no de aquí.
    pub traffic_cloud: bool,
    /// 2: ganancia 60 % + expo 20 % por defecto (antes 35 % sin expo).
    pub settings_v: u8,
    /// Desactiva fundidos y desplazamientos de la interfaz. Los avisos de
    /// vuelo (enlace, batería, SEGURO, confirmaciones) no dependen de esto.
    /// `COMETA_REDUCED_MOTION=1` y la preferencia del sistema también lo activan.
    pub reduced_motion: bool,
    /// Size of the whole interface on top of the one that fits the window (1..=2).
    pub ui_zoom: f32,
    /// Voz local del asistente. Apagada hasta que el piloto la active.
    /// No guarda audio ni la ruta de una clave.
    pub voice_enabled: bool,
    /// Ruta opcional del modelo whisper. Vacía: la ruta por defecto bajo los datos.
    pub whisper_model: String,
    /// Panel web local de solo lectura. Apagado por defecto.
    pub web_panel_enabled: bool,
    /// Interfaz de escucha del panel: loopback, LAN o Tailscale.
    pub web_panel_scope: WebPanelScope,
    /// Puerto del panel web local.
    pub web_panel_port: u16,
    /// Panel persistente en Cometapp Cloud: sincronización opcional.
    pub cloud_sync_enabled: bool,
    /// Servidor de Cometapp Cloud.
    pub cloud_api_base: String,
    /// Subir los MP4 de misión a la nube.
    pub cloud_include_videos: bool,
    /// Subir fotos manuales a la nube.
    pub cloud_include_photos: bool,
    /// Subir avistamientos (PNG + miniatura) a la nube.
    pub cloud_include_sightings: bool,
    /// Sincronizar automáticamente cuando cambian los vuelos.
    pub cloud_auto_sync: bool,
    /// Also send the cabin's live card (battery, link, wind) while the app is open.
    pub cloud_live: bool,
}

/// Alcance de escucha del panel web local.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WebPanelScope {
    #[default]
    Local,
    Lan,
    Tailscale,
}

impl WebPanelScope {
    pub fn code(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Lan => "lan",
            Self::Tailscale => "tailscale",
        }
    }
    pub fn from_code(s: &str) -> Self {
        match s.trim() {
            "lan" => Self::Lan,
            "tailscale" => Self::Tailscale,
            _ => Self::Local,
        }
    }
}

/// Fuente de mando elegida por el piloto. Nunca se cambia sola en vuelo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputSource {
    /// Mando físico (XInput / gamepad). Sin mando presente no hay eje que salga.
    #[default]
    Gamepad,
    /// Teclado WASD/flechas. Un mando conectado y quieto no lo inhibe.
    Keyboard,
}

impl InputSource {
    pub fn label_es(self) -> &'static str {
        match self {
            Self::Gamepad => "Mando",
            Self::Keyboard => "Teclado",
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Gamepad => "gamepad",
            Self::Keyboard => "keyboard",
        }
    }

    pub fn from_code(s: &str) -> Self {
        match s.trim() {
            "keyboard" => Self::Keyboard,
            _ => Self::Gamepad,
        }
    }
}

/// How hard vision and the simulator may work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Performance {
    Saver,
    #[default]
    Balanced,
    Max,
}

impl Performance {
    /// Images a second that vision looks at, at most. Trees do not move, and counting them
    /// without rest took 35 W on a Legion Go.
    pub fn vision_hz(self, mode: DetectMode) -> f64 {
        match (self, mode) {
            (Self::Saver, _) | (Self::Balanced, DetectMode::Census) => 4.0,
            _ => RATE_HZ,
        }
    }

    /// Milliseconds between two pictures of the simulator, to the closest number of refreshes.
    /// The flight goes at 60, so a screen of 144 can draw one of every two, or one of three.
    pub fn picture_ms(self) -> f64 {
        match self {
            Self::Saver => 19.5,
            Self::Balanced => 14.0,
            Self::Max => 0.0,
        }
    }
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
            input_source: InputSource::default(),
            performance: Performance::default(),
            fast_render: false,
            deadzone: 0.08,
            hover_throttle: HOVER_THROTTLE_DEFAULT,
            video_fill: false,
            hud: true,
            check_updates: true,
            capture_link: false,
            detect: false,
            detect_conf: 0.25,
            detect_sound: true,
            detect_vibration: true,
            alert_sound: true,
            sound_volume: 0.7,
            fauna_model: FaunaModel::default(),
            detect_mode: DetectMode::default(),
            vision_models: Vec::new(),
            fauna_model_id: String::new(),
            llm_provider: LlmProvider::default(),
            llm_model: String::new(),
            llm_api_key_env: String::new(),
            flights_dir_override: None,
            last_transport: String::new(),
            mavlink_endpoint: DEFAULT_MAVLINK_ENDPOINT.into(),
            dronebridge_host: String::new(),
            crsf_baud: crate::crsf::BAUD_DEFAULT,
            crsf_arm_channel: 5,
            betaflight_serial: String::new(),
            pilot_gnss_port: String::new(),
            pilot_windows_location: false,
            pilot_ip_location: true,
            enaire_show: true,
            enaire_aero: true,
            enaire_urbano: true,
            enaire_infra: true,
            weather_enabled: false,
            weather_block_takeoff: false,
            traffic_enabled: false,
            traffic_url: String::new(),
            traffic_cloud: false,
            settings_v: 2,
            reduced_motion: false,
            ui_zoom: 1.0,
            voice_enabled: false,
            whisper_model: String::new(),
            web_panel_enabled: false,
            web_panel_scope: WebPanelScope::Local,
            web_panel_port: 8090,
            cloud_sync_enabled: false,
            cloud_api_base: "https://app.cometapp.org".into(),
            cloud_include_videos: true,
            cloud_include_photos: true,
            cloud_include_sightings: true,
            cloud_auto_sync: true,
            cloud_live: false,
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
        // Same limits as Settings::load: perfiles.json is also user-editable.
        self.gain = within("gain", f.gain);
        self.expo = within("expo", f.expo);
        self.deadzone = within("deadzone", f.deadzone);
        self.batt_land_soc = within("batt_land_soc", f.batt_land_soc as f64) as u8;
        self.geofence_alt_m = within("geofence_alt_m", f.geofence_alt_m);
        self.geofence_dist_m = within("geofence_dist_m", f.geofence_dist_m);
        self.geofence_land = f.geofence_land;
        self.gps_takeoff_min = within("gps_takeoff_min", f.gps_takeoff_min as f64) as u8;
        self.gps_stable_s = within("gps_stable_s", f.gps_stable_s);
        self.detect = f.detect;
        self.detect_conf = within("detect_conf", f.detect_conf);
    }

    /// Recuerda el enlace ELRS que acaba de abrirse bien.
    pub fn remember_crsf(&mut self, baud: u32, arm_channel: u8) {
        if CRSF_BAUDS.contains(&baud) {
            self.crsf_baud = baud;
        }
        self.crsf_arm_channel = arm_channel.clamp(5, 16);
    }

    /// Recuerda el endpoint MAVLink que acaba de abrirse bien (y, si es de
    /// DroneBridge, la IP del puente).
    pub fn remember_mavlink(&mut self, endpoint: &str) {
        let endpoint = endpoint.trim();
        if !(endpoint.starts_with("udpin:") || endpoint.starts_with("udpout:")) {
            return;
        }
        self.mavlink_endpoint = endpoint.to_string();
        if let Some(host) = bridge_host_of(endpoint) {
            self.dronebridge_host = host.to_string();
        }
    }

    /// Línea del registro de arranque: cómo se ve y cómo responde, sin datos privados.
    pub fn summary(&self) -> String {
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
        let llm_provider = match self.llm_provider {
            LlmProvider::None => "none",
            LlmProvider::Openai => "openai",
            LlmProvider::Anthropic => "anthropic",
            LlmProvider::Ollama => "ollama",
            LlmProvider::Qdiv0 => "qdiv0",
            LlmProvider::Nan => "nan",
        };
        let llm_model = if self.llm_model.is_empty() {
            "-"
        } else {
            self.llm_model.as_str()
        };
        format!(
            "input={} performance={:?} fast_render={} video_fill={} hud={} detect={} detect_conf={:.2} fauna_model={} llm_provider={llm_provider} llm_model={llm_model} gain={}% expo={}% deadzone={}% hover={}% mode={} inverted={}",
            self.input_source.code(),
            self.performance,
            self.fast_render,
            self.video_fill,
            self.hud,
            self.detect,
            self.detect_conf,
            self.fauna_model.label(),
            (self.gain * 100.0).round() as i64,
            (self.expo * 100.0).round() as i64,
            (self.deadzone * 100.0).round() as i64,
            (self.hover_throttle * 100.0).round() as i64,
            self.mode,
            if inverted.is_empty() { "none".to_string() } else { inverted.join(",") },
        )
    }
}

/// Quita claves y hosts prohibidos. Una URL a medias se conserva para poder seguir escribiéndola.
fn traffic_url_kept(raw: &str) -> String {
    let url: String = raw.trim().chars().take(300).collect();
    if url.is_empty() {
        return url;
    }
    if matches!(
        crate::traffic::validate_source(&url, true),
        Err(crate::traffic::SourceError::EmbeddedKey)
            | Err(crate::traffic::SourceError::Credentials)
            | Err(crate::traffic::SourceError::Forbidden)
    ) {
        String::new()
    } else {
        url
    }
}

/// Una ruta de modelo no puede colar una clave. Si el texto parece un secreto, se tira.
fn voice_path_kept(raw: &str) -> String {
    let path = raw.trim();
    if path.is_empty() || path.chars().count() > 300 {
        return String::new();
    }
    let lower = path.to_ascii_lowercase();
    if lower.contains("api_key")
        || lower.contains("key=")
        || lower.contains("token")
        || lower.contains("secret")
        || lower.contains("password")
    {
        return String::new();
    }
    path.to_string()
}

/// Host of a DroneBridge `udpout:<host>:<port>` endpoint (no port, no scheme).
fn bridge_host_of(endpoint: &str) -> Option<&str> {
    let (host, _) = endpoint.trim().strip_prefix("udpout:")?.rsplit_once(':')?;
    bridge_host_kept(host).then_some(host)
}

/// A plain host name or IP: what the DroneBridge field may hold.
fn bridge_host_kept(h: &str) -> bool {
    !h.is_empty()
        && h.len() <= 253
        && h.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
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
        Self::try_load(path).unwrap_or_default()
    }

    /// None: there is a file, but no settings can be read from it. The next
    /// change saves over it, so a copy of what it held stays in `<file>.bak`.
    pub fn try_load(path: impl AsRef<Path>) -> Option<Self> {
        let path = path.as_ref();
        // Bytes, not text: a file damaged into invalid UTF-8 must be kept too.
        let raw = match std::fs::read(path) {
            Ok(raw) => raw,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(Self::default()),
            Err(_) => {
                crate::cred::keep_unreadable_copy(path);
                return None;
            }
        };
        // Some Windows editors put a byte order mark before the JSON.
        let text = raw.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&raw);
        if text.trim_ascii().is_empty() {
            return Some(Self::default());
        }
        if let Ok(serde_json::Value::Object(stored)) = serde_json::from_slice(text) {
            return Some(Self::read(&stored));
        }
        crate::cred::keep_unreadable_copy(path);
        None
    }

    /// The same settings with one of them changed, inside its limits. None: there
    /// is no such setting, or it cannot hold that value.
    pub fn with(&self, key: &str, value: serde_json::Value) -> Option<Self> {
        let mut all = serde_json::to_value(self).ok()?;
        let slot = all.get_mut(key)?;
        if std::mem::discriminant(slot) != std::mem::discriminant(&value) {
            return None;
        }
        *slot = value.clone();
        let mut next = Self::read(all.as_object()?);
        next.allow_no_gps_flight = self.allow_no_gps_flight;
        // A word that is not one of its choices would fall back to the default.
        let unknown = value.is_string() && serde_json::to_value(&next).ok()?[key] != value;
        (!unknown).then_some(next)
    }

    fn read(obj: &serde_json::Map<String, serde_json::Value>) -> Self {
        let mut data = Self::default();
        let getf = |k: &str, d: f64| {
            obj.get(k)
                .and_then(|x| x.as_f64())
                .filter(|x| x.is_finite())
                .unwrap_or(d)
        };
        let getb = |k: &str, d: bool| obj.get(k).and_then(|x| x.as_bool()).unwrap_or(d);
        data.gain = within("gain", getf("gain", data.gain));
        data.expo = within("expo", getf("expo", 0.2));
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
        data.performance = obj
            .get("performance")
            .and_then(|x| serde_json::from_value(x.clone()).ok())
            .unwrap_or_default();
        data.fast_render = getb("fast_render", false);
        data.video_fill = getb("video_fill", false);
        data.hud = getb("hud", true);
        data.check_updates = getb("check_updates", true);
        data.capture_link = getb("capture_link", false);
        data.batt_land_soc = within("batt_land_soc", getf("batt_land_soc", 12.0)) as u8;
        data.gps_takeoff_min = within("gps_takeoff_min", getf("gps_takeoff_min", 12.0)) as u8;
        data.gps_stable_s = within("gps_stable_s", getf("gps_stable_s", 10.0));
        // VUELO SIN GPS es solo de sesión: se confirma en cada despegue y nunca
        // se lee del disco (un settings.json viejo con `true` arranca en false).
        data.allow_no_gps_flight = false;
        data.input_source = obj
            .get("input_source")
            .and_then(|x| x.as_str())
            .map(InputSource::from_code)
            .unwrap_or_default();
        data.geofence_alt_m = within("geofence_alt_m", getf("geofence_alt_m", 60.0));
        data.geofence_dist_m = within("geofence_dist_m", getf("geofence_dist_m", 60.0));
        data.deadzone = within("deadzone", getf("deadzone", 0.08));
        data.hover_throttle = within(
            "hover_throttle",
            getf("hover_throttle", HOVER_THROTTLE_DEFAULT),
        );
        data.detect = getb("detect", false);
        data.detect_conf = within("detect_conf", getf("detect_conf", 0.25));
        data.detect_sound = getb("detect_sound", true);
        data.detect_vibration = getb("detect_vibration", true);
        data.alert_sound = getb("alert_sound", true);
        data.sound_volume = within("sound_volume", getf("sound_volume", 0.7)) as f32;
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
        data.last_transport = obj
            .get("last_transport")
            .and_then(|v| v.as_str())
            .filter(|v| matches!(*v, "ble" | "udp" | "wifi" | "crsf" | "mavlink" | "msp"))
            .unwrap_or_default()
            .into();
        data.mavlink_endpoint = obj
            .get("mavlink_endpoint")
            .and_then(|x| x.as_str())
            .map(str::trim)
            .filter(|s| s.starts_with("udpin:") || s.starts_with("udpout:"))
            // The old default sits in every saved file though nobody typed it.
            .filter(|s| *s != "udpin:127.0.0.1:14550")
            .unwrap_or(DEFAULT_MAVLINK_ENDPOINT)
            .to_string();
        data.dronebridge_host = obj
            .get("dronebridge_host")
            .and_then(|x| x.as_str())
            .map(str::trim)
            .filter(|h| bridge_host_kept(h))
            .unwrap_or_default()
            .to_string();
        data.crsf_baud = obj
            .get("crsf_baud")
            .and_then(|x| x.as_u64())
            .and_then(|v| u32::try_from(v).ok())
            .filter(|v| CRSF_BAUDS.contains(v))
            .unwrap_or(crate::crsf::BAUD_DEFAULT);
        data.crsf_arm_channel = clamp(getf("crsf_arm_channel", 5.0), 5.0, 16.0) as u8;
        data.betaflight_serial = obj
            .get("betaflight_serial")
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .trim()
            .to_string();
        data.pilot_gnss_port = obj
            .get("pilot_gnss_port")
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .trim()
            .to_string();
        data.pilot_windows_location = getb("pilot_windows_location", false);
        data.pilot_ip_location = getb("pilot_ip_location", true);
        data.enaire_show = getb("enaire_show", true);
        data.enaire_aero = getb("enaire_aero", true);
        data.enaire_urbano = getb("enaire_urbano", true);
        data.enaire_infra = getb("enaire_infra", true);
        data.weather_enabled = getb("weather_enabled", false);
        data.weather_block_takeoff = getb("weather_block_takeoff", false);
        data.traffic_enabled = getb("traffic_enabled", false);
        data.traffic_cloud = getb("traffic_cloud", false);
        data.traffic_url = traffic_url_kept(
            obj.get("traffic_url")
                .and_then(|x| x.as_str())
                .unwrap_or_default(),
        );
        data.settings_v = 2;
        data.reduced_motion = getb("reduced_motion", false);
        data.ui_zoom = within("ui_zoom", getf("ui_zoom", 1.0)) as f32;
        data.voice_enabled = getb("voice_enabled", false);
        data.whisper_model = voice_path_kept(
            obj.get("whisper_model")
                .and_then(|x| x.as_str())
                .unwrap_or_default(),
        );
        data.web_panel_enabled = getb("web_panel_enabled", false);
        data.web_panel_scope = WebPanelScope::from_code(
            obj.get("web_panel_scope")
                .and_then(|x| x.as_str())
                .unwrap_or("local"),
        );
        data.web_panel_port = obj
            .get("web_panel_port")
            .and_then(|x| x.as_u64())
            .and_then(|v| u16::try_from(v).ok())
            .filter(|v| (1024..=65535).contains(v))
            .unwrap_or(8090);
        data.cloud_sync_enabled = getb("cloud_sync_enabled", false);
        data.cloud_api_base = obj
            .get("cloud_api_base")
            .and_then(|x| x.as_str())
            .map(|s| s.trim().trim_end_matches('/').to_string())
            .filter(|s| !s.is_empty() && s.len() <= 200)
            .unwrap_or_else(|| "https://app.cometapp.org".into());
        data.cloud_include_videos = getb("cloud_include_videos", true);
        data.cloud_include_photos = getb("cloud_include_photos", true);
        data.cloud_include_sightings = getb("cloud_include_sightings", true);
        data.cloud_auto_sync = getb("cloud_auto_sync", true);
        data.cloud_live = getb("cloud_live", false);
        data
    }

    pub fn save(&self, path: impl AsRef<Path>) -> std::io::Result<PathBuf> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut stored = self.clone();
        stored.traffic_url = traffic_url_kept(&stored.traffic_url);
        stored.whisper_model = voice_path_kept(&stored.whisper_model);
        let text = serde_json::to_string_pretty(&stored)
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
    let mut custom = custom_profiles(settings_path.as_ref())?;
    custom.retain(|p| p.name != name);
    let mut profile = settings.flight_profile();
    profile.name = name.to_string();
    custom.push(profile);
    let overflow = custom.len().saturating_sub(MAX_CUSTOM_PROFILES);
    custom.drain(0..overflow);
    write_custom_profiles(settings_path.as_ref(), &custom)?;
    Ok(load_profiles(settings_path))
}

/// Forgets a saved profile. A built-in one it shadowed comes back.
pub fn delete_custom_profile(
    settings_path: impl AsRef<Path>,
    name: &str,
) -> std::io::Result<Vec<FlightProfile>> {
    let mut custom = custom_profiles(settings_path.as_ref())?;
    custom.retain(|p| p.name != name);
    write_custom_profiles(settings_path.as_ref(), &custom)?;
    Ok(load_profiles(settings_path))
}

/// Names of the profiles the pilot saved, the only ones that can be deleted.
pub fn custom_profile_names(settings_path: impl AsRef<Path>) -> Vec<String> {
    let path = settings_path.as_ref().with_file_name("perfiles.json");
    let raw = std::fs::read_to_string(path).unwrap_or_default();
    let values: Vec<serde_json::Value> = serde_json::from_str(&raw).unwrap_or_default();
    values
        .into_iter()
        .filter_map(|v| serde_json::from_value::<FlightProfile>(v).ok())
        .map(|p| p.name)
        .collect()
}

/// An error leaves the file as it is: rewriting it would lose every profile.
fn custom_profiles(settings_path: &Path) -> std::io::Result<Vec<FlightProfile>> {
    let path = settings_path.with_file_name("perfiles.json");
    // Si el fichero existe pero no se puede leer entero, ABORTAR: antes se
    // reescribía solo con el perfil nuevo y borraba todos los personalizados.
    let custom: Vec<FlightProfile> = match std::fs::read_to_string(&path) {
        Ok(raw) => match serde_json::from_str::<Vec<FlightProfile>>(&raw) {
            Ok(list) => list,
            Err(_) if raw.trim().is_empty() => Vec::new(),
            Err(_) => {
                // Entrada inválida (p. ej. perfil viejo sin campos nuevos): se
                // descarta SOLO esa, no el fichero entero; un fichero que no es
                // un array JSON se deja intacto en vez de reescribirlo vacío.
                let values: Vec<serde_json::Value> = serde_json::from_str(&raw).map_err(|_| {
                    std::io::Error::new(std::io::ErrorKind::InvalidData, "perfiles.json corrupto")
                })?;
                let values_count = values.len();
                let salvados: Vec<FlightProfile> = values
                    .into_iter()
                    .filter_map(|v| serde_json::from_value(v).ok())
                    .collect();
                if salvados.len() < values_count {
                    // Do not silently lose legacy profiles: keep a copy first.
                    std::fs::write(path.with_extension("json.bak"), raw.as_bytes())?;
                }
                salvados
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e),
    };
    Ok(custom)
}

fn write_custom_profiles(settings_path: &Path, custom: &[FlightProfile]) -> std::io::Result<()> {
    let path = settings_path.with_file_name("perfiles.json");
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let text = serde_json::to_string_pretty(custom)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))?
        + "\n";
    crate::cred::atomic_write_text(&path, &text)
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
    fn a_byte_order_mark_does_not_reset_the_settings() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("settings.json");
        std::fs::write(&p, "\u{feff}{\"gain\":0.35,\"invert_pitch\":true}\r\n").unwrap();
        let s = Settings::try_load(&p).unwrap();
        assert_eq!((s.gain, s.invert_pitch), (0.35, true));
        assert!(!dir.path().join("settings.json.bak").exists());
    }

    #[test]
    fn settings_that_cannot_be_read_are_told_and_kept_aside() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("settings.json");
        let bak = dir.path().join("settings.json.bak");
        for fresh in [None, Some(""), Some(" \r\n")] {
            if let Some(raw) = fresh {
                std::fs::write(&p, raw).unwrap();
            }
            assert!(
                Settings::try_load(&p).is_some(),
                "{fresh:?}: nothing was lost"
            );
            assert!(!bak.exists());
        }
        let utf16 = [0xFF, 0xFE, b'{', 0, b'}', 0];
        for raw in [b"{\"gain\": 0.35, ".as_slice(), b"[1]", &utf16] {
            std::fs::write(&p, raw).unwrap();
            assert!(Settings::try_load(&p).is_none());
            Settings::load(&p).save(&p).unwrap();
            assert_eq!(std::fs::read(&bak).unwrap(), raw, "the only copy");
            assert!(Settings::try_load(&p).is_some());
        }
        // It is there, but this is not a file that can be opened.
        assert!(Settings::try_load(dir.path()).is_none());
        assert!(p.exists(), "a folder stays where it is");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |path, bits| {
                std::fs::set_permissions(path, PermissionsExt::from_mode(bits)).unwrap()
            };
            std::fs::write(&p, "{\"gain\":0.35}").unwrap();
            mode(&p, 0o000);
            // Root reads it all the same.
            if std::fs::read(&p).is_err() {
                assert!(Settings::try_load(&p).is_none());
                Settings::default().save(&p).unwrap();
                mode(&bak, 0o600);
                assert_eq!(std::fs::read(&bak).unwrap(), b"{\"gain\":0.35}");
            }
        }
    }

    #[test]
    fn one_setting_changes_inside_its_limits_and_leaves_the_rest_alone() {
        let stored = |s: &Settings| serde_json::to_value(s).unwrap();
        let before = Settings {
            gain: 0.8,
            sound_volume: 0.35,
            allow_no_gps_flight: true,
            mavlink_endpoint: "udpout:10.0.0.7:14550".into(),
            llm_provider: LlmProvider::Ollama,
            web_panel_scope: WebPanelScope::Tailscale,
            ..Default::default()
        };
        for (key, [lo, hi, step]) in LIMITS {
            assert!(step > 0. && step < hi - lo, "{key}");
            for (asked, kept) in [(-1e9, lo), (1e9, hi)] {
                let after = before.with(key, asked.into()).unwrap();
                assert_eq!(stored(&after)[key].as_f64(), Some(kept), "{key}");
                assert!(after.allow_no_gps_flight, "the session keeps its consent");
                let back = after.with(key, stored(&before)[key].clone()).unwrap();
                assert_eq!(stored(&back), stored(&before), "{key}");
            }
        }
        assert!(!before.with("hud", false.into()).unwrap().hud);
        assert!(before.with("hud", 0.into()).is_none(), "another kind");
        let saver = before.with("performance", "saver".into()).unwrap();
        assert_eq!(saver.performance, Performance::Saver);
        assert!(before.with("performance", "turbo".into()).is_none());
        let mode = before.with("detect_mode", "Census".into()).unwrap();
        assert_eq!(mode.detect_mode, DetectMode::Census);
        assert!(before.with("detect_mode", "Moon".into()).is_none());
        assert!(before.with("allow_no_gps_flight", false.into()).is_none());
        assert!(before.with("nothing", 1.into()).is_none());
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
    fn deleting_a_profile_keeps_the_others_and_never_rewrites_a_broken_file() {
        let dir = tempfile::tempdir().unwrap();
        let sp = dir.path().join("settings.json");
        let settings = Settings::default();
        save_custom_profile(&settings, &sp, "one").unwrap();
        save_custom_profile(&settings, &sp, "bosque").unwrap();
        let left = delete_custom_profile(&sp, "bosque").unwrap();
        assert_eq!(custom_profile_names(&sp), ["one"]);
        assert!(
            left.iter().any(|p| p.name == "bosque"),
            "the built-in one stays"
        );
        std::fs::write(dir.path().join("perfiles.json"), "{broken").unwrap();
        assert!(delete_custom_profile(&sp, "one").is_err());
        let raw = std::fs::read_to_string(dir.path().join("perfiles.json")).unwrap();
        assert_eq!(raw, "{broken");
    }

    #[test]
    fn flight_profiles_clamp_and_corrupt_files_are_preserved() {
        let dir = tempfile::tempdir().unwrap();
        let sp = dir.path().join("settings.json");
        let extreme = Settings {
            gain: 99.0,
            expo: -1.0,
            deadzone: f64::NAN,
            batt_land_soc: 255,
            geofence_alt_m: 999.0,
            geofence_dist_m: 1.0,
            gps_takeoff_min: 99,
            gps_stable_s: f64::INFINITY,
            detect_conf: 9.0,
            ..Default::default()
        };
        let mut target = Settings::default();
        target.apply_flight_profile(&extreme.flight_profile());
        assert_eq!(target.gain, 1.0);
        assert_eq!(target.expo, 0.0);
        assert_eq!(target.deadzone, 0.03);
        assert_eq!(target.batt_land_soc, 40);
        assert_eq!(target.geofence_alt_m, 120.0);
        assert_eq!(target.geofence_dist_m, 10.0);
        assert_eq!(target.gps_takeoff_min, 20);
        assert_eq!(target.gps_stable_s, 120.0);
        assert_eq!(target.detect_conf, 0.95);
        let path = dir.path().join("perfiles.json");
        std::fs::write(&path, "{not json").unwrap();
        assert!(save_custom_profile(&Settings::default(), &sp, "x").is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{not json");
        // An empty file and old unreadable entries must not block new profiles.
        std::fs::write(&path, "").unwrap();
        assert!(save_custom_profile(&Settings::default(), &sp, "x").is_ok());
        std::fs::write(&path, r#"[{"name":"viejo"}]"#).unwrap();
        assert!(save_custom_profile(&Settings::default(), &sp, "y").is_ok());
        assert_eq!(
            std::fs::read_to_string(path.with_extension("json.bak")).unwrap(),
            r#"[{"name":"viejo"}]"#
        );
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

    /// Every persisted field must come back from disk. The struct is built
    /// without `..Default::default()` so a new field breaks compilation here,
    /// and each value differs from its default so a field nobody reads fails.
    #[test]
    fn every_field_survives_a_roundtrip() {
        let dir = std::env::temp_dir().join(format!("cometa-settings-all-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("settings.json");
        let s = Settings {
            gain: 0.7,
            expo: 0.3,
            mode: 1,
            invert_throttle: true,
            invert_yaw: true,
            invert_pitch: true,
            invert_roll: true,
            batt_land_soc: 21,
            geofence_alt_m: 45.0,
            geofence_dist_m: 90.0,
            geofence_land: true,
            gps_takeoff_min: 8,
            gps_stable_s: 5.0,
            allow_no_gps_flight: false,
            input_source: InputSource::Keyboard,
            performance: Performance::Max,
            fast_render: true,
            deadzone: 0.1,
            hover_throttle: 0.5,
            video_fill: true,
            hud: false,
            check_updates: false,
            capture_link: true,
            detect: true,
            detect_conf: 0.4,
            detect_sound: false,
            detect_vibration: false,
            alert_sound: false,
            sound_volume: 0.25,
            fauna_model: FaunaModel::ALL[FaunaModel::ALL.len() - 1],
            detect_mode: DetectMode::ALL[DetectMode::ALL.len() - 1],
            vision_models: vec!["m1-vigilancia".into()],
            fauna_model_id: "yolo-x".into(),
            llm_provider: LlmProvider::Ollama,
            llm_model: "llama4".into(),
            llm_api_key_env: "MY_KEY".into(),
            flights_dir_override: Some("/tmp/vuelos".into()),
            mavlink_endpoint: "udpout:10.0.0.8:14550".into(),
            dronebridge_host: "10.0.0.8".into(),
            crsf_baud: 115_200,
            crsf_arm_channel: 7,
            last_transport: "crsf".into(),
            betaflight_serial: "COM4".into(),
            pilot_gnss_port: "COM7".into(),
            pilot_windows_location: true,
            pilot_ip_location: false,
            enaire_show: false,
            enaire_aero: false,
            enaire_urbano: false,
            enaire_infra: false,
            weather_enabled: true,
            weather_block_takeoff: true,
            traffic_enabled: true,
            traffic_url: "http://192.168.1.5:8080".into(),
            traffic_cloud: true,
            settings_v: 2,
            reduced_motion: true,
            ui_zoom: 1.5,
            voice_enabled: true,
            whisper_model: "/tmp/whisper.bin".into(),
            web_panel_enabled: true,
            web_panel_scope: WebPanelScope::Lan,
            web_panel_port: 9000,
            cloud_sync_enabled: true,
            cloud_api_base: "https://example.org".into(),
            cloud_include_videos: false,
            cloud_include_photos: false,
            cloud_include_sightings: false,
            cloud_auto_sync: false,
            cloud_live: true,
        };
        let d = serde_json::to_value(Settings::default()).unwrap();
        let want = serde_json::to_value(&s).unwrap();
        for (k, v) in want
            .as_object()
            .unwrap()
            .iter()
            .filter(|(k, _)| *k != "settings_v")
        {
            assert_ne!(
                d.get(k),
                Some(v),
                "`{k}` equals its default: the test proves nothing"
            );
        }
        s.save(&p).unwrap();
        let got = serde_json::to_value(Settings::load(&p)).unwrap();
        assert_eq!(got, want);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn connection_data_is_validated_on_load_and_remembered() {
        let dir = std::env::temp_dir().join(format!("cometa-settings-conn-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("settings.json");
        std::fs::write(
            &p,
            r#"{"mavlink_endpoint":"serial:COM3:57600","dronebridge_host":"a b;rm","crsf_baud":12345,"crsf_arm_channel":99}"#,
        )
        .unwrap();
        let s = Settings::load(&p);
        assert_eq!(s.mavlink_endpoint, DEFAULT_MAVLINK_ENDPOINT);
        assert_eq!(s.dronebridge_host, "");
        assert_eq!(s.crsf_baud, crate::crsf::BAUD_DEFAULT);
        assert_eq!(s.crsf_arm_channel, 16);
        let mut s = Settings::default();
        s.remember_mavlink("udpout:10.0.0.8:14550");
        s.remember_crsf(crate::crsf::BAUD_ALT, 6);
        s.remember_mavlink("serial:COM3:57600"); // not a transport: ignored
        s.save(&p).unwrap();
        let s = Settings::load(&p);
        assert_eq!(s.mavlink_endpoint, "udpout:10.0.0.8:14550");
        assert_eq!(s.dronebridge_host, "10.0.0.8");
        assert_eq!(
            (s.crsf_baud, s.crsf_arm_channel),
            (crate::crsf::BAUD_ALT, 6)
        );
        // The old default, written by every save, gives way to the new one.
        std::fs::write(&p, r#"{"mavlink_endpoint":"udpin:127.0.0.1:14550"}"#).unwrap();
        assert_eq!(
            Settings::load(&p).mavlink_endpoint,
            DEFAULT_MAVLINK_ENDPOINT
        );
        // A SITL endpoint does not erase the bridge IP.
        let mut s = s;
        s.remember_mavlink("udpin:0.0.0.0:14550");
        assert_eq!(s.dronebridge_host, "10.0.0.8");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn save_load_roundtrip() {
        let dir = std::env::temp_dir().join(format!("cometa-settings-rt-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("settings.json");
        let s = Settings {
            last_transport: "crsf".into(),
            gain: 0.8,
            invert_yaw: true,
            ..Default::default()
        };
        s.save(&p).unwrap();
        let s2 = Settings::load(&p);
        assert_eq!(s2.gain, 0.8);
        assert_eq!(s2.last_transport, "crsf");
        assert!(s2.invert_yaw);
        // JSON corrupto o tipos erróneos caen a defaults sin pánico.
        std::fs::write(
            &p,
            r#"{"gain": "fast", "mode": 99, "deadzone": -5, "hover_throttle": 5}"#,
        )
        .unwrap();
        let s3 = Settings::load(&p);
        assert_eq!(s3.gain, 0.6);
        assert!(s3.last_transport.is_empty());
        assert_eq!(s3.mode, 2);
        assert_eq!(s3.deadzone, 0.03);
        assert_eq!(s3.hover_throttle, HOVER_THROTTLE_MAX);
        // Un settings.json de antes del ajuste flota al 35 %, no al 50 %.
        std::fs::write(&p, r#"{"gain": 0.8}"#).unwrap();
        assert_eq!(Settings::load(&p).hover_throttle, HOVER_THROTTLE_DEFAULT);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn traffic_is_off_by_default_and_a_key_never_lands_in_settings() {
        let fresh = Settings::default();
        assert!(!fresh.traffic_enabled);
        assert!(!fresh.traffic_cloud);
        assert!(fresh.traffic_url.is_empty());
        let dir = std::env::temp_dir().join(format!("cometa-traffic-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        let mut saved = Settings {
            traffic_enabled: true,
            traffic_url: "http://127.0.0.1:8080/data/aircraft.json?api_key=pilot-secret".into(),
            traffic_cloud: true,
            ..Default::default()
        };
        saved.save(&path).unwrap();
        let raw = std::fs::read_to_string(&path).unwrap();
        assert!(!raw.contains("pilot-secret"));
        assert!(!raw.contains("api_key="));
        assert!(!raw.contains("x-api-key"));
        let loaded = Settings::load(&path);
        assert!(loaded.traffic_enabled);
        assert!(loaded.traffic_cloud);
        assert!(loaded.traffic_url.is_empty());
        saved.traffic_url = "http://192.168.1.20:8080/data/aircraft.json".into();
        saved.save(&path).unwrap();
        assert_eq!(
            Settings::load(&path).traffic_url,
            "http://192.168.1.20:8080/data/aircraft.json"
        );
        std::fs::write(
            &path,
            r#"{"traffic_url":"https://opensky-network.org/api/states/all","traffic_enabled":true}"#,
        )
        .unwrap();
        let banned = Settings::load(&path);
        assert!(banned.traffic_url.is_empty());
        assert!(banned.traffic_enabled);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn input_source_roundtrips_and_unknown_defaults_to_gamepad() {
        let dir = std::env::temp_dir().join(format!("cometa-input-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("settings.json");
        let mut s = Settings::default();
        assert_eq!(s.input_source, InputSource::Gamepad);
        s.input_source = InputSource::Keyboard;
        s.save(&p).unwrap();
        assert_eq!(Settings::load(&p).input_source, InputSource::Keyboard);
        std::fs::write(&p, r#"{"input_source":"weird"}"#).unwrap();
        assert_eq!(Settings::load(&p).input_source, InputSource::Gamepad);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn balanced_rests_only_where_nobody_misses_it() {
        let hz = |p: Performance| DetectMode::ALL.map(|mode| (mode, p.vision_hz(mode)));
        for (mode, rate) in hz(Performance::Balanced) {
            let census = mode == DetectMode::Census;
            assert_eq!(rate, if census { 4.0 } else { RATE_HZ });
        }
        assert!(hz(Performance::Saver).iter().all(|(_, rate)| *rate == 4.0));
        assert!(hz(Performance::Max)
            .iter()
            .all(|(_, rate)| *rate == RATE_HZ));
        // Pictures a second on a screen, as `tick` of the page has them.
        let pictures = |p: Performance, screen: f64| {
            let refresh = 1000.0 / screen;
            screen / (p.picture_ms() / refresh).round().max(1.0)
        };
        let on_a_legion = [Performance::Saver, Performance::Balanced, Performance::Max]
            .map(|p| pictures(p, 144.0));
        assert_eq!(on_a_legion, [48.0, 72.0, 144.0]);
        assert_eq!(pictures(Performance::Saver, 60.0), 60.0);
    }

    #[test]
    fn reduced_motion_defaults_off_and_roundtrips() {
        assert!(!Settings::default().reduced_motion);
        let dir = std::env::temp_dir().join(format!("cometa-motion-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("settings.json");
        std::fs::write(&p, r#"{"gain": 0.6}"#).unwrap();
        assert!(
            !Settings::load(&p).reduced_motion,
            "un ajuste viejo sigue con movimiento"
        );
        let s = Settings {
            reduced_motion: true,
            ..Default::default()
        };
        s.save(&p).unwrap();
        assert!(Settings::load(&p).reduced_motion);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn web_panel_is_off_by_default_and_roundtrips() {
        let fresh = Settings::default();
        assert!(!fresh.web_panel_enabled);
        assert_eq!(fresh.web_panel_scope, WebPanelScope::Local);
        assert_eq!(fresh.web_panel_port, 8090);
        let path =
            std::env::temp_dir().join(format!("cometa-web-settings-{}.json", std::process::id()));
        let saved = Settings {
            web_panel_enabled: true,
            web_panel_scope: WebPanelScope::Tailscale,
            web_panel_port: 9123,
            ..Default::default()
        };
        saved.save(&path).unwrap();
        let loaded = Settings::load(&path);
        let _ = std::fs::remove_file(&path);
        assert!(loaded.web_panel_enabled);
        assert_eq!(loaded.web_panel_scope, WebPanelScope::Tailscale);
        assert_eq!(loaded.web_panel_port, 9123);
    }

    #[test]
    fn voice_is_off_by_default_and_a_secret_never_lands_in_the_model_path() {
        let fresh = Settings::default();
        assert!(!fresh.voice_enabled);
        assert!(fresh.whisper_model.is_empty());
        let dir =
            std::env::temp_dir().join(format!("cometa-voice-settings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        let saved = Settings {
            voice_enabled: true,
            whisper_model: "whisper/ggml-base-q5_1.bin?api_key=pilot-secret".into(),
            ..Default::default()
        };
        saved.save(&path).unwrap();
        let raw = std::fs::read_to_string(&path).unwrap();
        assert!(!raw.contains("pilot-secret"));
        assert!(!raw.contains("api_key="));
        assert!(!raw.contains("whisper/ggml"));
        let loaded = Settings::load(&path);
        assert!(loaded.voice_enabled);
        assert!(loaded.whisper_model.is_empty());
        let clean = Settings {
            voice_enabled: true,
            whisper_model: "whisper/ggml-base-q5_1.bin".into(),
            ..Default::default()
        };
        clean.save(&path).unwrap();
        assert_eq!(
            Settings::load(&path).whisper_model,
            "whisper/ggml-base-q5_1.bin"
        );
        std::fs::remove_dir_all(&dir).ok();
    }
}
