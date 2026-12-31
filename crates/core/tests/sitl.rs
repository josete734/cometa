//! Cometa's own MAVLink session flying a real ArduCopter and a real PX4 in simulation
//! (SITL). Every test starts an autopilot, so they need its binary and only run when asked
//! to: see docs/SITL.md.

use std::net::{SocketAddr, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};

use cometa_core::driver::DriverSession;
use cometa_core::drivers::mavlink::MavlinkSession;
use cometa_core::mission_plan::Waypoint;
use cometa_core::session::{LogSink, SessionConfig, Snapshot, Stage};
use cometa_core::sticks::{GamepadProvider, GamepadReading};
use mavlink::dialects::ardupilotmega as apm;
use mavlink::{MavHeader, MavlinkReader, MavlinkVersion, Message};

/// Flight modes of ArduCopter.
const STABILIZE: u32 = 0;
const ALT_HOLD: u32 = 2;
const AUTO: u32 = 3;
const GUIDED: u32 = 4;
const LOITER: u32 = 5;
const RTL: u32 = 6;
const LAND: u32 = 9;

/// The modes that every flight goes through.
struct Modes {
    /// The sticks fly it, and it stays where it is when they are let go.
    pilot: u32,
    plan: u32,
    home: u32,
    land: u32,
}

const COPTER: Modes = Modes {
    pilot: LOITER,
    plan: AUTO,
    home: RTL,
    land: LAND,
};

/// PX4 writes them as main mode and submode.
const PX4: Modes = Modes {
    pilot: 3 << 16,
    plan: 4 << 16 | 4 << 24,
    home: 4 << 16 | 5 << 24,
    land: 4 << 16 | 6 << 24,
};

/// The pilot's hands: left x and y, right x and y.
#[derive(Default)]
struct Pad(Mutex<[f64; 4]>);

impl GamepadProvider for Pad {
    fn read_full(&self) -> Option<GamepadReading> {
        let [lx, ly, rx, ry] = *self.0.lock().unwrap();
        Some(GamepadReading {
            lx,
            ly,
            rx,
            ry,
            lt: 0.,
            rt: 0.,
            buttons: 0,
            packet: 0,
            slot: None,
        })
    }

    fn rumble(&self, _strength: f64, _ms: u32) {}
}

/// What passes between the autopilot, Cometa and a second ground station that plays the
/// pilot's radio: it changes modes and parameters.
#[derive(Default)]
struct Air {
    stop: AtomicBool,
    /// Cometa and the autopilot stop hearing each other. The drone flies on.
    cut: AtomicBool,
    sent: Mutex<Vec<apm::MavMessage>>,
    heard: Mutex<Vec<apm::MavMessage>>,
    copter: Mutex<Option<SocketAddr>>,
}

fn messages(bytes: &[u8]) -> Vec<apm::MavMessage> {
    let mut reader = MavlinkReader::new(bytes);
    let mut all = Vec::new();
    while let Ok(raw) = reader.read_raw_message::<apm::MavMessage>(MavlinkVersion::V2) {
        let msg = apm::MavMessage::parse(MavlinkVersion::V2, raw.message_id(), raw.payload());
        all.extend(msg.ok());
    }
    all
}

/// A frame of the second station.
fn frame(msg: &apm::MavMessage) -> Vec<u8> {
    let header = MavHeader {
        system_id: 254,
        component_id: 190,
        sequence: 0,
    };
    let mut frame = Vec::new();
    mavlink::write_v2_msg(&mut frame, header, msg).unwrap();
    frame
}

fn carry(air: &Air, copter: &UdpSocket, cometa: &UdpSocket, tower: &UdpSocket) {
    // The autopilot only tells its news to whoever has greeted it.
    let greeting = frame(&apm::MavMessage::HEARTBEAT(apm::HEARTBEAT_DATA {
        custom_mode: 0,
        mavtype: apm::MavType::MAV_TYPE_GCS,
        autopilot: apm::MavAutopilot::MAV_AUTOPILOT_INVALID,
        base_mode: apm::MavModeFlag::empty(),
        system_status: apm::MavState::MAV_STATE_ACTIVE,
        mavlink_version: 3,
    }));
    let mut greeted = Instant::now();
    let mut buf = [0; 4096];
    let mut back = None;
    while !air.stop.load(SeqCst) {
        let to = *air.copter.lock().unwrap();
        if let Some(to) = to.filter(|_| greeted.elapsed() > Duration::from_secs(1)) {
            greeted = Instant::now();
            let _ = tower.send_to(&greeting, to);
        }
        let cut = air.cut.load(SeqCst);
        while let Ok((n, from)) = copter.recv_from(&mut buf) {
            back = Some(from);
            if !cut {
                let _ = cometa.send(&buf[..n]);
            }
        }
        while let Ok(n) = cometa.recv(&mut buf) {
            air.sent.lock().unwrap().extend(messages(&buf[..n]));
            if let Some(to) = back.filter(|_| !cut) {
                let _ = copter.send_to(&buf[..n], to);
            }
        }
        while let Ok((n, from)) = tower.recv_from(&mut buf) {
            *air.copter.lock().unwrap() = Some(from);
            air.heard.lock().unwrap().extend(messages(&buf[..n]));
        }
        sleep(Duration::from_millis(2));
    }
}

