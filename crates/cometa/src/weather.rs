//! Panel y estado de la meteorología opt-in (Open-Meteo). Solo informa:
//! no envía órdenes al dron ni obtiene ninguna referencia de vuelo.
use crate::app::CometaApp;
use crate::format::quantity;
use crate::i18n::{fill, t};
use crate::theme::Tone;
use cometa_core::weather::{self, WeatherAssessment, WeatherConfig, WeatherData, WeatherState};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const RETRY_S: u64 = 60;
const CACHE_FILE: &str = "weather.json";

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn rounded(lat: f64, lon: f64) -> (i64, i64) {
    ((lat * 100.).round() as i64, (lon * 100.).round() as i64)
}

fn cache_path() -> std::path::PathBuf {
    cometa_core::cred::config_dir().join(CACHE_FILE)
}

type Job = JoinHandle<(u64, Result<Option<WeatherData>, String>)>;

#[derive(Default)]
pub struct Weather {
    pub data: Option<WeatherData>,
    pub error: Option<String>,
    pub loading: bool,
    job: Option<Job>,
    cancel: Option<Arc<AtomicBool>>,
    seq: u64,
    loaded_place: Option<(i64, i64)>,
    last_attempt: Option<Instant>,
    force: bool,
    limit_alerted: bool,
    still_air: bool,
}

impl Weather {
    pub fn request_refresh(&mut self) {
        self.force = true;
    }

    fn cancel_job(&mut self) {
        self.seq = self.seq.wrapping_add(1);
        if let Some(cancel) = self.cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        self.job = None;
        self.loading = false;
    }

    fn poll_job(&mut self) {
        let done = self.job.as_ref().is_some_and(JoinHandle::is_finished);
        if !done {
            return;
        }
        let Some(job) = self.job.take() else {
            return;
        };
        // A superseded job is dropped by `cancel_job`, so this one is current.
        let (seq, result) = job.join().unwrap_or_else(|_| {
            (
                self.seq,
                Err("el hilo del tiempo terminó de forma inesperada".into()),
            )
        });
        if seq != self.seq {
            return;
        }
        self.cancel = None;
        self.loading = false;
        self.last_attempt = Some(Instant::now());
        match result {
            Ok(Some(data)) => {
                cometa_core::logbuf::info(
                    "weather",
                    &format!(
                        "fetch_ok icon_age_s={} ifs_age_s={}",
                        data.icon_age_s(now_secs()),
                        data.ifs_age_s(now_secs())
                    ),
                );
                let _ = weather::save_cache(&cache_path(), &data);
                self.data = Some(data);
                self.error = None;
            }
            Ok(None) => {
                cometa_core::logbuf::info("weather", "fetch_cancelled");
            }
            Err(e) => {
                cometa_core::logbuf::warn("weather", &format!("fetch_failed err=\"{e}\""));
                self.error = Some("No se pudo consultar el tiempo".into());
            }
        }
    }

    pub fn status(&self, demo: bool, enabled: bool, now: i64) -> WeatherState {
        if demo {
            return WeatherState::Demo;
        }
        if !enabled {
            return WeatherState::Off;
        }
        if self.loading && self.data.is_none() {
            return WeatherState::Loading;
        }
        match &self.data {
            Some(data) => data.state(now),
            None if self.loading => WeatherState::Loading,
            None => WeatherState::NoData,
        }
    }

    pub fn data_for(&self, demo: bool, now: i64) -> Option<WeatherData> {
        if demo {
            let mut data = weather::demo_data(now);
            if self.still_air {
                for sample in [
                    &mut data.icon.wind_10m,
                    &mut data.icon.wind_80m,
                    &mut data.icon.wind_120m,
                ] {
                    sample.speed_ms = 0.;
                    sample.gust_ms = sample.gust_ms.map(|_| 0.);
                    sample.direction_deg = None;
                }
            }
            return Some(data);
        }
        self.data.clone()
    }

    pub fn assessment(&self, demo: bool, now: i64) -> Option<WeatherAssessment> {
        if demo {
            return self.data_for(true, now).as_ref().map(weather::assess);
        }
        self.data.as_ref().map(weather::assess)
    }

    pub fn takeoff_blocked(
        &self,
        settings: &cometa_core::Settings,
        demo: bool,
        neo_profile: bool,
        now: i64,
    ) -> bool {
        !demo
            && neo_profile
            && settings.weather_enabled
            && settings.weather_block_takeoff
            && self.status(false, true, now) == WeatherState::Fresh
            && self.assessment(false, now).is_some_and(|a| a.limit)
    }

