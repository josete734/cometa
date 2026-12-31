//! A single XInput controller for a dedicated simulator session. The real
//! controller and its driver threads never receive a handle to this reader.
use super::{lock, Arc, Duration, GamepadReading, Instant, Mutex};

const MAX_AGE: Duration = Duration::from_millis(150);

#[derive(Default)]
pub(super) struct Reader {
    latest: Arc<Mutex<Option<(Instant, GamepadReading)>>>,
    ready: Option<u8>,
}

impl Reader {
    pub(super) fn start() -> Self {
        let reader = Self::default();
        #[cfg(windows)]
        {
            // Probing an unplugged XInput slot can stall. Keep it off the UI
            // thread and let the worker stop when its DemoState is dropped.
            let latest = Arc::downgrade(&reader.latest);
            let _ = std::thread::Builder::new()
                .name("sim-xinput".into())
                .spawn(move || {
                    while latest.strong_count() > 0 {
                        let at = Instant::now();
                        let reading = poll();
                        let Some(dst) = latest.upgrade() else { break };
                        *lock(&dst) = reading.map(|p| (at, p));
                        drop(dst);
                        std::thread::sleep(Duration::from_millis(8));
                    }
                });
        }
        reader
    }

    pub(super) fn read(&mut self, focused: bool, now: Instant) -> Option<GamepadReading> {
        let sample = *lock(&self.latest);
        let Some((_, p)) =
            sample.filter(|(at, _)| focused && now.saturating_duration_since(*at) <= MAX_AGE)
        else {
            self.ready = None;
            return None;
        };
        // Never replay held buttons or axes on startup, refocus or a slot change.
        if self.ready != p.slot {
            self.ready = None;
            if p.buttons != 0
                || [p.lx, p.ly, p.rx, p.ry, p.lt, p.rt]
                    .iter()
                    .any(|a| a.abs() >= 0.06)
            {
                return None;
            }
            self.ready = p.slot;
        }
        Some(p)
    }
}