struct Rig {
    t0: Instant,
    /// Its number in MAVLink.
    system: u8,
    modes: Modes,
    copter: Child,
    session: MavlinkSession,
    pad: Arc<Pad>,
    air: Arc<Air>,
    tower: UdpSocket,
    told: AtomicUsize,
    last: Mutex<String>,
    _dir: tempfile::TempDir,
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.session.stop();
        self.air.stop.store(true, SeqCst);
        let _ = self.copter.kill();
        let _ = self.copter.wait();
    }
}

fn bind(port: u16) -> (UdpSocket, u16) {
    let socket = UdpSocket::bind(("127.0.0.1", port)).unwrap();
    socket.set_nonblocking(true).unwrap();
    let port = socket.local_addr().unwrap().port();
    (socket, port)
}

fn quiet(program: PathBuf) -> Command {
    let mut command = Command::new(program);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

/// The folder that the variable names.
fn folder(name: &str) -> PathBuf {
    let path = std::env::var(name).unwrap_or_else(|_| panic!("{name}: see docs/SITL.md"));
    PathBuf::from(path).canonicalize().unwrap()
}

impl Rig {
    /// ArduCopter. `params` go on top of its own ones for the simulator.
    fn start(instance: u8, params: &str, tune: impl FnOnce(&mut SessionConfig)) -> Self {
        let sitl = folder("COMETA_SITL");
        Self::fly(1, COPTER, 0, tune, |dir, copter_port, tower_port| {
            std::fs::write(dir.join("test.parm"), params).unwrap();
            quiet(sitl.join("arducopter"))
                .current_dir(dir)
                .args(["--model", "quad", "--speedup", "1"])
                .args(["--home", "40.62365,-3.63916,650,0"])
                .arg(format!("-I{instance}"))
                .arg("--defaults")
                .arg(format!("{},test.parm", sitl.join("copter.parm").display()))
                .args(["--serial0", &format!("udpclient:127.0.0.1:{copter_port}")])
                .args(["--serial1", &format!("udpclient:127.0.0.1:{tower_port}")])
                .spawn()
                .unwrap()
        })
    }

    /// PX4 with the simulator that it carries inside.
    fn px4(instance: u8, params: &[(&str, &str)], tune: impl FnOnce(&mut SessionConfig)) -> Self {
        let bin = folder("COMETA_PX4");
        let number = instance.to_string();
        let mut to = 0;
        // It speaks to an onboard computer on this port: the tower's.
        let port = u16::from(instance);
        let rig = Self::fly(
            instance + 1,
            PX4,
            14540 + port,
            tune,
            |dir, copter_port, _| {
                to = copter_port;
                let params = params.iter().map(|(k, v)| (format!("PX4_PARAM_{k}"), v));
                quiet(bin.join("px4"))
                    .current_dir(dir)
                    .args(["-d", "-i", &number])
                    .arg(bin.with_file_name("etc"))
                    .env("PX4_SIM_MODEL", "sihsim_quadx")
                    .env("PX4_HOME_LAT", "40.62365")
                    .env("PX4_HOME_LON", "-3.63916")
                    .env("PX4_HOME_ALT", "650")
                    .envs(params)
                    .spawn()
                    .unwrap()
            },
        );
        while rig.truth().is_none() {
            assert!(rig.t0.elapsed() < Duration::from_secs(40), "PX4 is silent");
            sleep(Duration::from_millis(100));
        }
        // Its ground station link always goes to 14550: another one, to this port.
        let from = 18570 + port;
        for order in [
            format!("stop -u {from}"),
            format!("start -x -f -r 400000 -u {from} -o {to}"),
        ] {
            let mut command = quiet(bin.join("px4-mavlink"));
            command.args(["--instance", &number]);
            command.args(order.split(' ')).status().unwrap();
        }
        rig
    }

    fn fly(
        system: u8,
        modes: Modes,
        tower_port: u16,
        tune: impl FnOnce(&mut SessionConfig),
        spawn: impl FnOnce(&Path, u16, u16) -> Child,
    ) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let (copter_side, copter_port) = bind(0);
        let (cometa_side, _) = bind(0);
        let (tower, tower_port) = bind(tower_port);
        // Free again for Cometa, which opens it by its number.
        let (_, cometa_port) = bind(0);
        let copter = spawn(dir.path(), copter_port, tower_port);

        let pad = Arc::new(Pad::default());
        let mut cfg = SessionConfig::new(Arc::new(LogSink::new(dir.path())), pad.clone());
        cfg.dry = true;
        tune(&mut cfg);
        let mut session = MavlinkSession::new(format!("udpin:127.0.0.1:{cometa_port}"), cfg);
        session.start();
        cometa_side.connect(("127.0.0.1", cometa_port)).unwrap();

        let air = Arc::new(Air::default());
        let (shared, ears) = (air.clone(), tower.try_clone().unwrap());
        std::thread::spawn(move || carry(&shared, &copter_side, &cometa_side, &ears));
        Self {
            t0: Instant::now(),
            system,
            modes,
            copter,
            session,
            pad,
            air,
            tower,
            told: AtomicUsize::new(0),
            last: Mutex::default(),
            _dir: dir,
        }
    }

    fn say(&self, what: &str) {
        println!("{:6.1}  {what}", self.t0.elapsed().as_secs_f64());
    }

    /// Prints what has changed, for whoever reads the run.
    fn look(&self) -> Snapshot {
        let snap = self.session.snapshot();
        let osd = snap.osd.as_ref();
        let now = format!(
            "{:?} {} {} {}{}{}",
            snap.stage,
            snap.fc_mode.as_deref().unwrap_or("-"),
            if osd.is_some_and(|o| o.motor_on) {
                "ARMED"
            } else {
                "disarmed"
            },
            if osd.is_some_and(|o| o.in_air) {
                "in the air"
            } else {
                "on the ground"
            },
            if snap.dry { " SAFE" } else { "" },
            if snap.takeoff_refusal.is_empty() {
                String::new()
            } else {
                format!(" «{}»", snap.takeoff_refusal)
            },
        );
        let mut last = self.last.lock().unwrap();
        if *last != now {
            let height = osd.map_or(f64::NAN, |o| o.height_m);
            self.say(&format!("Cometa: {now} ({height:.1} m)"));
            *last = now;
        }
        let texts = self.texts();
        for text in &texts[self.told.swap(texts.len(), SeqCst).min(texts.len())..] {
            self.say(&format!("autopilot: {text}"));
        }
        snap
    }

    fn until(&self, what: &str, secs: u64, ok: impl Fn(&Snapshot) -> bool) -> Snapshot {
        let end = Instant::now() + Duration::from_secs(secs);
        loop {
            let snap = self.look();
            if ok(&snap) {
                self.say(&format!("- {what}"));
                return snap;
            }
            assert!(Instant::now() < end, "never: {what}\n{snap:#?}");
            sleep(Duration::from_millis(50));
        }
    }

    fn wait(&self, secs: f64) -> Snapshot {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        while Instant::now() < end {
            self.look();
            sleep(Duration::from_millis(50));
        }
        self.look()
    }

    fn hands(&self, sticks: [f64; 4]) {
        *self.pad.0.lock().unwrap() = sticks;
    }

    fn texts(&self) -> Vec<String> {
        let heard = self.air.heard.lock().unwrap();
        let texts = heard.iter().filter_map(|msg| match msg {
            apm::MavMessage::STATUSTEXT(st) => st.text.to_str().ok().map(str::to_owned),
            _ => None,
        });
        texts.collect()
    }

    /// The autopilot's own word: its mode and whether it is armed.
    fn truth(&self) -> Option<(u32, bool)> {
        let heard = self.air.heard.lock().unwrap();
        heard.iter().rev().find_map(|msg| match msg {
            // Those of Cometa also get here.
            apm::MavMessage::HEARTBEAT(hb) if hb.mavtype != apm::MavType::MAV_TYPE_GCS => Some((
                hb.custom_mode,
                hb.base_mode
                    .contains(apm::MavModeFlag::MAV_MODE_FLAG_SAFETY_ARMED),
            )),
            _ => None,
        })
    }

    fn tower(&self, msg: &apm::MavMessage) {
        let to = self.air.copter.lock().unwrap().unwrap();
        self.tower.send_to(&frame(msg), to).unwrap();
    }

    fn request_mode(&self, mode: u32) {
        let (main, submode) = match mode >> 16 {
            0 => (mode, 0),
            px4 => (px4 & 0xff, mode >> 24),
        };
        self.tower(&apm::MavMessage::COMMAND_LONG(apm::COMMAND_LONG_DATA {
            param1: 1.,
            param2: main as f32,
            param3: submode as f32,
            param4: 0.,
            param5: 0.,
            param6: 0.,
            param7: 0.,
            command: apm::MavCmd::MAV_CMD_DO_SET_MODE,
            target_system: self.system,
            target_component: 1,
            confirmation: 0,
        }));
    }

    /// Its number, as the heartbeat gives it.
    fn mode(&self, mode: u32) {
        self.until(&format!("mode {mode} from the radio"), 20, |_| {
            self.request_mode(mode);
            sleep(Duration::from_millis(300));
            self.truth().is_some_and(|(now, _)| now == mode)
        });
    }

    fn param(&self, name: &str, value: f32) {
        let set = apm::MavMessage::PARAM_SET(apm::PARAM_SET_DATA {
            param_value: value,
            target_system: self.system,
            target_component: 1,
            param_id: name.into(),
            param_type: apm::MavParamType::MAV_PARAM_TYPE_REAL32,
        });
        self.until(&format!("{name} = {value}"), 10, |_| {
            self.tower(&set);
            sleep(Duration::from_millis(300));
            let heard = self.air.heard.lock().unwrap();
            heard.iter().rev().any(|msg| {
                matches!(msg, apm::MavMessage::PARAM_VALUE(v)
                    if v.param_id.to_str() == Ok(name) && v.param_value == value)
            })
        });
    }

    fn sent(&self, ok: impl Fn(&apm::MavMessage) -> bool) -> usize {
        self.air
            .sent
            .lock()
            .unwrap()
            .iter()
            .filter(|m| ok(m))
            .count()
    }

    fn located(&self) {
        self.until("position, battery, satellites and home", 90, |s| {
            s.osd.as_ref().is_some_and(|o| o.sats >= 6) && s.batt.is_some() && s.home.is_some()
        });
    }

    /// Everything a pilot waits for before a flight.
    fn ready(&self) {
        self.located();
        if self.modes.pilot == LOITER {
            self.until("the autopilot trusts its GPS", 90, |_| {
                self.texts().iter().any(|t| t.contains("is using GPS"))
            });
            self.wait(2.);
        } else {
            // PX4 does not say it.
            self.wait(20.);
        }
    }

    fn safe_off(&self) {
        self.session.set_dry(false);
        self.until("the sticks are centred", 5, |s| !s.awaiting_neutral);
        // By then the autopilot already hears them.
        self.wait(2.);
    }

    /// Safe off, sticks centred and «Despegar», once.
    fn take_off(&self) {
        self.safe_off();
        assert!(self.session.request_takeoff(), "{:?}", self.look());
        self.until("in the air", 15, |s| {
            s.osd.as_ref().is_some_and(|o| o.in_air && o.height_m > 1.5)
        });
    }

    /// In the hands of the pilot, 10 m up, still.
    fn hover(&self) {
        self.mode(self.modes.pilot);
        self.take_off();
        self.hands([0., 0.6, 0., 0.]);
        self.until("10 m", 30, |s| height(s) > 10.);
        self.hands([0.; 4]);
        self.wait(4.);
    }

    /// Cometa and the autopilot agree on what it is doing.
    fn lands(&self) -> Snapshot {
        self.until("lands", 5, |s| {
            s.fc_mode.as_deref() == Some("Aterrizando")
                && self.truth() == Some((self.modes.land, true))
        })
    }

    fn on_the_ground(&self, secs: u64) {
        self.until("landed, motors stopped", secs, |s| {
            s.osd.as_ref().is_some_and(|o| o.on_ground && !o.motor_on)
        });
        assert_eq!(self.truth().map(|(_, armed)| armed), Some(false));
    }
}

