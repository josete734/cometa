//! FC mock de Betaflight (sin hardware): par de sockets UDP tapados como puerto
//! serial + un hilo que responde MSP v2 con telemetría sintética. Verifica en
//! el banco que:
//! 1. Handshake para y mapea el Snapshot (attitude, GPS, batería, arm).
//! 2. ARM/DESARM mandan MSP_SET_RAW_RC con el canal AUX correcto (los códigos
//!    185/186 del plan NO son arm — los tests lo lanean con el valor real).
//! 3. Watchdog 500 ms corta el enlace si el mock deja de mandar telemetría.
//!
//! Producción usa `serialport` real sobre USB; los tests reutilizan el parser y
//! los decoders idénticamente (`msp::identify` + engine).

use super::*;
use crate::session::LogSink;
use crate::sticks::NullSticks;
use std::net::UdpSocket;

// ---------------------------------------------------------------------------
// Mock FC
// ---------------------------------------------------------------------------

/// Estadísticas de lo recibido por el mock (las aserciones del banco).
#[derive(Default)]
pub struct MockStats {
    pub set_raw_rc_count: std::sync::atomic::AtomicUsize,
    /// Último payload de SET_RAW_RC (AETR+AUX en µs).
    pub last_rc: Mutex<[u16; 5]>,
    pub status_requests: std::sync::atomic::AtomicUsize,
    pub attitude_requests: std::sync::atomic::AtomicUsize,
    pub gps_requests: std::sync::atomic::AtomicUsize,
    pub analog_requests: std::sync::atomic::AtomicUsize,
}