#[cfg(any(windows, test))]
fn reading(
    slot: u8,
    packet: u32,
    sticks: [i16; 4],
    triggers: [u8; 2],
    buttons: u16,
) -> GamepadReading {
    let [lx, ly, rx, ry] = sticks.map(|v| (f64::from(v) / 32767.).max(-1.));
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

#[cfg(any(windows, test))]
fn single(mut pads: impl Iterator<Item = GamepadReading>) -> Option<GamepadReading> {
    let pad = pads.next()?;
    pads.next().is_none().then_some(pad)
}

#[cfg(windows)]
fn poll() -> Option<GamepadReading> {
    use windows_sys::Win32::UI::Input::XboxController::{
        XInputGetState, XINPUT_STATE, XUSER_MAX_COUNT,
    };
    single((0..XUSER_MAX_COUNT).filter_map(|index| {
        let mut state = XINPUT_STATE::default();
        // SAFETY: index is a documented user index, state is a writable XINPUT_STATE.
        if unsafe { XInputGetState(index, &mut state) } != 0 {
            return None;
        }
        let pad = state.Gamepad;
        Some(reading(
            index as u8,
            state.dwPacketNumber,
            [pad.sThumbLX, pad.sThumbLY, pad.sThumbRX, pad.sThumbRY],
            [pad.bLeftTrigger, pad.bRightTrigger],
            pad.wButtons,
        ))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use cometa_core::sticks::{XINPUT_A, XINPUT_B, XINPUT_DPAD_LEFT, XINPUT_DPAD_UP};

    #[cfg(windows)]
    #[test]
    #[ignore = "requires exactly one resting XInput controller on Windows"]
    fn read_only_windows_pad_at_rest() {
        let mut reader = Reader::start();
        let until = Instant::now() + Duration::from_secs(3);
        while Instant::now() < until {
            if let Some(p) = reader.read(true, Instant::now()) {
                assert!(p.slot.is_some());
                assert_eq!(p.buttons, 0);
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("no fresh, centred XInput sample");
    }

    #[test]
    fn demo_reader_drives_pause_and_back_without_opening_a_live_session() {
        let (mut app, _dir) = crate::app::interaction::demo_app("direct-pad");
        let reader = Reader::default();
        let latest = reader.latest.clone();
        app.demo.as_mut().unwrap().direct_pad = Some(reader);
        let send = |buttons, ly| {
            *lock(&latest) = Some((
                Instant::now(),
                reading(0, 1, [0, ly, 0, 0], [0, 0], buttons),
            ));
        };
        send(XINPUT_A, 0);
        app.poll_gamepad(false);
        assert!(app.pad_reading.is_none());
        send(0, 0);
        app.poll_gamepad(false);
        send(0, i16::MAX);
        app.poll_gamepad(false);
        assert_eq!(app.pad_reading.unwrap().ly, 1.);
        // Settings offers the check here: it opens, without the reader of the radio.
        let on = crate::bridge::Args::of(serde_json::json!({"on": true}));
        (crate::app::pad::ZONE.command)(&mut app, "pad.check", &on).unwrap();
        assert!(app.pad_check.take().unwrap().probe.is_none());
        send(XINPUT_DPAD_UP, 0);
        app.poll_gamepad(false);
        assert!(app.demo_paused);
        send(0, 0);
        app.poll_gamepad(false);
        send(XINPUT_B, 0);
        app.poll_gamepad(false);
        assert!(!app.demo_paused && app.demo.as_ref().unwrap().sim.airborne());
        app.toggle_demo();
        assert!(app.leaving && app.direct_demo() && app.controller.idle_for_demo());
    }

    #[test]
    fn both_sticks_triggers_and_menu_edges_use_the_existing_layout() {
        let buttons = XINPUT_A | XINPUT_B | XINPUT_DPAD_LEFT;
        let p = reading(
            2,
            77,
            [i16::MIN, i16::MAX, 0, -8192],
            [0, 255],
            buttons | 0x0c00,
        );
        assert_eq!([p.lx, p.ly, p.rx, p.lt, p.rt], [-1., 1., 0., 0., 1.]);
        assert!((p.ry + 0.25).abs() < 0.001);
        assert_eq!((p.slot, p.packet, p.buttons), (Some(2), 77, buttons));
    }

    #[test]
    fn ambiguity_is_not_a_controller_selection() {
        let pad = reading(1, 0, [0; 4], [0; 2], 0);
        assert_eq!(single(std::iter::empty()), None);
        assert_eq!(single([pad].into_iter()), Some(pad));
        assert_eq!(single([pad, pad].into_iter()), None);
    }

    #[test]
    fn focus_disconnect_staleness_and_slot_changes_require_neutral() {
        let mut r = Reader::default();
        let now = Instant::now();
        let idle = reading(0, 0, [0; 4], [0; 2], 0);
        let held = reading(0, 1, [0, 0, 0, i16::MAX], [0, 0], XINPUT_A);
        let set = |r: &Reader, p| *lock(&r.latest) = Some((now, p));
        for p in [
            held,
            GamepadReading { rt: 1., ..idle },
            GamepadReading {
                buttons: XINPUT_B,
                ..idle
            },
        ] {
            set(&r, p);
            assert!(r.read(true, now).is_none());
        }
        for reason in 0..4 {
            set(&r, idle);
            assert_eq!(r.read(true, now), Some(idle));
            set(&r, held);
            assert_eq!(r.read(true, now), Some(held));
            match reason {
                0 => assert!(r.read(false, now).is_none()),
                1 => assert!(r.read(true, now + Duration::from_secs(1)).is_none()),
                2 => {
                    *lock(&r.latest) = None;
                    assert!(r.read(true, now).is_none());
                }
                _ => {
                    set(
                        &r,
                        GamepadReading {
                            slot: Some(1),
                            ..held
                        },
                    );
                    assert!(r.read(true, now).is_none());
                }
            }
            set(&r, held);
            assert!(r.read(true, now).is_none());
        }
    }
}