fn height(snap: &Snapshot) -> f64 {
    snap.osd.as_ref().map_or(f64::NAN, |o| o.height_m)
}

fn away(snap: &Snapshot) -> f64 {
    snap.dist_home_m.unwrap_or(f64::NAN)
}

/// Metres it has moved over the ground.
fn apart(from: &Snapshot, to: &Snapshot) -> f64 {
    let (Some(from), Some(to)) = (&from.osd, &to.osd) else {
        return f64::NAN;
    };
    ((to.lat - from.lat) * 111_320.).hypot((to.lon - from.lon) * 84_500.)
}

/// ArduPilot keeps quiet until a station asks, and with the safe on asking is all Cometa does.
#[test]
#[ignore = "needs ArduCopter SITL"]
fn the_telemetry_arrives_when_asked_for() {
    let rig = Rig::start(0, "", |_| {});
    rig.until("the autopilot answers", 60, |s| !s.serial_hex.is_empty());
    rig.ready();
    let snap = rig.look();
    assert_eq!(snap.stage, Stage::Live);
    assert_eq!(snap.fc_mode.as_deref(), Some("Estabilizado"));
    assert!(snap.control_ready() && snap.heading_deg.is_some());
    assert!(!rig.session.request_takeoff());
    rig.wait(3.);
    let others = rig.sent(|msg| match msg {
        apm::MavMessage::HEARTBEAT(_) => false,
        apm::MavMessage::COMMAND_LONG(c) => c.command != apm::MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL,
        _ => true,
    });
    assert_eq!(others, 0, "the safe is on");
}