    /// Called once per frame from `CometaApp::update` through [`tick`].
    fn tick_inner(&mut self, app: &mut CometaApp) {
        let now = now_secs();
        if !app.maybe_flying() {
            self.limit_alerted = false;
        }
        if app.demo.is_some() {
            if self.job.is_some() || self.loading {
                self.cancel_job();
            }
            self.still_air = app.demo.as_ref().is_some_and(|d| d.sim.still_air());
            self.data = self.data_for(true, now);
            self.error = None;
            self.loaded_place = None;
            self.limit_alerted = false;
            return;
        }
        if !app.settings.weather_enabled {
            if self.job.is_some() || self.loading {
                self.cancel_job();
            }
            self.data = None;
            self.error = None;
            self.loading = false;
            self.loaded_place = None;
            self.limit_alerted = false;
            return;
        }
        let Some(loc) = crate::minimap::app_location(app) else {
            if self.job.is_some() || self.loading {
                self.cancel_job();
            }
            self.data = None;
            self.error = None;
            self.loaded_place = None;
            return;
        };
        let (lat2, lon2) = rounded(loc.lat, loc.lon);
        if self.loaded_place != Some((lat2, lon2)) {
            if self.job.is_some() || self.loading {
                self.cancel_job();
            }
            self.loaded_place = Some((lat2, lon2));
            self.last_attempt = None;
            self.force = true;
            self.data = weather::load_cache(&cache_path())
                .filter(|d| rounded(d.latitude, d.longitude) == (lat2, lon2));
            cometa_core::logbuf::info(
                "weather",
                &format!("cache_lookup hit={}", self.data.is_some()),
            );
            self.error = None;
        }
        self.poll_job();
        if !weather::in_domain(lat2 as f64 / 100., lon2 as f64 / 100.) {
            if self.job.is_some() || self.loading {
                self.cancel_job();
            }
            self.data = None;
            return;
        }
        let fresh = self
            .data
            .as_ref()
            .is_some_and(|d| d.state(now) == WeatherState::Fresh);
        let retry_ok = self
            .last_attempt
            .is_none_or(|at| at.elapsed() >= Duration::from_secs(RETRY_S));
        if !self.loading && (self.force || (!fresh && retry_ok)) {
            self.force = false;
            self.seq = self.seq.wrapping_add(1);
            let seq = self.seq;
            let lat = lat2 as f64 / 100.;
            let lon = lon2 as f64 / 100.;
            cometa_core::logbuf::info("weather", "fetch_started models=icon+ifs");
            let cancel = Arc::new(AtomicBool::new(false));
            let cancel_thread = cancel.clone();
            let spawned = std::thread::Builder::new()
                .name("cometa-weather".into())
                .spawn(move || {
                    // Optional commercial key from the user's data folder;
                    // never copied into settings, diagnostics or errors.
                    let key_path = cometa_core::cred::config_dir().join("weather.key");
                    let api_key = std::fs::read_to_string(key_path)
                        .ok()
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty());
                    let config = WeatherConfig {
                        api_key,
                        ..Default::default()
                    };
                    let result = cometa_core::runtime::io().and_then(|rt| {
                        rt.block_on(weather::fetch_cancellable(
                            &config,
                            lat,
                            lon,
                            &cancel_thread,
                        ))
                    });
                    (seq, result)
                });
            match spawned {
                Ok(handle) => {
                    self.loading = true;
                    self.last_attempt = Some(Instant::now());
                    self.job = Some(handle);
                    self.cancel = Some(cancel);
                }
                Err(e) => {
                    cometa_core::logbuf::warn(
                        "weather",
                        &format!("fetch_spawn_failed err=\"{e}\""),
                    );
                    self.error = Some("No se pudo consultar el tiempo".into());
                    self.last_attempt = Some(Instant::now());
                }
            }
        }
        // At most one in-flight notice per flight session, even across refreshes.
        let flying = app.maybe_flying();
        let fresh_limit = neo_profile(app)
            && self.status(false, true, now) == WeatherState::Fresh
            && self.assessment(false, now).is_some_and(|a| a.limit);
        if !flying {
            self.limit_alerted = false;
        } else if fresh_limit && !self.limit_alerted {
            app.toast("Viento en el límite de vuelo · 8 m/s o más", Tone::Warn);
            self.limit_alerted = true;
        }
    }
}

/// Advance the weather state without holding two mutable borrows of CometaApp.
pub fn tick(app: &mut CometaApp) {
    let mut weather = std::mem::take(&mut app.weather);
    weather.tick_inner(app);
    app.weather = weather;
}

