//! Legion Go XInput. The UI can suppress input until neutral. A CRSF session
//! instead pins one physical slot and accepts only actual, recent polls.
use super::{lock, Arc, CometaApp, Duration, GamepadReading, Instant, Mutex};
use cometa_core::padmap::PadInfo;
use cometa_core::sticks::{GamepadProvider, PadSample};
mod roll;
use roll::RollCheck;

const MAX_AGE: Duration = Duration::from_millis(150);

fn supported(pads: &[PadInfo]) -> bool {
    matches!(pads, [p] if p.active && p.known && !p.custom && p.key.starts_with("17ef:61eb:"))
}

const CENTER: f64 = 0.06;

pub(super) fn released(p: GamepadReading) -> bool {
    p.buttons == 0
        && [p.lx, p.ly, p.rx, p.ry, p.lt, p.rt]
            .iter()
            .all(|v| v.abs() < CENTER)
}

#[derive(Default)]
enum FlightState {
    #[default]
    Waiting,
    Live(PadSample),
    Lost,
}

impl FlightState {
    fn sample(&mut self, now: Instant) -> Option<PadSample> {
        if let Self::Live(s) = self {
            if now.saturating_duration_since(s.at) <= MAX_AGE {
                return Some(*s);
            }
            *self = Self::Lost;
        }
        None
    }

    fn observe(&mut self, at: Instant, reading: Option<GamepadReading>) {
        let last = self.sample(at);
        let Some(p) = reading.filter(|p| p.slot.is_some()) else {
            *self = Self::Lost;
            return;
        };
        if last.is_some_and(|s| s.reading.slot != p.slot) {
            *self = Self::Lost;
        }
        if matches!(self, Self::Lost) || (last.is_none() && !released(p)) {
            return;
        }
        *self = Self::Live(PadSample {
            at,
            reading: p,
            cut_buttons: p.buttons,
        });
    }
}

pub(crate) struct FlightPad {
    base: Arc<dyn GamepadProvider>,
    state: Mutex<FlightState>,
}

impl FlightPad {
    #[cfg(windows)]
    pub(crate) fn start(base: Arc<dyn GamepadProvider>) -> Option<Arc<Self>> {
        Self::reader(base, None, poll)
    }

    fn reader(
        base: Arc<dyn GamepadProvider>,
        offline: Option<Arc<Mutex<OfflineChecks>>>,
        poll_slot: impl Fn(u8) -> Option<GamepadReading> + Send + 'static,
    ) -> Option<Arc<Self>> {
        let pads = base.pads();
        if !supported(&pads) {
            return None;
        }
        let pad = Arc::new(Self {
            base,
            state: Mutex::default(),
        });
        let weak = Arc::downgrade(&pad);
        // No API calls, allocations or slot scans on the radio thread. A failed
        // start also leaves this session without a sample, never on a fallback.
        let worker = std::thread::Builder::new()
            .name("legion-crsf-pad".into())
            .spawn(move || {
                let slot = single((0..4).filter_map(&poll_slot)).and_then(|p| p.slot);
                while let Some(pad) = weak.upgrade() {
                    let at = Instant::now();
                    let current = pad.base.pads();
                    // This is a liveness check on the device list. The event
                    // backend's axes and buttons never drive this session.
                    let reading = slot
                        .filter(|_| {
                            same_controller(&pads[0], &current)
                                && pad
                                    .base
                                    .read_sample()
                                    .is_some_and(|s| s.reading.slot == Some(pads[0].slot))
                        })
                        .and_then(&poll_slot);
                    let mut state = lock(&pad.state);
                    state.observe(at, reading);
                    if matches!(*state, FlightState::Lost) {
                        if let Some(check) = &offline {
                            lock(check).interrupt();
                        }
                        break;
                    }
                    drop(state);
                    if let (Some(check), Some(p)) = (&offline, reading) {
                        lock(check).observe(at, p);
                    }
                    drop(pad);
                    std::thread::sleep(Duration::from_millis(8));
                }
            });
        if worker.is_err() {
            *lock(&pad.state) = FlightState::Lost;
        }
        Some(pad)
    }
}

fn same_controller(original: &PadInfo, pads: &[PadInfo]) -> bool {
    supported(pads) && pads[0].slot == original.slot && pads[0].key == original.key
}

impl GamepadProvider for FlightPad {
    fn check_angle_level(&self) -> bool {
        true
    }

    fn full_travel_descent(&self) -> bool {
        true
    }

    fn read_full(&self) -> Option<GamepadReading> {
        self.read_sample().map(|s| s.reading)
    }
    fn read_sample(&self) -> Option<PadSample> {
        lock(&self.state).sample(Instant::now())
    }
    fn rumble(&self, strength: f64, ms: u32) {
        self.base.rumble(strength, ms);
    }
    fn rumble_pattern(&self, pattern: &[(f64, u32)]) {
        self.base.rumble_pattern(pattern);
    }
}

/// Diagnostics from raw polls stay in the offline check. None of these
/// results can mark a flight reader ready or send a command.
#[derive(Default)]
struct OfflineChecks {
    roll: RollCheck,
    rejection: Option<(Instant, &'static str, f64)>,
    chord: Option<cometa_core::drivers::crsf::CutHold>,
    practiced: bool,
    back_released: bool,
    back_presses: u8,
}

impl OfflineChecks {
    fn observe(&mut self, at: Instant, p: GamepadReading) {
        // A rejected stick can leave navigation suppressed. Two deliberate
        // presses of B can still dismiss this check, never navigate or fly.
        use cometa_core::sticks::XINPUT_B;
        if self.back_released && p.buttons == XINPUT_B {
            self.back_presses = self.back_presses.saturating_add(1);
        }
        self.back_released = p.buttons & XINPUT_B == 0;
        self.rejection = if p.buttons != 0 {
            Some((at, "button", 0.))
        } else {
            [
                ("lx", p.lx),
                ("ly", p.ly),
                ("rx", p.rx),
                ("ry", p.ry),
                ("lt", p.lt),
                ("rt", p.rt),
            ]
            .into_iter()
            .filter(|(_, v)| v.abs() >= CENTER)
            .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
            .map(|(key, v)| (at, key, (v * 10000.).round() / 100.))
        };
        if let Some(hold) = &mut self.chord {
            use cometa_core::sticks::{XINPUT_LEFT_SHOULDER, XINPUT_RIGHT_SHOULDER};
            let alone =
                !self.roll.running() && p.buttons == XINPUT_LEFT_SHOULDER | XINPUT_RIGHT_SHOULDER;
            self.practiced |= hold.update(if alone { p.buttons } else { 0 }, at);
        }
        self.roll.observe(at, p);
    }