/// It goes where the sticks say. Then the pilot orders to land with one of them pushed: it
/// lands, and neither letting go nor a menu that opens and closes call it off.
fn flies_and_lands(rig: &Rig) {
    rig.ready();
    rig.hover();
    let up = height(&rig.look());
    rig.hands([0., 0., 0., 0.7]);
    rig.until("goes forward", 30, |s| {
        s.speed_ms.is_some_and(|v| v > 2.) && away(s) > 10.
    });
    rig.hands([0.; 4]);
    rig.until("stops", 20, |s| s.speed_ms.is_some_and(|v| v < 0.3));
    let before = rig.look();
    rig.hands([0.7, 0., 0., 0.]);
    rig.until("turns to the right", 20, |s| {
        let turned = s.heading_deg.unwrap() - before.heading_deg.unwrap();
        (60.0..180.).contains(&turned.rem_euclid(360.))
    });
    rig.hands([0.; 4]);
    assert!((height(&rig.wait(2.)) - up).abs() < 1.5);

    rig.hands([0., 0., 0.7, 0.]);
    rig.wait(2.);
    rig.session.request_land();
    rig.lands();
    let from = rig.wait(2.);
    rig.session.set_ui_modal(true);
    rig.wait(1.);
    rig.session.set_ui_modal(false);
    rig.wait(1.);
    rig.hands([0.; 4]);
    let now = rig.wait(1.);
    assert_eq!(rig.truth(), Some((rig.modes.land, true)));
    assert!(height(&now) < height(&from) - 1.);
    assert!(apart(&from, &now) < 2.);
}

