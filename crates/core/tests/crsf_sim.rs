//! Módulo ELRS simulado sobre un par de sockets: ejercita el lazo CRSF completo
//! (canales de ida, telemetría de vuelta, corte al quedarse mudo) sin hardware.

use std::io::{Read, Write};
#[cfg(not(unix))]
use std::net::TcpStream as Peer;
#[cfg(unix)]
use std::os::unix::net::UnixStream as Peer;
use std::sync::atomic::{AtomicBool, AtomicI8, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use cometa_core::crsf;
use cometa_core::driver::DriverSession;
use cometa_core::drivers::crsf::{link_loop, CrsfSession};
use cometa_core::drivers::neo::Shared;
use cometa_core::session::{LogSink, SessionConfig, Stage};
use cometa_core::sticks::NullSticks;

/// Socketpair con el extremo del módulo en modo no bloqueante.
fn pair() -> (Peer, Peer) {
    #[cfg(unix)]
    let (a, b) = Peer::pair().expect("socketpair");
    #[cfg(not(unix))]
    let (a, b) = {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let client = Peer::connect(listener.local_addr().unwrap()).unwrap();
        let (server, addr) = listener.accept().unwrap();
        assert_eq!(addr, client.local_addr().unwrap());
        client.set_nodelay(true).unwrap();
        server.set_nodelay(true).unwrap();
        (client, server)
    };
    // Los DOS extremos no bloqueantes: el lazo lee en bucle y, si el extremo del
    // driver bloquea, nunca vuelve a mirar la bandera de parada (se colgaba).
    a.set_nonblocking(true).expect("nonblocking módulo");
    b.set_nonblocking(true).expect("nonblocking driver");
    (a, b)
}

fn session_and_shared(dry: bool) -> (CrsfSession, Arc<Shared>, Arc<AtomicBool>) {
    let log = Arc::new(LogSink::new(&std::env::temp_dir()));
    let mut cfg = SessionConfig::new(log, Arc::new(NullSticks));
    cfg.method = "crsf".into();
    cfg.dry = dry;
    // Constructor público para pruebas: no abre puerto.
    let session = CrsfSession::for_test(cfg);
    let shared = session.shared();
    let stop = Arc::new(AtomicBool::new(false));
    shared.controls.lock().unwrap().dry = dry;
    (session, shared, stop)
}

fn run(shared: Arc<Shared>, stop: Arc<AtomicBool>, mut port: Peer) -> std::thread::JoinHandle<()> {
    let tx = Arc::new(AtomicU64::new(0));
    let rx = Arc::new(AtomicU64::new(0));
    let log = shared.log.clone();
    std::thread::spawn(move || {
        link_loop(&shared, &stop, &mut port, 4, &tx, &rx, &log);
    })
}

#[test]
fn channels_go_out_and_telemetry_comes_in() {
    let (mut module_side, driver_side) = pair();
    let (_session, shared, stop) = session_and_shared(false);
    let h = run(shared.clone(), stop.clone(), driver_side);

    // El módulo manda actitud y batería mientras el lazo arranca.
    let zeros = [0u8; 6];
    let mut parser = crsf::Parser::new();
    let mut buf = [0u8; 512];
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut live = false;
    let mut saw_channels = false;
    while Instant::now() < deadline && !(live && saw_channels) {
        let _ = module_side.write_all(&crsf::frame(
            crsf::TYPE_LINK_STATS,
            &[62, 70, 97, 8, 0, 1, 3, 70, 88, 5],
        ));
        let _ = module_side.write_all(&crsf::frame(crsf::TYPE_ATTITUDE, &zeros));
        let _ = module_side.write_all(&crsf::frame(
            crsf::TYPE_BATTERY,
            &[0x00, 0x7D, 0x00, 0x64, 0, 0, 1, 88],
        ));
        match module_side.read(&mut buf) {
            Ok(n) if n > 0 => {
                for pkt in parser.push(&buf[..n]) {
                    if pkt.ftype == crsf::TYPE_CHANNELS {
                        let ch = crsf::decode_channels(&pkt.payload).expect("22 bytes");
                        // Ninguna conexión hereda la petición de ARM del perfil.
                        assert_eq!(ch[4], crsf::axis_to_channel(-1.0));
                        assert_eq!(ch[2], crsf::axis_to_channel(-1.0));
                        saw_channels = true;
                    }
                }
            }
            Ok(_) => {}
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(_) => break,
        }
        let snapshot = shared.snapshot.lock().unwrap();
        live = snapshot.stage == Stage::Live && snapshot.batt.is_some();
        drop(snapshot);
        std::thread::sleep(Duration::from_millis(20));
    }
    stop.store(true, Ordering::SeqCst);
    let _ = h.join();

    assert!(live, "con telemetría el snapshot debe pasar a Live");
    assert!(saw_channels, "el driver debe enviar 0x16 con los canales");
    let snap = shared.snapshot.lock().unwrap().clone();
    assert_eq!(snap.method, "crsf");
    assert!(snap.batt.is_none() && snap.battery_age_s.is_none());
    assert!(snap.crsf_power.at.is_none() && snap.crsf_power.drawn_mah.is_none());
    assert!(snap.osd.is_some(), "la actitud CRSF se mapea al snapshot");
}

#[test]
fn seguro_centers_the_sticks() {
    let (mut module_side, driver_side) = pair();
    let (_session, shared, stop) = session_and_shared(true);
    let h = run(shared.clone(), stop.clone(), driver_side);
    let mut parser = crsf::Parser::new();
    let mut buf = [0u8; 512];
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut ch = None;
    while Instant::now() < deadline && ch.is_none() {
        let _ = module_side.write_all(&crsf::frame(crsf::TYPE_ATTITUDE, &[0u8; 6]));
        if let Ok(n) = module_side.read(&mut buf) {
            for pkt in parser.push(&buf[..n]) {
                if pkt.ftype == crsf::TYPE_CHANNELS {
                    ch = crsf::decode_channels(&pkt.payload);
                }
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    stop.store(true, Ordering::SeqCst);
    let _ = h.join();
    let ch = ch.expect("debe llegar un frame de canales");
    assert_eq!(ch[2], crsf::axis_to_channel(-1.0));
    for v in [&ch[0], &ch[1], &ch[3]] {
        assert_eq!(*v, crsf::CH_CENTER, "SEGURO: ejes al centro");
    }
    assert!(ch[4] < crsf::CH_CENTER, "SEGURO: ARM abajo");
}

#[test]
fn permanent_usb_read_error_ends_control_and_requests_neutral_once() {
    #[derive(Default)]
    struct LostUsb(Vec<u8>);
    impl Read for LostUsb {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
    }
    impl Write for LostUsb {
        fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
            self.0.extend_from_slice(data);
            Ok(data.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let (_session, shared, stop) = session_and_shared(false);
    {
        let mut s = shared.snapshot.lock().unwrap();
        s.crsf_power.at = Some(Instant::now());
        s.crsf_power.drawn_mah = Some(22);
        s.crsf_power.inspect = true;
        s.battery_age_s = Some(0.);
    }
    let mut port = LostUsb::default();
    let tx = Arc::new(AtomicU64::new(0));
    let rx = Arc::new(AtomicU64::new(0));
    link_loop(&shared, &stop, &mut port, 4, &tx, &rx, &shared.log);
    let frames = crsf::Parser::new().push(&port.0);
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].ftype, crsf::TYPE_CHANNELS);
    let channels = crsf::decode_channels(&frames[0].payload).unwrap();
    assert!(channels[4] < crsf::CH_CENTER);
    assert_eq!(channels[2], crsf::axis_to_channel(-1.));
    assert!(shared.controls.lock().unwrap().dry);
    let snapshot = shared.snapshot.lock().unwrap();
    assert_eq!(snapshot.stage, Stage::Error);
    assert!(snapshot.dry && !snapshot.land_ready && snapshot.fc_mode.is_none());
    assert!(snapshot.batt.is_none() && snapshot.battery_age_s.is_none());
    assert!(snapshot.crsf_power.at.is_none() && snapshot.crsf_power.drawn_mah.is_none());
    assert!(snapshot.crsf_power.inspect);
}

#[test]
fn a_silent_module_is_cut_off_instead_of_being_steered_blind() {
    let (mut module_side, driver_side) = pair();
    let (_session, shared, stop) = session_and_shared(false);
    let h = run(shared.clone(), stop.clone(), driver_side);
    // 10 s de margen para la primera trama (el módulo puede estar reiniciando).
    let deadline = Instant::now() + Duration::from_secs(14);
    let mut errored = false;
    let mut buf = [0u8; 4096];
    while Instant::now() < deadline {
        // Se vacía el socket: el corte debe ser por silencio, no por escritura.
        while matches!(module_side.read(&mut buf), Ok(n) if n > 0) {}
        let s = shared.snapshot.lock().unwrap().clone();
        if s.stage == Stage::Error {
            assert!(
                s.status_text.contains("no responde"),
                "motivo inesperado: {}",
                s.status_text
            );
            errored = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    stop.store(true, Ordering::SeqCst);
    let _ = h.join();
    assert!(
        errored,
        "sin telemetría el enlace debe cerrarse, no seguir mandando órdenes"
    );
}

/// ELRS 3.x sin receptor enlazado solo manda su sincronismo (0x3A): la sesión
/// sigue abierta para poder enlazar, sin contarlo como telemetría del dron, y
/// se corta igual si el módulo calla.
#[test]
fn module_only_frames_keep_the_session_without_proving_a_link() {
    let (mut module_side, driver_side) = pair();
    let (_session, shared, stop) = session_and_shared(false);
    let h = run(shared.clone(), stop.clone(), driver_side);
    // dest 0xEA, origen 0xEE, subtipo 0x10, intervalo 4 ms, offset 0.
    let sync = crsf::frame(
        crsf::TYPE_RADIO_ID,
        &[0xEA, 0xEE, 0x10, 0, 0, 0x9C, 0x40, 0, 0, 0, 0],
    );
    // Leer lo que manda el driver: con el socket lleno fallaría por escritura.
    let drain = |m: &mut Peer| {
        let mut buf = [0u8; 4096];
        while matches!(m.read(&mut buf), Ok(n) if n > 0) {}
    };
    let until = Instant::now() + Duration::from_secs(4);
    while Instant::now() < until {
        let _ = module_side.write_all(&sync);
        drain(&mut module_side);
        std::thread::sleep(Duration::from_millis(200));
    }
    let s = shared.snapshot.lock().unwrap().clone();
    assert_eq!(s.stage, Stage::Connecting, "{}", s.status_text);
    assert!(
        s.status_text.starts_with("La radio responde"),
        "{}",
        s.status_text
    );
    assert_eq!(s.rx_packets, 0, "el sincronismo no es telemetría del dron");
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline && shared.snapshot.lock().unwrap().stage != Stage::Error {
        drain(&mut module_side);
        std::thread::sleep(Duration::from_millis(100));
    }
    stop.store(true, Ordering::SeqCst);
    let _ = h.join();
    let s = shared.snapshot.lock().unwrap().clone();
    assert!(
        s.stage == Stage::Error && s.status_text.contains("no responde"),
        "si el módulo calla 3 s la sesión se corta: {}",
        s.status_text
    );
}

#[test]
fn link_statistics_reach_the_snapshot() {
    // Este test existe porque `stats` se quedó fija en el valor por defecto y
    // la UI habría mostrado «ELRS 0 % · 0 dBm» eternamente sin que nada fallara.
    let (mut module_side, driver_side) = pair();
    let (_session, shared, stop) = session_and_shared(false);
    let h = run(shared.clone(), stop.clone(), driver_side);

    let payload = [62, 70, 97, 8, 0, 1, 3, 70, 88, 5];
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut ok = false;
    while Instant::now() < deadline {
        let _ = module_side.write_all(&crsf::frame(crsf::TYPE_ATTITUDE, &[0u8; 6]));
        let _ = module_side.write_all(&crsf::frame(crsf::TYPE_LINK_STATS, &payload));
        std::thread::sleep(Duration::from_millis(40));
        let s = shared.snapshot.lock().unwrap().clone();
        if s.stage == Stage::Live && s.status_text.contains("97") && s.status_text.contains("-62") {
            ok = true;
            break;
        }
    }
    let snap = shared.snapshot.lock().unwrap().clone();
    stop.store(true, Ordering::SeqCst);
    h.join().unwrap();
    assert!(
        ok,
        "el estado debe reflejar LQ y RSSI del módulo, y decía: {}",
        snap.status_text
    );
    assert!(
        snap.link_health.is_some(),
        "debe publicarse la salud del enlace"
    );
    let stopped = shared.snapshot.lock().unwrap();
    assert_eq!(stopped.stage, Stage::Disconnected);
    assert!(stopped.link_health.is_none() && stopped.dry && !stopped.land_ready);
}

#[test]
fn flight_controller_data_alone_cannot_keep_a_radio_link_live() {
    let (mut peer, port) = pair();
    let (_session, shared, stop) = session_and_shared(true);
    let h = run(shared.clone(), stop.clone(), port);
    let mut feed = |lq: Option<u8>, mode: &[u8], duration: Duration| {
        let until = Instant::now() + duration;
        let mut buf = [0; 4096];
        while Instant::now() < until {
            peer.write_all(&crsf::frame(crsf::TYPE_ATTITUDE, &[0; 6]))
                .unwrap();
            peer.write_all(&crsf::frame(crsf::TYPE_FLIGHT_MODE, mode))
                .unwrap();
            if let Some(lq) = lq {
                peer.write_all(&crsf::frame(
                    crsf::TYPE_LINK_STATS,
                    &[62, 70, lq, 8, 0, 1, 3, 70, 88, 5],
                ))
                .unwrap();
            }
            let _ = peer.read(&mut buf);
            std::thread::sleep(Duration::from_millis(12));
        }
        shared.snapshot.lock().unwrap().clone()
    };
    let tick = Duration::from_millis(160);
    let initial = feed(None, b"STAB*\0", tick);
    let live = feed(Some(95), b"STAB*\0", tick);
    let stale = feed(None, b"STAB*\0", Duration::from_millis(680));
    let zero = feed(Some(0), b"STAB*\0", tick);
    let failsafe = feed(Some(95), b"!FS!*\0", tick);
    let restored = feed(Some(95), b"STAB*\0", tick);
    stop.store(true, Ordering::SeqCst);
    h.join().unwrap();
    for s in [initial, stale, zero, failsafe] {
        assert_eq!(s.stage, Stage::Connecting, "{}", s.status_text);
        assert!(s.dry && s.link_health.is_none() && !s.land_ready);
    }
    for s in [live, restored] {
        assert_eq!(s.stage, Stage::Live);
        assert!(s.dry && s.link_health.is_some());
    }
}

#[test]
fn echo_noise_and_invalid_payloads_do_not_prove_a_link() {
    let (mut peer, port) = pair();
    let (_, shared, stop) = session_and_shared(false);
    let h = run(shared.clone(), stop.clone(), port);
    let mut bad = crsf::frame(crsf::TYPE_ATTITUDE, &[0; 6]);
    *bad.last_mut().unwrap() ^= 1;
    for _ in 0..10 {
        let _ = peer.write_all(&[0xAA, 0, 1, 2, 3]);
        let _ = peer.write_all(&bad);
        let _ = peer.write_all(&crsf::frame(crsf::TYPE_BATTERY, &[0; 2]));
        let _ = peer.write_all(&crsf::frame(crsf::TYPE_CHANNELS, &[0; 22]));
        std::thread::sleep(Duration::from_millis(10));
    }
    stop.store(true, Ordering::SeqCst);
    h.join().unwrap();
    let s = shared.snapshot.lock().unwrap();
    assert_eq!(s.rx_packets, 0);
    assert_ne!(s.stage, Stage::Live);
}

#[test]
fn a_refused_control_request_says_why_and_stays_safe() {
    let (mut module_side, driver_side) = pair();
    let (_session, shared, stop) = session_and_shared(true);
    let h = run(shared.clone(), stop.clone(), driver_side);
    let mut buf = [0u8; 512];
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut refusal = String::new();
    while Instant::now() < deadline && refusal.is_empty() {
        let _ = module_side.write_all(&crsf::frame(crsf::TYPE_ATTITUDE, &[0u8; 6]));
        let _ = module_side.read(&mut buf);
        // «Activar control» sin mando: el lazo debe negarse y decir por qué.
        shared.controls.lock().unwrap().dry = false;
        std::thread::sleep(Duration::from_millis(30));
        refusal = shared.snapshot.lock().unwrap().takeoff_refusal.clone();
    }
    stop.store(true, Ordering::SeqCst);
    let _ = h.join();
    assert!(refusal.starts_with("No se ha armado"), "{refusal:?}");
    assert!(shared.controls.lock().unwrap().dry, "sigue en SEGURO");
    assert!(shared.snapshot.lock().unwrap().dry);
}

/// Simulate the spring-centred Legion stick in mode 2.
struct ReadyPad(AtomicI8, AtomicI8);
impl cometa_core::sticks::GamepadProvider for ReadyPad {
    fn full_travel_descent(&self) -> bool {
        true
    }
    fn read_full(&self) -> Option<cometa_core::sticks::GamepadReading> {
        Some(cometa_core::sticks::GamepadReading {
            lx: 0.0,
            ly: f64::from(self.0.load(Ordering::SeqCst).min(1)),
            rx: f64::from(self.1.load(Ordering::SeqCst)),
            ry: 0.0,
            lt: 0.0,
            rt: 0.0,
            buttons: if self.0.load(Ordering::SeqCst) == 2 {
                cometa_core::sticks::XINPUT_LEFT_SHOULDER
                    | cometa_core::sticks::XINPUT_RIGHT_SHOULDER
            } else {
                0
            },
            packet: 1,
            slot: Some(0),
        })
    }
    fn read_sample(&self) -> Option<cometa_core::sticks::PadSample> {
        // Only a TX poll consumes the tap. Diagnostic reads of the full pad
        // must not steal it, even if the socket reader is descheduled.
        let mut reading = self.read_full()?;
        reading.rx = f64::from(self.1.swap(0, Ordering::SeqCst));
        Some(cometa_core::sticks::PadSample {
            at: Instant::now(),
            cut_buttons: reading.buttons,
            reading,
        })
    }

    fn rumble(&self, _: f64, _: u32) {}
}

#[test]
fn betaflight_refusing_to_arm_is_reported_instead_of_trusting_arm_high() {
    let (mut module_side, driver_side) = pair();
    let pad = Arc::new(ReadyPad(AtomicI8::new(-1), AtomicI8::new(0)));
    let mut cfg = SessionConfig::new(Arc::new(LogSink::new(&std::env::temp_dir())), pad.clone());
    cfg.method = "crsf".into();
    cfg.settings.mode = 2;
    cfg.gain = 1.;
    let session = CrsfSession::for_test(cfg);
    let shared = session.shared();
    let stop = Arc::new(AtomicBool::new(false));
    let h = run(shared.clone(), stop.clone(), driver_side);
    let stats = [62, 70, 97, 8, 0, 1, 3, 70, 88, 5];
    let mut buf = [0u8; 4096];
    let mut parser = crsf::Parser::new();
    let last = std::cell::Cell::new([0u16; 16]);
    let questions = std::cell::Cell::new(0);
    let banked = std::cell::Cell::new(None);
    let low = crsf::axis_to_channel(-1.0);
    let high = crsf::axis_to_channel(1.0);
    let attitude = std::cell::Cell::new([0u8; 6]);
    // Feeds the loop like a Betaflight FC behind an ELRS link until `done`;
    // `arm` asks for control once the link is Live.
    let mut until = |fc_mode: &[u8], arm: bool, done: &dyn Fn() -> bool| {
        let mut requested = false;
        // Allow for the simulated FC's grace period and scheduling on CI.
        let deadline = Instant::now() + Duration::from_secs(8);
        while Instant::now() < deadline && !done() {
            let _ = module_side.write_all(&crsf::frame(crsf::TYPE_ATTITUDE, &attitude.get()));
            let _ = module_side.write_all(&crsf::frame(crsf::TYPE_LINK_STATS, &stats));
            // The FC can only acknowledge ARM after it has seen a high AUX.
            let report = if arm && last.get()[4] != high && fc_mode == b"STAB\0" {
                b"STAB*\0".as_slice()
            } else {
                fc_mode
            };
            let _ = module_side.write_all(&crsf::frame(crsf::TYPE_FLIGHT_MODE, report));
            if let Ok(n) = module_side.read(&mut buf) {
                for pkt in parser.push(&buf[..n]) {
                    if pkt.ftype == crsf::TYPE_CHANNELS {
                        let channels = crsf::decode_channels(&pkt.payload).unwrap();
                        if channels[0] == low {
                            assert!(banked.replace(Some(channels)).is_none(), "tap repeated");
                        }
                        last.set(channels);
                    } else {
                        // A question to the module never travels with ARM high.
                        assert_ne!(last.get()[4], high, "{:#04x}", pkt.ftype);
                        questions.set(questions.get() + 1);
                    }
                }
            }
            if arm && !requested && shared.snapshot.lock().unwrap().stage == Stage::Live {
                requested = true;
                shared.controls.lock().unwrap().dry = false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        done()
    };
    let refused = until(b"ACRO*\0", true, &|| {
        let s = shared.snapshot.lock().unwrap();
        s.takeoff_refusal.starts_with("Betaflight no ha armado") && !s.crsf_gas.awaiting_disarm
    });
    let disarmed = shared.snapshot.lock().unwrap().clone();
    assert!(disarmed.dry && shared.controls.lock().unwrap().dry);
    // The operator must explicitly re-arm. A new valid FC report alone
    // must not resume control.
    let armed = until(b"STAB\0", true, &|| {
        let s = shared.snapshot.lock().unwrap();
        s.crsf_gas.confirmed && !s.dry && s.fc_armed() == Some(true) && s.takeoff_refusal.is_empty()
    });
    let flying = shared.snapshot.lock().unwrap().clone();
    use cometa_core::drivers::crsf::request_progressive_throttle;
    assert!(!request_progressive_throttle(&shared));
    pad.0.store(0, Ordering::SeqCst);
    assert!(until(b"STAB\0", false, &|| shared
        .snapshot
        .lock()
        .unwrap()
        .crsf_gas
        .ready
        && last.get()[4] == high));
    assert_eq!(last.get()[2], low);
    assert!(request_progressive_throttle(&shared));
    assert!(until(b"STAB\0", false, &|| shared
        .snapshot
        .lock()
        .unwrap()
        .crsf_gas
        .enabled));
    assert_eq!(last.get()[2], low);
    pad.0.store(1, Ordering::SeqCst);
    assert!(until(b"STAB\0", false, &|| last.get()[2] > low + 260));
    pad.0.store(0, Ordering::SeqCst);
    // Drain in-flight packets and check that returning to centre holds
    // the same on-wire throttle without jumping to the old hover setting.
    let mut settle = |ms, below| {
        let start = Instant::now();
        assert!(until(b"STAB\0", false, &|| {
            start.elapsed() >= Duration::from_millis(ms) && last.get()[2] < below
        }));
        last.get()[2]
    };
    let held = settle(120, high);
    assert!(held > low && held < crsf::axis_to_channel(-0.5));
    assert_eq!(settle(160, high), held);
    // Check decoded packets, not only the UI percentage. A brief full-down
    // movement lowers gas, then releasing the spring stick holds the new level.
    pad.0.store(-1, Ordering::SeqCst);
    // Release as soon as the peer decodes a decrease. A wall-clock sleep
    // can finish before the first changed packet reaches the reader.
    let descending = settle(0, held);
    assert!(descending > low && descending < held);
    pad.0.store(0, Ordering::SeqCst);
    let lower = settle(100, held);
    assert!(lower > low && lower <= descending);
    assert_eq!(settle(100, held), lower);
    assert!(shared.snapshot.lock().unwrap().crsf_gas.enabled);
    // Exercise both observations across the serial boundary. Compare the
    // decoded channels themselves, including held gas and ARM, with baseline.
    use cometa_core::drivers::crsf::Balance;
    let baseline = last.get();
    let mut tilted = [0u8; 6];
    tilted[2..4].copy_from_slice(&(-500i16).to_be_bytes());
    attitude.set(tilted);
    assert!(until(b"STAB\0", false, &|| {
        shared.snapshot.lock().unwrap().crsf_monitor.balance == Balance::Left
    }));
    assert_eq!(last.get(), baseline);
    pad.1.store(-1, Ordering::SeqCst);
    // A single socket read can contain both the tap and the return to centre.
    assert!(until(b"STAB\0", false, &|| banked.get().is_some()));
    let mut bank = baseline;
    bank[0] = low;
    assert_eq!(banked.get(), Some(bank));
    assert!(until(b"STAB\0", false, &|| {
        let report = shared.snapshot.lock().unwrap().crsf_monitor;
        last.get() == baseline
            && report.pulse.is_some_and(|p| p.peak < 0)
            && report.balance == Balance::Measuring
    }));
    attitude.set([0; 6]);
    // The operator can cut even with the throttle pushed up, without a UI
    // thread. Echoed armed reports must not be presented as a confirmed stop.
    pad.0.store(2, Ordering::SeqCst);
    assert!(until(b"STAB\0", false, &|| {
        let s = shared.snapshot.lock().unwrap();
        s.dry && s.crsf_gas.awaiting_disarm && last.get()[4] == low && last.get()[2] == low
    }));
    pad.0.store(-1, Ordering::SeqCst);
    assert_eq!(
        shared.snapshot.lock().unwrap().crsf_monitor,
        Default::default()
    );
    assert!(until(b"STAB*\0", false, &|| {
        let s = shared.snapshot.lock().unwrap();
        s.dry && !s.crsf_gas.awaiting_disarm && s.fc_armed() == Some(false)
    }));
    assert!(until(b"STAB\0", true, &|| {
        let s = shared.snapshot.lock().unwrap();
        s.crsf_gas.confirmed && !s.dry
    }));
    let returned_safe = until(b"STAB*\0", false, &|| {
        let s = shared.snapshot.lock().unwrap();
        s.dry
            && s.takeoff_refusal.starts_with("Betaflight ha desarmado")
            && last.get()[4] == low
            && last.get()[2] == low
    });
    let _ = until(b"STAB\0", false, &|| {
        shared.snapshot.lock().unwrap().fc_armed() == Some(true)
    });
    let safe = shared.snapshot.lock().unwrap().clone();
    stop.store(true, Ordering::SeqCst);
    let _ = h.join();
    assert!(refused, "{:?}", disarmed.takeoff_refusal);
    assert!(returned_safe && safe.dry);
    assert!(questions.get() > 0, "it does ask with the control off");
    assert!(!safe.crsf_gas.enabled && !safe.crsf_gas.ready);
    assert_eq!(safe.last_sticks[2], crsf::axis_to_channel(-1.));
    assert_eq!(disarmed.fc_armed(), Some(false));
    assert!(
        disarmed.status_text.ends_with("Betaflight desarmado"),
        "{}",
        disarmed.status_text
    );
    assert!(armed, "{:?}", flying.takeoff_refusal);
    assert!(
        flying.status_text.ends_with("Betaflight armado · Angle"),
        "{}",
        flying.status_text
    );
}
