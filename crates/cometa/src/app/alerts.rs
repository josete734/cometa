//! Local, edge-triggered sound requests. A receipt describes only the OS call.
//! The flight loop neither reads nor waits on this history.
use cometa_core::{
    audio::{self, AlertCue, Dispatch},
    link_health::{LinkHealth, LinkQuality},
    session::LINK_LOST_TIMEOUT_S,
    Settings, Snapshot, Stage,
};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

const HISTORY: usize = 64;
const STABLE_CLEAR: Duration = Duration::from_secs(3);
const VISIBLE: Duration = Duration::from_secs(4);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Reason {
    MotorsOn,
    MotorsOff,
    Battery,
    MotorLoad,
    P1Hot,
    Geofence,
    Terrain,
    Video,
    Link,
    Lost,
    Fauna,
    Test,
    Traffic,
    TrafficNoHeight,
}

impl Reason {
    fn info(self) -> (&'static str, &'static str, AlertCue, u8) {
        match self {
            Self::MotorsOn => ("Motores activos", "motors_on", AlertCue::Takeoff, 1),
            Self::MotorsOff => ("Motores parados", "motors_off", AlertCue::Landing, 1),
            Self::Battery => ("Batería baja", "battery", AlertCue::LowBattery, 5),
            Self::MotorLoad => (
                "Consumo alto · Dron armado",
                "motor_load",
                AlertCue::MotorLoad,
                5,
            ),
            Self::P1Hot => ("P1 · Temperatura alta", "p1_hot", AlertCue::VideoPoor, 4),
            Self::Geofence => ("Fuera de la geocerca", "geofence", AlertCue::Terrain, 4),
            Self::Terrain => ("Aviso de terreno", "terrain", AlertCue::Terrain, 4),
            Self::Video => ("Vídeo degradado", "video", AlertCue::VideoPoor, 2),
            Self::Link => ("Enlace degradado", "link", AlertCue::LinkPoor, 3),
            Self::Lost => (
                "Sin respuesta del enlace",
                "link_timeout",
                AlertCue::LinkLost,
                6,
            ),
            Self::Fauna => ("Avistamiento", "fauna", AlertCue::Fauna, 0),
            Self::Test => ("Prueba de sonido", "test", AlertCue::Fauna, 0),
            Self::Traffic => ("Tráfico cercano", "traffic", AlertCue::Traffic, 1),
            Self::TrafficNoHeight => (
                "Tráfico cercano · altura desconocida",
                "traffic",
                AlertCue::Traffic,
                1,
            ),
        }
    }
}

fn link_reason(snapshot: &Snapshot) -> Option<Reason> {
    if crate::format::elrs_lost(snapshot) {
        return Some(Reason::Lost); // Its stage goes back to Connecting at once.
    }
    if !matches!(snapshot.stage, Stage::Live | Stage::Error) {
        return None;
    }
    let h = snapshot.link_health.as_ref();
    if h.and_then(|h| h.age_s)
        .or(snapshot.link_age_s)
        .is_some_and(|age| age.is_finite() && age > LINK_LOST_TIMEOUT_S)
    {
        return Some(Reason::Lost);
    }
    // A covered antenna on the table is nothing to beep about.
    if snapshot.method == "crsf" && snapshot.dry {
        return None;
    }
    let h = h.filter(|h| h.quality == LinkQuality::Poor)?;
    // The combined indicator can turn poor just because the decoder stalled.
    // Re-evaluate the exact same transport measurements without video pressure.
    let network = LinkHealth::evaluate(
        h.age_s,
        h.stat_hz,
        h.stat_gap_ms,
        h.video_packets,
        h.video_dropped,
        0,
        h.retransmits,
        h.dropped_tx,
        None,
        h.keyframe_age_s,
    );
    let stalled = h.queue_drops > 0 || h.video_stall_s.is_some_and(|s| s > 2.);
    if stalled && network.quality != LinkQuality::Poor {
        Some(Reason::Video)
    } else {
        Some(Reason::Link)
    }
}