#[test]
#[ignore = "needs ArduCopter SITL"]
fn takes_off_flies_and_lands() {
    let rig = Rig::start(1, "", |_| {});
    flies_and_lands(&rig);
    // Pushed again on purpose, the stick chooses where.
    let from = rig.look();
    rig.hands([0., 0., 0.7, 0.]);
    rig.until("moves aside while it lands", 10, |s| apart(&from, s) > 2.);
    assert_eq!(rig.truth(), Some((LAND, true)));
    rig.hands([0.; 4]);
    rig.on_the_ground(60);
    assert_eq!(
        rig.look().fc_mode,
        None,
        "no manoeuvre with the motors stopped"
    );
}

#[test]
#[ignore = "needs PX4 SITL"]
fn px4_takes_off_flies_and_lands() {
    let rig = Rig::px4(1, &[], |_| {});
    flies_and_lands(&rig);
    rig.hands([0., 0., 0.7, 0.]);
    rig.until("a push on purpose calls it off", 5, |_| {
        rig.truth() == Some((rig.modes.pilot, true))
    });
    rig.session.request_land();
    rig.lands();
    rig.on_the_ground(60);
}

/// The link drops in flight and the pilot orders to land meanwhile.
#[test]
#[ignore = "needs ArduCopter SITL"]
fn a_landing_ordered_without_a_link_waits_for_it() {
    let rig = Rig::start(2, "", |_| {});
    rig.ready();
    rig.mode(GUIDED);
    rig.take_off();
    rig.wait(5.);
    rig.say("the link is cut");
    rig.air.cut.store(true, SeqCst);
    let lost = rig.until("Cometa notices", 8, |s| {
        s.link_age_s.is_some_and(|a| a > 4.)
    });
    assert_eq!(lost.stage, Stage::Live, "it may still be flying");
    assert!(lost.osd.is_none() && lost.dry);
    rig.session.request_land();
    rig.wait(3.);
    assert_eq!(rig.truth(), Some((GUIDED, true)));
    rig.say("the link is back");
    rig.air.cut.store(false, SeqCst);
    rig.lands();
    rig.on_the_ground(60);
}

/// It is too early for the autopilot: the pilot reads its reason and no motor turns.
#[test]
#[ignore = "needs ArduCopter SITL"]
fn a_refused_takeoff_says_why() {
    let rig = Rig::start(3, "", |_| {});
    rig.located();
    rig.mode(LOITER);
    rig.safe_off();
    assert!(rig.session.request_takeoff());
    rig.until("it says why", 5, |s| {
        s.takeoff_refusal
            .starts_with("El autopiloto no deja armar los motores · ")
    });
    // The rest do not take off, and nothing is sent.
    let commands = || rig.sent(|m| matches!(m, apm::MavMessage::COMMAND_LONG(_)));
    for mode in [STABILIZE, ALT_HOLD, AUTO, RTL, LAND] {
        rig.mode(mode);
        rig.until("Cometa knows", 3, |s| s.no_takeoff_mode);
        let before = commands();
        assert!(!rig.session.request_takeoff());
        rig.wait(1.);
        assert_eq!(commands(), before);
    }
    let heard = rig.air.heard.lock().unwrap();
    assert!(!heard
        .iter()
        .any(|m| matches!(m, apm::MavMessage::HEARTBEAT(hb)
        if hb.base_mode.contains(apm::MavModeFlag::MAV_MODE_FLAG_SAFETY_ARMED))));
}

