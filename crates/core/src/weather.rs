//! Meteorología de vuelo **opt-in** (plan maestro 1.5, sección 3).
//!
//! Informativo: **no es permiso ni orden de vuelo**, no sustituye al juicio del piloto
//! ni a la normativa. Atribución obligatoria de los datos: [`ATTRIBUTION`]
//! («Weather data by Open-Meteo.com»; datos CC BY 4.0, servidor AGPL-3).
//!
//! Dos modelos **separados**, nunca `best_match` (que mezcla modelos y puede decir
//! «despejado» donde otro modelo ve niebla):
//! - [`ICON_MODEL`] (`icon_eu`): viento a 10/80/120 m, dirección y racha a 10 m.
//! - [`IFS_MODEL`] (`ecmwf_ifs`): visibilidad y `weather_code`, con su propia edad.
//!
//! **Dominio:** [`in_domain`] es una caja amplia Europa/Canarias/Ceuta (la máscara
//! real de ICON-EU no cubre toda Canarias). Dentro de la caja puede no haber datos
//! (`NoData`); fuera se responde `NoData` sin hacer HTTP ni usar otro modelo de
//! refuerzo. Enviar la consulta comunica una posición aproximada (~1 km: coordenadas
//! redondeadas a 2 decimales). No se guardan claves; el soporte de clave comercial
//! local (nunca argv/repo/log) queda fuera de este núcleo.
//!
//! La **demo** ([`demo_data`]) es puramente sintética: no tiene
//! cliente HTTP ni URL, así que no puede hacer red.

use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use chrono::{DateTime, NaiveDateTime};
use serde::{Deserialize, Serialize};

/// Atribución que la UI debe mostrar junto a los datos.
pub const ATTRIBUTION: &str = "Weather data by Open-Meteo.com";
/// Endpoint por defecto; inyectable en [`WeatherConfig::base_url`] para pruebas.
pub const DEFAULT_BASE_URL: &str = "https://api.open-meteo.com/v1/forecast";
/// Modelo de viento (nunca `best_match`).
pub const ICON_MODEL: &str = "icon_eu";
/// Modelo de visibilidad/código de cielo.
pub const IFS_MODEL: &str = "ecmwf_ifs";
/// Fresco: edad < 15 min.
pub const FRESH_S: i64 = 15 * 60;
/// Antiguo: edad ≤ 60 min (por encima, caducado).
pub const STALE_S: i64 = 60 * 60;
/// Aviso Neo: viento medio a 10 m ≥ 5,0 m/s.
pub const WARN_MEAN_MS: f64 = 5.0;
/// Aviso Neo: racha a 10 m ≥ 6,0 m/s.
pub const WARN_GUST_MS: f64 = 6.0;
/// Límite Neo: viento medio a 10 m ≥ 8,0 m/s.
pub const LIMIT_MEAN_MS: f64 = 8.0;
/// Caja de dominio (grados): Europa + Canarias + Ceuta. No es la máscara exacta de
/// ICON-EU (oficial ~29,5–70,5 N, 23,5 W–62,5 E): dentro puede faltar dato y se
/// devuelve «sin datos» sin fallback.
pub const DOMAIN_LAT_MIN: f64 = 27.0;
pub const DOMAIN_LAT_MAX: f64 = 72.0;
pub const DOMAIN_LON_MIN: f64 = -25.0;
pub const DOMAIN_LON_MAX: f64 = 45.0;
/// Distancia máxima aceptada entre `now` y la hora real de la serie.
pub const MAX_SAMPLE_SKEW_S: i64 = 3 * 3600;

const MAX_BODY_BYTES: usize = 256 * 1024;
const MAX_WIND_SPEED_MS: f64 = 120.0;
const MAX_GUST_MS: f64 = 150.0;
const MAX_VISIBILITY_M: f64 = 1_000_000.0;
const AIR_C: std::ops::RangeInclusive<f64> = -60.0..=60.0;
/// Below this the air is worth a note: a cold pack sags and lasts less. Cometa's own mark, not a maker's limit.
pub const COLD_BATTERY_C: f64 = 10.0;
const USER_AGENT: &str = concat!("Cometa/", env!("CARGO_PKG_VERSION"), " (weather)");

/// Estado de la meteorología en la UI (códigos estables para i18n/diagnóstico).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeatherState {
    /// Desactivada por ajuste (no se consulta nada).
    Off,
    /// Consulta en curso (lo pinta la UI mientras espera).
    Loading,
    /// Datos con edad < 15 min.
    Fresh,
    /// Datos con edad 15–60 min.
    Stale,
    /// Datos con edad > 60 min.
    Expired,
    /// Sin datos: apagado/red/dominio/caché inválida.
    NoData,
    /// Viento del simulador; nunca red.
    Demo,
}

impl WeatherState {
    /// Código estable (minúsculas, sin dependencias de idioma).
    pub fn code(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Loading => "loading",
            Self::Fresh => "fresh",
            Self::Stale => "stale",
            Self::Expired => "expired",
            Self::NoData => "nodata",
            Self::Demo => "demo",
        }
    }
}

/// Viento en una altura: media, racha y dirección (grados, de donde viene).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindSample {
    pub speed_ms: f64,
    /// Racha a 10 m; `None` en 80/120 m (no se piden).
    pub gust_ms: Option<f64>,
    /// Dirección a 10 m; `None` en 80/120 m.
    pub direction_deg: Option<f64>,
}

/// Viento ICON-EU con su hora de validez y su `fetched_at`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IconWind {
    pub at: i64,
    pub fetched_at: i64,
    pub wind_10m: WindSample,
    pub wind_80m: WindSample,
    pub wind_120m: WindSample,
    /// Air at 2 m. `None` without it, as in a `weather.json` saved by an older version.
    #[serde(default)]
    pub temp_c: Option<f64>,
}

/// Visibilidad/código de cielo ECMWF IFS con su hora y su `fetched_at`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IfsSky {
    pub at: i64,
    pub fetched_at: i64,
    pub visibility_m: Option<f64>,
    pub weather_code: Option<u8>,
}

/// Datos meteorológicos combinados de dos modelos separados.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WeatherData {
    pub latitude: f64,
    pub longitude: f64,
    pub icon: IconWind,
    pub ifs: IfsSky,
}

impl WeatherData {
    /// Edad en segundos de los datos ICON-EU (viento).
    pub fn icon_age_s(&self, now: i64) -> i64 {
        now.saturating_sub(self.icon.fetched_at).max(0)
    }

    /// Edad en segundos de los datos IFS (visibilidad/cielo).
    pub fn ifs_age_s(&self, now: i64) -> i64 {
        now.saturating_sub(self.ifs.fetched_at).max(0)
    }

    /// Edad en segundos de lo más viejo que se muestra (base de frescura).
    pub fn age_s(&self, now: i64) -> i64 {
        self.icon_age_s(now).max(self.ifs_age_s(now))
    }

    /// Estado de frescura (nunca `Off`/`Loading`/`NoData`/`Demo`: eso es de la UI).
    pub fn state(&self, now: i64) -> WeatherState {
        let age = self.age_s(now);
        if age < FRESH_S {
            WeatherState::Fresh
        } else if age <= STALE_S {
            WeatherState::Stale
        } else {
            WeatherState::Expired
        }
    }
}

