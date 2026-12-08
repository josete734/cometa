//! Probe UDP pasivo: escucha 30 s el tráfico DUML del dron en la Wi-Fi y hace
//! dump de los tipos de frame que llegan. Diagnosis del "no llega serial".
//! Uso: udp_probe.exe [segundos] [ip_local]

use cometa_core::duml;
use std::collections::{BTreeMap, HashMap};
use std::net::UdpSocket;
use std::time::{Duration, Instant};

fn main() {
    let secs: u64 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(30);
    let local_ip = std::env::args()
        .nth(2)
        .unwrap_or_else(|| "192.168.2.128".into());
    let sock = UdpSocket::bind((local_ip.as_str(), 0)).expect("bind en la ip local");
    sock.set_read_timeout(Some(Duration::from_millis(200)))
        .unwrap();
    println!(
        "bound {} (pasivo, sin sesión: solo escucha)",
        sock.local_addr().unwrap()
    );

    let t0 = Instant::now();
    let mut buf = [0u8; 65536];
    let mut n_pkts = 0usize;
    let mut n_frames = 0usize;
    let mut seen: BTreeMap<(u8, u8, u8, u8), usize> = BTreeMap::new();
    type FrameDump = HashMap<(u8, u8, u8, u8), (usize, Vec<u8>)>;
    let mut dump_first: FrameDump = HashMap::new();
    while t0.elapsed() < Duration::from_secs(secs) {
        match sock.recv(&mut buf) {
            Ok(n) => {
                n_pkts += 1;
                for f in duml::parse_frames(&buf[..n], true) {
                    let key = (f.sender, f.receiver, f.cmd_set, f.cmd_id);
                    *seen.entry(key).or_insert(0) += 1;
                    n_frames += 1;
                    dump_first
                        .entry(key)
                        .or_insert_with(|| (f.cmd_type as usize, f.payload.clone()));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(e) => {
                eprintln!("recv: {e}");
                break;
            }
        }
    }
    println!("paquetes UDP: {n_pkts} · frames DUML válidos: {n_frames}");
    for (k, c) in &seen {
        let (ct, p) = &dump_first[k];
        let head: Vec<String> = p.iter().take(24).map(|b| format!("{b:02x}")).collect();
        println!(
            "{:02x}->{:02x} {:#04x}/{:#04x} tipo={:#04x}: x{} · {} B · {:?}",
            k.0,
            k.1,
            k.2,
            k.3,
            ct,
            c,
            p.len(),
            head
        );
    }
}