/// What the cockpit warns about in Guided.
#[test]
#[ignore = "needs ArduCopter SITL"]
fn in_guided_the_sticks_only_turn_it() {
    let rig = Rig::start(4, "", |_| {});
    rig.ready();
    rig.mode(GUIDED);
    rig.take_off();
    let before = rig.wait(4.);
    for hands in [[0., 0.7, 0., 0.], [0., 0., 0.7, 0.], [0., 0., 0., 0.7]] {
        rig.hands(hands);
        let after = rig.wait(3.);
        assert!((height(&after) - height(&before)).abs() < 0.5);
        assert!(away(&after) < 1.);
    }
    rig.hands([0.7, 0., 0., 0.]);
    rig.until("turns", 5, |s| {
        s.heading_deg.is_some_and(|h| (45.0..180.).contains(&h))
    });
}

/// The pilot opens a menu, or another window, with a stick pushed: for as long as it lasts
/// the drone stays where it is, in its mode. An autopilot that stops hearing the sticks
/// leaves for home or, with a radio on the table, obeys its throttle.
fn a_menu_opens(rig: &Rig) {
    rig.hover();
    rig.hands([0., 0.7, 0., 0.7]);
    rig.session.set_ui_modal(true);
    let before = rig.wait(2.);
    for _ in 0..8 {
        let now = rig.wait(1.);
        assert_eq!(rig.truth(), Some((rig.modes.pilot, true)));
        assert!((height(&now) - height(&before)).abs() < 1.);
        assert!(apart(&before, &now) < 2.);
    }
    rig.session.set_ui_modal(false);
    rig.until("the sticks are back", 10, |s| {
        height(s) > height(&before) + 2.
    });
    rig.hands([0.; 4]);
}

#[test]
#[ignore = "needs ArduCopter SITL"]
fn a_menu_holds_a_drone_with_a_radio_whose_throttle_is_down() {
    let rig = Rig::start(5, "", |_| {});
    rig.ready();
    a_menu_opens(&rig);
    rig.session.set_ui_modal(true);
    rig.session.request_land();
    rig.on_the_ground(60);
}

/// Without a radio, silence is the end of the flight: only the safe and a lost controller
/// or link give the drone up.
fn only_the_safe_gives_the_drone_up(rig: &Rig) {
    rig.ready();
    a_menu_opens(rig);
    rig.session.set_dry(true);
    // PX4 waits for its pilot first.
    rig.until("the autopilot goes home by itself", 12, |s| {
        s.fc_mode.as_deref() == Some("Volviendo a casa")
    });
    assert_eq!(rig.truth(), Some((rig.modes.home, true)));
    rig.session.request_land();
    rig.lands();
    rig.on_the_ground(60);
}

#[test]
#[ignore = "needs ArduCopter SITL"]
fn without_a_radio_only_the_safe_gives_the_drone_up() {
    only_the_safe_gives_the_drone_up(&Rig::start(6, "SIM_RC_FAIL 1\n", |_| {}));
}

#[test]
#[ignore = "needs PX4 SITL"]
fn px4_without_a_radio_only_the_safe_gives_the_drone_up() {
    only_the_safe_gives_the_drone_up(&Rig::px4(2, &[], |_| {}));
}

/// Cometa lands it, and neither the pilot's hands nor the lack of a radio get in the way.
fn the_battery_lands_it(rig: &Rig) {
    rig.hands([0., 0.4, 0., 0.7]);
    rig.until("lands", 60, |s| s.fc_mode.as_deref() == Some("Aterrizando"));
    let from = rig.look();
    rig.until("on the ground, in the same mode", 60, |s| {
        let (mode, armed) = rig.truth().unwrap();
        // It may brake, but not go on. PX4 leaves the mode once on the ground.
        let strays = apart(&from, s) > 15.;
        assert!(!armed || (mode == rig.modes.land && !strays));
        !armed
    });
    rig.on_the_ground(5);
}

#[test]
#[ignore = "needs ArduCopter SITL"]
fn a_low_battery_lands_without_a_radio() {
    let rig = Rig::start(7, "SIM_RC_FAIL 1\n", |cfg| cfg.settings.batt_land_soc = 20);
    rig.ready();
    rig.hover();
    rig.param("BATT_CAPACITY", 100.);
    the_battery_lands_it(&rig);
}

fn returning_outside_both_limits(instance: u8) -> Rig {
    let rig = Rig::start(instance, "RTL_LOIT_TIME 15000\n", |_| {});
    rig.ready();
    rig.hover();
    rig.hands([0., 0.5, 0., 0.7]);
    rig.until("outside the future fence", 30, |s| {
        away(s) > 25. && height(s) > 14.
    });
    rig.hands([0.; 4]);
    rig.mode(RTL);
    rig.until("return reported by Cometa", 5, |s| {
        s.fc_mode.as_deref() == Some("Volviendo a casa")
    });
    rig.session
        .set_safety(Some(40), Some(10.), Some(10.), Some(true));
    rig.param("BATT_CAPACITY", 100.);
    rig.until("low battery outside the fence during RTL", 30, |s| {
        s.battery_percent().is_some_and(|p| p <= 40)
            && height(s) > 12.
            && s.fc_mode.as_deref() == Some("Volviendo a casa")
            && !s.dry
    });
    rig
}