    fn blocker(&self, now: Instant) -> serde_json::Value {
        match self.rejection {
            Some((at, control, percent))
                if now
                    .checked_duration_since(at)
                    .is_some_and(|age| age <= MAX_AGE) =>
            {
                serde_json::json!({"control":control,"percent":percent})
            }
            _ => serde_json::Value::Null,
        }
    }

    fn interrupt(&mut self) {
        self.roll.interrupt();
        self.rejection = None;
        self.chord = None;
        self.practiced = false;
    }
}

/// A separate reader for the offline check. It never has a session, a serial
/// port, or a reference to flight controls. Its result is never used to arm.
pub(super) struct Probe {
    pad: Arc<FlightPad>,
    offline: Arc<Mutex<OfflineChecks>>,
    zone: f64,
    phase: Phase,
    mode_one: bool,
    inverted: bool,
    pub(super) last: Option<GamepadReading>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Waiting,
    Minimum,
    Release,
    Passed,
    Lost,
}

impl Probe {
    #[cfg(windows)]
    pub(super) fn start(
        base: Arc<dyn GamepadProvider>,
        settings: &super::Settings,
    ) -> Option<Self> {
        Self::from_poller(base, settings, poll)
    }

    fn from_poller(
        base: Arc<dyn GamepadProvider>,
        settings: &super::Settings,
        poll_slot: impl Fn(u8) -> Option<GamepadReading> + Send + 'static,
    ) -> Option<Self> {
        let offline = Arc::default();
        let reader = FlightPad::reader(base, Some(Arc::clone(&offline)), poll_slot)?;
        Some(Self {
            offline,
            ..Self::new(reader, settings)
        })
    }

    pub(super) fn start_roll(&self) {
        if self.phase != Phase::Lost {
            let r = &mut lock(&self.offline).roll;
            if !r.running() {
                r.start(self.zone, self.mode_one, self.inverted);
            }
        }
    }

    pub(super) fn view(&self) -> serde_json::Value {
        let offline = lock(&self.offline);
        let show_center = if offline.roll.running() {
            offline.roll.waiting_for_center()
        } else {
            matches!(self.phase, Phase::Waiting | Phase::Release)
                || (self.phase == Phase::Passed
                    && offline.rejection.is_some_and(|(_, key, _)| key != "button"))
        };
        serde_json::json!({
            "phase": self.status(), "direction": self.direction(), "roll":offline.roll.view(),
            "blocker":show_center.then(||offline.blocker(Instant::now())),
            "practiced":offline.practiced,
        })
    }
    pub(super) fn dismissed(&self) -> bool {
        lock(&self.offline).back_presses >= 2
    }

    pub(super) fn roll_report(&self) -> Option<String> {
        lock(&self.offline).roll.report()
    }

    pub(super) fn new(pad: Arc<FlightPad>, settings: &cometa_core::settings::Settings) -> Self {
        Self {
            pad,
            offline: Arc::default(),
            zone: settings.deadzone,
            phase: Phase::Waiting,
            mode_one: settings.mode == 1,
            inverted: settings.invert_throttle,
            last: None,
        }
    }

    pub(super) fn status(&self) -> &'static str {
        match self.phase {
            Phase::Waiting => "waiting",
            Phase::Minimum => "minimum",
            Phase::Release => "release",
            Phase::Passed => "passed",
            Phase::Lost => "lost",
        }
    }

