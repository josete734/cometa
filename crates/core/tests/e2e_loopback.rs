//! Pruebas E2E sobre loopback UDP real con un DJI Neo 1 simulado completo:
//!   1. Vuelo completo + vídeo HEVC libx265 en vivo + FFmpeg decode + foto nativa + REC .hevc
//!      + remux .mp4 + telemetría CSV 5 Hz + captura .pcap + aterrizaje por throttle mínimo
//!      + invariante de seguridad: jamás se envía 0x02/0xB3 (NORMAL_LANDING).
//!   2. Ventana RX del dron congelada: keyframe manual en ventana llena mantiene los ACKs
//!      de vídeo a ~30 Hz (sin bloqueo) y recupera sticks y keyframe al descongelar.
//!   3. Amnesia de sesión SWUDP del dron: auto-resync (>6 s de silencio) renegocia sesión,
//!      reenvía INIT + enganche WLM y recupera control_ready y sticks a 20 Hz.
//!   4. Lista de medios QuickTransfer (0x00/0x26 -> state -> proceed -> chunks -> release).
//!   5. A lost keyboard packet must be repaired in sequence while video continues.

use std::net::{SocketAddr, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cometa_core::driver::DriverSession;
use cometa_core::duml::{parse_frames, DumlPacket};
use cometa_core::flight::{AUTO_FLY, CH_CENTER, CH_MIN};
use cometa_core::media::{self, SUB_PROCEED, SUB_RELEASE};
use cometa_core::replay;

/// Margen para que el AUTO_FLY crítico encuentre hueco en la ventana SWUDP
/// aunque el arnés lleve mucho tráfico encima.
const TELEOP_WAIT_S: u64 = 12;
use cometa_core::session::{LogSink, Session, SessionConfig};
use cometa_core::sticks::NullSticks;
use cometa_core::swudp::{udp_header, T_ACK, T_CMD, T_STAT, T_SYN, T_VIDEO};
use cometa_core::video::{VIDEO_PAYLOAD_MAX, VIDEO_SUB};

fn tmp_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "cometa-e2e-{tag}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Decodifica los 4 canales de 11 bits (roll, pitch, throttle, yaw) de un payload 0x01/0x0A.
fn unpack_stick_channels(payload: &[u8]) -> Option<[u16; 4]> {
    if payload.len() < 9 {
        return None;
    }
    let mut b = [0u8; 8];
    b[..6].copy_from_slice(&payload[3..9]);
    let raw = u64::from_le_bytes(b);
    Some([
        (raw & 0x7FF) as u16,
        ((raw >> 11) & 0x7FF) as u16,
        ((raw >> 22) & 0x7FF) as u16,
        ((raw >> 33) & 0x7FF) as u16,
    ])
}

/// Parte un buffer Annex-B en unidades de acceso (misma regla H.265 7.4.2.4.4 que el decoder).
fn split_hevc_aus(data: &[u8]) -> Vec<Vec<u8>> {
    let mut boundaries: Vec<usize> = Vec::new();
    let mut first_nal: Option<usize> = None;
    let mut i = 0usize;
    while i + 3 <= data.len() {
        if data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1 {
            let start = if i > 0 && data[i - 1] == 0 { i - 1 } else { i };
            let hdr = i + 3;
            if hdr >= data.len() {
                break;
            }
            if first_nal.is_none() {
                first_nal = Some(start);
            }
            let nal_type = (data[hdr] >> 1) & 0x3F;
            if nal_type < 32 && hdr + 2 < data.len() && data[hdr + 2] & 0x80 != 0 {
                boundaries.push(start);
            }
            i = hdr;
        } else {
            i += 1;
        }
    }
    let Some(fs) = first_nal else {
        return vec![data.to_vec()];
    };
    if boundaries.is_empty() {
        return vec![data[fs..].to_vec()];
    }
    if boundaries[0] > fs {
        boundaries[0] = fs;
    }
    let mut aus = Vec::with_capacity(boundaries.len());
    for w in boundaries.windows(2) {
        aus.push(data[w[0]..w[1]].to_vec());
    }
    aus.push(data[*boundaries.last().unwrap()..].to_vec());
    aus
}

/// Empaqueta una AU HEVC como datagramas SWUDP T_VIDEO (2 paquetes llenos por parte no terminal,
/// paquete corto < 1452 B al cerrar la parte terminal).
fn packetize_video_au(session: u16, fn_: u8, seq: &mut u16, au: &[u8]) -> Vec<Vec<u8>> {
    let mut slices: Vec<&[u8]> = Vec::new();
    let mut off = 0usize;
    while off < au.len() {
        let rem = au.len() - off;
        if rem > VIDEO_PAYLOAD_MAX {
            slices.push(&au[off..off + VIDEO_PAYLOAD_MAX]);
            off += VIDEO_PAYLOAD_MAX;
        } else if rem == VIDEO_PAYLOAD_MAX {
            slices.push(&au[off..off + VIDEO_PAYLOAD_MAX - 1]);
            slices.push(&au[off + VIDEO_PAYLOAD_MAX - 1..off + VIDEO_PAYLOAD_MAX]);
            off += VIDEO_PAYLOAD_MAX;
        } else {
            slices.push(&au[off..]);
            off = au.len();
        }
    }
    if slices.is_empty() {
        slices.push(&[0u8]);
    }
    let mut out = Vec::with_capacity(slices.len());
    for (idx, chunk) in slices.into_iter().enumerate() {
        let part = (idx / 2) as u16;
        let mut body = vec![0u8; VIDEO_SUB + chunk.len()];
        body[8] = fn_;
        body[10..12].copy_from_slice(&part.to_le_bytes());
        body[VIDEO_SUB..].copy_from_slice(chunk);
        *seq = seq.wrapping_add(8);
        let mut dgram = udp_header((8 + body.len()) as u16, session, *seq, T_VIDEO).to_vec();
        dgram.extend_from_slice(&body);
        out.push(dgram);
    }
    out
}

fn generate_hevc_stream(dir: &Path) -> Option<Vec<Vec<u8>>> {
    let out = dir.join("source.hevc");
    let st = std::process::Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=640x360:rate=30:duration=1",
            "-c:v",
            "libx265",
            "-x265-params",
            "keyint=10:bframes=0:log-level=none",
            "-f",
            "hevc",
            "-y",
        ])
        .arg(&out)
        .status()
        .ok()?;
    if !st.success() || !out.exists() {
        return None;
    }
    let raw = std::fs::read(&out).ok()?;
    let aus = split_hevc_aus(&raw);
    if aus.is_empty() {
        None
    } else {
        Some(aus)
    }
}