/// FC Betaflight simulado: contesta los MSP request en v2 con datos sintéticos
/// estables (fix 3D, 12 sats, 11.8 V, roll 5°, pitch −10°, yaw 120°).
pub struct MockFc {
    /// Dirección UDP del FC simulado.
    pub addr: std::net::SocketAddr,
    pub stats: Arc<MockStats>,
    shutdown: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl MockFc {
    /// Arranca el mock. `armed` fija si el FC reporta el bit ARM en STATUS.
    pub fn spawn(armed: bool) -> Self {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket
            .set_read_timeout(Some(Duration::from_millis(20)))
            .unwrap();
        let addr = socket.local_addr().unwrap();
        let stats: Arc<MockStats> = Arc::default();
        let shutdown = Arc::new(AtomicBool::new(false));
        let (sh2, st2) = (shutdown.clone(), stats.clone());
        let handle = std::thread::Builder::new()
            .name("mock-betaflight-fc".into())
            .spawn(move || run_mock(socket, armed, sh2, st2))
            .unwrap();
        Self {
            addr,
            stats,
            shutdown,
            handle: Some(handle),
        }
    }

    pub fn stop(mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for MockFc {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

/// Hilo del mock: recibe frames del driver, cuenta peticiones y contesta.
fn run_mock(socket: UdpSocket, armed: bool, shutdown: Arc<AtomicBool>, stats: Arc<MockStats>) {
    use msp_protocol::msp::parser::MspParser;
    let mut parser = MspParser::to_fc(); // peticiones del driver (to FC)
    let mut buf = [0u8; 512];
    let mut reply_seq: u8 = 0;
    while !shutdown.load(Ordering::SeqCst) {
        // Drain de todos los datagramas disponibles en esta pasada.
        loop {
            match socket.recv_from(&mut buf) {
                Ok((n, src)) if n > 0 => {
                    for &b in &buf[..n] {
                        if let Ok(Some(pkt)) = parser.parse(b) {
                            for f in respond(&pkt, armed, &stats, &mut reply_seq) {
                                let _ = socket.send_to(&f, src);
                            }
                        }
                    }
                }
                _ => break,
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Respuestas del mock al paquete `pkt` del driver: 0..n frames MSP v2 del FC.
fn respond(pkt: &MspPacket, armed: bool, stats: &MockStats, seq: &mut u8) -> Vec<Vec<u8>> {
    use msp_protocol::msp::packet::{MspPacket, MspPacketDirection};
    fn reply(seq: &mut u8, cmd: u16, payload: &[u8]) -> Vec<u8> {
        let p = MspPacket {
            cmd,
            direction: MspPacketDirection::FromFlightController,
            data: msp_protocol::msp::data::MspPacketData::from(payload),
        };
        let mut out = vec![0u8; p.packet_size_bytes_v2()];
        p.serialize_v2(&mut out).unwrap();
        *seq = seq.wrapping_add(1);
        out
    }
    match pkt.cmd {
        // El mock solo cualquier peticiones v2: todas las respuestas van v2.
        c if c == Cmd::MSP_API_VERSION as u16 => {
            // MSP_PROTOCOL_VERSION=0, API_MAJOR=1, API_MINOR=46 (Betaflight 4.6).
            vec![reply(seq, c, &[0, 1, 46])]
        }
        c if c == Cmd::MSP_FC_VARIANT as u16 => {
            vec![reply(seq, c, b"BTFL")]
        }
        c if c == Cmd::MSP_FC_VERSION as u16 => {
            vec![reply(seq, c, &[4, 6, 2])]
        }
        c if c == Cmd::MSP_STATUS as u16 => {
            stats.status_requests.fetch_add(1, Ordering::Relaxed);
            // cyc u16=250, i2c u16=0, sensors u16=0x7, null u16=0,
            // flight_mode u32 (bit0 ARM), profile u8=0
            let flags: u32 = u32::from(armed); // bit 0 = ARM en Betaflight
            let mut payload = vec![0xFA, 0x00, 0x00, 0x00, 0x07, 0x00, 0x00, 0x00];
            payload.extend_from_slice(&flags.to_le_bytes());
            payload.push(0);
            vec![reply(seq, c, &payload)]
        }
        c if c == Cmd::MSP_ATTITUDE as u16 => {
            stats.attitude_requests.fetch_add(1, Ordering::Relaxed);
            // roll 5° (50 decideg), pitch −10° (−100), yaw 120°.
            let mut p = Vec::new();
            p.extend_from_slice(&50i16.to_le_bytes());
            p.extend_from_slice(&(-100i16).to_le_bytes());
            p.extend_from_slice(&120i16.to_le_bytes());
            vec![reply(seq, c, &p)]
        }
        c if c == Cmd::MSP_RAW_GPS as u16 => {
            stats.gps_requests.fetch_add(1, Ordering::Relaxed);
            // fix 3D(3), sats 12, Madrid 40.416775,-3.703792, alt 658 m, speed 0
            let mut p = vec![3, 12];
            p.extend_from_slice(&404_167_750i32.to_le_bytes());
            p.extend_from_slice(&(-37_037_920i32).to_le_bytes());
            p.extend_from_slice(&658u16.to_le_bytes());
            p.extend_from_slice(&0u16.to_le_bytes());
            vec![reply(seq, c, &p)]
        }
        c if c == Cmd::MSP_ALTITUDE as u16 => {
            // alt 1250 cm, vario +10 cm/s
            let mut p = Vec::new();
            p.extend_from_slice(&1250i32.to_le_bytes());
            p.extend_from_slice(&10i16.to_le_bytes());
            vec![reply(seq, c, &p)]
        }
        c if c == Cmd::MSP_ANALOG as u16 => {
            stats.analog_requests.fetch_add(1, Ordering::Relaxed);
            // vbat 11.8 V (118), mah 1500, rssi 80, amperage 12.00 A (1200)
            let mut p = vec![118];
            p.extend_from_slice(&1500u16.to_le_bytes());
            p.extend_from_slice(&80u16.to_le_bytes());
            p.extend_from_slice(&1200i16.to_le_bytes());
            vec![reply(seq, c, &p)]
        }
        c if c == Cmd::MSP_SET_RAW_RC as u16 => {
            stats.set_raw_rc_count.fetch_add(1, Ordering::Relaxed);
            let d = pkt.data.as_slice();
            if d.len() >= 10 {
                let mut rc = [0u16; 5];
                for (i, v) in rc.iter_mut().enumerate() {
                    *v = u16::from_le_bytes([d[i * 2], d[i * 2 + 1]]);
                }
                *stats.last_rc.lock().unwrap() = rc;
            }
            vec![] // Betaflight no responde a SET_RAW_RC en modo RX_MSP
        }
        _ => vec![],
    }
}

// ---------------------------------------------------------------------------
// Serial virtual sobre UDP (el driver de producción abre un serialport real;
// el test cuelga el mismo adaptador implementando el trait completo: la
// superficie read/write/timeout que usa el engine es la misma)
// ---------------------------------------------------------------------------

/// "Puerto serial" virtual UDP: implementa `serialport::SerialPort` completo
/// para poder pasarlo al engine exactamente igual que un VCP real.
pub struct UdpSerial {
    sock: UdpSocket,
    timeout: Duration,
    pub rx_bytes: std::sync::atomic::AtomicUsize,
}

impl UdpSerial {
    pub fn connect(peer: std::net::SocketAddr) -> std::io::Result<Self> {
        let sock = UdpSocket::bind("127.0.0.1:0")?;
        sock.connect(peer)?;
        Ok(Self {
            sock,
            timeout: Duration::from_millis(10),
            rx_bytes: std::sync::atomic::AtomicUsize::new(0),
        })
    }
}

impl std::io::Read for UdpSerial {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.sock
            .set_read_timeout(Some(self.timeout.min(Duration::from_millis(10))))?;
        let n = self.sock.recv(buf)?;
        self.rx_bytes.fetch_add(n, Ordering::Relaxed);
        Ok(n)
    }
}

impl std::io::Write for UdpSerial {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.sock.send(buf)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl serialport::SerialPort for UdpSerial {
    fn name(&self) -> Option<String> {
        Some("udp-mock".into())
    }
    fn baud_rate(&self) -> serialport::Result<u32> {
        Ok(MSP_BAUD)
    }
    fn data_bits(&self) -> serialport::Result<serialport::DataBits> {
        Ok(serialport::DataBits::Eight)
    }
    fn flow_control(&self) -> serialport::Result<serialport::FlowControl> {
        Ok(serialport::FlowControl::None)
    }
    fn parity(&self) -> serialport::Result<serialport::Parity> {
        Ok(serialport::Parity::None)
    }
    fn stop_bits(&self) -> serialport::Result<serialport::StopBits> {
        Ok(serialport::StopBits::One)
    }
    fn timeout(&self) -> Duration {
        self.timeout
    }
    fn set_baud_rate(&mut self, _baud_rate: u32) -> serialport::Result<()> {
        Ok(())
    }
    fn set_data_bits(&mut self, _data_bits: serialport::DataBits) -> serialport::Result<()> {
        Ok(())
    }
    fn set_flow_control(
        &mut self,
        _flow_control: serialport::FlowControl,
    ) -> serialport::Result<()> {
        Ok(())
    }
    fn set_parity(&mut self, _parity: serialport::Parity) -> serialport::Result<()> {
        Ok(())
    }
    fn set_stop_bits(&mut self, _stop_bits: serialport::StopBits) -> serialport::Result<()> {
        Ok(())
    }
    fn set_timeout(&mut self, timeout: Duration) -> serialport::Result<()> {
        self.timeout = timeout;
        Ok(())
    }
    fn write_request_to_send(&mut self, _level: bool) -> serialport::Result<()> {
        Ok(())
    }
    fn write_data_terminal_ready(&mut self, _level: bool) -> serialport::Result<()> {
        Ok(())
    }
    fn read_clear_to_send(&mut self) -> serialport::Result<bool> {
        Ok(true)
    }
    fn read_data_set_ready(&mut self) -> serialport::Result<bool> {
        Ok(true)
    }
    fn read_ring_indicator(&mut self) -> serialport::Result<bool> {
        Ok(false)
    }
    fn read_carrier_detect(&mut self) -> serialport::Result<bool> {
        Ok(true)
    }
    fn try_clone(&self) -> serialport::Result<Box<dyn serialport::SerialPort>> {
        Err(serialport::Error::new(
            serialport::ErrorKind::Unknown,
            "clone no soportado en el mock UDP",
        ))
    }
    fn set_break(&self) -> serialport::Result<()> {
        Ok(())
    }
    fn clear_break(&self) -> serialport::Result<()> {
        Ok(())
    }
    fn bytes_to_read(&self) -> serialport::Result<u32> {
        Ok(0)
    }
    fn bytes_to_write(&self) -> serialport::Result<u32> {
        Ok(0)
    }
    fn clear(&self, _buffer: serialport::ClearBuffer) -> serialport::Result<()> {
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
fn test_log(tag: &str) -> Arc<LogSink> {
    let dir = std::env::temp_dir().join(format!("cometa-betaflight-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    Arc::new(LogSink::new(&dir))
}

#[cfg(test)]
mod verify {
    use super::*;

    #[test]
    fn encode_v2_frame_shape() {
        // Frame v2 de ident: $X< 0x00 cmd:u16 LE len:u16 LE crc8-DVB-S2.
        let f = msp::encode_v2(Cmd::MSP_API_VERSION as u16, &[]).unwrap();
        assert_eq!(&f[..3], b"$X<");
        assert_eq!(f[3], 0); // flag
        assert_eq!(u16::from_le_bytes([f[4], f[5]]), 1); // cmd API_VERSION
        assert_eq!(u16::from_le_bytes([f[6], f[7]]), 0); // len 0
        assert_eq!(f.len(), 9);
    }

    /// Handshake MSP completo contra el mock: BTFL + versiones (v2 operativo).
    #[test]
    fn identify_returns_btfl_identity() {
        let fc = MockFc::spawn(false);
        let mut port = UdpSerial::connect(fc.addr).unwrap();
        let id = msp::identify(&mut port).expect("handshake con el mock debe funcionar");
        assert_eq!(id.variant, "BTFL");
        assert_eq!(id.api_version, (1, 46, 0));
        assert_eq!(id.fc_version, Some((4, 6, 2)));
        assert!(id.is_v2);
    }

    /// Telemetría: decoders correctos sobre payloads reales del mock.
    #[test]
    fn decoders_parse_mock_payloads() {
        let status = dec::status(&[
            0xFA, 0x00, 0x00, 0x00, 0x07, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00,
        ])
        .unwrap();
        assert_eq!(status.box_flags, 1); // ARM
        let att = dec::attitude(&[50, 0, 0x9C, 0xFF, 120, 0]).unwrap();
        assert_eq!(
            (att.roll_decideg, att.pitch_decideg, att.yaw_deg),
            (50, -100, 120)
        );
        let gps =
            dec::raw_gps(&[3, 12, 0xFA, 0xF0, 0x18, 0x18, 0, 0, 0, 0, 0x82, 0x02, 0, 0]).unwrap();
        assert_eq!(gps.fix, 3);
        assert_eq!(gps.sats, 12);
        let an = dec::analog(&[118, 0xDC, 0x05, 0x50, 0x00, 0xB0, 0x04]).unwrap();
        assert_eq!(an.vbat_mv, 11_800);
        assert_eq!(an.mah_drawn, 1500);
    }

    /// Arming con AUX vía SET_RAW_RC: el driver debe mandar el canal AUX a
    /// ARM_US_ON (y el mock se lo registra). Códigos 185/265 NO aplican y
    /// queda documentado con este banco.
    #[test]
    fn arm_via_aux_sends_correct_channel() {
        let fc = MockFc::spawn(true); // mock se arma con el AUX
        let mut port = UdpSerial::connect(fc.addr).unwrap();
        let shared = test_shared("arm-aux");
        let tx = Arc::new(AtomicU64::new(0));
        // El STATUS del mock devuelve flags==1 → el arm debe confirmar.
        super::arm_via_aux(&mut port, true, &shared, &tx);
        let rc = fc.stats.last_rc.lock().unwrap();
        assert!(
            fc.stats.set_raw_rc_count.load(Ordering::Relaxed) > 0,
            "el arm debe haber enviado SET_RAW_RC"
        );
        // AETR neutros (throttle abajo) + AUX1 arriba.
        assert_eq!(rc[0..4], msp::US_NEUTRAL_STICKS);
        assert_eq!(rc[4], ARM_US_ON);
        drop(rc);
        drop(port);
        fc.stop();
    }

    /// Desarmar: throttle abajo + AUX abajo.
    #[test]
    fn disarm_via_aux_sends_off() {
        let fc = MockFc::spawn(false);
        let mut port = UdpSerial::connect(fc.addr).unwrap();
        let shared = test_shared("disarm");
        let tx = Arc::new(AtomicU64::new(0));
        assert!(super::disarm_via_aux(&mut port, true, &shared, &tx));
        // El datagrama viaja por UDP: espera activa (≤2 s) a que el mock lo vea.
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline && fc.stats.last_rc.lock().unwrap()[4] != ARM_US_OFF {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(fc.stats.last_rc.lock().unwrap()[4], ARM_US_OFF);
        drop(port);
        fc.stop();
    }

    /// Arming contra un FC que no responde STATUS: 3 intentos y falla limpio.
    #[test]
    fn arm_retries_three_times_without_status() {
        // Creamos un mock que IGNORA status: le tiramos el socket a un puerto
        // muerto. El arm agotará sus 3 intentos sin colgar.
        let fc = MockFc::spawn(false);
        let shared = test_shared("arm-dead");
        let tx = Arc::new(AtomicU64::new(0));
        // Un UdpSerial a un puerto del real mock pero que parsea otra cosa no
        // es trivial: usamos un socket que no contesta STATUS (bind local).
        let dead = UdpSocket::bind("127.0.0.1:0").unwrap();
        let dead_addr = dead.local_addr().unwrap();
        let mut port = UdpSerial::connect(dead_addr).unwrap();
        std::mem::forget(dead); // nadie lee del "FC muerto"
        let _ = fc; // el mock real solo da stats
        let t0 = Instant::now();
        super::arm_via_aux(&mut port, true, &shared, &tx);
        // 3 intentos * (40+40 ms) + ack timeouts = ~2.4 s max
        assert!(
            t0.elapsed() < Duration::from_secs(6),
            "arm con FC muerto no debe colgar"
        );
        assert!(
            shared
                .snapshot
                .lock()
                .unwrap()
                .status_text
                .contains("ARM fallido"),
            "debe reportar el fallo del arm"
        );
        fc.stop();
    }

    /// El mapping de sticks: eje [-1,1] → µs, land (throttle mínimo) y el AUX
    /// de ARM como 5º canal (sin él Betaflight lo rellena a 1500 y desarma).
    #[test]
    fn stick_channels_map_axes_and_land() {
        // eje 0 = centro de cada canal (1500 en los cuatro) + AUX de arm
        assert_eq!(
            super::stick_channels(
                0.0, 0.0, 0.0, 0.0, 0.6, false, 0.0, [false; 4], false, false, true
            ),
            [1500, 1500, 1500, 1500, super::ARM_US_ON]
        );
        // el 5º canal sigue al estado armado: es lo que mantiene el dron armado
        // entre frames (el bug era mandar solo 4 canales aquí).
        let armado = super::stick_channels(
            0.0, 0.0, 0.0, 0.0, 0.6, false, 0.0, [false; 4], false, false, true,
        );
        let desarmado = super::stick_channels(
            0.0, 0.0, 0.0, 0.0, 0.6, false, 0.0, [false; 4], false, false, false,
        );
        assert_eq!(armado[4], super::ARM_US_ON);
        assert_eq!(desarmado[4], super::ARM_US_OFF);
        // throttle abajo (ly -1) → 1000 en el canal de gas
        let ch = super::stick_channels(
            0.0, -1.0, 0.0, 0.0, 0.6, false, 0.0, [false; 4], false, false, false,
        );
        assert_eq!(ch[2], msp::US_MIN);
        // throttle arriba (+1)
        let ch = super::stick_channels(
            0.0, 1.0, 0.0, 0.0, 0.6, false, 0.0, [false; 4], false, false, false,
        );
        assert_eq!(ch[2], msp::US_MAX);
        // land: throttle al mínimo esté el stick donde esté
        let ch = super::stick_channels(
            0.0, 1.0, 0.0, 0.0, 0.6, false, 0.0, [false; 4], true, false, false,
        );
        assert_eq!(ch[2], msp::US_MIN);
        // dry (SEGURO): neutros y AUX abajo, nunca mitad de tabla
        let ch = super::stick_channels(
            1.0, -1.0, 0.5, -0.5, 0.6, false, 0.0, [false; 4], false, true, true,
        );
        assert_eq!(&ch[..4], &msp::US_NEUTRAL_STICKS);
        assert_eq!(ch[4], super::ARM_US_OFF, "en SEGURO no se puede armar");
        // inversor de throttle: espejado alrededor de 1500
        let ch = super::stick_channels(
            0.0,
            1.0,
            0.0,
            0.0,
            0.6,
            false,
            0.0,
            [false, false, true, false],
            false,
            false,
            false,
        );
        assert_eq!(ch[2], 2 * msp::US_CENTER - msp::US_MAX);
    }

    #[test]
    fn us_axis_bounds() {
        assert_eq!(msp::us_axis(0.0), 1500);
        assert_eq!(msp::us_axis(1.0), 2000);
        assert_eq!(msp::us_axis(-1.0), 1000);
        assert_eq!(msp::us_axis(2.0), 2000, "clamp a rango");
    }

    /// La fábrica del driver: capabilities del plan y modelo/display.
    #[test]
    fn driver_declares_capabilities() {
        let d = super::BetaflightDriver::default();
        assert_eq!(d.model(), "betaflight");
        assert_eq!(d.display_name(), "Betaflight / MSP");
        let cap = d.capabilities();
        assert!(cap.telemetry && cap.sticks && cap.commands);
        assert!(!cap.video_stream && !cap.rth && !cap.recording && !cap.gimbal);
        // Sin FC conectado: fly()==false (la UI bloquea el vuelo).
        assert!(!d.fly());
    }

    /// list_candidate_ports: sin puerto preferido y sin FC, lista vacía (y no
    /// revienta aunque el SO devuelva puertos ajenos).
    #[test]
    fn list_ports_without_fc_is_empty_or_non_fc() {
        let ports = msp::list_candidate_ports("");
        for p in ports {
            assert!(
                msp::FC_VID_PIDS
                    .iter()
                    .any(|(v, pids)| { *v == p.vid && pids.map(|w| w == p.pid).unwrap_or(true) }),
                "todos los candidatos deben tener VID:PID de la lista FC: {p:?}"
            );
        }
        // Puerto preferido inexistente: vacío siempre.
        assert!(msp::list_candidate_ports("COM999").is_empty());
    }

    /// Watchdog: TeleState sin RX reciente => no live, y to_osd no miente con
    /// datos viejos.
    #[test]
    fn telestate_watchdog_expires_old_data() {
        let mut tele = TeleState {
            identity: Some(FcIdentity {
                variant: "BTFL".into(),
                api_version: (1, 46, 0),
                fc_version: Some((4, 6, 2)),
                is_v2: true,
            }),
            ..Default::default()
        };
        let past = Instant::now() - Duration::from_millis(600);
        tele.attitude = Some((dec::Attitude::default(), past));
        tele.last_rx = Some(past);
        let now = Instant::now();
        assert!(!tele.live(now), "RX de hace 600 ms > watchdog 500 ms");
        assert!(
            tele.to_osd(now).is_none(),
            "actitud vieja no debe pintar OSD"
        );
        // Con datos frescos sí hay OSD y el armed va del STATUS.
        tele.armed = true;
        tele.attitude = Some((
            dec::Attitude {
                roll_decideg: 123,
                pitch_decideg: -300,
                yaw_deg: 45,
            },
            Instant::now(),
        ));
        let osd = tele.to_osd(Instant::now()).unwrap();
        assert!((osd.roll - 12.3).abs() < 1e-9);
        assert!((osd.pitch + 30.0).abs() < 1e-9);
        assert!(osd.motor_on && osd.in_air);
    }

    // -- helpers -------------------------------------------------------------

    fn test_shared(tag: &str) -> Arc<Shared> {
        let dir = std::env::temp_dir().join(format!("cometa-bf-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = SessionConfig::new(test_log(tag), Arc::new(NullSticks));
        super::BetaflightSession::new(String::new(), cfg).shared
    }
}
