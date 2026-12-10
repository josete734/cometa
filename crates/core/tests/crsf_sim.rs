//! Módulo ELRS simulado sobre un socketpair Unix: ejercita el lazo CRSF completo
//! (canales de ida, telemetría de vuelta, corte al quedarse mudo) sin hardware.

#![cfg(unix)]

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use cometa_core::crsf;
use cometa_core::driver::DriverSession;
use cometa_core::drivers::crsf::{link_loop, CrsfSession};
use cometa_core::drivers::neo::Shared;
use cometa_core::session::{LogSink, SessionConfig, Stage};
use cometa_core::sticks::NullSticks;

/// Socketpair con el extremo del módulo en modo no bloqueante.
fn pair() -> (UnixStream, UnixStream) {
    let (a, b) = UnixStream::pair().expect("socketpair");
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

fn run(
    shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
    mut port: UnixStream,
) -> std::thread::JoinHandle<()> {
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
                        // Control armado (dry=false): el AUX debe ir arriba.
                        assert!(
                            ch[4] > crsf::CH_CENTER,
                            "con control armado el AUX va arriba: {}",
                            ch[4]
                        );
                        saw_channels = true;
                    }
                }
            }
            Ok(_) => {}
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(_) => break,
        }
        live = shared.snapshot.lock().unwrap().stage == Stage::Live;
        std::thread::sleep(Duration::from_millis(20));
    }
    stop.store(true, Ordering::SeqCst);
    let _ = h.join();

    assert!(live, "con telemetría el snapshot debe pasar a Live");
    assert!(saw_channels, "el driver debe enviar 0x16 con los canales");
    let snap = shared.snapshot.lock().unwrap().clone();
    assert_eq!(snap.method, "crsf");
    assert!(snap.batt.is_some(), "la batería CRSF se mapea al snapshot");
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
    for v in &ch[..4] {
        assert_eq!(*v, crsf::CH_CENTER, "SEGURO: ejes al centro");
    }
    assert!(ch[4] < crsf::CH_CENTER, "SEGURO: ARM abajo");
}

#[test]
fn a_silent_module_is_cut_off_instead_of_being_steered_blind() {
    let (_module_side, driver_side) = pair();
    let (_session, shared, stop) = session_and_shared(false);
    let h = run(shared.clone(), stop.clone(), driver_side);
    let deadline = Instant::now() + Duration::from_secs(8);
    let mut errored = false;
    while Instant::now() < deadline {
        let s = shared.snapshot.lock().unwrap().clone();
        if s.stage == Stage::Error {
            assert!(
                s.status_text.contains("CRSF") || s.status_text.contains("responde"),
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

#[test]
fn link_statistics_reach_the_snapshot() {
    // Este test existe porque `stats` se quedó fija en el valor por defecto y
    // la UI habría mostrado «ELRS 0 % · 0 dBm» eternamente sin que nada fallara.
    let (mut module_side, driver_side) = pair();
    let (_session, shared, stop) = session_and_shared(false);
    let h = run(shared.clone(), stop.clone(), driver_side);

    // 0x14 ELRS: rssi 62 (=-62 dBm), LQ 97 %, SNR 8, antena 0, modo 1,
    // potencia 3 (100 mW), downlink rssi, downlink LQ 88, SNR 5, ant2.
    let mut payload = vec![62, 97, 8, 0, 1, 3, 0];
    payload.extend_from_slice(&[70, 88, 5, 0]);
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
    stop.store(true, Ordering::SeqCst);
    let _ = h.join();
    let snap = shared.snapshot.lock().unwrap().clone();
    assert!(
        ok,
        "el estado debe reflejar LQ y RSSI del módulo, y decía: {}",
        snap.status_text
    );
    assert!(
        snap.link_health.is_some(),
        "debe publicarse la salud del enlace"
    );
}