fn build_stat_beacon_packet(
    session: u16,
    win_start: u16,
    win_end: u16,
    motors_on: bool,
    height_dm: i16,
    soc: u8,
) -> Vec<u8> {
    let mut bp = [0u8; 55];
    bp[1] = 0x04;
    bp[2] = 0x02;
    bp[4..24].copy_from_slice(b"1581F6Z9C248A0012345");
    bp[24..27].copy_from_slice(&[4, 4, 4]); // LinkState::Granted
    bp[51] = 0x04;
    let beacon = DumlPacket::new(0xE9, 0xEE, 0x0074, 0x00, 0x51, 0x13, bp.to_vec())
        .encode()
        .unwrap();

    let mut op = [0u8; 39];
    // lon / lat en radianes (~Madrid), height en décimas de metro (offset 16..18).
    op[0..8].copy_from_slice(&(-0.0646f64).to_le_bytes());
    op[8..16].copy_from_slice(&(0.7054f64).to_le_bytes());
    op[16..18].copy_from_slice(&height_dm.to_le_bytes());
    let flags: u32 = if motors_on { 0x0C } else { 0x02 }; // in_air(0x04)+motor_on(0x08); 0x02=on_ground
    op[32..36].copy_from_slice(&flags.to_le_bytes());
    op[36] = 14; // satélites
    let osd = DumlPacket::new(0x03, 0x02, 0x0100, 0x00, 0x03, 0x43, op.to_vec())
        .encode()
        .unwrap();

    let mut batt_p = [0u8; 24];
    batt_p[4..6].copy_from_slice(&7850u16.to_le_bytes()); // 7.85 V
    batt_p[20] = soc;
    let batt = DumlPacket::new(0x0D, 0x02, 0x0101, 0x00, 0x0D, 0x02, batt_p.to_vec())
        .encode()
        .unwrap();

    let mut gimb_p = [0u8; 6];
    gimb_p[0..2].copy_from_slice(&(-150i16).to_le_bytes()); // -15.0°
    let gimbal = DumlPacket::new(0x04, 0x02, 0x0102, 0x00, 0x04, 0x05, gimb_p.to_vec())
        .encode()
        .unwrap();

    let mut home_p = [0u8; 24];
    home_p[0..8].copy_from_slice(&(-0.0646f64).to_le_bytes());
    home_p[8..16].copy_from_slice(&(0.7054f64).to_le_bytes());
    home_p[20..22].copy_from_slice(&0x0081u16.to_le_bytes()); // homepoint_set | has_go_home
    home_p[22..24].copy_from_slice(&30u16.to_le_bytes());
    let home = DumlPacket::new(0x03, 0x02, 0x0103, 0x00, 0x03, 0x44, home_p.to_vec())
        .encode()
        .unwrap();

    let mut stat_hdr = [0u8; 26];
    stat_hdr[16..18].copy_from_slice(&win_start.to_le_bytes());
    stat_hdr[18..20].copy_from_slice(&win_end.to_le_bytes());
    let mut body = stat_hdr.to_vec();
    body.extend_from_slice(&beacon);
    body.extend_from_slice(&osd);
    body.extend_from_slice(&batt);
    body.extend_from_slice(&gimbal);
    body.extend_from_slice(&home);

    let mut pkt = udp_header((8 + body.len()) as u16, session, 0x40, T_STAT).to_vec();
    pkt.extend_from_slice(&body);
    pkt
}