/// Evaluación informativa de umbrales Neo a 10 m.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeatherAssessment {
    pub mean_ms: f64,
    pub gust_ms: f64,
    pub warning: bool,
    pub limit: bool,
    /// `"none"`, `"wind"`, `"gust"` o `"limit"`. El bloqueo de despegue efectivo
    /// es decisión de la UI (`weather_enabled && weather_block_takeoff` y datos
    /// frescos en límite); aquí solo se evalúa.
    pub reason: &'static str,
}

/// Evalúa viento/racha a 10 m (función pura). Aviso: media ≥ 5 o racha ≥ 6 m/s;
/// límite: media ≥ 8 m/s (la racha sola no activa el límite).
pub fn assess(data: &WeatherData) -> WeatherAssessment {
    let wind = &data.icon.wind_10m;
    let mean_ms = wind.speed_ms;
    let gust_ms = wind.gust_ms.unwrap_or(0.0);
    let limit = mean_ms >= LIMIT_MEAN_MS;
    let warning = limit || mean_ms >= WARN_MEAN_MS || gust_ms >= WARN_GUST_MS;
    let reason = if limit {
        "limit"
    } else if mean_ms >= WARN_MEAN_MS {
        "wind"
    } else if gust_ms >= WARN_GUST_MS {
        "gust"
    } else {
        "none"
    };
    WeatherAssessment {
        mean_ms,
        gust_ms,
        warning,
        limit,
        reason,
    }
}

/// Configuración del cliente. `base_url` inyectable para pruebas.
#[derive(Clone)]
pub struct WeatherConfig {
    pub base_url: String,
    pub timeout: Duration,
    pub https_only: bool,
    pub max_bytes: usize,
    /// Clave comercial opcional (se lee de `weather.key` en la carpeta de
    /// datos; nunca se guarda en ajustes, diagnóstico ni errores).
    pub api_key: Option<String>,
}

impl std::fmt::Debug for WeatherConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WeatherConfig")
            .field("base_url", &self.base_url)
            .field("timeout", &self.timeout)
            .field("https_only", &self.https_only)
            .field("max_bytes", &self.max_bytes)
            .field("api_key", &self.api_key.as_ref().map(|_| "[redacted]"))
            .finish()
    }
}

impl Default for WeatherConfig {
    fn default() -> Self {
        Self {
            base_url: DEFAULT_BASE_URL.to_string(),
            timeout: Duration::from_secs(8),
            https_only: true,
            max_bytes: MAX_BODY_BYTES,
            api_key: None,
        }
    }
}

/// ¿Cae el punto en la caja amplia Europa/Canarias/Ceuta? Falso si no es finito.
pub fn in_domain(latitude: f64, longitude: f64) -> bool {
    latitude.is_finite()
        && longitude.is_finite()
        && (DOMAIN_LAT_MIN..=DOMAIN_LAT_MAX).contains(&latitude)
        && (DOMAIN_LON_MIN..=DOMAIN_LON_MAX).contains(&longitude)
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Datos sintéticos de la demo: viento del simulador (~3 m/s del WSW, racha ~4,1).
/// Función pura: no hay cliente ni URL, es imposible que haga HTTP.
pub fn demo_data(now: i64) -> WeatherData {
    WeatherData {
        latitude: 40.42,
        longitude: -3.70,
        icon: IconWind {
            at: now,
            fetched_at: now,
            wind_10m: WindSample {
                speed_ms: 3.0,
                gust_ms: Some(4.1),
                direction_deg: Some(250.0),
            },
            wind_80m: WindSample {
                speed_ms: 3.6,
                gust_ms: None,
                direction_deg: None,
            },
            wind_120m: WindSample {
                speed_ms: 4.1,
                gust_ms: None,
                direction_deg: None,
            },
            temp_c: Some(18.0),
        },
        ifs: IfsSky {
            at: now,
            fetched_at: now,
            visibility_m: Some(20_000.0),
            weather_code: Some(1),
        },
    }
}

// ---------------------------------------------------------------------------
// Parseo estricto
// ---------------------------------------------------------------------------

struct Table {
    times: Vec<i64>,
    cols: HashMap<String, Vec<Option<f64>>>,
}

fn parse_hour(s: &str, offset_s: i64) -> Result<i64, String> {
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Ok(dt.timestamp());
    }
    for fmt in ["%Y-%m-%dT%H:%M", "%Y-%m-%dT%H:%M:%S"] {
        if let Ok(ndt) = NaiveDateTime::parse_from_str(s, fmt) {
            return Ok(ndt.and_utc().timestamp() - offset_s);
        }
    }
    Err(format!("hora no reconocida: {s}"))
}

fn parse_table(body: &str) -> Result<Table, String> {
    let v: serde_json::Value = serde_json::from_str(body)
        .map_err(|e| format!("respuesta de Open-Meteo no válida: {e}"))?;
    let offset_s = match v.get("utc_offset_seconds") {
        None => 0,
        Some(x) => x
            .as_i64()
            .filter(|o| o.abs() <= 14 * 3600)
            .ok_or("utc_offset_seconds inválido")?,
    };
    let hourly = v
        .get("hourly")
        .and_then(|h| h.as_object())
        .ok_or("respuesta sin hourly")?;
    let time_arr = hourly
        .get("time")
        .and_then(|t| t.as_array())
        .ok_or("respuesta sin hourly.time")?;
    if time_arr.is_empty() {
        return Err("serie horaria vacía".into());
    }
    let mut times = Vec::with_capacity(time_arr.len());
    for (i, t) in time_arr.iter().enumerate() {
        let s = t.as_str().ok_or_else(|| format!("hora[{i}] no es texto"))?;
        times.push(parse_hour(s, offset_s).map_err(|e| format!("hora[{i}] inválida: {e}"))?);
    }
    let mut cols = HashMap::new();
    for (name, arr) in hourly {
        if name == "time" {
            continue;
        }
        let arr = arr
            .as_array()
            .ok_or_else(|| format!("columna {name} no es lista"))?;
        if arr.len() != times.len() {
            return Err(format!(
                "columna {name} con {} valores y {} horas",
                arr.len(),
                times.len()
            ));
        }
        let mut out = Vec::with_capacity(arr.len());
        for (i, x) in arr.iter().enumerate() {
            if x.is_null() {
                out.push(None);
                continue;
            }
            let n = x
                .as_f64()
                .ok_or_else(|| format!("columna {name}[{i}] no es número"))?;
            if !n.is_finite() {
                return Err(format!("columna {name}[{i}] no es finita"));
            }
            out.push(Some(n));
        }
        cols.insert(name.clone(), out);
    }
    Ok(Table { times, cols })
}

fn col<'a>(table: &'a Table, name: &str) -> Result<&'a [Option<f64>], String> {
    table
        .cols
        .get(name)
        .map(Vec::as_slice)
        .ok_or_else(|| format!("falta la columna {name}"))
}

fn check_speed(v: f64, name: &str) -> Result<f64, String> {
    if (0.0..=MAX_WIND_SPEED_MS).contains(&v) {
        Ok(v)
    } else {
        Err(format!("{name} fuera de rango: {v}"))
    }
}

