//! Direct, read-only XInput for the Legion Go on the home screen and in the
//! simulator. Never installed on Controller, which owns the aircraft provider.
use super::{lock, Arc, CometaApp, Duration, GamepadReading, Instant, Mutex};
use cometa_core::padmap::PadInfo;

const MAX_AGE: Duration = Duration::from_millis(150);

fn supported(pads: &[PadInfo]) -> bool {
    matches!(pads, [p] if p.active && p.known && !p.custom && p.key.starts_with("17ef:61eb:"))
}

#[derive(Default)]
pub(super) struct Input {
    reader: Option<Reader>,
    direct: bool,
    saw_stick: bool,
    saw_button: bool,
    prompted: bool,
}

impl Input {
    pub(super) fn active(&self) -> bool {
        self.direct
    }

    pub(super) fn waiting_for_center(&self) -> bool {
        self.direct && self.reader.as_ref().is_some_and(|r| r.ready.is_none())
    }
}

impl CometaApp {
    fn accepts_legion(&self) -> bool {
        (self.demo.is_some() || self.at_start())
            && self.auto_connect.is_none()
            && self.controller.idle_for_demo()
            && !self.controller.closing()
            && self.capture.is_none()
            && !self.banco.active()
            && self.pad_wizard.is_none()
    }

    pub(super) fn legion_reading(
        &mut self,
        normal: Option<GamepadReading>,
    ) -> Option<GamepadReading> {
        let eligible = self.accepts_legion() && supported(&self.controller.gamepad.pads());
        let before = self.legion.direct;
        let mut result = normal;
        if eligible {
            let reader = self.legion.reader.get_or_insert_with(Reader::start);
            let sample = reader.read(self.keys.focused, Instant::now());
            // Until XInput has supplied a real sample, keep normal input. Once
            // selected, a stalled or missing poll is a loss, never a handoff.
            if before || sample.is_some() {
                self.legion.direct = true;
                result = sample;
            }
        } else {
            self.legion = Input::default();
        }
        if before != self.legion.direct {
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
        let waiting = self.keys.focused && result.is_some() && self.legion.waiting_for_center();
        if waiting && !self.legion.prompted {
            self.toast(
                "Centra las palancas y suelta los botones",
                super::Tone::Info,
            );
        }
        self.legion.prompted = waiting;
        if let Some(p) = result.filter(|_| self.legion.direct) {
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
struct Reader {
    latest: Arc<Mutex<Option<(Instant, GamepadReading)>>>,
    ready: Option<u8>,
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
                        *lock(&dst) = sample.map(|p| (at, p));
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
        let sample = *lock(&self.latest);
        let Some((_, p)) = sample.filter(|(at, _)| now.saturating_duration_since(*at) <= MAX_AGE)
        else {
            self.ready = None;
            return None;
        };
        if !focused || self.ready != p.slot {
            self.ready = None;
            if !focused
                || p.buttons != 0
                || [p.lx, p.ly, p.rx, p.ry, p.lt, p.rt]
                    .iter()
                    .any(|x| x.abs() >= 0.06)
            {
                // Refocusing is not a disconnect. Keep the slot, but suppress
                // all actions until both sticks, triggers and buttons are free.
                return Some(reading(p.slot?, p.packet, [0; 4], [0; 2], 0));
            }
            self.ready = p.slot;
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
        *lock(&reader.latest) = pad.map(|p| (Instant::now(), p));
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
    fn no_replay_on_startup_focus_change_expiry_or_slot_change() {
        let mut r = Reader::default();
        let now = Instant::now();
        let held = GamepadReading {
            lx: 0.8,
            buttons: XINPUT_B,
            ..idle()
        };
        let put = |r: &Reader, p| *lock(&r.latest) = Some((now, p));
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
    }
}