/// Neo/DJI links (BLE, Wi-Fi, UDP) are the only profiles that use the 5/6/8 m/s
/// thresholds, their colors and the takeoff block. CRSF, MAVLink and the other
/// links still show the reading, without those limits.
pub fn neo_profile(app: &CometaApp) -> bool {
    matches!(app.snapshot.method.as_str(), "ble" | "wifi" | "udp")
}

fn state_label(state: WeatherState) -> &'static str {
    match state {
        WeatherState::Off => t("Desactivado"),
        WeatherState::Loading => t("Consultando"),
        WeatherState::Fresh => t("Reciente"),
        WeatherState::Stale => t("Antiguo"),
        WeatherState::Expired => t("Caducado"),
        WeatherState::NoData => t("Sin datos"),
        WeatherState::Demo => t("Simulador"),
    }
}

/// The air outside when it is cold enough to shorten a flight. It says nothing
/// of the pack itself, that may come from a warm pocket, and it blocks nothing.
fn cold(data: &WeatherData) -> Option<String> {
    let degrees = (data.icon.temp_c).filter(|degrees| *degrees < weather::COLD_BATTERY_C)?;
    // Without the minus of a rounded "-0".
    Some(quantity(Some(degrees.round() + 0.), 0, "°C"))
}

/// The wind for the corner of the cockpit, or null when the pilot turned it off.
/// The gust is only worth the room when it is close to what a Neo can take, and
/// an old reading always says so.
pub(crate) fn wind(app: &CometaApp) -> serde_json::Value {
    let demo = app.demo.is_some();
    let now = now_secs();
    let state = app.weather.status(demo, app.settings.weather_enabled, now);
    let mut level = match state {
        WeatherState::Off => return serde_json::Value::Null,
        WeatherState::Fresh | WeatherState::Demo => Tone::Ok,
        WeatherState::Stale | WeatherState::Loading => Tone::Info,
        WeatherState::Expired | WeatherState::NoData => Tone::Warn,
    };
    let data = app.weather.data_for(demo, now);
    let text = data.as_ref().map(|data| {
        let air = weather::assess(data);
        let neo = neo_profile(app);
        if neo && air.limit {
            level = Tone::Warn;
        } else if neo && air.warning && level == Tone::Ok {
            level = Tone::Info;
        }
        let mean = quantity(Some(air.mean_ms), 1, "m/s");
        let gust = data.icon.wind_10m.gust_ms.filter(|_| air.warning);
        let text = match gust {
            Some(_) => fill("~, rachas ~", &[&mean, &quantity(gust, 1, "m/s")]),
            None => mean,
        };
        let text = match cold(data) {
            Some(degrees) => format!("{text} · {degrees}"),
            None => text,
        };
        match state {
            WeatherState::Fresh | WeatherState::Demo => text,
            _ => format!("{text} ({})", state_label(state).to_lowercase()),
        }
    });
    let aloft = data.as_ref().map(|data| {
        let at = |wind: &weather::WindSample| quantity(Some(wind.speed_ms), 1, "m/s");
        let (low, high) = (at(&data.icon.wind_80m), at(&data.icon.wind_120m));
        let aloft = fill("A 80 m: ~ · a 120 m: ~", &[&low, &high]);
        match cold(data) {
            Some(degrees) => format!(
                "{aloft} · {}",
                fill("Hace ~: con frío la batería dura menos", &[&degrees])
            ),
            None => aloft,
        }
    });
    serde_json::json!({
        "text": text.unwrap_or_else(|| fill("Viento: ~", &[&state_label(state).to_lowercase()])),
        "aloft": aloft,
        "from": data.and_then(|data| data.icon.wind_10m.direction_deg),
        "tone": crate::bridge::tone(level),
    })
}