/// A brief recovery followed by the same problem must not start a beep loop.
/// A more serious condition always breaks through the hold immediately.
#[derive(Default)]
struct Episode {
    previous: Option<Reason>,
    peak: Option<Reason>,
    recovered_since: Option<Instant>,
}

impl Episode {
    fn transition(&mut self, now: Instant, next: Option<Reason>) -> Option<(Reason, bool)> {
        if self
            .recovered_since
            .is_some_and(|t| now.saturating_duration_since(t) >= STABLE_CLEAR)
        {
            // A recovered link with a still-impaired video feed must warn
            // again on a subsequent outage, even if the video never recovers.
            self.peak = self.previous;
            self.recovered_since = None;
        }
        let old = std::mem::replace(&mut self.previous, next);
        if old == next {
            return None;
        }
        if self
            .peak
            .is_some_and(|p| next.is_none_or(|r| r.info().3 < p.info().3))
        {
            self.recovered_since.get_or_insert(now);
        } else {
            self.recovered_since = None;
        }
        let reason = next?;
        let repeat = self.peak.is_some_and(|p| p.info().3 >= reason.info().3);
        if !repeat {
            self.peak = Some(reason);
        }
        Some((reason, repeat))
    }
}

enum Request {
    Off,
    Volume,
    Repeated,
    Audio(Dispatch),
}

impl Request {
    // Diagnostic codes intentionally carry more detail than the short F3 label.
    fn status(&self) -> (&'static str, &'static str) {
        match self {
            Self::Off => ("Silenciado", "muted_settings"),
            Self::Volume => ("Silenciado", "muted_volume"),
            Self::Repeated => ("Repetición omitida", "suppressed_repeat"),
            Self::Audio(Dispatch::Suppressed) => ("Silenciado", "muted_environment"),
            Self::Audio(Dispatch::Failed) => ("Error de audio", "dispatch_failed"),
            Self::Audio(Dispatch::Submitted(result)) => match result.get() {
                None => ("Solicitado", "pending"),
                Some(true) => ("Enviado al sistema", "os_accepted"),
                Some(false) => ("Error de audio", "os_error"),
            },
        }
    }
}

struct Event {
    at: Instant,
    reason: Reason,
    request: Request,
    demo: bool,
}

#[derive(Default)]
struct Flight {
    demo: bool,
    airborne: bool,
    battery: Episode,
    load: Episode,
    heat: Episode,
    geofence: Episode,
    terrain: Episode,
    link: Episode,
    fauna: Option<Instant>,
}

pub(crate) struct AlertManager {
    flight: Flight,
    notice: Option<(Instant, Reason)>,
    events: VecDeque<Event>,
    emit: fn(AlertCue, f32) -> Dispatch,
}

impl Default for AlertManager {
    fn default() -> Self {
        Self {
            flight: Flight::default(),
            notice: None,
            events: VecDeque::with_capacity(HISTORY),
            // Unit tests of the binary compile cometa-core as a normal dependency.
            emit: if cfg!(test) {
                |_, _| Dispatch::Suppressed
            } else {
                audio::dispatch
            },
        }
    }
}