fn check_gust(v: f64) -> Result<f64, String> {
    if (0.0..=MAX_GUST_MS).contains(&v) {
        Ok(v)
    } else {
        Err(format!("wind_gusts_10m fuera de rango: {v}"))
    }
}

fn check_direction(v: f64) -> Result<f64, String> {
    if (0.0..=360.0).contains(&v) {
        Ok(v)
    } else {
        Err(format!("wind_direction_10m fuera de rango: {v}"))
    }
}

fn check_visibility(v: f64) -> Result<f64, String> {
    if (0.0..=MAX_VISIBILITY_M).contains(&v) {
        Ok(v)
    } else {
        Err(format!("visibility fuera de rango: {v}"))
    }
}

fn check_weather_code(v: f64) -> Result<u8, String> {
    if v.fract() == 0.0 && (0.0..=99.0).contains(&v) {
        Ok(v as u8)
    } else {
        Err(format!("weather_code inválido: {v}"))
    }
}

fn pick_nearest<T>(mut best: Option<(i64, T)>, dist: i64, value: T) -> Option<(i64, T)> {
    if dist > MAX_SAMPLE_SKEW_S {
        return best;
    }
    match &best {
        Some((bd, _)) if *bd <= dist => best,
        _ => {
            best = Some((dist, value));
            best
        }
    }
}

/// Parsea una respuesta ICON-EU y elige la hora real más cercana a `now`.
/// Filas con `null` se saltan; valores no finitos o fuera de rango son error.
pub fn parse_icon(body: &str, now: i64, fetched_at: i64) -> Result<IconWind, String> {
    let table = parse_table(body)?;
    let s10 = col(&table, "wind_speed_10m")?;
    let s80 = col(&table, "wind_speed_80m")?;
    let s120 = col(&table, "wind_speed_120m")?;
    let dir = col(&table, "wind_direction_10m")?;
    let gust = col(&table, "wind_gusts_10m")?;
    let mut best: Option<(i64, IconWind)> = None;
    for i in 0..table.times.len() {
        let (Some(v10), Some(v80), Some(v120), Some(vdir), Some(vgust)) =
            (s10[i], s80[i], s120[i], dir[i], gust[i])
        else {
            continue;
        };
        let wind_10m = WindSample {
            speed_ms: check_speed(v10, "wind_speed_10m")?,
            gust_ms: Some(check_gust(vgust)?),
            direction_deg: Some(check_direction(vdir)?),
        };
        let wind_80m = WindSample {
            speed_ms: check_speed(v80, "wind_speed_80m")?,
            gust_ms: None,
            direction_deg: None,
        };
        let wind_120m = WindSample {
            speed_ms: check_speed(v120, "wind_speed_120m")?,
            gust_ms: None,
            direction_deg: None,
        };
        let at = table.times[i];
        best = pick_nearest(
            best,
            (at - now).abs(),
            IconWind {
                at,
                fetched_at,
                wind_10m,
                wind_80m,
                wind_120m,
                // Only a note: a bad temperature must not cost the pilot the wind.
                temp_c: (table.cols.get("temperature_2m"))
                    .and_then(|column| column[i])
                    .filter(|degrees| AIR_C.contains(degrees)),
            },
        );
    }
    best.map(|(_, w)| w)
        .ok_or_else(|| "sin hora ICON-EU utilizable cerca de ahora".into())
}

/// Parsea una respuesta ECMWF IFS y elige la hora real más cercana a `now`.
pub fn parse_ifs(body: &str, now: i64, fetched_at: i64) -> Result<IfsSky, String> {
    let table = parse_table(body)?;
    let vis = col(&table, "visibility")?;
    let code = col(&table, "weather_code")?;
    let mut best: Option<(i64, IfsSky)> = None;
    for i in 0..table.times.len() {
        let visibility_m = match vis[i] {
            Some(v) => Some(check_visibility(v)?),
            None => None,
        };
        let weather_code = match code[i] {
            Some(c) => Some(check_weather_code(c)?),
            None => None,
        };
        if visibility_m.is_none() && weather_code.is_none() {
            continue;
        }
        let at = table.times[i];
        best = pick_nearest(
            best,
            (at - now).abs(),
            IfsSky {
                at,
                fetched_at,
                visibility_m,
                weather_code,
            },
        );
    }
    best.map(|(_, s)| s)
        .ok_or_else(|| "sin hora IFS utilizable cerca de ahora".into())
}

/// Combina dos respuestas ya descargadas (pura; útil para tests y para la UI).
pub fn parse_weather(
    icon_body: &str,
    ifs_body: &str,
    latitude: f64,
    longitude: f64,
    now: i64,
) -> Result<WeatherData, String> {
    if !in_domain(latitude, longitude) {
        return Err(format!(
            "fuera del dominio ICON-EU ({latitude:.2}, {longitude:.2})"
        ));
    }
    let data = WeatherData {
        latitude: round2(latitude),
        longitude: round2(longitude),
        icon: parse_icon(icon_body, now, now)?,
        ifs: parse_ifs(ifs_body, now, now)?,
    };
    if !is_valid(&data) {
        return Err("datos meteorológicos inválidos".into());
    }
    Ok(data)
}

fn is_valid(data: &WeatherData) -> bool {
    let wind_ok = |w: &WindSample, need_extras: bool| -> bool {
        w.speed_ms.is_finite()
            && (0.0..=MAX_WIND_SPEED_MS).contains(&w.speed_ms)
            && match w.gust_ms {
                Some(g) => g.is_finite() && (0.0..=MAX_GUST_MS).contains(&g),
                None => !need_extras,
            }
            && match w.direction_deg {
                Some(d) => d.is_finite() && (0.0..=360.0).contains(&d),
                None => !need_extras,
            }
    };
    let sky_ok = data
        .ifs
        .visibility_m
        .is_none_or(|v| v.is_finite() && (0.0..=MAX_VISIBILITY_M).contains(&v))
        && data.ifs.weather_code.is_none_or(|c| c <= 99);
    in_domain(data.latitude, data.longitude)
        && wind_ok(&data.icon.wind_10m, true)
        && wind_ok(&data.icon.wind_80m, false)
        && wind_ok(&data.icon.wind_120m, false)
        && data
            .icon
            .temp_c
            .is_none_or(|degrees| AIR_C.contains(&degrees))
        && sky_ok
        && data.icon.at > 0
        && data.ifs.at > 0
        && data.icon.fetched_at > 0
        && data.ifs.fetched_at > 0
}

// ---------------------------------------------------------------------------
// Cliente HTTP
// ---------------------------------------------------------------------------

fn key_param(key: Option<&str>) -> Result<String, String> {
    let Some(key) = key.map(str::trim).filter(|k| !k.is_empty()) else {
        return Ok(String::new());
    };
    if key.len() > 200
        || !key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err("clave de Open-Meteo no válida".into());
    }
    Ok(format!("&apikey={key}"))
}

fn icon_url(base: &str, lat: f64, lon: f64, key: &str) -> String {
    format!(
        "{base}?latitude={lat:.2}&longitude={lon:.2}&hourly=wind_speed_10m,wind_speed_80m,\
wind_speed_120m,wind_direction_10m,wind_gusts_10m,temperature_2m&models={ICON_MODEL}&wind_speed_unit=ms&\
timezone=auto&forecast_hours=24{key}"
    )
}