/// Small testable summary for the diagnostic summary (no coordinates).
pub fn diagnostic_line(app: &CometaApp, now: i64) -> String {
    let state = app
        .weather
        .status(app.demo.is_some(), app.settings.weather_enabled, now);
    let extra = app
        .weather
        .assessment(app.demo.is_some(), now)
        .map(|a| {
            format!(
                " wind10={:.1} gust10={:.1} warn={} limit={}",
                a.mean_ms, a.gust_ms, a.warning, a.limit
            )
        })
        .unwrap_or_default();
    format!(
        "weather={} enabled={} block_takeoff={}{}",
        state.code(),
        app.settings.weather_enabled,
        app.settings.weather_block_takeoff,
        extra
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use cometa_core::settings::Settings;
    use cometa_core::weather::{IconWind, IfsSky, WindSample};

    fn sample(now: i64, speed: f64, gust: f64, age_s: i64) -> WeatherData {
        WeatherData {
            latitude: 40.42,
            longitude: -3.70,
            icon: IconWind {
                at: now - age_s,
                fetched_at: now - age_s,
                wind_10m: WindSample {
                    speed_ms: speed,
                    gust_ms: Some(gust),
                    direction_deg: Some(250.),
                },
                wind_80m: WindSample {
                    speed_ms: speed,
                    gust_ms: None,
                    direction_deg: None,
                },
                wind_120m: WindSample {
                    speed_ms: speed,
                    gust_ms: None,
                    direction_deg: None,
                },
                temp_c: None,
            },
            ifs: IfsSky {
                at: now - age_s,
                fetched_at: now - age_s,
                visibility_m: Some(15_000.),
                weather_code: Some(1),
            },
        }
    }

    #[test]
    fn off_by_default_and_demo_uses_simulator_wind_without_blocking() {
        let now = 1_791_794_520;
        let w = Weather::default();
        assert_eq!(w.status(false, false, now), WeatherState::Off);
        assert_eq!(w.status(true, false, now), WeatherState::Demo);
        let demo = w.data_for(true, now).unwrap();
        assert_eq!(demo.icon.wind_10m.speed_ms, 3.0);
        assert!(!w.takeoff_blocked(&Settings::default(), false, true, now));
        assert!(!w.takeoff_blocked(&Settings::default(), true, true, now));
    }

    #[test]
    fn takeoff_block_requires_enabled_switch_fresh_data_and_limit() {
        let now = 1_791_794_520;
        let mut w = Weather {
            data: Some(sample(now, 8.0, 9.0, 0)),
            ..Default::default()
        };
        let mut settings = Settings {
            weather_enabled: true,
            weather_block_takeoff: true,
            ..Default::default()
        };
        assert!(w.takeoff_blocked(&settings, false, true, now));
        assert!(!w.takeoff_blocked(&settings, false, false, now));
        settings.weather_block_takeoff = false;
        assert!(!w.takeoff_blocked(&settings, false, true, now));
        settings.weather_block_takeoff = true;
        settings.weather_enabled = false;
        assert!(!w.takeoff_blocked(&settings, false, true, now));
        settings.weather_enabled = true;
        // 15 min and 61 min are no longer fresh.
        w.data = Some(sample(now, 8.0, 9.0, 15 * 60));
        assert!(!w.takeoff_blocked(&settings, false, true, now));
        w.data = Some(sample(now, 8.0, 9.0, 61 * 60));
        assert!(!w.takeoff_blocked(&settings, false, true, now));
        // Gust alone is a warning, not the limit.
        w.data = Some(sample(now, 7.9, 12.0, 0));
        assert!(!w.takeoff_blocked(&settings, false, true, now));
        w.data = Some(sample(now, 8.0, 8.0, 0));
        assert!(w.takeoff_blocked(&settings, false, true, now));
    }

    #[test]
    fn ui_tick_off_spawns_no_network_job_and_diagnostics_have_no_coordinates() {
        let mut app = crate::app::interaction::isolated_app();
        app.settings.weather_enabled = false;
        tick(&mut app);
        let now = now_secs();
        assert!(!app.weather.loading);
        assert!(app.weather.data.is_none());
        assert_eq!(app.weather.status(false, false, now), WeatherState::Off);
        let line = diagnostic_line(&app, now);
        assert!(line.contains("weather=off"));
        assert!(!line.contains("latitude"));
        assert!(!line.contains("longitude"));
        assert!(!line.contains(','));
    }

    #[test]
    fn ui_demo_tick_uses_simulator_wind_and_spawns_no_job() {
        let mut app = crate::app::interaction::isolated_app();
        app.toggle_demo();
        assert!(app.demo.is_some());
        tick(&mut app);
        let now = now_secs();
        assert!(!app.weather.loading);
        assert!(app.weather.job.is_none());
        assert_eq!(app.weather.status(true, false, now), WeatherState::Demo);
        let data = app.weather.data_for(true, now).unwrap();
        assert_eq!(data.icon.wind_10m.speed_ms, 3.0);
        app.set_demo_profile(cometa_core::demo_sim::SimProfile::MeteorElrs);
        tick(&mut app);
        let calm = app.weather.data_for(true, now).unwrap();
        assert_eq!(calm.icon.wind_10m.speed_ms, 0.);
        assert_eq!(calm.icon.wind_10m.gust_ms, Some(0.));
        assert!(app.weather.job.is_none());
        app.demo.as_mut().unwrap().sim.meteor_wind = true;
        tick(&mut app);
        assert!(
            app.weather
                .data_for(true, now)
                .unwrap()
                .icon
                .wind_10m
                .speed_ms
                > 0.
        );
    }

    #[test]
    fn cold_air_is_told_beside_the_wind_and_holds_nothing() {
        let mut app = crate::app::interaction::isolated_app();
        app.settings.weather_enabled = true;
        app.settings.weather_block_takeoff = true;
        app.snapshot.method = "ble".into();
        let now = now_secs();
        let mut told = |degrees: Option<f64>| {
            let mut data = sample(now, 2., 3., 0);
            data.icon.temp_c = degrees;
            app.weather.data = Some(data);
            assert!(!app.weather.takeoff_blocked(&app.settings, false, true, now));
            let wind = wind(&app);
            assert_eq!(wind["tone"], "ok");
            let words = |key: &str| wind[key].as_str().unwrap().to_string();
            (words("text"), words("aloft"))
        };
        let aloft = "A 80 m: 2,0\u{a0}m/s · a 120 m: 2,0\u{a0}m/s";
        for quiet in [None, Some(10.), Some(24.)] {
            assert_eq!(told(quiet), ("2,0\u{a0}m/s".into(), aloft.into()));
        }
        for (degrees, words) in [
            (3.6, "4\u{a0}°C"),
            (-0.2, "0\u{a0}°C"),
            (-7.5, "-8\u{a0}°C"),
        ] {
            let (text, more) = told(Some(degrees));
            assert_eq!(text, format!("2,0\u{a0}m/s · {words}"));
            assert_eq!(
                more,
                format!("{aloft} · Hace {words}: con frío la batería dura menos")
            );
        }
    }

    #[test]
    fn a_panicked_fetch_does_not_leave_the_panel_loading() {
        let mut w = Weather {
            seq: 3,
            loading: true,
            job: Some(std::thread::spawn(|| panic!("boom"))),
            ..Default::default()
        };
        while !w.job.as_ref().unwrap().is_finished() {
            std::thread::sleep(Duration::from_millis(5));
        }
        w.poll_job();
        assert!(!w.loading);
        assert!(w.error.is_some());
        assert!(w.last_attempt.is_some());
    }

    #[test]
    fn cancel_job_signals_the_running_fetch() {
        let mut w = Weather::default();
        let flag = Arc::new(AtomicBool::new(false));
        w.cancel = Some(flag.clone());
        w.job = Some(std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(50));
            (0, Ok(None))
        }));
        w.loading = true;
        w.cancel_job();
        assert!(flag.load(Ordering::Relaxed));
        assert!(!w.loading);
        assert!(w.job.is_none());
        assert!(w.cancel.is_none());
    }

    #[test]
    fn neo_thresholds_and_block_are_only_for_neo_links() {
        let mut app = crate::app::interaction::isolated_app();
        for method in ["ble", "wifi", "udp"] {
            app.snapshot.method = method.into();
            assert!(neo_profile(&app), "{method}");
        }
        for method in ["crsf", "mavlink", "betaflight", "msp"] {
            app.snapshot.method = method.into();
            assert!(!neo_profile(&app), "{method}");
        }
    }

    /// Demo must replace a real `data` reading and drop the in-flight `job`.
    /// A late result from that job must not come back.
    #[test]
    fn demo_replaces_real_data_and_drops_the_in_flight_job() {
        let mut app = crate::app::interaction::isolated_app();
        let now = now_secs();
        app.settings.weather_enabled = true;
        app.weather.data = Some(sample(now, 12.0, 14.0, 0));
        app.weather.loading = true;
        app.weather.seq = 4;
        let flag = Arc::new(AtomicBool::new(false));
        app.weather.cancel = Some(flag.clone());
        app.weather.job = Some(std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(30));
            (4, Ok(Some(sample(1_800_000_000, 12.0, 14.0, 0))))
        }));
        app.toggle_demo();
        assert!(app.demo.is_some());
        tick(&mut app);
        assert!(flag.load(Ordering::Relaxed), "la demo cancela el job real");
        assert!(app.weather.job.is_none());
        assert!(!app.weather.loading);
        assert_eq!(
            app.weather.data.as_ref().unwrap().icon.wind_10m.speed_ms,
            3.0
        );
        std::thread::sleep(Duration::from_millis(50));
        tick(&mut app);
        assert!(app.weather.job.is_none());
        assert_eq!(
            app.weather.data.as_ref().unwrap().icon.wind_10m.speed_ms,
            3.0
        );
    }
}
