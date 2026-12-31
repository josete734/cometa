//! The USB bench: a Betaflight flight controller read over its own cable.
//!
//! Only used with no flight session, and while its page is on screen (or it is
//! connected) the flight buttons of the pad do not fly.
use crate::{app::CometaApp, i18n::fill, i18n::t, i18n::text, theme::Tone};
use cometa_core::bench::{self, firmware::FirmwareChecker, Bench, BenchPort, BenchState, Phase};
use cometa_core::sticks::{XINPUT_A, XINPUT_B, XINPUT_START, XINPUT_X, XINPUT_Y};
use std::{
    thread::JoinHandle,
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Banco {
    pub bench: Bench,
    pub(crate) ports: Vec<BenchPort>,
    listed_at: Option<Instant>,
    /// Port enumeration running off the app's thread.
    listing: Option<JoinHandle<Vec<BenchPort>>>,
    pub(crate) selected: usize,
    pub(crate) firmware: FirmwareChecker,
    /// The board that the heading below belongs to.
    pub(crate) board: Option<String>,
    /// Heading when it was plugged in: the drawing starts facing forward.
    pub(crate) yaw0: Option<f32>,
    /// A board that tests make up, with no thread behind it.
    #[cfg(test)]
    pub(crate) pretend: Option<BenchState>,
}

/// Pad buttons that fly: photo, record, take off, land and sport.
const FLIGHT_BUTTONS: u16 = XINPUT_A | XINPUT_X | XINPUT_Y | XINPUT_B | XINPUT_START;

/// Takes the flight buttons away while the bench has the pad.
pub fn flight_buttons(pressed: u16, bench_holds_pad: bool) -> u16 {
    if bench_holds_pad {
        pressed & !FLIGHT_BUTTONS
    } else {
        pressed
    }
}

/// Is the page on screen?
pub fn visible(app: &CometaApp) -> bool {
    app.on_connect_page() && app.connect_brand == "betaflight" && app.demo.is_none()
}

/// Debug builds only: `COMETA_BENCH_MOCK=demo|usb` puts a pretend board on the list.
#[cfg(debug_assertions)]
fn pretend_board() -> Option<bench::mock::Scenario> {
    use bench::mock::Scenario;
    match std::env::var("COMETA_BENCH_MOCK").ok()?.as_str() {
        "usb" => Some(Scenario::usb_only()),
        _ => Some(Scenario::demo()),
    }
}

fn probe() -> Vec<BenchPort> {
    #[cfg(debug_assertions)]
    if pretend_board().is_some() {
        return vec![BenchPort {
            name: "usbmodem01".into(),
            vid: 0x0483,
            pid: 0x5740,
            product: Some("Betaflight STM32G47x".into()),
            serial_hash: None,
        }];
    }
    bench::list_ports()
}

impl Banco {
    pub(crate) fn active(&self) -> bool {
        #[cfg(test)]
        if self.pretend.is_some() {
            return true;
        }
        self.bench.active()
    }

    pub(crate) fn state(&self) -> BenchState {
        #[cfg(test)]
        if let Some(state) = &self.pretend {
            return state.clone();
        }
        self.bench.snapshot()
    }

    pub(crate) fn disconnect(&mut self) {
        #[cfg(test)]
        {
            self.pretend = None;
        }
        self.bench.disconnect();
    }

    /// The bench keeps the pad while its page is on screen or it is connected.
    pub fn holds_pad(&self, visible: bool) -> bool {
        visible || self.active()
    }

    /// Lists the ports every 2 s while the page is there (it opens none), on a
    /// thread: it can take seconds.
    pub(crate) fn refresh_ports(&mut self) {
        self.refresh_ports_with(probe);
    }

    fn refresh_ports_with(&mut self, probe: fn() -> Vec<BenchPort>) {
        if let Some(job) = self.listing.take_if(|job| job.is_finished()) {
            self.ports = job.join().unwrap_or_default();
            self.selected = self.selected.min(self.ports.len().saturating_sub(1));
        }
        let recent = |at: Instant| at.elapsed() < Duration::from_secs(2);
        if self.listing.is_some() || self.listed_at.is_some_and(recent) {
            return;
        }
        self.listed_at = Some(Instant::now());
        self.listing = std::thread::Builder::new()
            .name("bench-ports".into())
            .spawn(probe)
            .ok();
    }

    pub(crate) fn connect(&mut self) {
        let Some(port) = self.ports.get(self.selected).cloned() else {
            return;
        };
        #[cfg(debug_assertions)]
        if let Some(scenario) = pretend_board() {
            return self.bench.connect_mock(port, scenario);
        }
        self.bench.connect(port);
    }
}

pub(crate) fn phase_text(s: &BenchState) -> (String, Tone) {
    match &s.phase {
        Phase::Idle => (t("Sin conectar").into(), Tone::Quiet),
        Phase::Connecting => (t("Conectando").into(), Tone::Info),
        Phase::Live => (t("En vivo por USB").into(), Tone::Ok),
        Phase::Waiting => (
            fill(
                "Desenchufado: esperando a que vuelva (~ de 8 s)",
                &[&s.waiting_elapsed_s.min(8.0).floor()],
            ),
            Tone::Warn,
        ),
        Phase::Failed(why) => (text(why), Tone::Danger),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cometa_core::sticks::{XINPUT_DPAD_RIGHT, XINPUT_DPAD_UP};

    #[test]
    fn port_listing_never_blocks_the_caller_and_lands_later() {
        fn slow() -> Vec<BenchPort> {
            std::thread::sleep(Duration::from_millis(300));
            vec![BenchPort {
                name: "COM9".into(),
                vid: 0x0483,
                pid: 0x5740,
                product: None,
                serial_hash: None,
            }]
        }
        let mut banco = Banco::default();
        let t0 = Instant::now();
        banco.refresh_ports_with(slow);
        assert!(
            t0.elapsed() < Duration::from_millis(100),
            "{:?}",
            t0.elapsed()
        );
        assert!(banco.ports.is_empty());
        while banco.ports.is_empty() && t0.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(10));
            banco.refresh_ports_with(slow);
        }
        assert_eq!(banco.ports.len(), 1);
    }

    #[test]
    fn the_bench_keeps_flight_buttons_away_from_flight() {
        let all = FLIGHT_BUTTONS | XINPUT_DPAD_UP | XINPUT_DPAD_RIGHT;
        assert_eq!(
            flight_buttons(all, true),
            XINPUT_DPAD_UP | XINPUT_DPAD_RIGHT
        );
        assert_eq!(flight_buttons(all, false), all);
        for b in [XINPUT_A, XINPUT_X, XINPUT_Y, XINPUT_B, XINPUT_START] {
            assert_eq!(flight_buttons(b, true), 0, "{b:#06x}");
        }
        let idle = Banco::default();
        assert!(!idle.holds_pad(false));
        assert!(idle.holds_pad(true));
    }

    #[test]
    fn phases_have_text_and_tone() {
        let of = |phase| BenchState {
            phase,
            waiting_elapsed_s: 3.4,
            ..Default::default()
        };
        assert_eq!(phase_text(&of(Phase::Live)).1, Tone::Ok);
        let waiting = phase_text(&of(Phase::Waiting));
        assert!(waiting.0.contains("3 de 8"), "{}", waiting.0);
        assert_eq!(waiting.1, Tone::Warn);
        assert_eq!(phase_text(&of(Phase::Failed("x".into()))).1, Tone::Danger);
    }
}