    pub(super) fn direction(&self) -> &'static str {
        match (self.mode_one, self.inverted) {
            (false, false) => "leftDown",
            (false, true) => "leftUp",
            (true, false) => "rightDown",
            (true, true) => "rightUp",
        }
    }

    pub(super) fn poll(
        &mut self,
        settings: &cometa_core::settings::Settings,
    ) -> Option<GamepadReading> {
        let mut state = lock(&self.pad.state);
        let sample = state.sample(Instant::now());
        if matches!(*state, FlightState::Lost)
            || self.mode_one != (settings.mode == 1)
            || self.inverted != settings.invert_throttle
            || self.zone != settings.deadzone
        {
            self.phase = Phase::Lost;
        }
        drop(state);
        if self.phase == Phase::Lost {
            lock(&self.offline).interrupt();
        }
        self.last = sample
            .filter(|_| self.phase != Phase::Lost)
            .map(|s| s.reading);
        let p = self.last?;
        self.phase = match self.phase {
            Phase::Waiting if released(p) => Phase::Minimum,
            Phase::Minimum
                if cometa_core::drivers::crsf::input_refusal(
                    sample,
                    self.mode_one,
                    self.inverted,
                )
                .is_none() =>
            {
                Phase::Release
            }
            Phase::Release if released(p) => {
                lock(&self.offline).chord = Some(Default::default());
                Phase::Passed
            }
            phase => phase,
        };
        Some(p)
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Route {
    #[default]
    Normal,
    Ui,
    Flight,
    DemoRecovery,
}

#[derive(Default)]
pub(super) struct Input {
    pub(super) poll_time: Option<Instant>,
    reader: Option<Reader>,
    route: Route,
    lost: bool,
    demo_ready: bool,
    saw_stick: bool,
    saw_button: bool,
    prompted: bool,
}

impl Input {
    pub(super) fn after_check(&mut self, now: Instant) {
        if let Some(reader) = &mut self.reader {
            reader.ready = None;
            reader.resume_after = Some(now);
        }
    }

    pub(super) fn active(&self) -> bool {
        matches!(self.route, Route::Ui | Route::Flight)
    }

    pub(super) fn in_flight_session(&self) -> bool {
        self.route == Route::Flight
    }

    pub(super) fn waiting_for_center(&self) -> bool {
        (self.route == Route::DemoRecovery && !self.demo_ready)
            || (self.route == Route::Ui && self.reader.as_ref().is_some_and(|r| r.ready.is_none()))
    }
}

impl CometaApp {
    fn accepts_legion(&self) -> bool {
        (self.demo.is_some()
            || self.at_start()
            || (self.capture.is_some() && self.snapshot.stage == super::Stage::Idle))
            && self.auto_connect.is_none()
            && self.controller.idle_for_demo()
            && !self.controller.closing()
            && !self.banco.active()
            && self.pad_wizard.is_none()
    }

    pub(super) fn legion_reading(
        &mut self,
        normal: Option<GamepadReading>,
    ) -> Option<GamepadReading> {
        let flight = self.controller.legion_flight.upgrade().filter(|pad| {
            let provider: Arc<dyn GamepadProvider> = pad.clone();
            self.controller
                .shared
                .as_ref()
                .is_some_and(|s| Arc::ptr_eq(&provider, &s.gamepad))
        });
        let eligible =
            flight.is_none() && self.accepts_legion() && supported(&self.controller.gamepad.pads());
        let before = self.legion.route;
        if self.legion.in_flight_session() != flight.is_some()
            || (before == Route::DemoRecovery && self.demo.is_none())
        {
            self.legion = Input::default();
        }
        let mut result = normal;
        let mut centering = false;
        if let Some(pad) = flight {
            self.legion.route = Route::Flight;
            let mut state = lock(&pad.state);
            let sample = state.sample(Instant::now());
            self.legion.poll_time = sample.map(|s| s.at);
            result = sample.map(|s| s.reading);
            centering = matches!(*state, FlightState::Waiting);
            let lost = matches!(*state, FlightState::Lost);
            drop(state);
            if lost && !self.legion.lost {
                self.controller
                    .log
                    .warn("[pad] crsf xinput lost reconnect_required");
                self.toast(
                    "Lectura del mando perdida · Reconecta la radio en tierra",
                    super::Tone::Danger,
                );
                self.rumble_pad_loss();
            }
            self.legion.lost = lost;
        } else if eligible {
            let sample = if self.legion.route == Route::DemoRecovery {
                None
            } else {
                self.legion
                    .reader
                    .get_or_insert_with(Reader::start)
                    .read(self.keys.focused, Instant::now())
            };
            self.legion.poll_time = self.legion.reader.as_ref().and_then(|r| r.polled);
            // Only in the simulator, after sustained HID movement against an
            // idle XInput sample. Require independent motion on the other API,
            // then release all controls before taking input from it.
            if self.demo.is_some()
                && self.keys.focused
                && self.pad_mute
                && self.legion.route == Route::Ui
                && !self.legion.waiting_for_center()
                && sample.is_some_and(released)
                && normal.is_some_and(|p| [p.lx, p.ly, p.rx, p.ry].iter().any(|a| a.abs() > 0.3))
            {
                self.legion = Input {
                    route: Route::DemoRecovery,
                    ..Default::default()
                };
                self.controller
                    .log
                    .info("[pad] demo recovery source=gilrs waiting_for_center");
            }
            if self.legion.route == Route::DemoRecovery {
                if !self.keys.focused || normal.is_none() {
                    self.legion.demo_ready = false;
                } else if normal.is_some_and(released) {
                    self.legion.demo_ready = true;
                }
                if !self.legion.demo_ready {
                    result = None;
                    centering = normal.is_some();
                }
            } else if self.legion.route == Route::Ui || sample.is_some() {
                // Until XInput has supplied a real sample, keep normal input. Once
                // selected, a stalled or missing poll is a loss, never a handoff.
                self.legion.route = Route::Ui;
                result = sample;
            }
        } else {
            self.legion = Input::default();
        }
        if before != self.legion.route {
            // Different APIs can use the same slot number. Never turn a held
            // button into a fresh press on either side of the transition.
            self.pad_buttons = result.map_or(0, |p| p.buttons);
            self.pad_mute_watch = Default::default();
            self.pad_mute = false;
            if self.demo.is_some() {
                self.sticks_hold = true;
                self.pad_hold_frame = true;
            }
            self.controller
                .log
                .info(&format!("[pad] route source={}", self.pad_source()));
        }
        let waiting = self.keys.focused
            && (centering || (result.is_some() && self.legion.waiting_for_center()));
        if waiting && !self.legion.prompted {
            self.toast(
                "Centra las palancas y suelta los botones",
                super::Tone::Info,
            );
        }
        self.legion.prompted = waiting;
        if let Some(p) = result.filter(|_| self.legion.active()) {
            // Presence only, once per connection. Never log positions or buttons.
            if !self.legion.saw_stick && [p.lx, p.ly, p.rx, p.ry].iter().any(|a| a.abs() > 0.3) {
                self.legion.saw_stick = true;
                self.controller
                    .log
                    .info("[pad] xinput stick movement received");
            }
            if !self.legion.saw_button && p.buttons != 0 {
                self.legion.saw_button = true;
                self.controller
                    .log
                    .info("[pad] xinput button input received");
            }
        }
        result
    }
}

#[derive(Default)]
struct Latest {
    sample: Option<(Instant, GamepadReading)>,
    interrupted: bool,
}

impl Latest {
    // A loss and recovery can both happen between two renders. Only the UI
    // uses this latch. The flight reader has its own independent loss policy.
    fn publish(&mut self, at: Instant, published: Instant, reading: Option<GamepadReading>) {
        self.interrupted |= reading.is_none()
            || self.sample.is_some_and(|(last, prior)| {
                published.saturating_duration_since(last) > MAX_AGE
                    || reading.is_some_and(|p| p.slot != prior.slot)
            });
        self.sample = reading.map(|p| (at, p));
    }
}

#[derive(Default)]
struct Reader {
    latest: Arc<Mutex<Latest>>,
    ready: Option<u8>,
    resume_after: Option<Instant>,
    polled: Option<Instant>,
}

impl Reader {
    fn start() -> Self {
        let reader = Self::default();
        #[cfg(windows)]
        {
            // Looking for unplugged controllers can stall. Keep all XInput
            // calls off the UI thread, and scan vacant slots only periodically.
            let latest = Arc::downgrade(&reader.latest);
            let _ = std::thread::Builder::new()
                .name("legion-ui-pad".into())
                .spawn(move || {
                    let mut slot = None;
                    let mut scan = Instant::now();
                    while latest.strong_count() > 0 {
                        let at = Instant::now();
                        let sample = if at >= scan {
                            scan = at + Duration::from_secs(1);
                            let found = single((0..4).filter_map(poll));
                            slot = found.and_then(|p| p.slot);
                            found
                        } else {
                            slot.and_then(poll)
                        };
                        if sample.is_none() {
                            slot = None;
                        }
                        let Some(dst) = latest.upgrade() else { break };
                        lock(&dst).publish(at, Instant::now(), sample);
                        drop(dst);
                        std::thread::sleep(Duration::from_millis(if slot.is_some() {
                            8
                        } else {
                            100
                        }));
                    }
                });
        }
        reader
    }

    fn read(&mut self, focused: bool, now: Instant) -> Option<GamepadReading> {
        let sample = {
            let mut latest = lock(&self.latest);
            if std::mem::take(&mut latest.interrupted) {
                self.ready = None;
            }
            latest.sample
        };
        let Some((at, p)) = sample.filter(|(at, _)| now.saturating_duration_since(*at) <= MAX_AGE)
        else {
            self.ready = None;
            return None;
        };
        self.polled = Some(at);
        if !focused || self.ready != p.slot {
            self.ready = None;
            if !focused || !released(p) || self.resume_after.is_some_and(|end| at <= end) {
                // Refocusing is not a disconnect. Keep the slot, but suppress
                // all actions until both sticks, triggers and buttons are free.
                return Some(reading(p.slot?, p.packet, [0; 4], [0; 2], 0));
            }
            self.ready = p.slot;
            self.resume_after = None;
        }
        Some(p)
    }
}

fn reading(
    slot: u8,
    packet: u32,
    axes: [i16; 4],
    triggers: [u8; 2],
    buttons: u16,
) -> GamepadReading {
    let [lx, ly, rx, ry] = axes.map(|v| (f64::from(v) / 32767.).max(-1.));
    let [lt, rt] = triggers.map(|v| f64::from(v) / 255.);
    GamepadReading {
        lx,
        ly,
        rx,
        ry,
        lt,
        rt,
        buttons: buttons & 0xf3ff,
        packet,
        slot: Some(slot),
    }
}

fn single(mut pads: impl Iterator<Item = GamepadReading>) -> Option<GamepadReading> {
    let pad = pads.next()?;
    pads.next().is_none().then_some(pad)
}

#[cfg(windows)]
fn poll(slot: u8) -> Option<GamepadReading> {
    use windows_sys::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};
    let mut state = XINPUT_STATE::default();
    // SAFETY: the slot comes from the four XInput indices and state is writable.
    if unsafe { XInputGetState(u32::from(slot), &mut state) } != 0 {
        return None;
    }
    let p = state.Gamepad;
    Some(reading(
        slot,
        state.dwPacketNumber,
        [p.sThumbLX, p.sThumbLY, p.sThumbRX, p.sThumbRY],
        [p.bLeftTrigger, p.bRightTrigger],
        p.wButtons,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::interaction::{demo_app, isolated_app};
    use cometa_core::session::Stage;
    use cometa_core::settings::InputSource;
    use cometa_core::sticks::{GamepadProvider, XINPUT_A, XINPUT_B, XINPUT_DPAD_UP};

    fn info() -> PadInfo {
        PadInfo {
            slot: 0,
            name: "Xbox".into(),
            key: "17ef:61eb:Xbox".into(),
            known: true,
            active: true,
            custom: false,
        }
    }
    fn idle() -> GamepadReading {
        reading(0, 0, [0; 4], [0; 2], 0)
    }

    struct Silent;
    impl GamepadProvider for Silent {
        fn read_full(&self) -> Option<GamepadReading> {
            Some(idle())
        }
        fn pads(&self) -> Vec<PadInfo> {
            vec![info()]
        }
        fn rumble(&self, _: f64, _: u32) {}
    }

    fn inject(app: &mut CometaApp, pad: Option<GamepadReading>) {
        let reader = app.legion.reader.get_or_insert_with(Reader::default);
        let now = Instant::now();
        lock(&reader.latest).publish(now, now, pad);
        let p = app.legion_reading(app.controller.gamepad.read_full());
        app.apply_pad_reading(p, false);
    }

    #[test]
    fn only_a_single_standard_legion_qualifies_regardless_of_display_language() {
        assert!(supported(&[info()]));
        assert!(supported(&[PadInfo {
            key: "17ef:61eb:Controlador".into(),
            ..info()
        }]));
        assert!(!supported(&[]));
        assert!(!supported(&[info(), info()]));
        for other in [
            PadInfo {
                active: false,
                ..info()
            },
            PadInfo {
                known: false,
                ..info()
            },
            PadInfo {
                custom: true,
                ..info()
            },
            PadInfo {
                key: "045e:028e:Xbox".into(),
                ..info()
            },
        ] {
            assert!(!supported(&[other]));
        }
        assert!(single(std::iter::empty()).is_none());
        assert_eq!(single([idle()].into_iter()), Some(idle()));
        assert!(single([idle(), idle()].into_iter()).is_none());
    }

    #[test]
    fn preserves_stick_direction_triggers_and_only_defined_buttons() {
        let p = reading(
            3,
            14,
            [i16::MIN, i16::MAX, 0, -8192],
            [0, 255],
            0x0c00 | XINPUT_A | XINPUT_DPAD_UP,
        );
        assert_eq!([p.lx, p.ly, p.rx, p.lt, p.rt], [-1., 1., 0., 0., 1.]);
        assert!((p.ry + 0.25).abs() < 0.001);
        assert_eq!(
            (p.packet, p.slot, p.buttons),
            (14, Some(3), XINPUT_A | XINPUT_DPAD_UP)
        );
    }

    #[test]
    fn ui_does_not_replay_a_button_after_a_gap_between_renders() {
        let now = Instant::now();
        let held = GamepadReading {
            buttons: XINPUT_A,
            ..idle()
        };
        for (elapsed, unplugged, accepted) in [
            (150, false, true),
            (151, false, false),
            (180, false, false),
            (145, true, false),
        ] {
            let mut r = Reader::default();
            lock(&r.latest).publish(now, now, Some(idle()));
            r.read(true, now);
            let at = now + Duration::from_millis(140);
            let done = now + Duration::from_millis(elapsed);
            if unplugged {
                lock(&r.latest).publish(at, at, None);
            }
            lock(&r.latest).publish(at, done, Some(held));
            assert_eq!(
                r.read(true, done),
                Some(if accepted { held } else { idle() })
            );
            lock(&r.latest).publish(done, done, Some(idle()));
            r.read(true, done);
            lock(&r.latest).publish(done, done, Some(held));
            assert_eq!(r.read(true, done), Some(held));
        }
    }

    #[test]
    fn no_replay_on_startup_focus_change_expiry_or_slot_change() {
        let mut r = Reader::default();
        let now = Instant::now();
        let held = GamepadReading {
            lx: 0.8,
            buttons: XINPUT_B,
            ..idle()
        };
        let put = |r: &Reader, p| lock(&r.latest).publish(now, now, Some(p));
        put(&r, held);
        assert_eq!(r.read(true, now), Some(idle()));
        put(&r, GamepadReading { rt: 1., ..idle() });
        assert_eq!(r.read(true, now), Some(idle()));
        put(&r, idle());
        assert_eq!(r.read(true, now), Some(idle()));
        put(&r, held);
        assert_eq!(r.read(true, now), Some(held));
        assert_eq!(r.read(false, now), Some(idle()));
        assert_eq!(r.read(true, now), Some(idle()));
        put(&r, idle());
        r.read(true, now);
        put(
            &r,
            GamepadReading {
                slot: Some(2),
                ..held
            },
        );
        assert_eq!(r.read(true, now).unwrap().buttons, 0);
        assert!(r.read(true, now + Duration::from_secs(1)).is_none());
        put(&r, held);
        assert_eq!(r.read(true, now), Some(idle()));
    }

    #[test]
    fn flight_requires_real_neutral_and_keeps_poll_time_and_cut_buttons() {
        use cometa_core::sticks::{XINPUT_LEFT_SHOULDER, XINPUT_RIGHT_SHOULDER};
        let at = Instant::now();
        let mut state = FlightState::default();
        let throttled = GamepadReading { ly: -1., ..idle() };
        for p in [
            throttled,
            GamepadReading {
                buttons: XINPUT_A,
                ..idle()
            },
            GamepadReading { lt: 0.2, ..idle() },
        ] {
            state.observe(at, Some(p));
            assert!(state.sample(at).is_none());
        }
        state.observe(at, Some(idle()));
        state.observe(at, Some(throttled));
        assert_eq!(state.sample(at).unwrap().reading, throttled);
        let chord = XINPUT_LEFT_SHOULDER | XINPUT_RIGHT_SHOULDER;
        state.observe(
            at,
            Some(GamepadReading {
                buttons: chord,
                ..idle()
            }),
        );
        let sample = state.sample(at + Duration::from_millis(100)).unwrap();
        assert_eq!((sample.at, sample.cut_buttons), (at, chord));
        let late = at + MAX_AGE + Duration::from_millis(1);
        assert!(state.sample(late).is_none());
        state.observe(late, Some(idle()));
        assert!(state.sample(late).is_none());
    }

    #[test]
    fn flight_loss_and_identity_change_are_latched_even_between_ui_ticks() {
        assert!(same_controller(&info(), &[info()]));
        assert!(!same_controller(&info(), &[PadInfo { slot: 1, ..info() }]));
        assert!(!same_controller(
            &info(),
            &[PadInfo {
                custom: true,
                ..info()
            }]
        ));
        assert!(!same_controller(&info(), &[info(), info()]));
        for lost in [
            None,
            Some(GamepadReading {
                slot: Some(2),
                ..idle()
            }),
        ] {
            let mut state = FlightState::default();
            let at = Instant::now();
            state.observe(at, Some(idle()));
            state.observe(at, lost);
            state.observe(at, Some(idle()));
            assert!(state.sample(at).is_none());
        }
    }

    #[test]
    fn a_delayed_ui_poll_cannot_replay_the_back_press_that_ended_a_check() {
        let now = Instant::now();
        let mut input = Input {
            reader: Some(Reader::default()),
            ..Default::default()
        };
        input.after_check(now);
        let r = input.reader.as_mut().unwrap();
        for (ms, buttons, expected) in [
            (0, 0, 0),
            (8, XINPUT_B, 0),
            (16, 0, 0),
            (24, XINPUT_B, XINPUT_B),
        ] {
            let at = now + Duration::from_millis(ms);
            lock(&r.latest).publish(at, at, Some(GamepadReading { buttons, ..idle() }));
            assert_eq!(r.read(true, at).unwrap().buttons, expected);
        }
    }

    #[test]
    fn offline_worker_reports_rejection_then_tracks_the_whole_check_without_a_session() {
        use cometa_core::sticks::{XINPUT_LEFT_SHOULDER, XINPUT_RIGHT_SHOULDER};
        let mut app = isolated_app();
        app.settings.mode = 2;
        app.settings.invert_throttle = false;
        let outside = reading(0, 1, [0, 0, 0, -2048], [0; 2], 0);
        let source = Arc::new(Mutex::new(Some(outside)));
        let feed = Arc::clone(&source);
        let mut probe = Probe::from_poller(Arc::new(Silent), &app.settings, move |slot| {
            if slot == 0 {
                *lock(&feed)
            } else {
                None
            }
        })
        .unwrap();
        let wait_for = |probe: &mut Probe, ready: fn(&Probe) -> bool| {
            let deadline = Instant::now() + Duration::from_secs(3);
            loop {
                probe.poll(&app.settings);
                if ready(probe) {
                    break;
                }
                assert!(Instant::now() < deadline, "{}", probe.view());
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        wait_for(&mut probe, |p| p.view()["blocker"]["percent"] == -6.25);
        assert!(probe.last.is_none() && probe.status() == "waiting");
        *lock(&source) = Some(idle());
        wait_for(&mut probe, |p| p.status() == "minimum");
        *lock(&source) = Some(GamepadReading { ly: -1., ..idle() });
        wait_for(&mut probe, |p| p.status() == "release");
        *lock(&source) = Some(idle());
        wait_for(&mut probe, |p| p.status() == "passed");
        *lock(&source) = Some(outside);
        wait_for(&mut probe, |p| p.view()["blocker"]["control"] == "ry");
        *lock(&source) = Some(GamepadReading {
            buttons: XINPUT_LEFT_SHOULDER | XINPUT_RIGHT_SHOULDER,
            ..idle()
        });
        wait_for(&mut probe, |p| p.view()["practiced"] == true);
        *lock(&source) = None;
        wait_for(&mut probe, |p| p.status() == "lost");
        assert!(probe.last.is_none() && probe.view()["practiced"] == false);
        assert!(app.controller.shared.is_none() && app.controller.idle_for_demo() && app.dry);
    }

    #[test]
    fn offline_exit_works_before_the_first_neutral_without_forwarding_buttons() {
        let mut app = isolated_app();
        app.show_tab(super::super::Tab::Pad);
        app.apply_pad_reading(Some(idle()), false);
        let pad = Arc::new(FlightPad {
            base: Arc::new(Silent),
            state: Mutex::default(),
        });
        let probe = Probe::new(pad.clone(), &app.settings);
        let observer = probe.offline.clone();
        app.pad_check = Some(super::super::PadCheck {
            probe: Some(probe),
            ..Default::default()
        });
        for buttons in [XINPUT_B, 0, XINPUT_B, XINPUT_B, 0] {
            let at = Instant::now();
            let p = GamepadReading {
                ry: -0.07,
                buttons,
                ..idle()
            };
            lock(&pad.state).observe(at, Some(p));
            lock(&observer).observe(at, p);
            app.apply_pad_reading(Some(idle()), false);
            assert_eq!(app.pad_check.as_ref().unwrap().buttons, 0);
        }
        lock(&observer).observe(
            Instant::now(),
            GamepadReading {
                ry: -0.07,
                buttons: XINPUT_B,
                ..idle()
            },
        );
        app.apply_pad_reading(Some(idle()), false);
        assert!(app.pad_check.is_none());
        assert!(app.controller.shared.is_none() && app.dry && app.menu_open);
    }

    #[test]
    fn offline_diagnostics_show_rejected_input_without_forwarding_it() {
        let now = Instant::now();
        let mut offline = OfflineChecks::default();
        let mut gate = FlightState::default();
        let sample = reading(0, 9, [-256, 0, 0, -2048], [0, 0], 0);
        gate.observe(now, Some(sample));
        assert!(gate.sample(now).is_none());
        offline.observe(now, sample);
        assert_eq!(
            offline.blocker(now),
            serde_json::json!({"control":"ry","percent":-6.25})
        );
        assert!(offline
            .blocker(now + MAX_AGE + Duration::from_millis(1))
            .is_null());
        for (v, blocked) in [(-1967, true), (-1966, false), (1966, false), (1967, true)] {
            let at = now + Duration::from_millis(8);
            offline.observe(at, reading(0, 10, [0, 0, 0, v], [0, 0], 0));
            assert_eq!(!offline.blocker(at).is_null(), blocked);
        }
        let held = GamepadReading {
            buttons: XINPUT_A,
            ..idle()
        };
        offline.observe(now, held);
        assert_eq!(offline.blocker(now)["control"], "button");
        offline.observe(now, idle());
        assert!(offline.blocker(now).is_null());
    }

    #[test]
    fn offline_cut_needs_the_minimum_sequence_then_continuous_polls() {
        use cometa_core::sticks::{XINPUT_LEFT_SHOULDER, XINPUT_RIGHT_SHOULDER};
        let both = XINPUT_LEFT_SHOULDER | XINPUT_RIGHT_SHOULDER;
        let mut offline = OfflineChecks::default();
        let now = Instant::now();
        let press = |offline: &mut OfflineChecks, ms, buttons| {
            offline.observe(
                now + Duration::from_millis(ms),
                GamepadReading { buttons, ..idle() },
            );
        };
        for ms in (0..=300).step_by(50) {
            press(&mut offline, ms, both);
        }
        assert!(!offline.practiced);
        offline.chord = Some(Default::default());
        for ms in [350, 400, 450, 500, 550, 600, 649, 649] {
            press(&mut offline, ms, both);
        }
        assert!(!offline.practiced);
        press(&mut offline, 650, both | XINPUT_A);
        for ms in [700, 750, 800, 850, 900, 950, 1026, 1101, 1176, 1251, 1325] {
            press(&mut offline, ms, both);
        }
        assert!(!offline.practiced);
        press(&mut offline, 1326, both);
        assert!(offline.practiced);
        offline.interrupt();
        assert!(!offline.practiced && offline.chord.is_none());
    }

    #[test]
    fn offline_elrs_requires_the_actual_endpoint_alone_and_a_new_neutral() {
        let mut app = isolated_app();
        for (mode, inverted, direction) in [
            (2, false, "leftDown"),
            (2, true, "leftUp"),
            (1, false, "rightDown"),
            (1, true, "rightUp"),
        ] {
            app.settings.mode = mode;
            app.settings.invert_throttle = inverted;
            let pad = Arc::new(FlightPad {
                base: Arc::new(Silent),
                state: Mutex::default(),
            });
            let mut probe = Probe::new(pad.clone(), &app.settings);
            assert_eq!(probe.direction(), direction);
            let put = |reading| lock(&pad.state).observe(Instant::now(), Some(reading));
            let gas = |value: f64| {
                let value = if inverted { -value } else { value };
                if mode == 1 {
                    GamepadReading {
                        ry: value,
                        ..idle()
                    }
                } else {
                    GamepadReading {
                        ly: value,
                        ..idle()
                    }
                }
            };
            put(gas(-1.));
            assert!(probe.poll(&app.settings).is_none());
            assert_eq!(probe.status(), "waiting");
            put(idle());
            probe.poll(&app.settings);
            for p in [
                gas(-0.76),
                gas(-0.949),
                gas(1.),
                GamepadReading {
                    buttons: XINPUT_A,
                    ..gas(-1.)
                },
                GamepadReading {
                    rt: 0.4,
                    ..gas(-1.)
                },
                GamepadReading {
                    lx: 0.11,
                    ..gas(-1.)
                },
            ] {
                put(p);
                probe.poll(&app.settings);
                assert_eq!(probe.status(), "minimum");
            }
            put(gas(-0.95));
            probe.poll(&app.settings);
            assert_eq!(probe.status(), "release");
            put(GamepadReading { lt: 0.2, ..idle() });
            probe.poll(&app.settings);
            assert_eq!(probe.status(), "release");
            put(idle());
            probe.poll(&app.settings);
            assert_eq!(probe.status(), "passed");
            lock(&pad.state).observe(Instant::now(), None);
            assert!(probe.poll(&app.settings).is_none());
            assert_eq!(probe.status(), "lost");
            assert!(app.controller.shared.is_none() && app.controller.idle_for_demo() && app.dry);
        }
    }

    #[test]
    fn offline_elrs_discards_a_success_after_a_settings_change() {
        let mut app = isolated_app();
        let pad = Arc::new(FlightPad {
            base: Arc::new(Silent),
            state: Mutex::default(),
        });
        let mut probe = Probe::new(pad.clone(), &app.settings);
        lock(&pad.state).observe(Instant::now(), Some(idle()));
        probe.poll(&app.settings);
        app.settings.invert_throttle = !app.settings.invert_throttle;
        assert!(probe.poll(&app.settings).is_none());
        assert_eq!(probe.status(), "lost");
        app.settings.invert_throttle = !app.settings.invert_throttle;
        assert!(probe.poll(&app.settings).is_none());
    }

    #[test]
    fn radio_and_ui_share_one_sample_even_when_the_normal_pad_is_silent() {
        use cometa_core::{driver::DroneDriver, drivers::CrsfDriver, session::SessionConfig};
        let mut app = isolated_app();
        app.controller.gamepad = Arc::new(Silent);
        inject(&mut app, Some(idle()));
        let pad = Arc::new(FlightPad {
            base: app.controller.gamepad.clone(),
            state: Mutex::default(),
        });
        app.controller.legion_flight = Arc::downgrade(&pad);
        let cfg = SessionConfig::new(app.controller.log.clone(), pad.clone());
        let session = CrsfDriver::new("mock", 0, 5).session(cfg);
        let shared = session.shared();
        app.controller.shared = Some(shared.clone());
        app.controller.session = Some(session);
        app.snapshot.stage = Stage::Live;
        app.snapshot.method = "crsf".into();
        app.snapshot.dry = true;
        app.snapshot.fc_mode = Some("ANGL*".into());
        app.snapshot.link_health = Some(cometa_core::link_health::LinkHealth::evaluate(
            Some(0.1),
            None,
            None,
            0,
            0,
            0,
            0,
            0,
            None,
            None,
        ));
        app.settings.mode = 2;
        assert!(app.elrs_ready());
        assert!(app.elrs_enable_block().is_some());
        assert!(app.legion_reading(Some(idle())).is_none());
        lock(&pad.state).observe(Instant::now(), Some(idle()));
        assert!(app.elrs_enable_block().unwrap().contains("gas"));
        app.ask_elrs(true);
        assert!(app.confirm.is_none());
        let p = GamepadReading { ly: -1., ..idle() };
        lock(&pad.state).observe(Instant::now(), Some(p));
        assert_eq!(shared.gamepad.read_full(), Some(p));
        assert_eq!(app.legion_reading(Some(idle())), Some(p));
        use cometa_core::drivers::crsf::AngleLevel;
        app.snapshot.crsf_level = Some(AngleLevel::Tilted);
        assert_eq!(app.elrs_enable_block(), AngleLevel::Tilted.block());
        app.ask_elrs(true);
        assert!(app.confirm.is_none());
        app.snapshot.crsf_level = Some(AngleLevel::Stable);
        assert_eq!(app.elrs_enable_block(), None);
        let off = crate::i18n::t("Los sonidos están apagados en Ajustes");
        for (sound, volume, told) in [(true, 0.7, false), (false, 0.7, true), (true, 0., true)] {
            (app.settings.alert_sound, app.settings.sound_volume) = (sound, volume);
            app.ask_elrs(true);
            let text = &app.confirm.as_ref().unwrap().text;
            assert_eq!(text.contains(off), told, "{text}");
        }
        app.snapshot.crsf_level = Some(AngleLevel::Waiting);
        app.run_confirm(crate::app::ConfirmAction::ChangeElrsControl { enable: true });
        assert!(app.dry && lock(&shared.controls).dry);
        app.snapshot.crsf_level = Some(AngleLevel::Stable);
        // The confirmation is not permission to replay the prior valid sample.
        lock(&pad.state).observe(Instant::now(), Some(idle()));
        app.run_confirm(crate::app::ConfirmAction::ChangeElrsControl { enable: true });
        assert!(app.dry);
        assert!(lock(&shared.controls).dry);
        lock(&pad.state).observe(Instant::now(), None);
        assert!(app.legion_reading(Some(idle())).is_none());
        assert!(shared.gamepad.read_sample().is_none());
        assert!(app.elrs_enable_block().is_some());
        assert!(app.legion.lost);
    }

    #[test]
    fn in_memory_radio_rejects_idle_never_retries_and_goes_safe_on_loss() {
        use cometa_core::{
            crsf,
            driver::DriverSession,
            drivers::crsf::{link_loop, CrsfSession},
            session::{SessionConfig, Shared},
        };
        use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
        struct Wire {
            shared: Arc<Shared>,
            pad: Arc<FlightPad>,
            stop: Arc<AtomicBool>,
            frames: Vec<[u16; 16]>,
            start: Instant,
            warmed: bool,
        }
        impl std::io::Read for Wire {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                let tilted =
                    self.frames.len() >= 4 || self.start.elapsed() < Duration::from_millis(100);
                let mut data = crsf::frame(
                    crsf::TYPE_ATTITUDE,
                    &[0, 0, if tilted { 2 } else { 0 }, 0, 0, 0],
                );
                data.extend(crsf::frame(
                    crsf::TYPE_LINK_STATS,
                    &[62, 70, 97, 8, 0, 1, 3, 70, 88, 5],
                ));
                data.extend(crsf::frame(crsf::TYPE_FLIGHT_MODE, b"STAB*\0"));
                buf[..data.len()].copy_from_slice(&data);
                Ok(data.len())
            }
        }
        impl std::io::Write for Wire {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                let packets = crsf::Parser::new().push(buf);
                // With ARM low the module is also asked about itself.
                if packets[0].ftype != crsf::TYPE_CHANNELS {
                    let armed = |ch: &[u16; 16]| ch[4] != crsf::axis_to_channel(-1.);
                    assert!(!self.frames.last().is_some_and(armed));
                    return Ok(buf.len());
                }
                let ch = crsf::decode_channels(&packets[0].payload).unwrap();
                if !self.warmed {
                    use cometa_core::drivers::crsf::AngleLevel;
                    assert!(self.start.elapsed() < Duration::from_secs(8));
                    assert_eq!(ch[4], crsf::axis_to_channel(-1.));
                    let status = lock(&self.shared.snapshot).crsf_level;
                    // First request with minimum gas, but a tilted aircraft.
                    if status == Some(AngleLevel::Tilted) {
                        lock(&self.pad.state)
                            .observe(Instant::now(), Some(GamepadReading { ly: -1., ..idle() }));
                        lock(&self.shared.controls).dry = false;
                    } else {
                        lock(&self.pad.state).observe(Instant::now(), Some(idle()));
                    }
                    if status != Some(AngleLevel::Stable) {
                        return Ok(buf.len());
                    }
                    assert!(lock(&self.shared.controls).dry);
                    self.warmed = true;
                }
                self.frames.push(ch);
                match self.frames.len() {
                    1 | 3 => lock(&self.shared.controls).dry = false,
                    2 => lock(&self.pad.state)
                        .observe(Instant::now(), Some(GamepadReading { ly: -1., ..idle() })),
                    5 => lock(&self.pad.state).observe(Instant::now(), None),
                    6 => self.stop.store(true, Ordering::Release),
                    _ => {}
                }
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let pad = Arc::new(FlightPad {
            base: Arc::new(Silent),
            state: Mutex::default(),
        });
        lock(&pad.state).observe(Instant::now(), Some(idle()));
        let mut cfg = SessionConfig::new(isolated_app().controller.log.clone(), pad.clone());
        cfg.settings.mode = 2;
        cfg.method = "crsf".into();
        let session = CrsfSession::for_test(cfg);
        let shared = session.shared();
        let stop = Arc::new(AtomicBool::new(false));
        let mut wire = Wire {
            shared: shared.clone(),
            pad,
            stop: stop.clone(),
            frames: Vec::new(),
            start: Instant::now(),
            warmed: false,
        };
        link_loop(
            &shared,
            &stop,
            &mut wire,
            4,
            &Arc::new(AtomicU64::default()),
            &Arc::new(AtomicU64::default()),
            &shared.log,
        );
        let low = crsf::axis_to_channel(-1.);
        let high = crsf::axis_to_channel(1.);
        assert_eq!(
            wire.frames.iter().map(|ch| ch[4]).collect::<Vec<_>>(),
            [low, low, low, high, high, low, low]
        );
        assert!(wire.frames.iter().all(|ch| ch[2] == low));
        assert!(lock(&shared.controls).dry);
    }

    #[test]
    fn a_recovered_xinput_sample_wins_over_the_previous_mute_warning() {
        let (mut app, _dir) = demo_app("legion-restored");
        app.controller.gamepad = Arc::new(Silent);
        inject(&mut app, Some(idle()));
        app.pad_mute = true;
        let moved = GamepadReading { rx: 1., ..idle() };
        let now = Instant::now();
        lock(&app.legion.reader.as_ref().unwrap().latest).publish(now, now, Some(moved));
        assert_eq!(app.legion_reading(Some(moved)), Some(moved));
        assert!(app.legion.active());
    }

    #[test]
    fn simulator_recovery_requires_motion_then_neutral_and_cannot_replay_a_button() {
        let (mut app, _dir) = demo_app("legion-recovery");
        app.controller.gamepad = Arc::new(Silent);
        inject(&mut app, Some(idle()));
        app.pad_mute = true;
        let moved = GamepadReading {
            rx: 1.,
            buttons: XINPUT_B,
            ..idle()
        };
        assert_eq!(app.legion_reading(Some(idle())), Some(idle()));
        assert!(app.legion.active());
        assert_eq!(app.legion_reading(Some(moved)), None);
        assert!(!app.legion.active());
        assert_eq!(app.legion_reading(Some(moved)), None);
        assert_eq!(app.legion_reading(Some(idle())), Some(idle()));
        assert_eq!(app.legion_reading(Some(moved)), Some(moved));
        app.keys.focused = false;
        assert!(app.legion_reading(Some(moved)).is_none());
        app.keys.focused = true;
        assert!(app.legion_reading(Some(moved)).is_none());
    }

    #[test]
    fn starts_at_home_and_releases_input_before_a_connection_or_wizard() {
        let mut app = isolated_app();
        app.controller.gamepad = Arc::new(Silent);
        assert!(app.at_start());
        inject(&mut app, Some(idle()));
        assert!(app.legion.active());
        inject(&mut app, Some(GamepadReading { rx: 0.8, ..idle() }));
        assert_eq!(app.pad_reading.unwrap().rx, 0.8);
        assert_eq!(app.controller.gamepad.read_full(), Some(idle()));
        app.pad_wizard = Some(crate::pad_wizard::Wizard::new(info().key, info().name));
        assert_eq!(app.legion_reading(Some(idle())), Some(idle()));
        assert!(!app.legion.active());
        app.pad_wizard = None;
        for stage in [Stage::Live, Stage::Disconnected, Stage::Error] {
            app.snapshot.stage = stage;
            assert!(!app.accepts_legion());
        }
    }

    #[test]
    fn silent_wgi_does_not_block_motion_pause_back_or_loss_in_the_simulator() {
        let (mut app, _dir) = demo_app("legion-menu");
        app.controller.gamepad = Arc::new(Silent);
        app.settings.input_source = InputSource::Gamepad;
        let fly = |app: &mut CometaApp| {
            let at = app.demo.as_ref().unwrap().sim_at + Duration::from_millis(40);
            app.tick_demo_at(at);
        };
        inject(&mut app, Some(idle()));
        fly(&mut app);
        fly(&mut app);
        let before = app.demo.as_ref().unwrap().sim.pose().up;
        for _ in 0..15 {
            inject(&mut app, Some(GamepadReading { ly: 1., ..idle() }));
            fly(&mut app);
        }
        assert!(app.demo.as_ref().unwrap().sim.pose().up > before);
        inject(
            &mut app,
            Some(GamepadReading {
                buttons: XINPUT_DPAD_UP,
                ..idle()
            }),
        );
        assert!(app.demo_paused);
        inject(&mut app, Some(idle()));
        inject(
            &mut app,
            Some(GamepadReading {
                buttons: XINPUT_B,
                ..idle()
            }),
        );
        assert!(!app.demo_paused);
        inject(&mut app, None);
        assert!(app.demo_paused && app.pad_reading.is_none());
        assert_eq!(app.controller.gamepad.read_full(), Some(idle()));
        assert!(app.controller.idle_for_demo());
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "requires a single standard Legion Go controller at rest"]
    fn legion_hardware_routes_the_real_provider_at_home_and_in_demo() {
        let mut app = isolated_app();
        let until = Instant::now() + Duration::from_secs(6);
        while Instant::now() < until {
            app.poll_gamepad(false);
            if app.legion.active() && app.legion.reader.as_ref().unwrap().ready.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(12));
        }
        assert!(app.legion.active() && app.legion.reader.as_ref().unwrap().ready.is_some());
        assert!(app.at_start());
        app.toggle_demo();
        assert!(app.demo.is_some());
        app.poll_gamepad(false);
        assert!(app.legion.active() && app.pad_reading.is_some());
        assert!(app.controller.idle_for_demo());
        // Exercise the real read-only provider without a transport or session.
        let pad = FlightPad::start(app.controller.gamepad.clone()).expect("single Legion");
        let deadline = Instant::now() + Duration::from_secs(5);
        while pad.read_sample().is_none() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        let first = pad.read_sample().expect("real neutral poll");
        assert!(released(first.reading));
        std::thread::sleep(Duration::from_millis(80));
        let next = pad.read_sample().expect("fresh second poll");
        assert!(next.at > first.at);
        assert_eq!(next.reading.slot, first.reading.slot);
    }
}