fn ifs_url(base: &str, lat: f64, lon: f64, key: &str) -> String {
    format!(
        "{base}?latitude={lat:.2}&longitude={lon:.2}&hourly=visibility,weather_code&\
models={IFS_MODEL}&timezone=auto&forecast_hours=24{key}"
    )
}

async fn get_json(client: &reqwest::Client, url: &str, max_bytes: usize) -> Result<String, String> {
    // Los errores nunca incluyen la URL: llevaría coordenadas o la clave.
    let mut resp = client
        .get(url)
        .send()
        .await
        .map_err(|_| "sin conexión con Open-Meteo".to_string())?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("Open-Meteo respondió {}", status.as_u16()));
    }
    if resp.content_length().is_some_and(|n| n > max_bytes as u64) {
        return Err("respuesta de Open-Meteo demasiado grande".into());
    }
    let mut buf = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|_| "respuesta de Open-Meteo ilegible".to_string())?
    {
        if buf.len() + chunk.len() > max_bytes {
            return Err("respuesta de Open-Meteo demasiado grande".into());
        }
        buf.extend_from_slice(&chunk);
    }
    String::from_utf8(buf).map_err(|_| "respuesta de Open-Meteo no es UTF-8".into())
}

async fn fetch_at(
    config: &WeatherConfig,
    latitude: f64,
    longitude: f64,
    now: i64,
) -> Result<WeatherData, String> {
    if !latitude.is_finite() || !longitude.is_finite() {
        return Err("coordenadas no finitas".into());
    }
    let lat = round2(latitude);
    let lon = round2(longitude);
    if !in_domain(lat, lon) {
        return Err(format!("fuera del dominio ICON-EU ({lat:.2}, {lon:.2})"));
    }
    let key = key_param(config.api_key.as_deref())?;
    let client = reqwest::Client::builder()
        .connect_timeout(config.timeout)
        .timeout(config.timeout)
        .https_only(config.https_only)
        .user_agent(USER_AGENT)
        .build()
        .map_err(|_| "cliente HTTP no válido".to_string())?;
    let icon_body = get_json(
        &client,
        &icon_url(&config.base_url, lat, lon, &key),
        config.max_bytes,
    )
    .await?;
    let ifs_body = get_json(
        &client,
        &ifs_url(&config.base_url, lat, lon, &key),
        config.max_bytes,
    )
    .await?;
    let data = WeatherData {
        latitude: lat,
        longitude: lon,
        icon: parse_icon(&icon_body, now, now)?,
        ifs: parse_ifs(&ifs_body, now, now)?,
    };
    if !is_valid(&data) {
        return Err("datos meteorológicos inválidos".into());
    }
    Ok(data)
}

/// Descarga ICON-EU (viento) e IFS (visibilidad/cielo) en dos peticiones separadas.
pub async fn fetch(
    config: &WeatherConfig,
    latitude: f64,
    longitude: f64,
) -> Result<WeatherData, String> {
    fetch_at(config, latitude, longitude, now_secs()).await
}

/// Como [`fetch`], pero abandona la petición en vuelo en cuanto `cancel` se activa.
/// Devuelve `Ok(None)` si se canceló antes de completar la descarga.
pub async fn fetch_cancellable(
    config: &WeatherConfig,
    latitude: f64,
    longitude: f64,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<Option<WeatherData>, String> {
    use std::sync::atomic::Ordering;
    if cancel.load(Ordering::Relaxed) {
        return Ok(None);
    }
    tokio::select! {
        result = fetch_at(config, latitude, longitude, now_secs()) => result.map(Some),
        _ = async {
            while !cancel.load(Ordering::Relaxed) {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        } => Ok(None),
    }
}

// ---------------------------------------------------------------------------
// Caché local `weather.json`
// ---------------------------------------------------------------------------

/// Carga tolerante: archivo ausente, corrupto, perfil antiguo o valores raros → `None`.
pub fn load_cache(path: &Path) -> Option<WeatherData> {
    let raw = std::fs::read_to_string(path).ok()?;
    let data: WeatherData = serde_json::from_str(&raw).ok()?;
    is_valid(&data).then_some(data)
}

/// Escritura atómica de `weather.json` en el directorio indicado por quien llama.
pub fn save_cache(path: &Path, data: &WeatherData) -> std::io::Result<()> {
    let text = serde_json::to_string_pretty(data)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))?
        + "\n";
    crate::cred::atomic_write_text(path, &text)
}

/// Refresco síncrono con configuración inyectable (pruebas/entornos).
/// Con `enabled=false` devuelve [`WeatherState::Off`] sin cliente, sin disco y sin red.
pub fn maybe_refresh_with(
    config: &WeatherConfig,
    enabled: bool,
    cache_path: &Path,
    latitude: f64,
    longitude: f64,
) -> WeatherState {
    maybe_refresh_at(config, enabled, cache_path, latitude, longitude, now_secs())
}

