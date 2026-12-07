//! Pruebas E2E a nivel de proceso del binario real `cometa`:
//!   - Flags CLI (--version, --help, flag inválido -> código 2, --headless sin ruta -> código 2)
//!   - --selftest (UDP + vídeo + fuentes + rutas -> código 0)
//!   - Bloqueo de instancia única entre dos procesos reales (el 2.º sale con código 3)
//!   - Modo --headless --no-wifi --dry contra un Neo UDP simulado (handshake completo + log sin PSK).

use std::net::{SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use cometa_core::duml::DumlPacket;
use cometa_core::swudp::{udp_header, T_CMD, T_STAT, T_SYN};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_cometa")
}

fn tmp_home(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "cometa-bin-e2e-{tag}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn cli_version_help_and_error_exit_codes() {
    let ver = Command::new(bin()).arg("--version").output().unwrap();
    assert!(ver.status.success());
    let ver_txt = String::from_utf8_lossy(&ver.stdout);
    assert!(ver_txt.contains("Cometa 0.1.0"), "stdout={ver_txt}");

    let help = Command::new(bin()).arg("--help").output().unwrap();
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("--selftest"));

    let bad = Command::new(bin())
        .arg("--bandera-inexistente")
        .output()
        .unwrap();
    assert_eq!(bad.status.code(), Some(2));

    let home = tmp_home("headless-missing");
    let no_route = Command::new(bin())
        .env("COMETA_HOME", &home)
        .arg("--headless")
        .output()
        .unwrap();
    assert_eq!(no_route.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&no_route.stderr).contains("--headless"));
    std::fs::remove_dir_all(&home).ok();
}

#[test]
fn cli_selftest_succeeds() {
    let home = tmp_home("selftest");
    let out = Command::new(bin())
        .env("COMETA_HOME", &home)
        .arg("--selftest")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "selftest falló: {stdout}");
    assert!(stdout.contains("[selftest] UDP: udp ok"), "stdout={stdout}");
    assert!(stdout.contains("[selftest] OK"), "stdout={stdout}");
    std::fs::remove_dir_all(&home).ok();
}

#[test]
fn single_instance_lock_rejects_second_process_with_exit_code_3() {
    let home = tmp_home("lock");
    let drone = UdpSocket::bind("127.0.0.1:0").unwrap();
    let port = drone.local_addr().unwrap().port();

    // El primer proceso mantiene el lock mientras espera SYN del dron falso.
    let mut first = Command::new(bin())
        .env("COMETA_HOME", &home)
        .args([
            "--headless",
            "--no-wifi",
            "--dry",
            "--ip",
            "127.0.0.1",
            "--port",
            &port.to_string(),
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    let lock_file = home.join("cometa.lock");
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(3) && !lock_file.exists() {
        std::thread::sleep(Duration::from_millis(25));
    }
    std::thread::sleep(Duration::from_millis(120));

    // Un segundo proceso sobre el mismo COMETA_HOME debe salir de inmediato con código 3.
    let second = Command::new(bin())
        .env("COMETA_HOME", &home)
        .args(["--headless", "--no-wifi", "--dry"])
        .output()
        .unwrap();
    let stderr2 = String::from_utf8_lossy(&second.stderr);

    let _ = first.kill();
    let _ = first.wait();

    assert_eq!(
        second.status.code(),
        Some(3),
        "el 2.º proceso debía devolver código 3: stderr={stderr2}"
    );
    assert!(
        stderr2.contains("Cometa ya está abierta"),
        "stderr={stderr2}"
    );
    std::fs::remove_dir_all(&home).ok();
}

#[test]
fn headless_udp_completes_live_handshake_and_never_leaks_psk_in_log() {
    let home = tmp_home("headless-live");
    let drone = UdpSocket::bind("127.0.0.1:0").unwrap();
    drone.set_nonblocking(true).unwrap();
    let port = drone.local_addr().unwrap().port();

    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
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
                            win_end = win_start.wrapping_add(64);
                        }
                        let mut syn_ack = udp_header(9, session, 0, T_SYN).to_vec();
                        syn_ack.push(0x01);
                        let _ = drone.send_to(&syn_ack, from);
                    }
                    T_CMD => {
                        let seq = u16::from_le_bytes([d[4], d[5]]);
                        win_start = seq.wrapping_add(8);
                        win_end = win_start.wrapping_add(64);
                    }
                    _ => {}
                }
            }
            if let Some(peer) = client {
                if session != 0 && last_beacon.elapsed() >= Duration::from_millis(80) {
                    last_beacon = Instant::now();
                    let mut bp = [0u8; 55];
                    bp[1] = 0x04;
                    bp[2] = 0x02;
                    bp[4..24].copy_from_slice(b"1581F6Z9C248A0099999");
                    bp[24..27].copy_from_slice(&[4, 4, 4]);
                    bp[51] = 0x04;
                    let beacon = DumlPacket::new(0xE9, 0xEE, 0x0074, 0x00, 0x51, 0x13, bp.to_vec())
                        .encode()
                        .unwrap();
                    let mut op = [0u8; 39];
                    op[32..36].copy_from_slice(&0x02u32.to_le_bytes());
                    op[36] = 12;
                    let osd = DumlPacket::new(0x03, 0x02, 0x0100, 0x00, 0x03, 0x43, op.to_vec())
                        .encode()
                        .unwrap();
                    let mut stat_hdr = [0u8; 26];
                    stat_hdr[16..18].copy_from_slice(&win_start.to_le_bytes());
                    stat_hdr[18..20].copy_from_slice(&win_end.to_le_bytes());
                    let mut body = stat_hdr.to_vec();
                    body.extend_from_slice(&beacon);
                    body.extend_from_slice(&osd);
                    let mut pkt =
                        udp_header((8 + body.len()) as u16, session, 0x40, T_STAT).to_vec();
                    pkt.extend_from_slice(&body);
                    let _ = drone.send_to(&pkt, peer);
                }
            }
            if !got {
                std::thread::sleep(Duration::from_millis(2));
            }
        }
    });

    // Pasamos también --psk con un secreto centinela para verificar que argv NUNCA se vuelca a cometa.log.
    let secret_psk = "SUPER_SECRET_PSK_DO_NOT_LOG_98765";
    let mut child = Command::new(bin())
        .env("COMETA_HOME", &home)
        .args([
            "--headless",
            "--no-wifi",
            "--dry",
            "--psk",
            secret_psk,
            "--ip",
            "127.0.0.1",
            "--port",
            &port.to_string(),
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();

    let log_file = home.join("cometa.log");
    let t0 = Instant::now();
    let mut reached_live = false;
    while t0.elapsed() < Duration::from_secs(6) {
        if let Ok(text) = std::fs::read_to_string(&log_file) {
            if text.contains("[udp] SYN ACK OK")
                && text.contains("[wlm] enlace granted")
                && text.contains("[tel] primer OSD")
            {
                reached_live = true;
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    let _ = child.kill();
    let _ = child.wait();
    stop.store(true, Ordering::SeqCst);
    let _ = handle.join();

    let log_text = std::fs::read_to_string(&log_file).unwrap_or_default();
    assert!(
        reached_live,
        "cometa --headless no alcanzó sesión viva: log=\n{log_text}"
    );
    assert!(
        !log_text.contains(secret_psk),
        "FUGA DE SECRETO: la PSK apareció en cometa.log"
    );
    assert!(
        !log_text.contains("1581F6Z9C248A0099999"),
        "FUGA DE PRIVACIDAD: el serial completo apareció en cometa.log"
    );
    std::fs::remove_dir_all(&home).ok();
}