fn land_requests(rig: &Rig) -> usize {
    rig.sent(|m| matches!(m, apm::MavMessage::COMMAND_LONG(c) if c.command == apm::MavCmd::MAV_CMD_NAV_LAND))
}

#[test]
#[ignore = "needs ArduCopter SITL"]
fn the_copter_keeps_returning_across_both_landing_limits() {
    let rig = returning_outside_both_limits(12);
    rig.until("back over home", 40, |s| {
        away(s) < 3. && rig.truth() == Some((RTL, true))
    });
    rig.on_the_ground(100);
    assert_eq!(land_requests(&rig), 0);
}

#[test]
#[ignore = "needs ArduCopter SITL"]
fn an_interrupted_return_reactivates_automatic_landing() {
    let rig = returning_outside_both_limits(13);
    assert_eq!(rig.truth(), Some((RTL, true)));
    assert_eq!(land_requests(&rig), 0);
    // Send this once: repeating it could itself cancel the landing.
    rig.request_mode(LOITER);
    rig.lands();
    assert!(land_requests(&rig) > 0);
    rig.on_the_ground(100);
}

#[test]
#[ignore = "needs PX4 SITL"]
fn px4_lands_with_a_low_battery() {
    // It empties in 40 s of flight, and PX4 itself does nothing about it.
    let params = [
        ("SIM_BAT_DRAIN", "40"),
        ("SIM_BAT_MIN_PCT", "5"),
        ("COM_LOW_BAT_ACT", "0"),
    ];
    let rig = Rig::px4(3, &params, |cfg| cfg.settings.batt_land_soc = 40);
    rig.ready();
    rig.take_off();
    the_battery_lands_it(&rig);
}

/// Out of the geofence it lands, with a stick pushed or not.
fn the_geofence_lands_it(rig: &Rig) {
    rig.hands([0., 0.5, 0., 0.]);
    // By the time the mode is known, it may be on its way down.
    let top = std::cell::Cell::new(0f64);
    let out = rig.until("lands", 30, |s| {
        top.set(top.get().max(height(s)));
        s.fc_mode.as_deref() == Some("Aterrizando")
    });
    assert!(top.get() > FENCE_M * 1.2);
    let now = rig.wait(4.);
    assert!(height(&now) < height(&out));
    assert_eq!(rig.truth(), Some((rig.modes.land, true)));
}

const FENCE_M: f64 = 12.;

fn fenced(cfg: &mut SessionConfig) {
    (cfg.settings.geofence_alt_m, cfg.settings.geofence_land) = (FENCE_M, true);
}

#[test]
#[ignore = "needs ArduCopter SITL"]
fn the_geofence_lands_the_copter() {
    let rig = Rig::start(9, "", fenced);
    rig.ready();
    rig.hover();
    the_geofence_lands_it(&rig);
    rig.on_the_ground(90);
}

/// A pilot who takes it back out there keeps it until it goes out again, as with the Neo.
#[test]
#[ignore = "needs PX4 SITL"]
fn px4_lands_out_of_the_geofence() {
    let rig = Rig::px4(6, &[], fenced);
    rig.ready();
    rig.hover();
    rig.hands([0., 0.5, 0., 0.]);
    rig.until("lands", 30, |s| s.fc_mode.as_deref() == Some("Aterrizando"));
    rig.hands([0.; 4]);
    rig.wait(0.5);
    rig.hands([0., 0.6, 0., 0.]);
    let out = |s: &Snapshot| {
        rig.truth() == Some((rig.modes.pilot, true)) && height(s) > FENCE_M * 1.2 + 1.
    };
    rig.until("the pilot takes it back, out of it", 30, out);
    assert!(out(&rig.wait(3.)));
    rig.hands([0., -0.6, 0., 0.]);
    rig.until("back within it", 30, |s| height(s) < FENCE_M - 1.);
    the_geofence_lands_it(&rig);
}

/// «Aterrizar» before it lifts, pressed twice: the motors stop, in the same mode.
fn is_called_off(rig: &Rig) {
    rig.ready();
    rig.mode(rig.modes.pilot);
    rig.safe_off();
    assert!(rig.session.request_takeoff());
    rig.until("the motors turn", 10, Snapshot::motors_running);
    rig.session.request_land();
    rig.session.request_land();
    rig.until("Cometa says so", 2, |s| !s.taking_off);
    let still = Some((rig.modes.pilot, false));
    rig.until("the motors stop", 5, |_| rig.truth() == still);
    assert!(height(&rig.wait(6.)) < 0.5);
    assert_eq!(rig.truth(), still);
}

#[test]
#[ignore = "needs ArduCopter SITL"]
fn a_takeoff_is_called_off() {
    is_called_off(&Rig::start(10, "", |_| {}));
}

#[test]
#[ignore = "needs PX4 SITL"]
fn px4_calls_off_a_takeoff() {
    is_called_off(&Rig::px4(7, &[], |_| {}));
}