fn maybe_refresh_at(
    config: &WeatherConfig,
    enabled: bool,
    cache_path: &Path,
    latitude: f64,
    longitude: f64,
    now: i64,
) -> WeatherState {
    if !enabled {
        return WeatherState::Off;
    }
    if !latitude.is_finite() || !longitude.is_finite() {
        return WeatherState::NoData;
    }
    let lat = round2(latitude);
    let lon = round2(longitude);
    if !in_domain(lat, lon) {
        return WeatherState::NoData;
    }
    // La caché solo vale para el mismo punto redondeado (~1 km).
    let cached = load_cache(cache_path).filter(|d| d.latitude == lat && d.longitude == lon);
    if let Some(data) = &cached {
        let state = data.state(now);
        if state == WeatherState::Fresh {
            return state;
        }
    }
    let Ok(runtime) = crate::runtime::io() else {
        return cached.map(|d| d.state(now)).unwrap_or(WeatherState::NoData);
    };
    match runtime.block_on(fetch_at(config, latitude, longitude, now)) {
        Ok(data) => {
            let state = data.state(now);
            let _ = save_cache(cache_path, &data);
            state
        }
        Err(_) => cached.map(|d| d.state(now)).unwrap_or(WeatherState::NoData),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::thread::JoinHandle;

    fn fixture(city: &str, model: &str) -> &'static str {
        match (city, model) {
            ("madrid", "icon_eu") => {
                include_str!("../tests/fixtures/weather/madrid_icon_eu.json")
            }
            ("madrid", "ecmwf_ifs") => {
                include_str!("../tests/fixtures/weather/madrid_ecmwf_ifs.json")
            }
            ("pamplona", "icon_eu") => {
                include_str!("../tests/fixtures/weather/pamplona_icon_eu.json")
            }
            ("pamplona", "ecmwf_ifs") => {
                include_str!("../tests/fixtures/weather/pamplona_ecmwf_ifs.json")
            }
            ("barcelona", "icon_eu") => {
                include_str!("../tests/fixtures/weather/barcelona_icon_eu.json")
            }
            ("barcelona", "ecmwf_ifs") => {
                include_str!("../tests/fixtures/weather/barcelona_ecmwf_ifs.json")
            }
            ("ceuta", "icon_eu") => {
                include_str!("../tests/fixtures/weather/ceuta_icon_eu.json")
            }
            ("ceuta", "ecmwf_ifs") => {
                include_str!("../tests/fixtures/weather/ceuta_ecmwf_ifs.json")
            }
            _ => panic!("fixture desconocida: {city} {model}"),
        }
    }

    fn first_hour(body: &str) -> i64 {
        parse_table(body).unwrap().times[0]
    }

    fn sample_data() -> WeatherData {
        let icon = fixture("madrid", "icon_eu");
        let ifs = fixture("madrid", "ecmwf_ifs");
        let now = first_hour(icon) + 2 * 3600;
        parse_weather(icon, ifs, 40.42, -3.70, now).unwrap()
    }

    fn with_fetch_age(mut data: WeatherData, now: i64, age_s: i64) -> WeatherData {
        data.icon.fetched_at = now - age_s;
        data.ifs.fetched_at = now - age_s;
        data
    }

    fn with_wind(mut data: WeatherData, mean: f64, gust: f64) -> WeatherData {
        data.icon.wind_10m.speed_ms = mean;
        data.icon.wind_10m.gust_ms = Some(gust);
        data
    }

    /// Servidor HTTP mínimo para probar el cliente de verdad sin salir a internet.
    struct TestServer {
        base_url: String,
        hits: Arc<AtomicUsize>,
        requests: Arc<Mutex<Vec<String>>>,
        stop: Arc<AtomicBool>,
        handle: Option<JoinHandle<()>>,
    }

    impl TestServer {
        fn start(respond: Arc<dyn Fn(&str) -> String + Send + Sync>) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            let addr = listener.local_addr().unwrap();
            let hits = Arc::new(AtomicUsize::new(0));
            let requests = Arc::new(Mutex::new(Vec::new()));
            let stop = Arc::new(AtomicBool::new(false));
            let (h, reqs, s) = (hits.clone(), requests.clone(), stop.clone());
            let handle = std::thread::spawn(move || {
                while !s.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            h.fetch_add(1, Ordering::SeqCst);
                            stream.set_nonblocking(false).ok();
                            stream
                                .set_read_timeout(Some(Duration::from_millis(500)))
                                .ok();
                            let mut buf = [0u8; 8192];
                            let n = stream.read(&mut buf).unwrap_or(0);
                            let req = String::from_utf8_lossy(&buf[..n]).to_string();
                            reqs.lock().unwrap().push(req.clone());
                            let path = req
                                .lines()
                                .next()
                                .and_then(|l| l.split(' ').nth(1))
                                .unwrap_or("")
                                .to_string();
                            let body = respond(&path);
                            let resp = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\
Content-Length: {}\r\nConnection: close\r\n\r\n{}",
                                body.len(),
                                body
                            );
                            let _ = stream.write_all(resp.as_bytes());
                            let _ = stream.flush();
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        Err(_) => break,
                    }
                }
            });
            Self {
                base_url: format!("http://127.0.0.1:{}/v1/forecast", addr.port()),
                hits,
                requests,
                stop,
                handle: Some(handle),
            }
        }

        fn hits(&self) -> usize {
            self.hits.load(Ordering::SeqCst)
        }

        fn requests(&self) -> Vec<String> {
            self.requests.lock().unwrap().clone()
        }
    }

    impl Drop for TestServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            if let Some(h) = self.handle.take() {
                let _ = h.join();
            }
        }
    }

    fn fixture_server() -> TestServer {
        TestServer::start(Arc::new(|path| {
            if path.contains("models=icon_eu") {
                fixture("madrid", "icon_eu").to_string()
            } else if path.contains("models=ecmwf_ifs") {
                fixture("madrid", "ecmwf_ifs").to_string()
            } else {
                "{}".to_string()
            }
        }))
    }

    #[test]
    fn fixtures_madrid_pamplona_barcelona_ceuta_keep_models_separate() {
        for (city, lat, lon) in [
            ("madrid", 40.42, -3.70),
            ("pamplona", 42.81, -1.64),
            ("barcelona", 41.39, 2.17),
            ("ceuta", 35.89, -5.32),
        ] {
            let icon = fixture(city, "icon_eu");
            let ifs = fixture(city, "ecmwf_ifs");
            let icon_times = parse_table(icon).unwrap().times;
            let ifs_times = parse_table(ifs).unwrap().times;
            let idx = 3;
            let now = icon_times[idx] + 120;
            let data = parse_weather(icon, ifs, lat, lon, now).unwrap();
            assert_eq!(data.icon.at, icon_times[idx], "{city}: hora ICON-EU");
            assert_eq!(data.ifs.at, ifs_times[idx], "{city}: hora IFS");
            assert_eq!(data.latitude, round2(lat));
            assert_eq!(data.longitude, round2(lon));

            // Los valores vienen de cada modelo, no mezclados.
            let icon_v: serde_json::Value = serde_json::from_str(icon).unwrap();
            let ifs_v: serde_json::Value = serde_json::from_str(ifs).unwrap();
            assert!(icon_v["hourly"].get("visibility").is_none());
            assert!(ifs_v["hourly"].get("wind_speed_10m").is_none());
            let h = &icon_v["hourly"];
            assert_eq!(
                data.icon.wind_10m.speed_ms,
                h["wind_speed_10m"][idx].as_f64().unwrap()
            );
            assert_eq!(
                data.icon.wind_80m.speed_ms,
                h["wind_speed_80m"][idx].as_f64().unwrap()
            );
            assert_eq!(
                data.icon.wind_120m.speed_ms,
                h["wind_speed_120m"][idx].as_f64().unwrap()
            );
            assert_eq!(
                data.icon.wind_10m.direction_deg,
                h["wind_direction_10m"][idx].as_f64()
            );
            assert_eq!(
                data.icon.wind_10m.gust_ms,
                h["wind_gusts_10m"][idx].as_f64()
            );
            assert_eq!(
                data.ifs.visibility_m,
                ifs_v["hourly"]["visibility"][idx].as_f64()
            );
            assert_eq!(
                data.ifs.weather_code,
                ifs_v["hourly"]["weather_code"][idx]
                    .as_f64()
                    .map(|c| c as u8)
            );
            // Cada parser rechaza el JSON del otro modelo.
            assert!(parse_icon(ifs, now, now).is_err());
            assert!(parse_ifs(icon, now, now).is_err());
        }
    }

    #[test]
    fn nearest_hour_and_unordered_or_gapped_series() {
        let icon = fixture("madrid", "icon_eu");
        let base: serde_json::Value = serde_json::from_str(icon).unwrap();
        let times = parse_table(icon).unwrap().times;
        let now = times[4] + 600;
        // Serie al revés: debe seguir eligiendo la hora real más cercana.
        let mut rev = base.clone();
        for arr in rev["hourly"].as_object_mut().unwrap().values_mut() {
            arr.as_array_mut().unwrap().reverse();
        }
        let sample = parse_icon(&rev.to_string(), now, now).unwrap();
        assert_eq!(sample.at, times[4]);
        assert_eq!(
            sample.wind_10m.speed_ms,
            base["hourly"]["wind_speed_10m"][4].as_f64().unwrap()
        );

        // Hueco: quitamos la hora 4 y con now en la 6 debe elegir la 6.
        let mut gapped = base.clone();
        for arr in gapped["hourly"].as_object_mut().unwrap().values_mut() {
            arr.as_array_mut().unwrap().remove(4);
        }
        let sample = parse_icon(&gapped.to_string(), times[6] + 30, now).unwrap();
        assert_eq!(sample.at, times[6]);
        // Sin ninguna hora a ≤ 3 h de now: error, no inventa.
        assert!(parse_icon(icon, times[0] + 48 * 3600, now).is_err());
    }

    #[test]
    fn the_air_temperature_is_an_extra_that_never_costs_the_wind() {
        let icon = fixture("madrid", "icon_eu");
        let now = first_hour(icon);
        let hours = parse_table(icon).unwrap().times.len();
        let with = |first: serde_json::Value| {
            let mut v: serde_json::Value = serde_json::from_str(icon).unwrap();
            let mut column = vec![serde_json::json!(21.0); hours];
            column[0] = first;
            v["hourly"]["temperature_2m"] = serde_json::json!(column);
            parse_icon(&v.to_string(), now, now).unwrap()
        };
        let plain = parse_icon(icon, now, now).unwrap();
        assert_eq!(plain.temp_c, None);
        assert_eq!(with(serde_json::json!(-3.6)).temp_c, Some(-3.6));
        for bad in [serde_json::Value::Null, serde_json::json!(999.0)] {
            assert_eq!(with(bad), plain);
        }
        // A file saved before the temperature existed is still good.
        let mut saved = serde_json::to_value(sample_data()).unwrap();
        saved["icon"].as_object_mut().unwrap().remove("temp_c");
        assert_eq!(
            serde_json::from_value::<WeatherData>(saved).unwrap(),
            sample_data()
        );
    }

    #[test]
    fn hostile_json_never_panics_and_rejects_bad_numbers() {
        let icon = fixture("madrid", "icon_eu");
        let ifs = fixture("madrid", "ecmwf_ifs");
        let now = first_hour(icon) + 3600;

        // Basura, truncado, tipos erróneos.
        for bad in [
            "",
            "<html>error</html>",
            "{",
            "[]",
            r#"{"hourly":[]}"#,
            r#"{"hourly":{"time":"x"}}"#,
        ] {
            assert!(parse_icon(bad, now, now).is_err(), "icon {bad:?}");
            assert!(parse_ifs(bad, now, now).is_err(), "ifs {bad:?}");
        }
        assert!(parse_weather(icon, ifs, f64::NAN, -3.7, now).is_err());

        // NaN literal y 1e999 (infinito) en la serie.
        assert!(parse_icon(&icon.replacen("0.92", "NaN", 1), now, now).is_err());
        assert!(parse_icon(&icon.replacen("0.92", "1e999", 1), now, now).is_err());
        // Número como texto.
        let mut v: serde_json::Value = serde_json::from_str(icon).unwrap();
        v["hourly"]["wind_speed_10m"][0] = serde_json::json!("0.92");
        assert!(parse_icon(&v.to_string(), now, now).is_err());
        // Negativo / dirección imposible / racha imposible.
        assert!(parse_icon(&icon.replacen("0.92", "-1.5", 1), now, now).is_err());
        let mut v: serde_json::Value = serde_json::from_str(icon).unwrap();
        v["hourly"]["wind_direction_10m"][0] = serde_json::json!(400.0);
        assert!(parse_icon(&v.to_string(), now, now).is_err());
        let mut v: serde_json::Value = serde_json::from_str(icon).unwrap();
        v["hourly"]["wind_gusts_10m"][0] = serde_json::json!(999.0);
        assert!(parse_icon(&v.to_string(), now, now).is_err());
        // Longitudes de columna distintas a las horas.
        let mut v: serde_json::Value = serde_json::from_str(icon).unwrap();
        v["hourly"]["wind_speed_10m"].as_array_mut().unwrap().pop();
        assert!(parse_icon(&v.to_string(), now, now).is_err());
        // Falta una columna obligatoria.
        let mut v: serde_json::Value = serde_json::from_str(icon).unwrap();
        v["hourly"]
            .as_object_mut()
            .unwrap()
            .remove("wind_gusts_10m");
        assert!(parse_icon(&v.to_string(), now, now).is_err());
        // Todo null en viento → sin datos.
        let mut v: serde_json::Value = serde_json::from_str(icon).unwrap();
        let len = v["hourly"]["time"].as_array().unwrap().len();
        v["hourly"]["wind_speed_10m"] = serde_json::json!(vec![serde_json::Value::Null; len]);
        assert!(parse_icon(&v.to_string(), now, now).is_err());
        // IFS: visibilidad negativa / código no entero.
        let mut v: serde_json::Value = serde_json::from_str(ifs).unwrap();
        v["hourly"]["visibility"][0] = serde_json::json!(-5.0);
        assert!(parse_ifs(&v.to_string(), now, now).is_err());
        let mut v: serde_json::Value = serde_json::from_str(ifs).unwrap();
        v["hourly"]["weather_code"][0] = serde_json::json!(1.5);
        assert!(parse_ifs(&v.to_string(), now, now).is_err());
        // offset imposible.
        assert!(parse_icon(
            &icon.replacen(
                "\"utc_offset_seconds\":3600",
                "\"utc_offset_seconds\":999999",
                1
            ),
            now,
            now
        )
        .is_err());
    }

    #[test]
    fn states_and_ages_14_15_60_61_minutes() {
        let now = 1_800_000_000;
        let data = sample_data();
        let aged = with_fetch_age(data.clone(), now, 14 * 60);
        assert_eq!(aged.state(now), WeatherState::Fresh);
        assert_eq!(aged.age_s(now), 840);

        let aged = with_fetch_age(data.clone(), now, 15 * 60);
        assert_eq!(aged.state(now), WeatherState::Stale);

        let aged = with_fetch_age(data.clone(), now, 60 * 60);
        assert_eq!(aged.state(now), WeatherState::Stale);

        let aged = with_fetch_age(data.clone(), now, 61 * 60);
        assert_eq!(aged.state(now), WeatherState::Expired);

        // Dos edades: si IFS es más viejo, manda la más vieja pero ambas se exponen.
        let mut two = data.clone();
        two.icon.fetched_at = now - 60;
        two.ifs.fetched_at = now - 1000;
        assert_eq!(two.icon_age_s(now), 60);
        assert_eq!(two.ifs_age_s(now), 1000);
        assert_eq!(two.state(now), WeatherState::Stale);
        // Reloj atrasado: edad 0, no negativa.
        let fresh = with_fetch_age(data, now, 0);
        assert_eq!(fresh.icon_age_s(now - 50), 0);
        assert_eq!(fresh.state(now - 50), WeatherState::Fresh);

        // Códigos estables.
        let codes: Vec<&str> = [
            WeatherState::Off,
            WeatherState::Loading,
            WeatherState::Fresh,
            WeatherState::Stale,
            WeatherState::Expired,
            WeatherState::NoData,
            WeatherState::Demo,
        ]
        .iter()
        .map(|s| s.code())
        .collect();
        assert_eq!(
            codes,
            ["off", "loading", "fresh", "stale", "expired", "nodata", "demo"]
        );
    }

    #[test]
    fn assessment_thresholds_5_9_6_0_8_0() {
        let now = 1_800_000_000;
        let base = with_fetch_age(sample_data(), now, 0);

        // Racha 5,9 con media suave: sin aviso.
        let a = assess(&with_wind(base.clone(), 4.9, 5.9));
        assert!(!a.warning && !a.limit);
        assert_eq!(a.reason, "none");

        // Racha 6,0 justo: aviso por racha, sin límite.
        let a = assess(&with_wind(base.clone(), 3.0, 6.0));
        assert!(a.warning && !a.limit);
        assert_eq!(a.reason, "gust");

        // Media 5,0 justo: aviso por viento.
        let a = assess(&with_wind(base.clone(), 5.0, 0.0));
        assert!(a.warning && !a.limit);
        assert_eq!(a.reason, "wind");

        // Media 7,9: aviso, aún no límite.
        let a = assess(&with_wind(base.clone(), 7.9, 6.0));
        assert!(a.warning && !a.limit);
        assert_eq!(a.reason, "wind");

        // Media 8,0 justo: límite.
        let a = assess(&with_wind(base.clone(), 8.0, 0.0));
        assert!(a.warning && a.limit);
        assert_eq!(a.reason, "limit");

        // Racha 8,0 con media 4,0: solo aviso (el límite es por media).
        let a = assess(&with_wind(base.clone(), 4.0, 8.0));
        assert!(a.warning && !a.limit);
        assert_eq!(a.reason, "gust");
    }

    #[test]
    fn domain_contains_spain_and_ceuta_but_not_new_york() {
        for (name, lat, lon) in [
            ("Madrid", 40.42, -3.70),
            ("Pamplona", 42.81, -1.64),
            ("Barcelona", 41.39, 2.17),
            ("Ceuta", 35.89, -5.32),
            ("Canarias", 28.12, -15.43),
        ] {
            assert!(in_domain(lat, lon), "{name} debe estar dentro");
        }
        assert!(!in_domain(40.71, -74.01), "Nueva York fuera");
        assert!(!in_domain(f64::NAN, -3.7));
        assert!(!in_domain(40.42, f64::INFINITY));
    }

    #[test]
    fn cache_roundtrip_and_tolerant_load() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("weather.json");
        let data = sample_data();

        assert!(load_cache(&path).is_none(), "ausente → None");
        save_cache(&path, &data).unwrap();
        assert_eq!(load_cache(&path), Some(data.clone()));

        // Archivo corrupto.
        std::fs::write(&path, "{no es json").unwrap();
        assert!(load_cache(&path).is_none());
        // Perfil antiguo / forma incompleta.
        std::fs::write(&path, r#"{"latitude":40.42,"longitude":-3.70}"#).unwrap();
        assert!(load_cache(&path).is_none());
        // Valores manipulados fuera de rango.
        let mut v = serde_json::to_value(&data).unwrap();
        v["icon"]["wind_10m"]["speed_ms"] = serde_json::json!(-3.0);
        std::fs::write(&path, v.to_string()).unwrap();
        assert!(load_cache(&path).is_none());
        // Coordenadas fuera de dominio en caché.
        let mut bad = data.clone();
        bad.latitude = 40.71;
        bad.longitude = -74.01;
        save_cache(&path, &bad).unwrap();
        assert!(load_cache(&path).is_none());
    }

    #[test]
    fn settings_weather_defaults_off_and_old_profile_loads() {
        let s = Settings::default();
        assert!(!s.weather_enabled, "weather apagado por defecto");
        assert!(!s.weather_block_takeoff, "bloqueo apagado por defecto");

        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("settings.json");
        // Perfil antiguo sin las claves nuevas: no rompe y quedan en false.
        std::fs::write(&p, r#"{"gain":0.7,"settings_v":2}"#).unwrap();
        let old = Settings::load(&p);
        assert_eq!(old.gain, 0.7);
        assert!(!old.weather_enabled);
        assert!(!old.weather_block_takeoff);

        // Valores explícitos se cargan.
        std::fs::write(
            &p,
            r#"{"weather_enabled":true,"weather_block_takeoff":true}"#,
        )
        .unwrap();
        let on = Settings::load(&p);
        assert!(on.weather_enabled);
        assert!(on.weather_block_takeoff);

        // Roundtrip de guardado con los campos nuevos.
        let s = Settings {
            weather_enabled: true,
            weather_block_takeoff: true,
            ..Default::default()
        };
        s.save(&p).unwrap();
        let back = Settings::load(&p);
        assert!(back.weather_enabled && back.weather_block_takeoff);
    }

    #[test]
    fn demo_is_synthetic_and_never_http() {
        let now = 1_800_000_000;
        let data = demo_data(now);
        assert!((data.icon.wind_10m.speed_ms - 3.0).abs() < 0.2);
        assert!((data.icon.wind_10m.gust_ms.unwrap() - 4.1).abs() < 0.1);
        assert_eq!(data.icon.wind_10m.direction_deg, Some(250.0));
        assert!(!assess(&data).warning, "demo ~3 m/s no debe avisar");
        // La demo no tiene campos de red ni URL: es pura por construcción.
        assert_eq!(data.state(now), WeatherState::Fresh);
    }

    #[test]
    fn disabled_makes_zero_http_and_writes_nothing() {
        let server = TestServer::start(Arc::new(|_| "{}".to_string()));
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("weather.json");
        let cfg = WeatherConfig {
            base_url: server.base_url.clone(),
            https_only: false,
            ..Default::default()
        };
        assert_eq!(
            maybe_refresh_with(&cfg, false, &cache, 40.42, -3.70),
            WeatherState::Off
        );
        std::thread::sleep(Duration::from_millis(60));
        assert_eq!(server.hits(), 0, "apagado no debe crear cliente ni red");
        assert!(!cache.exists(), "apagado no debe tocar disco");
    }

    #[test]
    fn fetch_uses_separate_models_rounded_coords_and_user_agent() {
        let server = fixture_server();
        let cfg = WeatherConfig {
            base_url: server.base_url.clone(),
            https_only: false,
            ..Default::default()
        };
        let icon_times = parse_table(fixture("madrid", "icon_eu")).unwrap().times;
        let now = icon_times[2] + 300;
        let data = crate::runtime::io()
            .unwrap()
            .block_on(fetch_at(&cfg, 40.4168, -3.7038, now))
            .unwrap();
        assert_eq!(data.latitude, 40.42);
        assert_eq!(data.longitude, -3.70);
        assert_eq!(data.icon.at, icon_times[2]);
        assert_eq!(server.hits(), 2, "una petición ICON-EU y otra IFS");

        let reqs = server.requests();
        let icon_req = reqs
            .iter()
            .find(|r| r.contains("models=icon_eu"))
            .expect("petición ICON-EU");
        let ifs_req = reqs
            .iter()
            .find(|r| r.contains("models=ecmwf_ifs"))
            .expect("petición IFS");
        assert!(icon_req.contains("latitude=40.42"));
        assert!(icon_req.contains("longitude=-3.70"));
        assert!(icon_req.contains("wind_speed_unit=ms"));
        assert!(icon_req.contains("timezone=auto"));
        assert!(icon_req.contains("forecast_hours=24"));
        assert!(icon_req.contains("wind_speed_10m"));
        assert!(icon_req.contains("wind_speed_80m"));
        assert!(icon_req.contains("wind_speed_120m"));
        assert!(icon_req.contains("temperature_2m"));
        assert!(!icon_req.contains("best_match"));
        assert!(ifs_req.contains("latitude=40.42"));
        assert!(ifs_req.contains("longitude=-3.70"));
        assert!(ifs_req.contains("hourly=visibility,weather_code"));
        assert!(ifs_req.contains("timezone=auto"));
        assert!(!ifs_req.contains("best_match"));
        assert!(!ifs_req.contains("wind_speed"));
        for r in &reqs {
            assert!(
                r.to_ascii_lowercase().contains("user-agent: cometa/"),
                "user-agent presente"
            );
        }
    }

    #[test]
    fn fetch_out_of_domain_and_oversize_fail_without_extra_http() {
        let server = fixture_server();
        let cfg = WeatherConfig {
            base_url: server.base_url.clone(),
            https_only: false,
            ..Default::default()
        };
        let now = first_hour(fixture("madrid", "icon_eu"));
        let rt = crate::runtime::io().unwrap();
        assert!(rt.block_on(fetch_at(&cfg, 40.71, -74.01, now)).is_err());
        assert_eq!(server.hits(), 0, "fuera de dominio no sale a red");

        let tiny = WeatherConfig {
            max_bytes: 16,
            ..cfg.clone()
        };
        assert!(rt.block_on(fetch_at(&tiny, 40.42, -3.70, now)).is_err());
        // El límite de bytes rechaza antes de aceptar datos.
        assert!(load_cache(Path::new("/no/existe/weather.json")).is_none());

        assert!(WeatherConfig::default().https_only);
        assert!(WeatherConfig::default().base_url.starts_with("https://"));
        assert!(WeatherConfig::default().timeout <= Duration::from_secs(10));
    }

    #[test]
    fn maybe_refresh_uses_cache_then_fetches_and_degrades_to_nodata() {
        let server = fixture_server();
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("weather.json");
        let cfg = WeatherConfig {
            base_url: server.base_url.clone(),
            https_only: false,
            ..Default::default()
        };
        let now = first_hour(fixture("madrid", "icon_eu")) + 1800;

        // Caché fresca: devuelve Fresh sin HTTP.
        let fresh = {
            let mut d = sample_data();
            d.icon.fetched_at = now;
            d.ifs.fetched_at = now;
            d
        };
        save_cache(&cache, &fresh).unwrap();
        assert_eq!(
            maybe_refresh_at(&cfg, true, &cache, 40.42, -3.70, now),
            WeatherState::Fresh
        );
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(server.hits(), 0, "caché fresca no sale a red");

        // Caché caducada + red: refresca, guarda y vuelve Fresh (2 peticiones).
        let stale = with_fetch_age(sample_data(), now, 61 * 60);
        save_cache(&cache, &stale).unwrap();
        assert_eq!(
            maybe_refresh_at(&cfg, true, &cache, 40.42, -3.70, now),
            WeatherState::Fresh
        );
        assert_eq!(server.hits(), 2);
        let saved = load_cache(&cache).unwrap();
        assert_eq!(saved.icon.fetched_at, now);

        // Fuera de dominio: NoData y 0 HTTP, aunque haya caché.
        let before = server.hits();
        assert_eq!(
            maybe_refresh_at(&cfg, true, &cache, 40.71, -74.01, now),
            WeatherState::NoData
        );
        assert_eq!(server.hits(), before);

        // Caché de Madrid no sirve para Barcelona: vuelve a consultar.
        let fresh_madrid = load_cache(&cache).unwrap();
        let mut fresh_madrid = fresh_madrid;
        fresh_madrid.latitude = 40.42;
        fresh_madrid.longitude = -3.70;
        fresh_madrid.icon.fetched_at = now;
        fresh_madrid.ifs.fetched_at = now;
        save_cache(&cache, &fresh_madrid).unwrap();
        assert_eq!(
            maybe_refresh_at(&cfg, true, &cache, 41.39, 2.17, now),
            WeatherState::Fresh
        );
        assert!(
            server.hits() > before,
            "punto distinto al de la caché debe consultar"
        );

        // Sin caché y con respuesta inválida: NoData.
        let dead = TestServer::start(Arc::new(|_| "no-json".to_string()));
        let dead_cfg = WeatherConfig {
            base_url: dead.base_url.clone(),
            https_only: false,
            ..Default::default()
        };
        let empty_cache = dir.path().join("empty.json");
        assert_eq!(
            maybe_refresh_at(&dead_cfg, true, &empty_cache, 40.42, -3.70, now),
            WeatherState::NoData
        );
        assert!(dead.hits() >= 1);

        // Con caché caducada del mismo punto y red caída: conserva el estado caducado.
        save_cache(&cache, &with_fetch_age(fresh_madrid, now, 61 * 60)).unwrap();
        assert_eq!(
            maybe_refresh_at(&dead_cfg, true, &cache, 40.42, -3.70, now + 2 * 3600),
            WeatherState::Expired
        );
    }

    #[test]
    fn optional_commercial_key_is_sent_but_redacted_from_debug_and_errors() {
        let server = fixture_server();
        let cfg = WeatherConfig {
            base_url: server.base_url.clone(),
            https_only: false,
            api_key: Some("secret_key-123".into()),
            ..Default::default()
        };
        let now = first_hour(fixture("madrid", "icon_eu"));
        let rt = crate::runtime::io().unwrap();
        assert!(rt.block_on(fetch_at(&cfg, 40.42, -3.70, now)).is_ok());
        let reqs = server.requests();
        assert!(reqs.iter().all(|r| r.contains("apikey=secret_key-123")));
        let debug = format!("{cfg:?}");
        assert!(!debug.contains("secret_key-123") && debug.contains("[redacted]"));

        let bad = WeatherConfig {
            base_url: "http://127.0.0.1:1/v1/forecast".into(),
            https_only: false,
            api_key: Some("secret_key-123".into()),
            ..Default::default()
        };
        let err = rt.block_on(fetch_at(&bad, 40.42, -3.70, now)).unwrap_err();
        assert!(!err.contains("secret_key-123"), "{err}");
        assert!(
            !err.contains("latitude") && !err.contains("longitude"),
            "{err}"
        );

        let invalid = WeatherConfig {
            api_key: Some("bad key/secret".into()),
            ..Default::default()
        };
        let err = rt
            .block_on(fetch_at(&invalid, 40.42, -3.70, now))
            .unwrap_err();
        assert!(!err.contains("bad key") && err.contains("clave"), "{err}");
    }
    #[test]
    fn fetch_cancellable_aborts_an_inflight_request() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let _server = std::thread::spawn(move || {
            if let Ok((_stream, _)) = listener.accept() {
                std::thread::sleep(Duration::from_millis(1200));
            }
        });
        let config = WeatherConfig {
            base_url: format!("http://{addr}/v1/forecast"),
            timeout: Duration::from_secs(5),
            https_only: false,
            ..Default::default()
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let trigger = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(120));
            trigger.store(true, Ordering::Relaxed);
        });
        let started = std::time::Instant::now();
        let result = crate::runtime::io()
            .unwrap()
            .block_on(fetch_cancellable(&config, 41.0, 1.0, &cancel));
        assert!(matches!(result, Ok(None)), "{result:?}");
        assert!(
            started.elapsed() < Duration::from_millis(900),
            "cancellation waited for the slow server: {:?}",
            started.elapsed()
        );
    }
}