#[test]
fn e2e_full_flight_hevc_photo_rec_mp4_csv_pcap_and_no_02b3() {
    let dir = tmp_dir("full-flight");
    let aus = generate_hevc_stream(&dir);
    let drone = UdpSocket::bind("127.0.0.1:0").unwrap();
    drone.set_nonblocking(true).unwrap();
    let port = drone.local_addr().unwrap().port();

    let stop = Arc::new(AtomicBool::new(false));
    let saw_autofly = Arc::new(AtomicBool::new(false));
    let saw_02b3 = Arc::new(AtomicBool::new(false));
    let min_throttle_seen = Arc::new(AtomicUsize::new(CH_CENTER as usize));
    let sticks_count = Arc::new(AtomicUsize::new(0));
    let acks_count = Arc::new(AtomicUsize::new(0));

    let stop2 = stop.clone();
    let saw_autofly2 = saw_autofly.clone();
    let saw_02b3_2 = saw_02b3.clone();
    let min_thr2 = min_throttle_seen.clone();
    let sticks2 = sticks_count.clone();
    let acks2 = acks_count.clone();
    let aus_for_drone = aus.clone();

    let handle = std::thread::spawn(move || {
        let mut buf = [0u8; 65535];
        let mut session = 0u16;
        let mut client: Option<SocketAddr> = None;
        let mut win_start = 0u16;
        let mut win_end = 0u16;
        let mut motors_on = false;
        let mut last_beacon = Instant::now() - Duration::from_secs(1);
        let mut last_video = Instant::now() - Duration::from_secs(1);
        let mut vid_seq = 0u16;
        let mut vid_fn = 0u8;
        let mut au_idx = 0usize;

        while !stop2.load(Ordering::Relaxed) {
            let mut active = false;
            while let Ok((n, from)) = drone.recv_from(&mut buf) {
                active = true;
                client = Some(from);
                let d = &buf[..n];
                if d.len() < 8 {
                    continue;
                }
                session = u16::from_le_bytes([d[2], d[3]]);
                match d[6] {
                    T_SYN => {
                        if n >= 10 {
                            win_start = u16::from_le_bytes([d[8], d[9]]);
                            win_end = win_start.wrapping_add(8);
                        }
                        let mut syn_ack = udp_header(9, session, 0, T_SYN).to_vec();
                        syn_ack.push(0x01);
                        let _ = drone.send_to(&syn_ack, from);
                    }
                    T_CMD => {
                        let seq = u16::from_le_bytes([d[4], d[5]]);
                        win_start = seq;
                        win_end = win_start.wrapping_add(8);
                        let mut stat_hdr = [0u8; 26];
                        stat_hdr[16..18].copy_from_slice(&win_start.to_le_bytes());
                        stat_hdr[18..20].copy_from_slice(&win_end.to_le_bytes());
                        let mut stat = udp_header(34, session, 0x40, T_STAT).to_vec();
                        stat.extend_from_slice(&stat_hdr);
                        let _ = drone.send_to(&stat, from);

                        for f in parse_frames(d, true) {
                            // Trampa crítica del Neo 1: JAMÁS enviar 0x03/0x2A:0x02 o 0x02/0xB3.
                            if (f.cmd_set == 0x02 && f.cmd_id == 0xB3)
                                || (f.cmd_set == 0x03
                                    && f.cmd_id == 0x2A
                                    && f.payload.first() == Some(&0x02))
                            {
                                saw_02b3_2.store(true, Ordering::SeqCst);
                            }
                            if f.cmd_set == 0x03
                                && f.cmd_id == 0x2A
                                && f.payload.first() == Some(&AUTO_FLY)
                            {
                                saw_autofly2.store(true, Ordering::SeqCst);
                                motors_on = true;
                                let ack = DumlPacket::new(
                                    0x03,
                                    0x02,
                                    f.seq,
                                    0x80,
                                    0x03,
                                    0x2A,
                                    vec![0x00],
                                )
                                .encode()
                                .unwrap();
                                let mut body = stat_hdr.to_vec();
                                body.extend_from_slice(&ack);
                                let mut pkt =
                                    udp_header((8 + body.len()) as u16, session, 0x41, T_STAT)
                                        .to_vec();
                                pkt.extend_from_slice(&body);
                                let _ = drone.send_to(&pkt, from);
                            }
                            if f.cmd_set == 0x01 && f.cmd_id == 0x0A {
                                sticks2.fetch_add(1, Ordering::Relaxed);
                                if let Some([_r, _p, thr, _y]) = unpack_stick_channels(&f.payload) {
                                    let _ = min_thr2.fetch_min(thr as usize, Ordering::SeqCst);
                                }
                            }
                        }
                    }
                    T_ACK => {
                        acks2.fetch_add(1, Ordering::Relaxed);
                    }
                    _ => {}
                }
            }
            if let Some(peer) = client {
                if session != 0 && last_beacon.elapsed() >= Duration::from_millis(80) {
                    last_beacon = Instant::now();
                    let height_dm = if motors_on { 125 } else { 0 };
                    let pkt = build_stat_beacon_packet(
                        session, win_start, win_end, motors_on, height_dm, 84,
                    );
                    let _ = drone.send_to(&pkt, peer);
                }
                if session != 0 && last_video.elapsed() >= Duration::from_millis(66) {
                    last_video = Instant::now();
                    let Some(list) = aus_for_drone.as_ref() else {
                        continue;
                    };
                    let au = &list[au_idx % list.len()];
                    au_idx += 1;
                    vid_fn = vid_fn.wrapping_add(1);
                    for dgram in packetize_video_au(session, vid_fn, &mut vid_seq, au) {
                        let _ = drone.send_to(&dgram, peer);
                    }
                }
            }
            if !active {
                std::thread::sleep(Duration::from_millis(2));
            }
        }
    });

    let log = Arc::new(LogSink::new(&dir));
    let mut cfg = SessionConfig::new(log, Arc::new(NullSticks));
    cfg.ip = "127.0.0.1".into();
    cfg.port = port;
    cfg.dry = false;
    cfg.method = "udp".into();
    // Explicit keyboard source: this harness has no gamepad.
    cfg.settings.input_source = cometa_core::settings::InputSource::Keyboard;

    let rec_path = dir.join("vuelo.hevc");
    let csv_path = dir.join("telemetria.csv");
    let pcap_path = dir.join("captura.pcap");

    let mut session = Session::new(cfg);
    session.start();
    session.set_capture(Some(pcap_path.clone()));
    session.set_telemetry_csv(Some(csv_path.clone()));
    assert!(session.set_record_path(Some(rec_path.clone())));

    // 1. Esperar a control_ready, neutral abierta y racha GPS estable del gate F1.9.
    // La racha son SEGUNDOS reales (no frames), así que se espera con reloj. Se
    // usa una ventana de 2 s: el dron fake de este arnés no sostiene 10 s de
    // tráfico continuo (la ventana SWUDP se llena y deja de ACKear), y eso es una
    // limitación del fake, no del gate. La acumulación de 10 s se prueba en
    // `takeoff_gps_gate_honors_settings` (core), que no depende de la red.
    session.set_gps_gate(12, 2.0);
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(8) {
        let s = session.snapshot();
        if s.control_ready() && !s.awaiting_neutral && s.gps_streak_s >= 2 {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let snap = session.snapshot();
    if !snap.control_ready() || snap.gps_streak_s < 10 {
        for line in session.shared().log.buffer.recent(40) {
            eprintln!("LOG {} {}", line.stamp, line.text);
        }
    }
    assert!(snap.control_ready(), "no llegó a control_ready: {snap:?}");
    assert!(!snap.awaiting_neutral, "la puerta de neutral no abrió");
    assert!(
        snap.gps_streak_s >= 2,
        "el gate F1.9 nunca vio la ventana estable (14 sats): streak={}",
        snap.gps_streak_s
    );

    // 2. Con FFmpeg + libx265 disponibles: verificar decode en vivo + foto nativa + REC + MP4.
    #[cfg(feature = "ffmpeg")]
    if aus.is_some() {
        let t_vid = Instant::now();
        while t_vid.elapsed() < Duration::from_secs(5) {
            if session.snapshot().video_decoded >= 5 {
                break;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        assert!(
            session.snapshot().video_decoded >= 5,
            "FFmpeg no decodificó el stream HEVC en vivo (kept={}, dec={})",
            session.snapshot().video_kept,
            session.snapshot().video_decoded
        );
        let photo = session
            .shared()
            .worker
            .request_photo(Duration::from_secs(2))
            .expect("foto nativa desde el decoder HEVC en vivo");
        assert_eq!((photo.width, photo.height), (640, 360));
        assert_eq!(photo.rgb.len(), 640 * 360 * 3);
    }

    // 3. Despegue -> motores en marcha -> aterrizaje seguro por throttle mínimo.
    // NullSticks representa un Neo sin mando. Solo se autoriza el teclado,
    // con GPS y origen fijado por el simulador, para este intento.
    assert!(session.snapshot().home.is_some_and(|h| h.homepoint_set));
    assert!(!session.request_takeoff(), "faltaba confirmar el teclado");
    assert!(
        !session.request_confirmed_neo_takeoff(true, false),
        "sin muestra de teclado"
    );
    let shared = session.shared();
    shared.keyboard.set_input([0.; 5], false);
    assert!(
        session.request_confirmed_neo_takeoff(true, false),
        "teclado con GPS rechazado: {}",
        session.snapshot().takeoff_refusal
    );
    // Con la ventana llena, el motor revalida el despegue antes de cada nuevo
    // intento. Se da margen para no depender de la carga del CI.
    let t_fly = Instant::now();
    while t_fly.elapsed() < Duration::from_secs(TELEOP_WAIT_S) {
        shared.keyboard.set_input([0.; 5], false);
        if session.snapshot().motors_running() {
            break;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    assert!(saw_autofly.load(Ordering::SeqCst), "no salió AUTO_FLY");
    assert!(
        session.snapshot().motors_running(),
        "OSD no reflejó motores en marcha"
    );

    // Dejar correr CSV (5 Hz -> >=3 muestras en 750 ms) y grabación HEVC.
    std::thread::sleep(Duration::from_millis(750));

    // Aterrizar: debe sostener CH_MIN (364) en throttle y jamás enviar 0x02/0xB3.
    session.request_land();
    let t_land = Instant::now();
    while t_land.elapsed() < Duration::from_secs(8) {
        if min_throttle_seen.load(Ordering::SeqCst) == CH_MIN as usize {
            break;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    if min_throttle_seen.load(Ordering::SeqCst) != CH_MIN as usize {
        for line in session.shared().log.buffer.recent(40) {
            eprintln!("LOG {} {}", line.stamp, line.text);
        }
    }
    let t_state = Instant::now();
    while t_state.elapsed() < Duration::from_secs(8) {
        if session.snapshot().last_sticks[2] == CH_MIN {
            break;
        }
        if min_throttle_seen.load(Ordering::SeqCst) == CH_MIN as usize {
            break;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    assert!(
        session.snapshot().last_sticks[2] == CH_MIN
            || min_throttle_seen.load(Ordering::SeqCst) == CH_MIN as usize,
        "el aterrizaje seguro debe bajar throttle a CH_MIN (364): estado {:?}, cable {}/{} sticks",
        session.snapshot().last_sticks,
        min_throttle_seen.load(Ordering::SeqCst),
        sticks_count.load(Ordering::Relaxed)
    );
    assert!(
        !saw_02b3.load(Ordering::SeqCst),
        "PROHIBIDO: se envió 0x02/0xB3 o NORMAL_LANDING al Neo 1"
    );

    // 4. Parar grabación en caliente y remuxar a .mp4 válido.
    assert!(session.set_record_path(None));
    assert!(session
        .shared()
        .worker
        .wait_rec_closed(Duration::from_secs(3)));

    #[cfg(feature = "ffmpeg")]
    if aus.is_some() {
        assert!(rec_path.metadata().unwrap().len() > 500, "vuelo.hevc vacío");
        let mp4 = cometa_core::decode::remux_to_mp4(&rec_path, 30).expect("remux E2E a MP4");
        let verify = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(&mp4)
            .args(["-f", "null", "-"])
            .output()
            .unwrap();
        assert!(
            verify.status.success(),
            "MP4 E2E inválido: {}",
            String::from_utf8_lossy(&verify.stderr)
        );
    }

    // 5. Cerrar sesión y verificar CSV de telemetría (con replay::load_csv) y captura PCAP.
    session.stop();
    stop.store(true, Ordering::SeqCst);
    let _ = handle.join();

    // Bajo carga el sim puede perder sticks (la ventana de TX se llena); basta con
    // haber visto tráfico de control real: >= 3 sticks y >= 10 ACKs.
    assert!(
        sticks_count.load(Ordering::Relaxed) >= 3,
        "sticks vistos por el sim: {}",
        sticks_count.load(Ordering::Relaxed)
    );
    assert!(
        acks_count.load(Ordering::Relaxed) >= 10,
        "ACKs vistos por el sim: {}",
        acks_count.load(Ordering::Relaxed)
    );

    let series = replay::load_csv(&csv_path);
    assert!(
        series.samples.len() >= 3,
        "CSV de telemetría con pocas muestras: {}",
        series.samples.len()
    );
    assert!(series.samples.iter().any(|s| s.altitude.is_some()));
    assert!(series.samples.iter().any(|s| s.battery.is_some()));

    let pcap_bytes = std::fs::read(&pcap_path).expect("pcap escrito");
    assert!(pcap_bytes.len() > 200);
    assert_eq!(&pcap_bytes[..4], &0xA1B2_C3D4u32.to_le_bytes());

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn neo_uplink_lost_keyboard_packet_needs_neutral_repair_with_live_video() {
    let dir = tmp_dir("keyboard-loss");
    let drone = UdpSocket::bind("127.0.0.1:0").unwrap();
    drone
        .set_read_timeout(Some(Duration::from_millis(5)))
        .unwrap();
    let mut cfg = SessionConfig::new(Arc::new(LogSink::new(&dir)), Arc::new(NullSticks));
    cfg.ip = "127.0.0.1".into();
    cfg.port = drone.local_addr().unwrap().port();
    cfg.dry = false;
    cfg.method = "udp".into();
    cfg.settings.input_source = cometa_core::settings::InputSource::Keyboard;
    let mut session = Session::new(cfg);
    let shared = session.shared();
    session.start();

    let mut peer = None;
    let mut id = 0;
    let mut next = 0u16;
    let mut buffered = std::collections::HashSet::new();
    let mut lost = None;
    let mut repaired = false;
    let mut opposite = false;
    let mut video_acks = 0;
    let mut video_seq = 0;
    let mut frame = 0u8;
    let mut buf = [0; 4096];
    let start = Instant::now();
    let mut beacon = start;
    let mut baseline = None;
    while start.elapsed() < Duration::from_secs(8) && !opposite {
        let snap = session.snapshot();
        if snap.control_ready() && !snap.awaiting_neutral && baseline.is_none() {
            baseline = snap.control_tx.map(|tx| tx.dropped);
        }
        let roll = if baseline.is_none() {
            0.
        } else if lost.is_none() {
            1.
        } else {
            -1.
        };
        shared.keyboard.set([0., 0., roll, 0., 0.]);
        if let Ok((n, from)) = drone.recv_from(&mut buf) {
            let d = &buf[..n];
            match d[6] {
                T_SYN => {
                    if peer.is_none() {
                        id = u16::from_le_bytes([d[2], d[3]]);
                        next = u16::from_le_bytes([d[8], d[9]]).wrapping_add(8);
                        peer = Some(from);
                    }
                    let mut ack = udp_header(9, id, 0, T_SYN).to_vec();
                    ack.push(1);
                    drone.send_to(&ack, from).unwrap();
                }
                T_CMD => {
                    let seq = u16::from_le_bytes([d[4], d[5]]);
                    let sticks = parse_frames(d, true)
                        .iter()
                        .find(|f| (f.cmd_set, f.cmd_id) == (0x01, 0x0a))
                        .and_then(|f| unpack_stick_channels(&f.payload));
                    if lost.is_none() && sticks.is_some_and(|c| c[0] > CH_CENTER) {
                        lost = Some(seq);
                        continue;
                    }
                    if lost == Some(seq) {
                        assert_eq!(sticks, Some([CH_CENTER; 4]));
                        repaired = true;
                    } else if repaired && sticks.is_some_and(|c| c[0] < CH_CENTER) {
                        opposite = true;
                    }
                    // Cumulative ACK only. Never advance past the missing packet.
                    if seq.wrapping_sub(next) <= 48 {
                        buffered.insert(seq);
                        while buffered.remove(&next) {
                            next = next.wrapping_add(8);
                        }
                    }
                }
                T_ACK if lost.is_some() && !repaired => video_acks += 1,
                _ => {}
            }
        }
        if let Some(to) = peer.filter(|_| Instant::now() >= beacon) {
            beacon = Instant::now() + Duration::from_millis(25);
            let stat = build_stat_beacon_packet(id, next.wrapping_sub(8), next, false, 0, 90);
            drone.send_to(&stat, to).unwrap();
            frame = frame.wrapping_add(1);
            for packet in packetize_video_au(id, frame, &mut video_seq, &[0, 0, 1, 2, 1, 0x80]) {
                drone.send_to(&packet, to).unwrap();
            }
        }
    }
    let snap = session.snapshot();
    session.stop();
    std::fs::remove_dir_all(&dir).ok();
    assert!(
        lost.is_some(),
        "no right roll sent: stage={:?} neutral={} channels={:?} tx={:?}",
        snap.stage,
        snap.awaiting_neutral,
        snap.last_sticks,
        snap.control_tx
    );
    assert!(video_acks > 0 && snap.video_packets > 0);
    assert!(repaired, "the receiver is still waiting for {lost:?}");
    assert!(opposite, "the fresh left roll did not arrive");
    let tx = snap.control_tx.unwrap();
    assert_eq!(Some(tx.dropped), baseline);
    assert!(!tx.await_release);
}

#[test]
fn e2e_frozen_rx_window_keeps_30hz_video_acks_and_recovers_on_thaw() {
    let dir = tmp_dir("frozen-window");
    let drone = UdpSocket::bind("127.0.0.1:0").unwrap();
    drone.set_nonblocking(true).unwrap();
    let port = drone.local_addr().unwrap().port();

    let stop = Arc::new(AtomicBool::new(false));
    let freeze_window = Arc::new(AtomicBool::new(false));
    let ack_times: Arc<Mutex<Vec<Instant>>> = Arc::new(Mutex::new(Vec::new()));
    let keyframes_seen = Arc::new(AtomicUsize::new(0));
    let sticks_after_thaw = Arc::new(AtomicUsize::new(0));
    let thawed = Arc::new(AtomicBool::new(false));

    let stop2 = stop.clone();
    let freeze2 = freeze_window.clone();
    let ack_times2 = ack_times.clone();
    let kf2 = keyframes_seen.clone();
    let sticks_thaw2 = sticks_after_thaw.clone();
    let thawed2 = thawed.clone();

    let handle = std::thread::spawn(move || {
        let mut buf = [0u8; 65535];
        let mut session = 0u16;
        let mut client: Option<SocketAddr> = None;
        let mut win_start = 0u16;
        let mut win_end = 0u16;
        let mut received_pending_keyframe = false;
        let mut last_beacon = Instant::now() - Duration::from_secs(1);
        let mut last_video = Instant::now() - Duration::from_secs(1);
        let mut vid_seq = 0u16;
        let mut vid_fn = 0u8;
        let fake_vps = [
            0x00, 0x00, 0x00, 0x01, 0x40, 0x01, 0x0C, 0x01, 0xFF, 0xFF, 0x01, 0x60,
        ];

        while !stop2.load(Ordering::Relaxed) {
            let mut active = false;
            while let Ok((n, from)) = drone.recv_from(&mut buf) {
                active = true;
                client = Some(from);
                let d = &buf[..n];
                if d.len() < 8 {
                    continue;
                }
                let packet_session = u16::from_le_bytes([d[2], d[3]]);
                match d[6] {
                    T_SYN => {
                        if n >= 10 && packet_session != session {
                            session = packet_session;
                            win_start = u16::from_le_bytes([d[8], d[9]]);
                            win_end = win_start.wrapping_add(8);
                        }
                        let mut syn_ack = udp_header(9, session, 0, T_SYN).to_vec();
                        syn_ack.push(0x01);
                        let _ = drone.send_to(&syn_ack, from);
                    }
                    T_CMD => {
                        let seq = u16::from_le_bytes([d[4], d[5]]);
                        // This receiver discards packets during the outage
                        // and accepts only the next sequence after recovery.
                        if freeze2.load(Ordering::SeqCst) || seq != win_end {
                            continue;
                        }
                        win_start = seq;
                        win_end = seq.wrapping_add(8);
                        for f in parse_frames(d, true) {
                            if f.cmd_set == 0x18 && f.cmd_id == 0x47 {
                                kf2.fetch_add(1, Ordering::SeqCst);
                                received_pending_keyframe = thawed2.load(Ordering::SeqCst);
                            }
                            if f.cmd_set == 0x01 && f.cmd_id == 0x0A && received_pending_keyframe {
                                sticks_thaw2.fetch_add(1, Ordering::SeqCst);
                            }
                        }
                    }
                    T_ACK => {
                        ack_times2.lock().unwrap().push(Instant::now());
                    }
                    _ => {}
                }
            }
            if let Some(peer) = client {
                if session != 0 && last_beacon.elapsed() >= Duration::from_millis(80) {
                    last_beacon = Instant::now();
                    let pkt = build_stat_beacon_packet(session, win_start, win_end, false, 0, 90);
                    let _ = drone.send_to(&pkt, peer);
                }
                if session != 0 && last_video.elapsed() >= Duration::from_millis(33) {
                    last_video = Instant::now();
                    vid_fn = vid_fn.wrapping_add(1);
                    for dgram in packetize_video_au(session, vid_fn, &mut vid_seq, &fake_vps) {
                        let _ = drone.send_to(&dgram, peer);
                    }
                }
            }
            if !active {
                std::thread::sleep(Duration::from_millis(2));
            }
        }
    });

    let log = Arc::new(LogSink::new(&dir));
    let mut cfg = SessionConfig::new(log, Arc::new(NullSticks));
    cfg.ip = "127.0.0.1".into();
    cfg.port = port;
    cfg.dry = false;
    cfg.method = "udp".into();
    let mut session = Session::new(cfg);
    session.start();

    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(5) && !session.snapshot().control_ready() {
        std::thread::sleep(Duration::from_millis(30));
    }
    assert!(session.snapshot().control_ready());

    // Request a keyframe while the receiver is dropping all uplink commands.
    freeze_window.store(true, Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(120));
    ack_times.lock().unwrap().clear();
    let kf_before = keyframes_seen.load(Ordering::SeqCst);
    session.request_keyframe();
    std::thread::sleep(Duration::from_millis(450));

    assert!(session.snapshot().control_tx.unwrap().dropped > 0);
    let frozen_acks = ack_times.lock().unwrap().clone();
    assert!(
        frozen_acks.len() >= 8,
        "los ACKs type-4 de vídeo se detuvieron con la ventana TX llena: solo {}",
        frozen_acks.len()
    );
    let max_gap_ms = frozen_acks
        .windows(2)
        .map(|w| w[1].duration_since(w[0]).as_secs_f64() * 1000.0)
        .fold(0.0f64, f64::max);
    assert!(
        max_gap_ms < 220.0,
        "bloqueo detectado en el hilo de sesión durante ventana llena: max_gap={max_gap_ms:.1} ms"
    );

    // Wait for in-order delivery of both the pending request and fresh controls.
    thawed.store(true, Ordering::SeqCst);
    freeze_window.store(false, Ordering::SeqCst);
    let t_rec = Instant::now();
    while t_rec.elapsed() < Duration::from_secs(2) {
        if keyframes_seen.load(Ordering::SeqCst) > kf_before
            && sticks_after_thaw.load(Ordering::SeqCst) >= 4
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    assert!(
        keyframes_seen.load(Ordering::SeqCst) > kf_before,
        "el keyframe pendiente no se reenvió al reabrir la ventana RX"
    );
    if sticks_after_thaw.load(Ordering::Relaxed) < 4 {
        for l in session.shared().log.buffer.recent(15) {
            eprintln!("LOG {} {}", l.stamp, l.text);
        }
    }
    assert!(
        sticks_after_thaw.load(Ordering::SeqCst) >= 4,
        "los sticks no se recuperaron tras reabrir la ventana RX: kf={} sticks={} win={:?}",
        keyframes_seen.load(Ordering::SeqCst),
        sticks_after_thaw.load(Ordering::SeqCst),
        session.snapshot().link_age_s
    );

    session.stop();
    stop.store(true, Ordering::SeqCst);
    let _ = handle.join();
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn e2e_drone_session_amnesia_auto_resyncs_and_recovers_control() {
    let dir = tmp_dir("amnesia-resync");
    let drone = UdpSocket::bind("127.0.0.1:0").unwrap();
    drone.set_nonblocking(true).unwrap();
    let port = drone.local_addr().unwrap().port();

    let stop = Arc::new(AtomicBool::new(false));
    let amnesia = Arc::new(AtomicBool::new(false));
    let syn_sessions: Arc<Mutex<Vec<u16>>> = Arc::new(Mutex::new(Vec::new()));
    let sticks_new_session = Arc::new(AtomicUsize::new(0));

    let stop2 = stop.clone();
    let amnesia2 = amnesia.clone();
    let syn_sessions2 = syn_sessions.clone();
    let sticks_new2 = sticks_new_session.clone();

    let handle = std::thread::spawn(move || {
        let mut buf = [0u8; 65535];
        let mut active_session = 0u16;
        let mut first_session: Option<u16> = None;
        let mut client: Option<SocketAddr> = None;
        let mut win_start = 0u16;
        let mut win_end = 0u16;
        let mut last_beacon = Instant::now() - Duration::from_secs(1);

        while !stop2.load(Ordering::Relaxed) {
            let mut got = false;
            while let Ok((n, from)) = drone.recv_from(&mut buf) {
                got = true;
                client = Some(from);
                let d = &buf[..n];
                if d.len() < 8 {
                    continue;
                }
                let sess = u16::from_le_bytes([d[2], d[3]]);
                match d[6] {
                    T_SYN => {
                        // Si está en amnesia, ignora los keepalives HELLO de la sesión vieja
                        // y solo acepta un SYN con un ID de sesión NUEVO (resync).
                        if amnesia2.load(Ordering::SeqCst) && Some(sess) == first_session {
                            continue;
                        }
                        if first_session.is_none() {
                            first_session = Some(sess);
                        }
                        if active_session != sess {
                            active_session = sess;
                            syn_sessions2.lock().unwrap().push(sess);
                            amnesia2.store(false, Ordering::SeqCst);
                        }
                        if n >= 10 {
                            win_start = u16::from_le_bytes([d[8], d[9]]);
                            win_end = win_start.wrapping_add(8);
                        }
                        let mut syn_ack = udp_header(9, sess, 0, T_SYN).to_vec();
                        syn_ack.push(0x01);
                        let _ = drone.send_to(&syn_ack, from);
                    }
                    T_CMD => {
                        if amnesia2.load(Ordering::SeqCst) || sess != active_session {
                            continue;
                        }
                        let seq = u16::from_le_bytes([d[4], d[5]]);
                        win_start = seq;
                        win_end = win_start.wrapping_add(8);
                        for f in parse_frames(d, true) {
                            if f.cmd_set == 0x01 && f.cmd_id == 0x0A && Some(sess) != first_session
                            {
                                sticks_new2.fetch_add(1, Ordering::SeqCst);
                            }
                        }
                    }
                    _ => {}
                }
            }
            if let Some(peer) = client {
                if active_session != 0
                    && !amnesia2.load(Ordering::SeqCst)
                    && last_beacon.elapsed() >= Duration::from_millis(80)
                {
                    last_beacon = Instant::now();
                    let pkt =
                        build_stat_beacon_packet(active_session, win_start, win_end, false, 0, 88);
                    let _ = drone.send_to(&pkt, peer);
                }
            }
            if !got {
                std::thread::sleep(Duration::from_millis(2));
            }
        }
    });

    let log = Arc::new(LogSink::new(&dir));
    let mut cfg = SessionConfig::new(log, Arc::new(NullSticks));
    cfg.ip = "127.0.0.1".into();
    cfg.port = port;
    cfg.dry = false;
    cfg.method = "udp".into();
    let mut session = Session::new(cfg);
    session.start();

    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(5) && !session.snapshot().control_ready() {
        std::thread::sleep(Duration::from_millis(30));
    }
    assert!(session.snapshot().control_ready());
    assert_eq!(syn_sessions.lock().unwrap().len(), 1);

    // Simular corte Wi-Fi / amnesia de sesión en el Neo: deja de responder a la sesión vieja.
    // Tras RESYNC_AFTER_S (6 s), Session debe lanzar resync con nuevo session_id y recuperar sticks.
    amnesia.store(true, Ordering::SeqCst);
    let t_wait = Instant::now();
    while t_wait.elapsed() < Duration::from_secs(10) {
        if sticks_new_session.load(Ordering::SeqCst) >= 3 && session.snapshot().control_ready() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let seen_sessions = syn_sessions.lock().unwrap().clone();
    assert!(
        seen_sessions.len() >= 2 && seen_sessions[0] != seen_sessions[1],
        "no hubo auto-resync con nuevo session_id: {seen_sessions:?}"
    );
    assert!(
        sticks_new_session.load(Ordering::SeqCst) >= 1,
        "no se reanudaron los sticks en la nueva sesión"
    );
    assert!(session.snapshot().control_ready());

    session.stop();
    stop.store(true, Ordering::SeqCst);
    let _ = handle.join();
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn e2e_media_list_query_state_proceed_reply_release_flow() {
    let dir = tmp_dir("media-flow");
    let drone = UdpSocket::bind("127.0.0.1:0").unwrap();
    drone.set_nonblocking(true).unwrap();
    let port = drone.local_addr().unwrap().port();

    let stop = Arc::new(AtomicBool::new(false));
    let saw_proceed = Arc::new(AtomicBool::new(false));
    let saw_release = Arc::new(AtomicBool::new(false));

    let stop2 = stop.clone();
    let saw_proceed2 = saw_proceed.clone();
    let saw_release2 = saw_release.clone();

    let handle = std::thread::spawn(move || {
        let mut buf = [0u8; 65535];
        let mut session = 0u16;
        let mut client: Option<SocketAddr> = None;
        let mut win_start = 0u16;
        let mut win_end = 0u16;
        let mut last_beacon = Instant::now() - Duration::from_secs(1);

        while !stop2.load(Ordering::Relaxed) {
            let mut got = false;
            while let Ok((n, from)) = drone.recv_from(&mut buf) {
                got = true;
                client = Some(from);
                let d = &buf[..n];
                if d.len() < 8 {
                    continue;
                }
                session = u16::from_le_bytes([d[2], d[3]]);
                match d[6] {
                    T_SYN => {
                        if n >= 10 {
                            win_start = u16::from_le_bytes([d[8], d[9]]);
                            win_end = win_start.wrapping_add(8);
                        }
                        let mut syn_ack = udp_header(9, session, 0, T_SYN).to_vec();
                        syn_ack.push(0x01);
                        let _ = drone.send_to(&syn_ack, from);
                    }
                    T_CMD => {
                        let seq = u16::from_le_bytes([d[4], d[5]]);
                        win_start = seq;
                        win_end = win_start.wrapping_add(8);
                        let mut stat_hdr = [0u8; 26];
                        stat_hdr[16..18].copy_from_slice(&win_start.to_le_bytes());
                        stat_hdr[18..20].copy_from_slice(&win_end.to_le_bytes());
                        // El dron real confirma cada envío: sin este STAT, la ventana
                        // RX del cliente (48) se llena de INIT/cámara y tira comandos.
                        let mut stat = udp_header(34, session, 0x40, T_STAT).to_vec();
                        stat.extend_from_slice(&stat_hdr);
                        let _ = drone.send_to(&stat, from);

                        for f in parse_frames(d, true) {
                            if f.cmd_set == 0x00 && f.cmd_id == 0x26 {
                                // 1. Responder con SUB_STATE (0x4A 0x03).
                                let mut state = vec![0x4A, 0x03, 0x0A, 0x00];
                                state.extend_from_slice(&f.seq.to_le_bytes());
                                state.extend_from_slice(&[0, 0, 0, 0]);
                                let fr =
                                    DumlPacket::new(0x01, 0x02, f.seq, 0x40, 0x00, 0x27, state)
                                        .encode()
                                        .unwrap();
                                let mut body = stat_hdr.to_vec();
                                body.extend_from_slice(&fr);
                                let mut pkt =
                                    udp_header((8 + body.len()) as u16, session, 0x42, T_STAT)
                                        .to_vec();
                                pkt.extend_from_slice(&body);
                                let _ = drone.send_to(&pkt, from);
                            } else if f.cmd_set == 0x00 && f.cmd_id == 0x27 {
                                if let Some((sub, qseq)) = media::envelope_subtype(&f.payload) {
                                    if sub == SUB_PROCEED {
                                        saw_proceed2.store(true, Ordering::SeqCst);
                                        // 2. Enviar 2 registros (MP4 + JPG) en 2 chunks desordenados.
                                        let stride = 94usize;
                                        let mut blob = vec![0u8; 8];
                                        for (i, dur) in [(7u32, 12u16), (8u32, 0u16)] {
                                            let mut rec = vec![0u8; stride];
                                            rec[4..8].copy_from_slice(&(4096 * i).to_le_bytes());
                                            rec[8..12].copy_from_slice(
                                                &((100u32 << 16) | i).to_le_bytes(),
                                            );
                                            rec[12..14].copy_from_slice(&dur.to_le_bytes());
                                            blob.extend_from_slice(&rec);
                                        }
                                        let total = blob.len() as u32;
                                        let split = 100usize;
                                        // Chunk 1 (final) primero, luego Chunk 0 (no final).
                                        let mut c1 = vec![0u8; 10];
                                        c1[0] = 0x4A;
                                        c1[1] = 0x01;
                                        let len1 = (10 + blob.len() - split) as u16 | 0x1000;
                                        c1[2..4].copy_from_slice(&len1.to_le_bytes());
                                        c1[4..6].copy_from_slice(&qseq.to_le_bytes());
                                        c1[6..10].copy_from_slice(&1u32.to_le_bytes());
                                        c1.extend_from_slice(&blob[split..]);

                                        let mut c0 = vec![0u8; 18];
                                        c0[0] = 0x4A;
                                        c0[1] = 0x01;
                                        let len0 = (18 + split) as u16;
                                        c0[2..4].copy_from_slice(&len0.to_le_bytes());
                                        c0[4..6].copy_from_slice(&qseq.to_le_bytes());
                                        c0[6..10].copy_from_slice(&0u32.to_le_bytes());
                                        c0[10..14].copy_from_slice(&2u32.to_le_bytes());
                                        c0[14..18].copy_from_slice(&total.to_le_bytes());
                                        c0.extend_from_slice(&blob[..split]);

                                        // Enviar c0 primero y c1 (con flag FINAL) segundo para cerrar al tener ambos.
                                        for chunk_payload in [c0, c1] {
                                            let fr = DumlPacket::new(
                                                0x01,
                                                0x02,
                                                qseq,
                                                0x40,
                                                0x00,
                                                0x27,
                                                chunk_payload,
                                            )
                                            .encode()
                                            .unwrap();
                                            let mut body = stat_hdr.to_vec();
                                            body.extend_from_slice(&fr);
                                            let mut pkt = udp_header(
                                                (8 + body.len()) as u16,
                                                session,
                                                0x43,
                                                T_STAT,
                                            )
                                            .to_vec();
                                            pkt.extend_from_slice(&body);
                                            let _ = drone.send_to(&pkt, from);
                                        }
                                    } else if sub == SUB_RELEASE {
                                        saw_release2.store(true, Ordering::SeqCst);
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            if let Some(peer) = client {
                if session != 0 && last_beacon.elapsed() >= Duration::from_millis(80) {
                    last_beacon = Instant::now();
                    let pkt = build_stat_beacon_packet(session, win_start, win_end, false, 0, 92);
                    let _ = drone.send_to(&pkt, peer);
                }
            }
            if !got {
                std::thread::sleep(Duration::from_millis(2));
            }
        }
    });

    let log = Arc::new(LogSink::new(&dir));
    let mut cfg = SessionConfig::new(log, Arc::new(NullSticks));
    cfg.ip = "127.0.0.1".into();
    cfg.port = port;
    cfg.dry = true;
    cfg.method = "udp".into();
    let mut session = Session::new(cfg);
    session.start();

    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(5) && !session.snapshot().control_ready() {
        std::thread::sleep(Duration::from_millis(30));
    }
    assert!(
        session.snapshot().control_ready(),
        "dron falso listo antes de pedir medios"
    );

    // La consulta de medios es non-critical: en un runner cargado la ventana de TX
    // puede estar llena y el envío cae; reintentar antes de dar por rota la prueba.
    let mut files = None;
    let mut last_err = String::new();
    for _ in 0..3 {
        match session.request_media_list(Duration::from_secs(3)) {
            Ok(f) => {
                files = Some(f);
                break;
            }
            Err(e) => last_err = e,
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    let files = match files {
        Some(f) => f,
        None => {
            for l in session.shared().log.buffer.recent(20) {
                eprintln!("LOG {} {}", l.stamp, l.text);
            }
            panic!("lista de medios E2E: {last_err}");
        }
    };
    assert_eq!(files.len(), 2);
    assert_eq!(files[0].name(), "DJI_100_0007.MP4");
    assert!(files[0].is_video());
    assert_eq!(files[1].name(), "DJI_100_0008.JPG");
    assert!(!files[1].is_video());
    assert!(saw_proceed.load(Ordering::SeqCst));

    // Dar un tick para que llegue el SUB_RELEASE enviado al cerrar la transferencia.
    let t_rel = Instant::now();
    while t_rel.elapsed() < Duration::from_millis(500) && !saw_release.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        saw_release.load(Ordering::SeqCst),
        "debe liberar siempre el slot de medios con SUB_RELEASE"
    );

    session.stop();
    stop.store(true, Ordering::SeqCst);
    let _ = handle.join();
    std::fs::remove_dir_all(&dir).ok();
}