/// The plan reaches the autopilot whole, and it flies it when the radio says so. ArduCopter
/// keeps the first item for home.
#[allow(deprecated)] // Both autopilots still use the old names.
fn a_plan_is_flown(rig: &Rig, first: u16) {
    rig.ready();
    let at = |north: f64, east: f64, alt_m: f64| Waypoint {
        lat: 40.62365 + north / 111_320.,
        lon: -3.63916 + east / 84_500.,
        alt_m,
        hold_s: 1.,
        photo: false,
    };
    let plan = [at(20., 0., 12.), at(20., 20., 14.), at(0., 20., 10.)];
    let answer = rig.session.upload_mission(&plan, 4.).unwrap();
    assert_eq!(answer.recv_timeout(Duration::from_secs(12)), Ok(Ok(3)));

    // The speed and the three points, read back by the other station.
    use apm::MavCmd::{MAV_CMD_DO_CHANGE_SPEED, MAV_CMD_NAV_WAYPOINT};
    use apm::MavFrame::{MAV_FRAME_GLOBAL_RELATIVE_ALT, MAV_FRAME_GLOBAL_RELATIVE_ALT_INT};
    let list = apm::MavMessage::MISSION_REQUEST_LIST(apm::MISSION_REQUEST_LIST_DATA {
        target_system: rig.system,
        target_component: 1,
    });
    rig.until("the plan as the autopilot has it", 10, |_| {
        rig.tower(&list);
        sleep(Duration::from_millis(300));
        let heard = rig.air.heard.lock().unwrap();
        heard
            .iter()
            .any(|m| matches!(m, apm::MavMessage::MISSION_COUNT(c) if c.count == first + 4))
    });
    let mut items = Vec::new();
    for seq in first..first + 4 {
        let ask = apm::MavMessage::MISSION_REQUEST_INT(apm::MISSION_REQUEST_INT_DATA {
            seq,
            target_system: rig.system,
            target_component: 1,
        });
        rig.until(&format!("item {seq}"), 10, |_| {
            rig.tower(&ask);
            sleep(Duration::from_millis(300));
            let heard = rig.air.heard.lock().unwrap();
            heard
                .iter()
                .any(|m| matches!(m, apm::MavMessage::MISSION_ITEM_INT(i) if i.seq == seq))
        });
        let heard = rig.air.heard.lock().unwrap();
        items.extend(heard.iter().rev().find_map(|m| match m {
            apm::MavMessage::MISSION_ITEM_INT(i) if i.seq == seq => Some(i.clone()),
            _ => None,
        }));
    }
    assert_eq!(items[0].command, MAV_CMD_DO_CHANGE_SPEED);
    assert_eq!(items[0].param2, 4.);
    for (item, point) in items[1..].iter().zip(&plan) {
        assert_eq!(item.command, MAV_CMD_NAV_WAYPOINT);
        // Two names for the height above home.
        assert!(matches!(
            item.frame,
            MAV_FRAME_GLOBAL_RELATIVE_ALT | MAV_FRAME_GLOBAL_RELATIVE_ALT_INT
        ));
        assert_eq!((item.param1, item.z), (1., point.alt_m as f32));
        assert!((f64::from(item.x) / 1e7 - point.lat).abs() < 2e-7);
        assert!((f64::from(item.y) / 1e7 - point.lon).abs() < 2e-7);
    }

    rig.mode(rig.modes.pilot);
    rig.take_off();
    rig.mode(rig.modes.plan);
    rig.until("follows the plan", 5, |s| {
        s.fc_mode.as_deref() == Some("Siguiendo el plan")
    });
    let far = rig.until("reaches 20 m to the north", 60, |s| away(s) > 18.);
    assert!(height(&far) > 8.);
    rig.mode(rig.modes.home);
    rig.until("goes home", 5, |s| {
        s.fc_mode.as_deref() == Some("Volviendo a casa")
    });
    rig.session.request_land();
    rig.lands();
    rig.on_the_ground(60);
}

#[test]
#[ignore = "needs ArduCopter SITL"]
fn a_plan_arrives_and_is_flown() {
    a_plan_is_flown(&Rig::start(8, "", |_| {}), 1);
}

#[test]
#[ignore = "needs PX4 SITL"]
fn px4_flies_a_plan() {
    a_plan_is_flown(&Rig::px4(4, &[], |_| {}), 0);
}

#[test]
#[ignore = "needs PX4 SITL"]
fn px4_says_why_it_does_not_take_off() {
    let rig = Rig::px4(5, &[("COM_ARM_MIS_REQ", "1")], |_| {});
    rig.ready();
    rig.safe_off();
    assert!(rig.session.request_takeoff());
    let snap = rig.until("it says why", 5, |s| !s.takeoff_refusal.is_empty());
    assert_eq!(
        snap.takeoff_refusal,
        "El autopiloto no deja armar los motores · \
         Arming denied: Resolve system health failures first"
    );
}