impl AlertManager {
    pub(crate) fn tick(
        &mut self,
        now: Instant,
        snapshot: &Snapshot,
        settings: &Settings,
        airborne: bool,
        demo: bool,
        terrain_warn: bool,
    ) {
        if self.flight.demo != demo {
            self.flight = Flight {
                demo,
                ..Flight::default()
            };
            self.notice = None;
        }
        // A missing telemetry frame (or closing a session) is not a landing.
        let disconnected = matches!(snapshot.stage, Stage::Idle | Stage::Disconnected) && !demo;
        if disconnected {
            self.flight.airborne = false;
            if !crate::format::elrs_lost(snapshot) {
                self.flight.link = Episode::default();
            }
            self.flight.battery = Episode::default();
            self.flight.geofence = Episode::default();
        } else if snapshot.osd.is_some() && self.flight.airborne != airborne {
            self.flight.airborne = airborne;
            let reason = if airborne {
                Reason::MotorsOn
            } else {
                Reason::MotorsOff
            };
            self.request(
                now,
                reason,
                false,
                settings.alert_sound,
                settings.sound_volume,
            );
        }
        let low = !disconnected
            && snapshot
                .battery_percent()
                .is_some_and(|soc| soc <= settings.batt_land_soc.saturating_add(5));
        let outside = crate::format::back_inside(snapshot, settings).is_some();
        let link = if demo { None } else { link_reason(snapshot) };
        let changes = [
            self.flight.link.transition(now, link),
            self.flight
                .battery
                .transition(now, low.then_some(Reason::Battery)),
            self.flight
                .geofence
                .transition(now, outside.then_some(Reason::Geofence)),
            self.flight
                .terrain
                .transition(now, terrain_warn.then_some(Reason::Terrain)),
        ];
        for (reason, repeat) in changes.into_iter().flatten() {
            self.request(
                now,
                reason,
                repeat,
                settings.alert_sound,
                settings.sound_volume,
            );
        }
    }

    /// A newly confirmed motor load triggers one haptic warning.
    #[must_use]
    pub(super) fn power(
        &mut self,
        now: Instant,
        settings: &Settings,
        high: bool,
        hot: bool,
    ) -> bool {
        let load = self
            .flight
            .load
            .transition(now, high.then_some(Reason::MotorLoad));
        let heat = self
            .flight
            .heat
            .transition(now, hot.then_some(Reason::P1Hot));
        for (reason, repeat) in [load, heat].into_iter().flatten() {
            self.request(
                now,
                reason,
                repeat,
                settings.alert_sound,
                settings.sound_volume,
            );
        }
        load.is_some_and(|(_, repeat)| !repeat)
    }

    pub(crate) fn fauna(&mut self, now: Instant, settings: &Settings) {
        let repeat = self
            .flight
            .fauna
            .is_some_and(|t| now.saturating_duration_since(t) < STABLE_CLEAR);
        if !repeat {
            self.flight.fauna = Some(now);
        }
        self.request(
            now,
            Reason::Fauna,
            repeat,
            settings.alert_sound && settings.detect_sound,
            settings.sound_volume,
        );
    }

    pub(crate) fn test(&mut self, now: Instant, enabled: bool, volume: f32) {
        self.request(now, Reason::Test, false, enabled, volume);
    }

    /// One ADS-B traffic beep when the core marks it due. The core already
    /// enforces the 15 s global gap and silences it when the link is lost.
    pub(crate) fn traffic(&mut self, now: Instant, settings: &Settings, no_height: bool) {
        self.request(
            now,
            if no_height {
                Reason::TrafficNoHeight
            } else {
                Reason::Traffic
            },
            false,
            settings.alert_sound,
            settings.sound_volume,
        );
    }

    fn request(&mut self, now: Instant, reason: Reason, repeat: bool, enabled: bool, volume: f32) {
        let request = if !enabled {
            Request::Off
        } else if !volume.is_finite() || volume <= 0.01 {
            Request::Volume
        } else if repeat {
            Request::Repeated
        } else {
            Request::Audio((self.emit)(reason.info().2, volume.min(1.)))
        };
        if reason == Reason::MotorLoad && !self.flight.demo {
            cometa_core::logbuf::warn(
                "crsf",
                &format!(
                    "motor_load audio={} rumble_requested={}",
                    request.status().1,
                    !repeat
                ),
            );
        }
        if !repeat
            && self.notice.is_none_or(|(t, r)| {
                now.saturating_duration_since(t) >= VISIBLE || r.info().3 <= reason.info().3
            })
        {
            self.notice = Some((now, reason));
        }
        if self.events.len() == HISTORY {
            self.events.pop_front();
        }
        self.events.push_back(Event {
            at: now,
            reason,
            request,
            demo: self.flight.demo,
        });
    }

