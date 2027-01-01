//! Transporte fiable DJI SWUDP sobre 192.168.2.1:9003.
//!
//! Port de `ally_neo/udp.py` (Cometa 1.7.2), formato verificado en vivo contra el DJI Neo 1:
//!   Cabecera común de 8 B LE:
//!     [0:2]  length | 0x8000
//!     [2:4]  session_id (aleatoria por conexión, 0x1000..0xFFFE)
//!     [4:6]  seq        (paso +8 mod 65536 en tipos 0x02/0x03/0x05; 0 en 0x00/0x01/0x04)
//!     [6]    ptype      (0x00 SYN, 0x01 STAT/Telem, 0x02 Video, 0x03 Data, 0x04 ACK, 0x05 Cmd)
//!     [7]    XOR(bytes[0:7])
//!
//! A diferencia del original (callback `on_packet` dentro de `pump`), aquí los datagramas
//! recibidos quedan en una cola interna (`pop_rx`) que el hilo de sesión drena tras cada
//! llamada: mismo hilo, sin locks, y el `send(critical)` puede bombear sin reentrancia.

use std::collections::{HashMap, VecDeque};
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rand::RngExt;
use socket2::{Domain, Protocol, Socket, Type};

pub const DRONE_IP: &str = "192.168.2.1";
pub const DRONE_PORT: u16 = 9003;

pub const T_SYN: u8 = 0x00;
pub const T_STAT: u8 = 0x01;
pub const T_VIDEO: u8 = 0x02;
pub const T_DATA: u8 = 0x03;
pub const T_ACK: u8 = 0x04;
pub const T_CMD: u8 = 0x05;
pub const T_ACK_ALT: u8 = 0x06;

/// Cola SYN de 38 B capturada (tamaños de ventana y MTU 1472).
const HELLO_TAIL: &str =
    "64006400c005140000640000019001c005140000640014006400c00514000064000101040102";
pub const HELLO_CAPTURED: &str =
    "30804d6e00000093687264006400c005140000640000019001c005140000640014006400c00514000064000101040102";

/// First repair under pressure or the next gap in a burst of losses.
const RTX_FAST_S: f64 = 0.05;

fn hex_bytes(h: &str) -> Vec<u8> {
    (0..h.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap())
        .collect()
}

/// Cabecera SWUDP de 8 B con checksum XOR en el byte 7.
pub fn udp_header(length: u16, session: u16, seq: u16, ptype: u8) -> [u8; 8] {
    let mut h = [0u8; 8];
    h[0] = (length & 0xFF) as u8;
    h[1] = 0x80 | ((length >> 8) & 0x7F) as u8;
    h[2] = (session & 0xFF) as u8;
    h[3] = (session >> 8) as u8;
    h[4] = (seq & 0xFF) as u8;
    h[5] = (seq >> 8) as u8;
    h[6] = ptype;
    h[7] = h[..7].iter().fold(0u8, |x, b| x ^ b);
    h
}

/// Type-0 SYN/HELLO (48 B). `seed` siembra el espacio de seq fiable (múltiplo de 8).
pub fn hello(session: u16, seed: u16) -> Vec<u8> {
    let mut out = udp_header(48, session, 0, T_SYN).to_vec();
    out.extend_from_slice(&seed.to_le_bytes());
    out.extend_from_slice(&hex_bytes(HELLO_TAIL));
    out
}

/// Type-5 de subida fiable: cabecera SWUDP de 20 B + trama DUML.
pub fn type5(session: u16, seq: u16, window_start: u16, counter: u8, duml: &[u8]) -> Vec<u8> {
    let length = 0x14 + duml.len() as u16;
    let mut out = udp_header(length, session, seq, T_CMD).to_vec();
    let mut fc = [0u8; 12];
    fc[0..2].copy_from_slice(&window_start.to_le_bytes());
    fc[2..4].copy_from_slice(&seq.to_le_bytes());
    fc[8] = counter;
    fc[9] = 0x01;
    out.extend_from_slice(&fc);
    out.extend_from_slice(duml);
    out
}

/// Type-4 ACK de bajada (~30 Hz). Sin él, el Neo corta el vídeo a los ~460 ms.
pub fn type4(session: u16, vid_seq: u16, tel_seq: u16) -> Vec<u8> {
    fn win(v: u16) -> [u8; 8] {
        let mut b = [0u8; 8];
        b[0..2].copy_from_slice(&v.to_le_bytes());
        b[2..4].copy_from_slice(&v.to_le_bytes());
        b
    }
    let mut out = udp_header(34, session, 0, T_ACK).to_vec();
    out.extend_from_slice(&win(vid_seq));
    out.extend_from_slice(&win(vid_seq));
    out.extend_from_slice(&win(tel_seq));
    out.extend_from_slice(&[0, 0]);
    out
}

#[derive(Debug, Clone)]
pub struct SwudpPacket {
    pub length: u16,
    pub session: u16,
    pub seq: u16,
    pub ptype: u8,
    pub payload: Vec<u8>,
}

/// Valida y parsea un datagrama SWUDP entrante (len + bit15 + checksum XOR).
pub fn parse_datagram(data: &[u8]) -> Option<SwudpPacket> {
    let length = checked_length(data)?;
    Some(SwudpPacket {
        length,
        session: data[2] as u16 | ((data[3] as u16) << 8),
        seq: data[4] as u16 | ((data[5] as u16) << 8),
        ptype: data[6],
        payload: data[8..length as usize].to_vec(),
    })
}

// Validate high-rate video in place, without allocating a second copy.
fn checked_length(data: &[u8]) -> Option<u16> {
    if data.len() < 8 || data[1] & 0x80 == 0 {
        return None;
    }
    let length = data[0] as u16 | (((data[1] & 0x7F) as u16) << 8);
    if length < 8 || length as usize > data.len() {
        return None;
    }
    let x = data[..7].iter().fold(0u8, |x, b| x ^ b);
    if x != data[7] {
        return None;
    }
    Some(length)
}

/// True para los SYN ACK del Neo 1 (9 B: 09 80 ...) y del Neo 2 (15 B: 0f 80 ...).
pub fn is_syn_ack(datagram: &[u8]) -> bool {
    match parse_datagram(datagram) {
        Some(pkt) => pkt.ptype == T_SYN && !pkt.payload.is_empty() && pkt.payload[0] == 0x01,
        None => false,
    }
}

/// Ventana RX type-5 del dron `(start, end/drone_next)` desde un STAT type-1.
pub fn stat_rx_window(datagram: &[u8]) -> Option<(u16, u16)> {
    if datagram.len() < 0x1C || datagram[6] != T_STAT {
        return None;
    }
    Some((
        u16::from_le_bytes([datagram[0x18], datagram[0x19]]),
        u16::from_le_bytes([datagram[0x1A], datagram[0x1B]]),
    ))
}

struct Retained {
    seq: u16,
    packet: Vec<u8>,
    neutralized: bool,
}

/// Lo único que el transporte puede volver a enviar para una secuencia.
enum Retry<'a> {
    Original,
    NeutralSticks(&'a [u8]),
    Keepalive(&'a [u8]),
}

/// Sesión SWUDP fiable con ventana de 16 bits segura ante wrap.
/// Un solo hilo dueño (el de sesión); la UI habla con la sesión, no con el Link.
pub struct Link {
    pub addr: SocketAddr,
    pub bind_ip: Option<String>,
    pub session: u16,
    pub seed: u16,
    pub seq: u16,
    pub ctr: u8,
    pub send_start: u16,
    pub drone_next: u16,
    /// FIFO para que la poda tire lo más viejo incluso con wrap de seq de 16 bits.
    sent: VecDeque<Retained>,
    sock: Option<UdpSocket>,
    rx_queue: VecDeque<Vec<u8>>,
    /// The session reads hundreds of times a second: clearing 64 KB each time shows.
    rx_buf: Box<[u8]>,

    pub rx_window: Option<(u16, u16)>,
    pub tx_packets: u64,
    pub rx_packets: u64,
    pub tx_bytes: u64,
    pub rx_bytes: u64,
    pub dropped_tx: u64,
    pub retransmits: u64,
    pub(crate) neutral_retries: u64,
    pub hellos: u64,
    pub tx_errors: u64,
    pub rx_errors: u64,
    /// WSAECONNRESET (10054): en Windows un ICMP "port unreachable" de un envío
    /// anterior aflora en el siguiente recvfrom; no es un error de envío.
    pub rx_resets: u64,
    pub last_rx_at: Option<Instant>,
    /// Last forward movement of this session's uplink window, independent of video.
    pub(crate) progress_at: Option<Instant>,
    ack_video: u16,
    ack_telemetry: u16,
    pub stat_windows: u64,
    pub rx_types: HashMap<u8, u64>,
    pub stat_len_last: usize,
    pub stat_len_max: usize,
    pub stat_gap_max: f64,
    stat_at: Option<Instant>,
    recovery_end: Option<u16>,

    next_seen: Option<u16>,
    next_since: Option<Instant>,
    rtx_chain: bool,
    rtx_fast: bool,
    pub capture: Option<PcapWriter>,
    /// Motivo por el que la captura se apagó sola; el lazo lo loguea una vez.
    pub capture_error: String,
    local_addr: SocketAddr,
}

impl Link {
    pub const WINDOW: u16 = 48;
    pub const MAX_UNACKED: usize = 256;

    pub fn new(
        ip: &str,
        port: u16,
        session: Option<u16>,
        seed: Option<u16>,
        bind_ip: Option<String>,
    ) -> Self {
        let mut rng = rand::rng();
        let session = session.unwrap_or_else(|| rng.random_range(0x1000..0xFFFE));
        let raw_seed = seed.unwrap_or_else(|| rng.random_range(0x1000..0xF000));
        let seed = raw_seed & 0xFFF8;
        let addr = SocketAddr::new(
            ip.parse()
                .unwrap_or(IpAddr::V4(Ipv4Addr::new(192, 168, 2, 1))),
            port,
        );
        Self {
            addr,
            bind_ip,
            session,
            seed,
            seq: seed.wrapping_add(8),
            ctr: 1,
            send_start: seed,
            drone_next: seed,
            sent: VecDeque::new(),
            sock: None,
            rx_queue: VecDeque::new(),
            rx_buf: vec![0; 65535].into(),
            rx_window: None,
            tx_packets: 0,
            rx_packets: 0,
            tx_bytes: 0,
            rx_bytes: 0,
            dropped_tx: 0,
            retransmits: 0,
            neutral_retries: 0,
            hellos: 0,
            tx_errors: 0,
            rx_errors: 0,
            rx_resets: 0,
            last_rx_at: None,
            progress_at: None,
            ack_video: 0,
            ack_telemetry: 0,
            stat_windows: 0,
            rx_types: HashMap::new(),
            stat_len_last: 0,
            stat_len_max: 0,
            stat_gap_max: 0.0,
            stat_at: None,
            recovery_end: None,
            next_seen: None,
            next_since: None,
            rtx_chain: false,
            rtx_fast: false,
            capture: None,
            capture_error: String::new(),
            local_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0),
        }
    }

    /// Abre el socket UDP, sube SO_RCVBUF y espera el SYN ACK del dron.
    /// `cancel`: desconectar durante el SYN (AP frío, hasta 5 s) sale en <50 ms.
    pub fn open(&mut self, tries: u32, try_wait: Duration, cancel: &AtomicBool) -> bool {
        self.close();
        crate::logbuf::debug(
            "swudp",
            &format!("open_start tries={tries} wait_ms={}", try_wait.as_millis()),
        );
        let sock = match Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP)) {
            Ok(s) => s,
            Err(_) => return false,
        };
        // 16 MB en Windows; escalera descendente para macOS (kern.ipc.maxsockbuf ~7 MB devuelve ENOBUFS).
        set_best_recv_buffer(&sock);
        // Fijar la IP de origen a la subred del dron evita que una VPN u otra NIC se lleve el tráfico.
        let bind_addr = self
            .bind_ip
            .as_ref()
            .and_then(|ip| ip.parse::<IpAddr>().ok())
            .map(|ip| SocketAddr::new(ip, 0))
            .unwrap_or_else(|| SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0));
        if sock.bind(&bind_addr.into()).is_err() {
            // La IP de la subred puede no estar asignada aún: mejor 0.0.0.0 que abortar.
            let any = SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0);
            if sock.bind(&any.into()).is_err() {
                return false;
            }
            self.bind_ip = None;
        }
        let _ = sock.set_nonblocking(true);
        let sock: UdpSocket = sock.into();
        self.local_addr = sock.local_addr().unwrap_or(bind_addr);
        self.sock = Some(sock);

        let mut buf = vec![0u8; 4096];
        for _ in 0..tries {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            if self.send_raw(&hello(self.session, self.seed)).is_err() {
                self.tx_errors += 1;
                std::thread::sleep(try_wait);
                continue;
            }
            self.hellos += 1;
            let t0 = Instant::now();
            while t0.elapsed() < try_wait {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                match self.sock.as_ref().unwrap().recv_from(&mut buf) {
                    Ok((n, from)) => {
                        if from.ip() == self.addr.ip()
                            && is_syn_ack(&buf[..n])
                            && buf[2..4] == self.session.to_le_bytes()
                        {
                            self.cap(&buf[..n], false);
                            self.last_rx_at = Some(Instant::now());
                            crate::logbuf::info(
                                "swudp",
                                &format!(
                                    "syn_ack session=0x{:04x} hellos={}",
                                    self.session, self.hellos
                                ),
                            );
                            return true;
                        }
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(1));
                    }
                    Err(e) if e.kind() == io::ErrorKind::ConnectionReset => continue,
                    Err(_) => break,
                }
            }
        }
        crate::logbuf::warn(
            "swudp",
            &format!(
                "open_failed hellos={} tx_errors={}",
                self.hellos, self.tx_errors
            ),
        );
        self.close();
        false
    }

    /// Re-handshake con sesión/seed nuevos tras el dron tirar la nuestra.
    /// Mantiene los contadores de tráfico; reinicia la ventana fiable.
    pub fn resync(&mut self, tries: u32, try_wait: Duration, cancel: &AtomicBool) -> bool {
        crate::logbuf::info("swudp", "resync_started");
        let mut rng = rand::rng();
        self.session = rng.random_range(0x1000..0xFFFE);
        self.seed = rng.random_range(0x1000..0xF000) & 0xFFF8;
        self.seq = self.seed.wrapping_add(8);
        self.ctr = 1;
        self.send_start = self.seed;
        self.drone_next = self.seed;
        self.sent.clear();
        self.rx_queue.clear();
        self.rx_window = None;
        self.ack_video = 0;
        self.ack_telemetry = 0;
        self.progress_at = None;
        self.stat_at = None;
        self.recovery_end = None;
        self.stat_gap_max = 0.;
        self.next_seen = None;
        self.next_since = None;
        self.rtx_chain = false;
        self.rtx_fast = false;
        self.open(tries, try_wait, cancel)
    }

    pub fn close(&mut self) {
        if self.sock.take().is_some() {
            crate::logbuf::debug("swudp", "socket_closed");
        }
    }

    pub fn is_open(&self) -> bool {
        self.sock.is_some()
    }

    /// Solo para tests/selftest: adjunta un socket ya creado (como `link.sock = ...` en Python).
    pub fn attach_socket(&mut self, sock: UdpSocket) {
        self.local_addr = sock.local_addr().unwrap_or(self.local_addr);
        let _ = sock.set_nonblocking(true);
        self.sock = Some(sock);
    }

    fn cap(&mut self, data: &[u8], tx: bool) {
        if let Some(cap) = self.capture.as_mut() {
            if let Err(e) = cap.write(data, self.local_addr, self.addr, tx) {
                // Disco lleno, OneDrive, antivirus: la captura nunca tumba el enlace.
                self.capture_error = format!("{}: {e}", cap.path_name());
                self.capture = None;
            }
        }
    }

    fn send_raw(&mut self, pkt: &[u8]) -> io::Result<()> {
        let sock = self
            .sock
            .as_ref()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotConnected, "closed"))?;
        sock.send_to(pkt, self.addr)?;
        self.cap(pkt, true);
        Ok(())
    }

    fn note(&mut self, datagram: &[u8]) {
        // Old-session datagrams may still be in the socket after reconnect.
        // Do not renew liveness, feed the decoder or dispatch a stale beacon.
        let Some(length) = checked_length(datagram) else {
            return;
        };
        if datagram[2..4] != self.session.to_le_bytes() {
            return;
        }
        let datagram = &datagram[..length as usize];
        if datagram[6] == T_STAT && length < 28 {
            return;
        }
        self.cap(datagram, false);
        self.rx_packets += 1;
        self.rx_bytes += datagram.len() as u64;
        let now = Instant::now();
        self.last_rx_at = Some(now);
        if datagram.len() >= 8 {
            *self.rx_types.entry(datagram[6]).or_insert(0) += 1;
            match datagram[6] {
                T_STAT => {
                    self.stat_len_last = datagram.len();
                    self.stat_len_max = self.stat_len_max.max(datagram.len());
                    self.ack_telemetry = u16::from_le_bytes([datagram[4], datagram[5]]);
                }
                T_VIDEO => {
                    self.ack_video = u16::from_le_bytes([datagram[4], datagram[5]]);
                }
                _ => {}
            }
        }
        // A delayed STAT must not rewind the transmit window. A cursor beyond
        // the next unsent packet would also turn an empty queue into a full one
        // through u16 wrap. Only accept aligned cursors for this session.
        if let Some((start, end)) = stat_rx_window(datagram).filter(|&(_, end)| {
            let advance = end.wrapping_sub(self.drone_next);
            advance <= self.ahead() && advance.is_multiple_of(8)
        }) {
            if end != self.drone_next {
                self.progress_at = Some(now);
                // Safety commands may have gone out since the first rejection.
                // A cumulative ACK can therefore pass the recovery boundary.
                if self.recovery_end.is_some_and(|target| {
                    target.wrapping_sub(self.drone_next) <= end.wrapping_sub(self.drone_next)
                }) {
                    self.recovery_end = None;
                }
                // A fully drained window ends the loss burst, even if a new
                // sample is sent before the next retry poll.
                if end == self.seq {
                    self.rtx_chain = false;
                    self.rtx_fast = false;
                }
            }
            let delta = start.wrapping_sub(self.send_start);
            if delta > 0 && delta < 0x8000 {
                self.send_start = start;
            }
            self.drone_next = end;
            self.rx_window = Some((start, end));
            if let Some(prev) = self.stat_at {
                self.stat_gap_max = self
                    .stat_gap_max
                    .max(now.duration_since(prev).as_secs_f64());
            }
            self.stat_at = Some(now);
            self.stat_windows += 1;
        }
        self.rx_queue.push_back(datagram.to_vec());
    }

    /// Drenado no bloqueante de hasta `budget` datagramas del dron. Quedan en `pop_rx`.
    pub fn pump(&mut self, budget: usize) -> usize {
        let Some(sock) = self.sock.as_ref() else {
            return 0;
        };
        let buf = &mut self.rx_buf;
        let mut received: Vec<Vec<u8>> = Vec::new();
        let mut resets = 0u64;
        let mut errors = 0u64;
        for _ in 0..budget {
            match sock.recv_from(buf) {
                Ok((n, from)) => {
                    if from.ip() == self.addr.ip() {
                        received.push(buf[..n].to_vec());
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == io::ErrorKind::ConnectionReset => {
                    resets += 1;
                    continue;
                }
                Err(_) => {
                    errors += 1;
                    break;
                }
            }
        }
        self.rx_resets += resets;
        self.rx_errors += errors;
        let count = received.len();
        for d in received {
            self.note(&d);
        }
        count
    }

    /// Siguiente datagrama recibido pendiente de procesar (telemetría/vídeo/WLM).
    pub fn pop_rx(&mut self) -> Option<Vec<u8>> {
        self.rx_queue.pop_front()
    }

    pub fn ahead(&self) -> u16 {
        self.seq.wrapping_sub(self.drone_next)
    }

    /// After an actual control rejection, finish repairing the packets already
    /// in flight. Otherwise each partial ACK admits one more out-of-order
    /// sample and a receiver without a reorder buffer can stay full forever.
    pub(crate) fn begin_control_recovery(&mut self) {
        self.recovery_end.get_or_insert(self.seq);
    }

    pub(crate) fn recovering_control(&self) -> bool {
        self.recovery_end.is_some()
    }

    /// Keep three more 20 Hz samples admissible after a maintenance send.
    /// WINDOW is inclusive and type-5 sequence numbers advance by eight.
    pub(crate) fn has_maintenance_room(&self) -> bool {
        !self.recovering_control() && self.ahead() <= Self::WINDOW - 3 * 8
    }

    /// Reenvía el type-5 perdido más viejo si la ventana RX del dron se atasca.
    pub fn retransmit_if_stuck(&mut self, stuck: f64) -> bool {
        if self.sock.is_none() {
            return false;
        }
        let now = Instant::now();
        if self.drone_next != self.next_seen.unwrap_or(self.drone_next.wrapping_add(1)) {
            self.next_seen = Some(self.drone_next);
            self.next_since = Some(now);
            // An advancing retry can expose a second gap in the same burst.
            self.rtx_fast = self.rtx_chain && self.ahead() > 0 && self.ahead() <= 0x8000;
            self.rtx_chain = false;
            return false;
        }
        let since = self.next_since.unwrap_or(now);
        // While short of room or draining a full window, allow one early
        // repair if a fresh, validated STAT still expects this sequence.
        // Video alone is not evidence of an uplink gap.
        let early_repair = !self.rtx_chain
            && !self.has_maintenance_room()
            && self.stat_at.is_some_and(|at| at > since);
        let threshold = if self.rtx_fast || early_repair {
            stuck.min(RTX_FAST_S)
        } else {
            stuck
        };
        if now.duration_since(since).as_secs_f64() < threshold {
            return false;
        }
        self.next_since = Some(now);
        self.rtx_fast = false;
        let gap = self.ahead();
        if gap > 0 && gap <= 0x8000 {
            // The SYN consumes seed. A lost first data packet has sequence
            // seed + 8, even before a STAT advertises that initial cursor.
            // After any progress (including a wrap), use the exact cursor.
            let expected = if self.progress_at.is_none() && self.drone_next == self.seed {
                self.seed.wrapping_add(8)
            } else {
                self.drone_next
            };
            if let Some(retained) = self.sent.iter().find(|p| p.seq == expected) {
                let pkt = retained.packet.clone();
                let neutralized = retained.neutralized;
                if self.send_raw(&pkt).is_err() {
                    self.tx_errors += 1;
                    return false;
                }
                self.retransmits += 1;
                self.neutral_retries += u64::from(neutralized);
                self.rtx_chain = true;
                return true;
            }
        }
        false
    }

    /// Envía una trama DUML en un type-5 respetando la ventana RX del dron.
    pub fn send(&mut self, duml: &[u8], critical: bool) -> Option<u16> {
        self.send_with_retry(duml, critical, Retry::Original)
    }

    /// Una muestra de sticks atrasada se sustituye por neutro.
    pub(crate) fn send_sample(&mut self, duml: &[u8], neutral: &[u8]) -> Option<u16> {
        self.send_with_retry(duml, false, Retry::NeutralSticks(neutral))
    }

    /// Si la orden requiere revalidación, el motor es el único que puede
    /// repetirla. Con la ventana llena debe revalidar antes de enviar. Para
    /// reparar un hueco de secuencia solo conservamos el keepalive.
    pub(crate) fn send_once(&mut self, duml: &[u8], keepalive: &[u8]) -> Option<u16> {
        self.send_with_retry(duml, false, Retry::Keepalive(keepalive))
    }

    fn send_with_retry(&mut self, duml: &[u8], critical: bool, retry: Retry<'_>) -> Option<u16> {
        self.sock.as_ref()?;
        if self.ahead() > Self::WINDOW {
            if !critical {
                self.dropped_tx += 1;
                return None;
            }
            // Mientras esperamos hueco, el ACK de vídeo (~30 Hz) y la retransmisión
            // siguen vivos: sin ACK el Neo corta el vídeo a ~460 ms.
            let t0 = Instant::now();
            let mut next_ack = Instant::now();
            while self.ahead() > Self::WINDOW && t0.elapsed().as_secs_f64() < 0.5 {
                self.pump(32);
                self.retransmit_if_stuck(0.05);
                let now = Instant::now();
                if now >= next_ack {
                    self.send_ack(None, None);
                    next_ack = now + Duration::from_millis(30);
                }
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        let pkt = type5(self.session, self.seq, self.send_start, self.ctr, duml);
        if self.send_raw(&pkt).is_err() {
            self.tx_errors += 1;
            return None;
        }
        let seq = self.seq;
        let packet_len = pkt.len();
        let retained = match retry {
            Retry::Original => pkt,
            Retry::NeutralSticks(frame) | Retry::Keepalive(frame) => {
                type5(self.session, seq, self.send_start, self.ctr, frame)
            }
        };
        self.sent.push_back(Retained {
            seq,
            packet: retained,
            neutralized: matches!(retry, Retry::NeutralSticks(_)),
        });
        self.seq = self.seq.wrapping_add(8);
        self.ctr = self.ctr.wrapping_add(1);
        while self.sent.len() > Self::MAX_UNACKED {
            self.sent.pop_front();
        }
        self.tx_packets += 1;
        self.tx_bytes += packet_len as u64;
        Some(seq)
    }

    /// ACK type-4 de bajada.
    pub fn send_ack(&mut self, vid_seq: Option<u16>, tel_seq: Option<u16>) -> bool {
        if self.sock.is_none() {
            return false;
        }
        if let Some(v) = vid_seq {
            self.ack_video = v;
        }
        if let Some(t) = tel_seq {
            self.ack_telemetry = t;
        }
        if self
            .send_raw(&type4(self.session, self.ack_video, self.ack_telemetry))
            .is_err()
        {
            self.tx_errors += 1;
            return false;
        }
        self.tx_packets += 1;
        true
    }

    /// Reenvía el HELLO de la sesión (~2 Hz) para mantener el enlace vivo.
    pub fn keepalive(&mut self) -> bool {
        if self.sock.is_none() {
            return false;
        }
        if self.send_raw(&hello(self.session, self.seed)).is_err() {
            self.tx_errors += 1;
            return false;
        }
        self.hellos += 1;
        true
    }
}

/// Captura del enlace para Wireshark: IPv4/UDP sintéticos sobre LINKTYPE_RAW.
/// El vídeo se trunca a 64 B (cabecera y seq): el flujo ya se graba en .hevc. Tope duro de 200 MB.
pub struct PcapWriter {
    path: std::path::PathBuf,
    file: Option<crate::bgwriter::BgWriter>,
    pub packets: u64,
    pub bytes: u64,
    pub full: bool,
}

impl PcapWriter {
    const VIDEO_SNAP: usize = 64;
    const MAX_BYTES: u64 = 200 * 1024 * 1024;

    pub fn new(path: impl AsRef<std::path::Path>) -> io::Result<Self> {
        use std::io::Write;
        let path = path.as_ref().to_path_buf();
        let mut f = std::fs::File::create(&path)?;
        // Cabecera pcap: magic, v2.4, thiszone 0, sigfigs 0, snaplen 65535, network 101 (RAW).
        let mut hdr = Vec::with_capacity(24);
        hdr.extend_from_slice(&0xA1B2C3D4u32.to_le_bytes());
        hdr.extend_from_slice(&2u16.to_le_bytes());
        hdr.extend_from_slice(&4u16.to_le_bytes());
        hdr.extend_from_slice(&0i32.to_le_bytes());
        hdr.extend_from_slice(&0u32.to_le_bytes());
        hdr.extend_from_slice(&65535u32.to_le_bytes());
        hdr.extend_from_slice(&101u32.to_le_bytes());
        f.write_all(&hdr)?;
        Ok(Self {
            path,
            // Packets go through a writer thread: the flight thread never waits for the disk.
            file: Some(crate::bgwriter::BgWriter::new(f, 8192)),
            packets: 0,
            bytes: 24,
            full: false,
        })
    }

    pub fn path_name(&self) -> String {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    pub fn write(
        &mut self,
        data: &[u8],
        local: SocketAddr,
        drone: SocketAddr,
        tx: bool,
    ) -> io::Result<()> {
        let (src, dst) = if tx { (local, drone) } else { (drone, local) };
        let orig = 28 + data.len();
        let data = if data.len() >= 8 && data[6] == T_VIDEO {
            &data[..data.len().min(Self::VIDEO_SNAP)]
        } else {
            data
        };
        let ip_src = match src.ip() {
            IpAddr::V4(v) => v.octets(),
            IpAddr::V6(_) => return Ok(()),
        };
        let ip_dst = match dst.ip() {
            IpAddr::V4(v) => v.octets(),
            IpAddr::V6(_) => return Ok(()),
        };
        let mut ip = [0u8; 20];
        ip[0] = 0x45;
        ip[2..4].copy_from_slice(&(orig as u16).to_be_bytes());
        ip[8] = 64;
        ip[9] = 17;
        ip[12..16].copy_from_slice(&ip_src);
        ip[16..20].copy_from_slice(&ip_dst);
        let mut sum: u32 = 0;
        for w in ip.chunks(2) {
            sum += u16::from_be_bytes([w[0], w[1]]) as u32;
        }
        sum = (sum & 0xFFFF) + (sum >> 16);
        let csum = !(((sum & 0xFFFF) + (sum >> 16)) & 0xFFFF) as u16;
        ip[10..12].copy_from_slice(&csum.to_be_bytes());
        let mut rec = ip.to_vec();
        rec.extend_from_slice(&src.port().to_be_bytes());
        rec.extend_from_slice(&dst.port().to_be_bytes());
        rec.extend_from_slice(&((orig - 20) as u16).to_be_bytes());
        rec.extend_from_slice(&0u16.to_be_bytes());
        rec.extend_from_slice(data);

        let Some(f) = self.file.as_mut() else {
            return Ok(());
        };
        if self.full {
            return Ok(());
        }
        if self.bytes + 16 + rec.len() as u64 > Self::MAX_BYTES {
            self.full = true;
            return Ok(());
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        let mut rh = Vec::with_capacity(16);
        rh.extend_from_slice(&(now.as_secs() as u32).to_le_bytes());
        rh.extend_from_slice(&now.subsec_micros().to_le_bytes());
        rh.extend_from_slice(&(rec.len() as u32).to_le_bytes());
        rh.extend_from_slice(&(orig as u32).to_le_bytes());
        rh.extend_from_slice(&rec);
        f.send(rh)?;
        self.packets += 1;
        self.bytes += 16 + rec.len() as u64;
        Ok(())
    }

    pub fn close(&mut self) {
        if let Some(mut f) = self.file.take() {
            f.close();
            if f.dropped() > 0 {
                crate::logbuf::warn(
                    "swudp",
                    &format!("pcap_blocks_dropped count={} reason=slow_disk", f.dropped()),
                );
            }
        }
    }
}

fn set_best_recv_buffer(sock: &Socket) {
    for mb in [16usize, 8, 4, 2, 1] {
        if sock.set_recv_buffer_size(mb * 1024 * 1024).is_ok() {
            break;
        }
    }
}

/// Prueba con sockets reales para `--selftest`: en Windows, enviar a un puerto cerrado
/// desde el propio socket deja un WSAECONNRESET (10054) pendiente; `pump` debe absorberlo y seguir recibiendo.
pub fn udp_loopback_check() -> Result<String, String> {
    let peer = UdpSocket::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let probe = UdpSocket::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let closed_port = probe.local_addr().map_err(|e| e.to_string())?.port();
    drop(probe);
    let sock = UdpSocket::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let sock_port = sock.local_addr().map_err(|e| e.to_string())?.port();
    let mut link = Link::new(
        "127.0.0.1",
        peer.local_addr().unwrap().port(),
        None,
        None,
        None,
    );
    link.attach_socket(sock);
    link.sock
        .as_ref()
        .unwrap()
        .send_to(b"x", ("127.0.0.1", closed_port))
        .map_err(|e| e.to_string())?;
    std::thread::sleep(Duration::from_millis(50));
    peer.send_to(
        &udp_header(8, link.session, 1, T_DATA),
        ("127.0.0.1", sock_port),
    )
    .map_err(|e| e.to_string())?;
    std::thread::sleep(Duration::from_millis(50));
    let got = link.pump(8);
    if got != 1 || link.pop_rx().is_none() {
        return Err(format!(
            "udp loopback: {got} datagramas (esperado 1), resets={}",
            link.rx_resets
        ));
    }
    Ok(format!("udp ok (resets 10054={})", link.rx_resets))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flight::{funcctrl_frame, AUTO_FLY};

    #[test]
    fn resync_stops_at_once_when_cancelled() {
        // Nothing listens on this port: an uncancelled resync waits tries * try_wait.
        let mut link = Link::new("127.0.0.1", 9, None, None, None);
        let cancel = AtomicBool::new(true);
        let t0 = Instant::now();
        assert!(!link.resync(4, Duration::from_millis(250), &cancel));
        assert!(t0.elapsed() < Duration::from_millis(200));
    }

    #[test]
    fn hello_exact_capture_bytes() {
        let h = hello(0x6E4D, 0x7268);
        assert_eq!(h.len(), 48);
        assert_eq!(crate::duml::hex(&h), HELLO_CAPTURED);
        let pkt = parse_datagram(&h).unwrap();
        assert_eq!(pkt.ptype, T_SYN);
        assert_eq!(pkt.session, 0x6E4D);
    }

    #[test]
    fn syn_ack_neo1_and_neo2() {
        let mut neo1 = udp_header(9, 0x6E4D, 0, T_SYN).to_vec();
        neo1.push(0x01);
        let mut neo2 = udp_header(15, 0x6E4D, 0, T_SYN).to_vec();
        neo2.extend_from_slice(&[0x01, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00]);
        let mut bad = udp_header(9, 0x6E4D, 0, T_SYN).to_vec();
        bad.push(0x00);
        assert!(is_syn_ack(&neo1));
        assert!(is_syn_ack(&neo2));
        assert!(!is_syn_ack(&bad));
    }

    #[test]
    fn type5_header_xor_and_length() {
        let auto = funcctrl_frame(0x8865, AUTO_FLY);
        let t5 = type5(0x1234, 0x00A0, 0x0090, 3, &auto);
        assert_eq!(t5.len(), 20 + auto.len());
        let pkt = parse_datagram(&t5).unwrap();
        assert_eq!(pkt.ptype, T_CMD);
        assert_eq!(pkt.seq, 0x00A0);
        assert_eq!(u16::from_le_bytes([t5[8], t5[9]]), 0x0090);
        assert_eq!(u16::from_le_bytes([t5[10], t5[11]]), 0x00A0);
        assert_eq!(t5[16], 3);
        assert_eq!(t5[17], 1);
        assert_eq!(&t5[20..], &auto[..]);
    }

    #[test]
    fn type4_ack_34_bytes() {
        let t4 = type4(0x2222, 0x1008, 0x2010);
        assert_eq!(t4.len(), 34);
        let pkt = parse_datagram(&t4).unwrap();
        assert_eq!(pkt.ptype, T_ACK);
        assert_eq!(u16::from_le_bytes([t4[8], t4[9]]), 0x1008);
        assert_eq!(u16::from_le_bytes([t4[10], t4[11]]), 0x1008);
        assert_eq!(u16::from_le_bytes([t4[16], t4[17]]), 0x1008);
        assert_eq!(u16::from_le_bytes([t4[24], t4[25]]), 0x2010);
        assert_eq!(u16::from_le_bytes([t4[26], t4[27]]), 0x2010);
    }

    #[test]
    fn stat_offsets_match_real_datagram() {
        let mut payload = [0u8; 26];
        payload[0..2].copy_from_slice(&0x0100u16.to_le_bytes());
        payload[2..4].copy_from_slice(&0x0120u16.to_le_bytes());
        payload[16..18].copy_from_slice(&0x3000u16.to_le_bytes());
        payload[18..20].copy_from_slice(&0x3018u16.to_le_bytes());
        let mut datagram = udp_header(34, 0x1234, 0x0040, T_STAT).to_vec();
        datagram.extend_from_slice(&payload);
        assert_eq!(stat_rx_window(&datagram), Some((0x3000, 0x3018)));
    }

    #[test]
    fn link_seq_increments_by_exact_8_and_wraps() {
        let srv = UdpSocket::bind("127.0.0.1:0").unwrap();
        srv.set_read_timeout(Some(Duration::from_millis(500)))
            .unwrap();
        let port = srv.local_addr().unwrap().port();
        let mut link = Link::new("127.0.0.1", port, Some(0x4444), Some(0xFFF0), None);
        let sock = UdpSocket::bind("127.0.0.1:0").unwrap();
        link.attach_socket(sock);

        let s1 = link.send(&[0x55; 13], false);
        let s2 = link.send(&[0x55; 13], false);
        let s3 = link.send(&[0x55; 13], false);
        assert_eq!((s1, s2, s3), (Some(0xFFF8), Some(0x0000), Some(0x0008)));
        assert_eq!(link.seq, 0x0010);

        let mut buf = [0u8; 4096];
        for expected in [0xFFF8u16, 0x0000, 0x0008] {
            let (n, _) = srv.recv_from(&mut buf).unwrap();
            let pkt = parse_datagram(&buf[..n]).unwrap();
            assert_eq!(pkt.seq, expected);
            assert_eq!(pkt.session, 0x4444);
        }
    }

    #[test]
    fn window_drop_and_critical_wait() {
        let srv = UdpSocket::bind("127.0.0.1:0").unwrap();
        let port = srv.local_addr().unwrap().port();
        let mut link = Link::new("127.0.0.1", port, Some(0x4444), Some(0x1000), None);
        link.attach_socket(UdpSocket::bind("127.0.0.1:0").unwrap());
        // La ventana admite 48 unidades de seq (paso 8): 6 type-5 en vuelo; el 7º se descarta.
        for _ in 0..6 {
            assert!(link.send(&[0x55; 13], false).is_some());
        }
        assert_eq!(link.ahead(), 56);
        assert!(link.send(&[0x55; 13], false).is_none());
        assert_eq!(link.dropped_tx, 1);
    }

    #[test]
    fn stat_advances_window_wrap_safe() {
        let mut link = Link::new("127.0.0.1", 9003, Some(0x4444), Some(0xFFF0), None);
        link.attach_socket(UdpSocket::bind("127.0.0.1:0").unwrap());
        link.send(&[0x55; 13], false).unwrap(); // seq 0xFFF8
                                                // STAT con ventana start=0xFFF8 end=0x0000 (wrap): confirma el envío.
        let mut payload = [0u8; 26];
        payload[16..18].copy_from_slice(&0xFFF8u16.to_le_bytes());
        payload[18..20].copy_from_slice(&0x0000u16.to_le_bytes());
        let mut d = udp_header(34, 0x4444, 0x0040, T_STAT).to_vec();
        d.extend_from_slice(&payload);
        link.note(&d);
        assert_eq!(link.send_start, 0xFFF8);
        assert_eq!(link.drone_next, 0x0000);
        assert_eq!(link.ahead(), 0);
        assert_eq!(link.rx_queue.len(), 1);
        assert!(link.pop_rx().is_some());
        assert!(link.pop_rx().is_none());
    }

    #[test]
    fn p0_only_valid_forward_stat_advances_uplink_progress() {
        let mut link = Link::new("127.0.0.1", 9003, Some(0x4444), Some(0x1000), None);
        let stat = |session, end: u16| {
            let mut d = udp_header(34, session, 0x40, T_STAT).to_vec();
            d.resize(34, 0);
            d[24..26].copy_from_slice(&end.wrapping_sub(8).to_le_bytes());
            d[26..28].copy_from_slice(&end.to_le_bytes());
            d
        };
        link.seq = 0x1030;
        link.note(&stat(0x4444, 0x1010));
        assert!(link.progress_at.is_some());
        // Make an erroneous refresh detectable even on coarse system clocks.
        let previous = Instant::now() - Duration::from_secs(3);
        link.progress_at = Some(previous);
        link.note(&stat(0x4444, 0x1010)); // duplicate
        link.note(&stat(0x4444, 0x1008)); // delayed
        link.note(&stat(0x4444, 0x1038)); // unsent
        link.note(&stat(0x4444, 0x1011)); // misaligned
        link.note(&stat(0x1234, 0x1020)); // previous session
        let mut corrupt = stat(0x4444, 0x1020);
        corrupt[7] ^= 1;
        link.note(&corrupt);
        assert_eq!(link.drone_next, 0x1010);
        assert_eq!(link.progress_at, Some(previous));
        assert_eq!(link.ahead(), 32);
        link.note(&stat(0x4444, 0x1030));
        assert_eq!(link.ahead(), 0);
        assert!(link.progress_at.unwrap() > previous);
    }

    #[test]
    fn rejected_packets_do_not_reach_telemetry_or_refresh_a_connection() {
        let mut link = Link::new("127.0.0.1", 9003, Some(0x4444), Some(0x1000), None);
        let mut stat = udp_header(34, 0x4444, 0x28, T_STAT).to_vec();
        stat.resize(34, 0);
        stat[24..26].copy_from_slice(&0x1000u16.to_le_bytes());
        stat[26..28].copy_from_slice(&0x1008u16.to_le_bytes());
        let mut wrong = stat.clone();
        wrong[..8].copy_from_slice(&udp_header(34, 0x4455, 0x28, T_STAT));
        link.note(&wrong);
        let mut bad = stat.clone();
        bad[7] ^= 1;
        link.note(&bad);
        link.note(&stat[..27]);
        link.note(&udp_header(8, 0x1234, 0x18, T_VIDEO));
        assert_eq!(
            (link.rx_packets, link.ack_telemetry, link.ack_video),
            (0, 0, 0)
        );
        assert!(link.last_rx_at.is_none() && link.pop_rx().is_none());
        link.note(&stat);
        assert_eq!(link.pop_rx(), Some(stat));
        assert_eq!(link.ack_telemetry, 0x28);
        assert!(link.last_rx_at.is_some());
    }

    #[test]
    fn neo_uplink_repairs_a_confirmed_gap_once_before_exhausting_control_room() {
        let rx = UdpSocket::bind("127.0.0.1:0").unwrap();
        rx.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
        let mut link = Link::new(
            "127.0.0.1",
            rx.local_addr().unwrap().port(),
            Some(0x4444),
            Some(0xfff0),
            None,
        );
        link.attach_socket(UdpSocket::bind("127.0.0.1:0").unwrap());
        let mut stat = udp_header(34, link.session, 0x40, T_STAT).to_vec();
        stat.resize(34, 0);
        stat[24..26].copy_from_slice(&0xfff0u16.to_le_bytes());
        stat[26..28].copy_from_slice(&0xfff8u16.to_le_bytes());
        link.note(&stat);
        let first = link.send_sample(b"right", b"idle").unwrap();
        assert!(!link.retransmit_if_stuck(0.3));
        link.next_since = Some(Instant::now() - Duration::from_millis(80));
        link.stat_at = Some(Instant::now() - Duration::from_secs(1));
        for _ in 0..3 {
            link.send(b"later", false).unwrap();
        }
        assert_eq!(link.ahead(), 32);
        let mut video = udp_header(64, link.session, 8, T_VIDEO).to_vec();
        video.resize(64, 0);
        link.note(&video);
        assert!(!link.retransmit_if_stuck(0.3));
        link.note(&stat);
        assert!(link.retransmit_if_stuck(0.3));
        let mut buf = [0; 128];
        for _ in 0..4 {
            rx.recv(&mut buf).unwrap();
        }
        let n = rx.recv(&mut buf).unwrap();
        assert_eq!(parse_datagram(&buf[..n]).unwrap().seq, first);
        assert_eq!(&buf[20..n], b"idle");
        assert_eq!(link.ahead(), 32);
        link.next_since = Some(Instant::now() - Duration::from_millis(80));
        link.note(&stat);
        assert!(!link.retransmit_if_stuck(0.3));
        assert_eq!(link.retransmits, 1);
        assert_eq!(link.neutral_retries, 1);
        // Only a valid cumulative STAT frees slots, even across a wrap.
        stat[24..26].copy_from_slice(&link.seq.wrapping_sub(8).to_le_bytes());
        stat[26..28].copy_from_slice(&link.seq.to_le_bytes());
        link.note(&stat);
        assert_eq!(link.ahead(), 0);
        link.send(b"new", false).unwrap();
        assert!(!link.retransmit_if_stuck(0.3));
        link.next_since = Some(Instant::now() - Duration::from_millis(80));
        assert!(!link.retransmit_if_stuck(0.3));
    }

    #[test]
    fn initial_gap_then_mixed_sample_and_command_retry_in_order() {
        let rx = UdpSocket::bind("127.0.0.1:0").unwrap();
        rx.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
        let mut link = Link::new(
            "127.0.0.1",
            rx.local_addr().unwrap().port(),
            Some(0x4444),
            Some(0xfff0),
            None,
        );
        link.attach_socket(UdpSocket::bind("127.0.0.1:0").unwrap());
        let mut buf = [0; 256];
        let mut recv = || {
            let (n, _) = rx.recv_from(&mut buf).unwrap();
            buf[..n].to_vec()
        };
        let first = link.send_sample(b"live", b"idle").unwrap();
        let original = recv();
        let second = link.send(b"command", true).unwrap();
        let command = recv();
        let third = link.send_once(b"once", b"keepalive").unwrap();
        let single = recv();
        assert_eq!(&single[20..], b"once");
        assert_eq!((first, second, third), (0xfff8, 0, 8));
        // Receiver loses all three outgoing packets and expects the first real
        // sequence after the SYN. No one has moved the cursor by hand.
        assert!(!link.retransmit_if_stuck(0.));
        assert!(link.retransmit_if_stuck(0.));
        let retry = recv();
        assert_eq!(&retry[..20], &original[..20]);
        assert_eq!(&retry[20..], b"idle");
        let ack = |last: u16| {
            let mut d = udp_header(34, 0x4444, 0x10, T_STAT).to_vec();
            d.resize(34, 0);
            d[24..26].copy_from_slice(&last.to_le_bytes());
            d[26..28].copy_from_slice(&last.wrapping_add(8).to_le_bytes());
            d
        };
        link.note(&ack(first));
        assert!(!link.retransmit_if_stuck(0.));
        assert!(link.retransmit_if_stuck(0.));
        assert_eq!(recv(), command);
        link.note(&ack(second));
        assert!(!link.retransmit_if_stuck(0.));
        assert!(link.retransmit_if_stuck(0.));
        let filler = recv();
        assert_eq!(parse_datagram(&filler).unwrap().seq, third);
        assert_eq!(&filler[20..], b"keepalive");
        link.note(&ack(third));
        assert_eq!(link.ahead(), 0);
        assert_eq!((link.retransmits, link.neutral_retries), (3, 1));
        assert!(!link.retransmit_if_stuck(0.));
        assert!(!link.retransmit_if_stuck(0.));
    }

    #[test]
    fn pcap_writes_tx_rx_with_truncated_video() {
        let dir = std::env::temp_dir().join(format!("cometa-pcap-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.pcap");
        let mut cap = PcapWriter::new(&path).unwrap();
        let local: SocketAddr = "192.168.2.20:5000".parse().unwrap();
        let drone: SocketAddr = "192.168.2.1:9003".parse().unwrap();
        let video = {
            let mut v = udp_header(1400, 1, 8, T_VIDEO).to_vec();
            v.extend_from_slice(&[0xAB; 1392]);
            v
        };
        cap.write(&video, local, drone, false).unwrap();
        cap.write(&hello(1, 8), local, drone, true).unwrap();
        cap.close();
        let raw = std::fs::read(&path).unwrap();
        assert_eq!(&raw[..4], &0xA1B2C3D4u32.to_le_bytes());
        // Primer registro: vídeo truncado a 64 B + 28 de cabeceras = 92; orig 1428.
        let incl = u32::from_le_bytes(raw[32..36].try_into().unwrap());
        let orig = u32::from_le_bytes(raw[36..40].try_into().unwrap());
        assert_eq!(incl, 92);
        assert_eq!(orig, 1428);
        assert_eq!(cap.packets, 2);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn loopback_check_passes() {
        let msg = udp_loopback_check().unwrap();
        assert!(msg.starts_with("udp ok"));
    }

    #[test]
    fn recv_buffer_ladder_allocates_at_least_one_mib() {
        let sock = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP)).unwrap();
        set_best_recv_buffer(&sock);
        let got = sock.recv_buffer_size().unwrap();
        assert!(
            got >= 1024 * 1024,
            "SO_RCVBUF demasiado pequeño ({got} B): riesgo de caída en IDR 1080p"
        );
    }

    #[test]
    fn pcap_limit_stops_cleanly_without_breaking_link() {
        let dir = std::env::temp_dir().join(format!("cometa-pcap-limit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("cap.pcap");
        let mut cap = PcapWriter::new(&path).unwrap();
        cap.bytes = PcapWriter::MAX_BYTES;
        let local: SocketAddr = "192.168.2.20:5000".parse().unwrap();
        let drone: SocketAddr = "192.168.2.1:9003".parse().unwrap();
        cap.write(&hello(1, 8), local, drone, true).unwrap();
        assert!(cap.full);
        assert_eq!(cap.packets, 0);
        std::fs::remove_dir_all(&dir).ok();
    }
}