    pub(crate) fn recent(&self, now: Instant) -> Option<&'static str> {
        self.notice
            .filter(|(at, _)| now.saturating_duration_since(*at) < VISIBLE)
            // The live instruments already include these notices and expire with their input.
            .filter(|(_, r)| !matches!(r, Reason::MotorLoad | Reason::P1Hot))
            .map(|(_, r)| r.info().0)
    }

    pub(crate) fn history(
        &self,
    ) -> impl DoubleEndedIterator<Item = (Instant, &'static str, &'static str, bool)> + '_ {
        self.events
            .iter()
            .map(|e| (e.at, e.reason.info().0, e.request.status().0, e.demo))
    }

    pub(crate) fn clear_history(&mut self) {
        self.events.clear();
    }

    pub(crate) fn diagnostics(&self, since: Instant) -> Vec<String> {
        self.events
            .iter()
            .map(|e| {
                format!(
                    "audio +{}ms demo={} cue={} result={}",
                    e.at.saturating_duration_since(since).as_millis(),
                    e.demo,
                    e.reason.info().1,
                    e.request.status().1,
                )
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, OnceLock};

    fn fake() -> AlertManager {
        AlertManager {
            emit: |_, volume| {
                assert!(volume > 0.01 && volume <= 1.);
                Dispatch::Submitted(Arc::new(OnceLock::from(true)))
            },
            ..Default::default()
        }
    }

    #[test]
    fn power_cues_do_not_repeat_or_outlive_their_readings() {
        let mut a = fake();
        let now = Instant::now();
        let settings = Settings::default();
        // Only what has just begun shakes the controller.
        let shakes = [0; 5].map(|_| a.power(now, &settings, true, true));
        assert_eq!(shakes, [true, false, false, false, false]);
        assert_eq!(a.history().count(), 2);
        assert!(a.recent(now).is_none());
        assert!(!a.power(now, &settings, false, false));
        assert!(
            !a.power(now, &settings, true, false),
            "a gap in the reading"
        );
        assert!(!a.power(now, &settings, false, false));
        let later = now + STABLE_CLEAR;
        assert!(a.power(later, &settings, true, false));
        assert!(
            !a.power(later, &settings, true, true),
            "heat does not shake"
        );
        assert_eq!(a.history().count(), 5);
        assert_ne!(Reason::MotorLoad.info().2, Reason::Battery.info().2);
    }

    fn session(age: f64, stall: f64, dropped: u64) -> Snapshot {
        Snapshot {
            stage: Stage::Live,
            link_age_s: Some(age),
            link_health: Some(LinkHealth::evaluate(
                Some(age),
                Some(20.),
                None,
                1000,
                0,
                dropped,
                0,
                0,
                Some(stall),
                None,
            )),
            ..Default::default()
        }
    }

    #[test]
    fn video_only_stall_and_queue_pressure_are_not_control_loss() {
        let start = Instant::now();
        let settings = Settings::default();
        for video in [session(0.02, 2.5, 0), session(0.02, 0., 1)] {
            let mut a = fake();
            a.emit = |cue, _| {
                assert_eq!(cue, AlertCue::VideoPoor);
                Dispatch::Submitted(Arc::new(OnceLock::from(true)))
            };
            for i in 0..600 {
                a.tick(
                    start + Duration::from_millis(i * 16),
                    &video,
                    &settings,
                    false,
                    false,
                    false,
                );
            }
            assert_eq!(
                a.history().collect::<Vec<_>>(),
                vec![(start, "Vídeo degradado", "Enviado al sistema", false)]
            );
            assert_eq!(a.recent(start + VISIBLE), None);
        }
    }

    #[test]
    fn jitter_is_logged_without_beep_loop_and_timeout_breaks_through() {
        let start = Instant::now();
        let mut a = fake();
        let mut feed = |ms, s: Snapshot| {
            a.tick(
                start + Duration::from_millis(ms),
                &s,
                &Settings::default(),
                false,
                false,
                false,
            );
        };
        // At the old Poor/Good boundary every oscillation sounded LinkLost.
        for n in 0..8 {
            feed(n * 1000, session(0.01, 2.1, 0));
            feed(n * 1000 + 500, session(0.01, 1.9, 0));
        }
        let mut poor = session(1.5, 3., 0);
        poor.link_health = Some(LinkHealth::evaluate(
            Some(1.5),
            Some(0.5),
            None,
            1,
            0,
            0,
            0,
            0,
            Some(3.),
            None,
        ));
        feed(8000, poor);
        feed(8050, session(4.5, 3., 0));
        feed(8100, session(0.02, 3., 0));
        feed(11400, session(4.5, 3., 0));
        let sent: Vec<_> = a
            .history()
            .filter(|e| e.2 == "Enviado al sistema")
            .map(|e| e.1)
            .collect();
        assert_eq!(
            sent,
            [
                "Vídeo degradado",
                "Enlace degradado",
                "Sin respuesta del enlace",
                "Sin respuesta del enlace"
            ]
        );
        assert_eq!(
            a.history().filter(|e| e.2 == "Repetición omitida").count(),
            8
        );
    }

    #[test]
    fn leaving_the_geofence_and_losing_an_elrs_aircraft_are_heard_once_each_time() {
        let start = Instant::now();
        let settings = Settings::default();
        let heard = |told: &[(u64, &Snapshot)]| {
            let mut a = fake();
            for (s, snapshot) in told {
                let now = start + Duration::from_secs(*s);
                a.tick(now, snapshot, &settings, true, false, false);
            }
            a.history()
                .filter(|e| e.2 == "Enviado al sistema" && e.1 != "Motores activos")
                .map(|e| (e.0.duration_since(start).as_secs(), e.1))
                .collect::<Vec<_>>()
        };
        let inside = cometa_core::demo::demo_snapshot();
        let mut outside = inside.clone();
        outside.osd.as_mut().unwrap().height_m = settings.geofence_alt_m + 1.;
        assert_eq!(
            heard(&[(0, &outside), (9, &outside), (10, &inside), (20, &outside)]),
            [(0, "Fuera de la geocerca"), (20, "Fuera de la geocerca")]
        );
        let watching = Snapshot {
            method: "mavlink".into(),
            dry: true,
            ..outside
        };
        assert_eq!(
            heard(&[(0, &watching), (2, &watching)]),
            [(0, "Fuera de la geocerca")]
        );
        let live = Snapshot {
            method: "crsf".into(),
            ..session(0.1, 0., 0)
        };
        let lost = Snapshot {
            stage: Stage::Connecting,
            link_health: None,
            ..live.clone()
        };
        assert_eq!(
            heard(&[(0, &live), (1, &lost), (9, &lost)]),
            [(1, "Sin respuesta del enlace")]
        );
        // Nobody has it under control yet.
        let waiting = Snapshot { dry: true, ..lost };
        assert!(heard(&[(0, &waiting)]).is_empty());
        // Half of the packets gone: heard once, and only with the control on.
        let mut weak = live.clone();
        weak.link_health.as_mut().unwrap().quality = LinkQuality::Poor;
        assert_eq!(
            heard(&[(0, &live), (1, &weak), (2, &live), (3, &weak), (9, &weak)]),
            [(1, "Enlace degradado")]
        );
        let table = Snapshot { dry: true, ..weak };
        assert!(heard(&[(0, &table)]).is_empty());
    }

    #[test]
    fn usb_loss_with_disarm_pending_stays_a_single_episode() {
        let mut manager = fake();
        let settings = Settings::default();
        let mut s = Snapshot {
            method: "crsf".into(),
            stage: Stage::Disconnected,
            dry: true,
            ..Default::default()
        };
        s.crsf_gas.awaiting_disarm = true;
        let start = Instant::now();
        for n in 0..10 {
            manager.tick(
                start + Duration::from_millis(25 * n),
                &s,
                &settings,
                false,
                false,
                false,
            );
        }
        assert_eq!(
            manager
                .history()
                .filter(|e| e.1 == "Sin respuesta del enlace")
                .count(),
            1
        );
    }

    #[test]
    fn missing_telemetry_never_announces_landing_and_demo_has_no_link_alarms() {
        let start = Instant::now();
        let mut a = fake();
        let settings = Settings::default();
        let mut s = cometa_core::demo::demo_snapshot();
        a.tick(start, &s, &settings, true, false, false);
        let osd = s.osd.take();
        a.tick(start, &s, &settings, false, false, false);
        s.osd = osd;
        a.tick(start, &s, &settings, true, false, false);
        a.tick(start, &s, &settings, false, false, false);
        a.tick(start, &session(5., 4., 1), &settings, false, true, false);
        assert_eq!(
            a.history().map(|e| e.1).collect::<Vec<_>>(),
            ["Motores activos", "Motores parados"]
        );
    }

    #[test]
    fn battery_and_terrain_survive_lost_link_and_clear_only_removes_history() {
        let now = Instant::now();
        let mut a = fake();
        let settings = Settings::default();
        let mut s = session(6., 4., 1);
        s.batt = cometa_core::demo::demo_snapshot().batt;
        s.batt.as_mut().unwrap().soc = 5;
        s.serial_hex = "NEVER_INCLUDE_SERIAL".to_owned();
        s.status_text = "NEVER_INCLUDE_FREE_TEXT".to_owned();
        a.tick(now, &s, &settings, false, false, true);
        let lines = a.diagnostics(now);
        assert_eq!(lines.len(), 3);
        assert!(lines
            .iter()
            .all(|l| !l.contains("NEVER_INCLUDE") && l.contains("result=os_accepted")));
        assert!(lines.iter().any(|l| l.contains("cue=battery")));
        assert!(lines.iter().any(|l| l.contains("cue=terrain")));
        a.clear_history();
        a.tick(now, &s, &settings, false, false, true);
        assert_eq!(a.history().count(), 0);
        assert_eq!(a.recent(now), Some("Sin respuesta del enlace"));
    }

    #[test]
    fn preview_volume_sighting_and_async_errors_are_distinct_and_bounded() {
        let now = Instant::now();
        let mut a = fake();
        let settings = Settings {
            detect_sound: false,
            ..Default::default()
        };
        a.fauna(now, &settings);
        a.test(now, true, 0.);
        a.test(now, true, 2.);
        a.emit = |_, _| Dispatch::Submitted(Arc::new(OnceLock::new()));
        a.test(now, true, 0.5);
        assert_eq!(a.history().next_back().unwrap().2, "Solicitado");
        let Request::Audio(Dispatch::Submitted(result)) = &a.events.back().unwrap().request else {
            panic!("expected pending request")
        };
        result.set(false).unwrap();
        assert_eq!(a.history().next_back().unwrap().2, "Error de audio");
        let lines = a.diagnostics(now);
        assert!(lines[0].contains("cue=fauna result=muted_settings"));
        assert!(lines[1].contains("cue=test result=muted_volume"));
        assert!(lines[2].contains("cue=test result=os_accepted"));
        assert!(lines[3].contains("cue=test result=os_error"));
        for i in 1..=HISTORY {
            a.test(now + Duration::from_millis(i as u64), false, 1.);
        }
        assert_eq!(a.history().count(), HISTORY);
        assert_eq!(
            a.history().next().unwrap().0,
            now + Duration::from_millis(1)
        );
    }

    #[test]
    fn distinct_link_cues_and_failed_or_silent_dispatches() {
        let start = Instant::now();
        let cues = [AlertCue::VideoPoor, AlertCue::LinkPoor, AlertCue::LinkLost];
        let waves = cues.map(|cue| audio::synthesize_wav(cue, 0.5));
        assert!(waves[0] != waves[1] && waves[1] != waves[2] && waves[0] != waves[2]);
        let mut a = fake();
        a.emit = |_, _| Dispatch::Suppressed;
        a.test(start, true, 1.);
        a.emit = |_, _| Dispatch::Failed;
        a.test(start + Duration::from_secs(1), true, 1.);
        let lines = a.diagnostics(start);
        assert_eq!(
            lines[0],
            "audio +0ms demo=false cue=test result=muted_environment"
        );
        assert_eq!(
            lines[1],
            "audio +1000ms demo=false cue=test result=dispatch_failed"
        );
    }
}
