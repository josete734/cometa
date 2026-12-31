//! Read-only MSP requests. A separate, typed path accepts just a single
//! confirmed accelerometer calibration. It never accepts a caller's opcode.
//!
//! Tres garantías, todas comprobadas por tests:
//! 1. [`FcLink::request`] solo admite códigos de [`ALLOWED`] (lecturas). Todo lo
//!    demás se rechaza antes de tocar el puerto.
//! 2. [`FcLink::request`] nunca lleva payload. El único comando con argumentos
//!    de lectura permitido es `MSP_DATAFLASH_READ` (71) por [`FcLink::read_dataflash_chunk`],
//!    que exige MSP v2 y fija siempre `compress = 0`.
//! 3. Este fichero es el único del banco que abre un puerto serie, y solo lo
//!    hace cuando el usuario pulsa «Conectar» ([`open`]); listar puertos
//!    ([`list_ports`]) no abre ninguno.

use super::proto::cmd;
use crate::drivers::betaflight::msp::{encode_v1, encode_v2, MspPacketDirection, MspParser};
use sha2::{Digest, Sha256};
use std::io::{ErrorKind, Read, Write};
use std::time::{Duration, Instant};

/// Generic request allowlist. Only read requests
/// («out message» en `msp_protocol.h` 4.5.3). Ningún `MSP_SET_*`, ni
/// `MSP_REBOOT` (68), `MSP_DATAFLASH_ERASE` (72), `MSP_SET_ARMING_DISABLED`
/// (99), `MSP_SET_RAW_RC` (200), `MSP_ACC_CALIBRATION` (205),
/// `MSP_SET_MOTOR` (214) o `MSP_EEPROM_WRITE` (250).
pub const ALLOWED: &[u16] = &[
    cmd::API_VERSION,
    cmd::FC_VARIANT,
    cmd::FC_VERSION,
    cmd::BOARD_INFO,
    cmd::BUILD_INFO,
    cmd::NAME,
    cmd::BATTERY_CONFIG,
    cmd::MODE_RANGES,
    cmd::FEATURE_CONFIG,
    cmd::RX_CONFIG,
    cmd::CF_SERIAL_CONFIG,
    cmd::ARMING_CONFIG,
    cmd::DATAFLASH_SUMMARY,
    cmd::DATAFLASH_READ,
    cmd::FAILSAFE_CONFIG,
    cmd::SENSOR_CONFIG,
    cmd::STATUS,
    cmd::RAW_IMU,
    cmd::MOTOR,
    cmd::RC,
    cmd::ATTITUDE,
    cmd::ALTITUDE,
    cmd::ANALOG,
    cmd::BOXNAMES,
    cmd::BOXIDS,
    cmd::SENSOR_ALIGNMENT,
    cmd::BATTERY_STATE,
    cmd::MOTOR_TELEMETRY,
    cmd::STATUS_EX,
    cmd::UID,
    cmd::MSP2_COMMON_SERIAL_CONFIG,
];

pub fn is_allowed(code: u16) -> bool {
    ALLOWED.contains(&code)
}

/// Lo que sabe leer y escribir el enlace: un puerto serie o, en los tests, el mock.
pub trait Transport: Read + Write + Send {}
impl<T: Read + Write + Send> Transport for T {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkError {
    /// El código no está en la lista blanca: no se ha enviado nada.
    Refused(u16),
    /// El FC no contestó a tiempo.
    Timeout(u16),
    /// El FC contestó con error (`$X!`): comando no soportado.
    Unsupported(u16),
    /// El puerto ha desaparecido (desenchufado o reinicio del FC).
    Gone(String),
}

impl std::fmt::Display for LinkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused(c) => write!(f, "MSP {c} rechazado: no es una lectura"),
            Self::Timeout(c) => write!(f, "MSP {c} sin respuesta"),
            Self::Unsupported(c) => write!(f, "MSP {c} no soportado por el FC"),
            Self::Gone(e) => write!(f, "puerto perdido: {e}"),
        }
    }
}

/// Plazo de respuesta por petición (el VCP contesta en ~1 ms).
pub const REPLY_TIMEOUT: Duration = Duration::from_millis(250);

/// Enlace con parser persistente: una respuesta partida entre dos lecturas
/// no se pierde, y las tramas que no se han pedido (OSD por MSP) se ignoran.
pub struct FcLink {
    io: Box<dyn Transport>,
    parser: MspParser,
    // STATUS_EX has no transaction ID. At most one unanswered request may
    // exist on this link. If its reply never arrives, only reopening recovers.
    status_pending: bool,
    pub v2: bool,
    /// Peticiones enviadas y rechazadas por la lista blanca.
    pub sent: u64,
    pub refused: u64,
}

impl FcLink {
    pub fn new(io: Box<dyn Transport>) -> Self {
        Self {
            io,
            parser: MspParser::from_fc(),
            status_pending: false,
            v2: true,
            sent: 0,
            refused: 0,
        }
    }

    /// Pide `code` (sin payload) y devuelve el payload de su respuesta.
    pub fn request(&mut self, code: u16, timeout: Duration) -> Result<Vec<u8>, LinkError> {
        // DATAFLASH_READ exige argumentos de dirección/tamaño vía `read_dataflash_chunk`.
        if code == cmd::DATAFLASH_READ {
            self.refused += 1;
            return Err(LinkError::Refused(code));
        }
        self.exchange(code, &[], timeout, |_| true)
    }

    /// Lee un bloque de la flash de Blackbox (`MSP_DATAFLASH_READ = 71`, `compress = 0`).
    /// Exige MSP v2; si la sesión cayó a v1 rechaza sin enviar nada.
    pub fn read_dataflash_chunk(
        &mut self,
        address: u32,
        size: u16,
        timeout: Duration,
    ) -> Result<super::proto::DataflashChunk, LinkError> {
        if !self.v2 || !is_allowed(cmd::DATAFLASH_READ) {
            self.refused += 1;
            return Err(LinkError::Refused(cmd::DATAFLASH_READ));
        }
        let req = super::proto::dataflash_read_request(address, size);
        // A late block of an earlier request is not this one: skip it.
        let mine =
            |d: &[u8]| super::proto::dataflash_read_reply(d).is_none_or(|c| c.address == address);
        let raw = self.exchange(cmd::DATAFLASH_READ, &req, timeout, mine)?;
        super::proto::dataflash_read_reply(&raw).ok_or(LinkError::Unsupported(cmd::DATAFLASH_READ))
    }

    fn exchange(
        &mut self,
        code: u16,
        payload: &[u8],
        timeout: Duration,
        accept: impl Fn(&[u8]) -> bool,
    ) -> Result<Vec<u8>, LinkError> {
        // En v1 el código ocupa un byte: el crate truncaría 0x1009 a 0x09.
        if !is_allowed(code) || (!self.v2 && code > 0xFF) {
            self.refused += 1;
            return Err(LinkError::Refused(code));
        }
        self.transfer(code, payload, timeout, accept)
    }

    // Neither 240 nor 205 is available through the generic request API.
    // A nonzero trim must be reviewed before a command that clears both.
    pub(super) fn zero_trims(&mut self) -> bool {
        self.v2
            && self
                .transfer(240, &[], REPLY_TIMEOUT, |_| true)
                .is_ok_and(|v| v == [0; 4])
    }

    pub(super) fn calibrate(&mut self, _: super::calibration::Permit) -> bool {
        self.v2
            && self
                .transfer(205, &[], REPLY_TIMEOUT, |_| true)
                .is_ok_and(|v| v.is_empty())
    }

    fn transfer(
        &mut self,
        code: u16,
        payload: &[u8],
        timeout: Duration,
        accept: impl Fn(&[u8]) -> bool,
    ) -> Result<Vec<u8>, LinkError> {
        let frame = match self.v2 {
            true => encode_v2(code, payload),
            false => encode_v1(code, payload),
        }
        .map_err(|_| LinkError::Refused(code))?;
        let status = code == cmd::STATUS_EX;
        let t0 = Instant::now();
        let mut sent = false;
        let mut buf = [0u8; 4096];
        loop {
            // After a timeout, first consume the outstanding status without
            // sending a probe. Other commands can still use the link.
            let blocked = status && self.status_pending;
            if !sent && !blocked {
                if !self.status_pending {
                    self.parser = MspParser::from_fc();
                }
                self.io
                    .write_all(&frame)
                    .and_then(|_| self.io.flush())
                    .map_err(|e| LinkError::Gone(e.to_string()))?;
                self.sent += 1;
                sent = true;
            }
            match self.io.read(&mut buf) {
                // EOF: el VCP puede devolver 0 al cerrarse. Sin pausa esto es
                // un busy-spin al 100 % de CPU hasta el plazo.
                Ok(0) => std::thread::sleep(Duration::from_millis(1)),
                Ok(n) => {
                    let mut answer = None;
                    for &b in &buf[..n] {
                        let Ok(Some(pkt)) = self.parser.parse(b) else {
                            continue;
                        };
                        if matches!(pkt.direction, MspPacketDirection::ToFlightController) {
                            continue;
                        }
                        if self.status_pending && pkt.cmd == cmd::STATUS_EX {
                            self.status_pending = false;
                            continue;
                        }
                        if !sent || pkt.cmd != code || answer.is_some() {
                            continue;
                        }
                        let data = pkt.data.as_slice();
                        answer = match pkt.direction {
                            MspPacketDirection::FromFlightController if accept(data) => {
                                Some(Ok(data.to_vec()))
                            }
                            MspPacketDirection::Unsupported => {
                                Some(Err(LinkError::Unsupported(code)))
                            }
                            _ => None,
                        };
                        // A late status may follow another answer in this read.
                        if answer.is_some() && !self.status_pending {
                            break;
                        }
                    }
                    if let Some(reply) = answer {
                        // A blocking read can finish after the deadline. The
                        // reply was consumed, but cannot confirm disarm now.
                        if status && t0.elapsed() >= timeout {
                            return Err(LinkError::Timeout(code));
                        }
                        return reply;
                    }
                }
                Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) => {}
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(LinkError::Gone(e.to_string())),
            }
            if t0.elapsed() >= timeout {
                if status && sent {
                    self.status_pending = true;
                }
                return Err(LinkError::Timeout(code));
            }
        }
    }

    /// Saludo: `MSP_API_VERSION` en v2 y, si no contesta, en v1 (la sesión
    /// entera sigue en el formato que haya funcionado).
    pub fn handshake(&mut self) -> Result<(u8, u8), LinkError> {
        for v2 in [true, false] {
            self.v2 = v2;
            match self.request(cmd::API_VERSION, REPLY_TIMEOUT) {
                Ok(d) => {
                    return super::proto::api_version(&d)
                        .ok_or(LinkError::Timeout(cmd::API_VERSION))
                }
                Err(LinkError::Timeout(_)) => continue,
                Err(e) => return Err(e),
            }
        }
        Err(LinkError::Timeout(cmd::API_VERSION))
    }
}

/// VCP USB de las placas Betaflight (`usbd_desc.c` y `ports::FC_VCP`):
/// STM32, GD32, AT32, APM32, X32, UM32, WCH y RP2350.
/// Los puentes USB-UART (CP210x, CH340…) no se listan: suelen ser radios o GPS.
pub const FC_VCP: [(u16, u16); 9] = [
    (0x0483, 0x5740), // STM32 VCP
    (0x0483, 0x3256), // STM32 VCP + HID
    (0x28E9, 0x018A), // GD32
    (0x2E3C, 0x5740), // AT32
    (0x314B, 0x5740), // APM32
    (0x3997, 0x5740), // X32
    (0x396A, 0x1000), // UM32
    (0x1A86, 0xE205), // WCH CH32
    (0x2E8A, 0x0009), // RP2350
];

/// Un puerto candidato. Del número de serie USB (que sale del UID del MCU)
/// solo se guarda un resumen.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct BenchPort {
    pub name: String,
    pub vid: u16,
    pub pid: u16,
    pub product: Option<String>,
    pub serial_hash: Option<String>,
}

/// Resumen corto (SHA-256) de un identificador de la unidad: sirve para
/// reconocerla sin publicar el número.
pub fn short_hash(raw: &[u8]) -> String {
    let d = Sha256::digest([b"cometa-bench:".as_slice(), raw].concat());
    d[..6].iter().map(|b| format!("{b:02x}")).collect()
}

// serialport 4.10.1 returns IOCalloutDevice and IODialinDevice for the same
// macOS service. Only collapse an exact pair, never just a shared serial.
fn macos_callout<'a>(dialin: &BenchPort, ports: &'a [BenchPort]) -> Option<&'a BenchPort> {
    if !cfg!(any(target_os = "macos", test)) {
        return None;
    }
    let suffix = dialin.name.strip_prefix("/dev/tty.")?;
    if suffix.is_empty() || suffix.contains('/') {
        return None;
    }
    let mut pair = ports
        .iter()
        .filter(|p| p.name == dialin.name || p.name.strip_prefix("/dev/cu.") == Some(suffix));
    let (a, b) = (pair.next()?, pair.next()?);
    if pair.next().is_some()
        || a.name == b.name
        || a.vid != b.vid
        || a.pid != b.pid
        || a.serial_hash != b.serial_hash
        || a.product != b.product
    {
        return None;
    }
    Some(if a.name == dialin.name { b } else { a })
}

fn distinct_ports(ports: &[BenchPort]) -> impl Iterator<Item = &BenchPort> + Clone {
    ports
        .iter()
        .filter(move |p| macos_callout(p, ports).is_none())
}

/// Puertos de FC conectados. Solo enumera: no abre ninguno.
pub fn list_ports() -> Vec<BenchPort> {
    let Ok(ports) = serialport::available_ports() else {
        return Vec::new();
    };
    let ports: Vec<_> = ports
        .into_iter()
        .filter_map(|p| {
            let serialport::SerialPortType::UsbPort(info) = p.port_type else {
                return None;
            };
            FC_VCP.contains(&(info.vid, info.pid)).then(|| BenchPort {
                name: p.port_name,
                vid: info.vid,
                pid: info.pid,
                product: info.product,
                serial_hash: info.serial_number.map(|s| short_hash(s.as_bytes())),
            })
        })
        .collect();
    if cfg!(target_os = "macos") {
        distinct_ports(&ports).cloned().collect()
    } else {
        ports
    }
}

/// Busca la misma unidad tras una reenumeración USB:
/// 1. Coincidencia exacta por `serial_hash` (aunque el nombre COM haya cambiado).
/// 2. Si no hay serie, coincidencia por mismo nombre y `(vid, pid)`.
/// 3. Si no coincide el nombre, único puerto disponible con el mismo `(vid, pid)`.
pub fn find_reopen_port(target: &BenchPort, available: &[BenchPort]) -> Option<BenchPort> {
    // Never fall back to a reused COM number if the original had a serial.
    let mut candidates = distinct_ports(available).filter(|p| {
        p.vid == target.vid
            && p.pid == target.pid
            && (target.serial_hash.is_none() || p.serial_hash == target.serial_hash)
    });
    if target.serial_hash.is_none() {
        let preferred = macos_callout(target, available).unwrap_or(target);
        let mut exact = candidates.clone().filter(|p| p.name == preferred.name);
        if let Some(p) = exact.next() {
            return exact.next().is_none().then(|| p.clone());
        }
    }
    let first = candidates.next()?;
    candidates.next().is_none().then(|| first.clone())
}

/// Errores clasificados al abrir un puerto serie del banco.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenError {
    /// Otro proceso tiene el puerto abierto en exclusiva (p. ej. Betaflight Configurator en Windows).
    Busy(String),
    /// El puerto ya no está conectado.
    NotFound(String),
    /// Otro fallo del sistema operativo.
    Other(String),
}

impl OpenError {
    pub fn is_busy(&self) -> bool {
        matches!(self, Self::Busy(_))
    }

    pub fn message(&self) -> String {
        match self {
            Self::Busy(port) => format!(
                "Puerto ocupado ({port}) · Lo está usando otro programa: cierra Betaflight Configurator."
            ),
            Self::NotFound(_) => "La placa ya no está enchufada".into(),
            // Linux: the user is not in the group that owns the serial ports.
            Self::Other(m) if m.to_ascii_lowercase().contains("permission denied") => {
                "Sin permiso para abrir el puerto · Añade tu usuario al grupo dialout y vuelve a iniciar sesión.".into()
            }
            Self::Other(_) => "No se ha podido abrir el puerto USB".into(),
        }
    }
}

/// Clasifica un error de apertura de puerto serie (Windows `ERROR_ACCESS_DENIED=5` /
/// `ERROR_SHARING_VIOLATION=32` / `ERROR_BUSY=170`, Unix `EBUSY=16` / `EACCES`).
pub fn classify_open_error(
    port_name: &str,
    io_kind: Option<ErrorKind>,
    raw_os_error: Option<i32>,
    description: &str,
) -> OpenError {
    let lower = description.to_ascii_lowercase();
    let busy_os = matches!(raw_os_error, Some(5 | 16 | 32 | 170));
    // Unix EACCES (PermissionDenied) is not "busy": only Windows sharing/denied
    // errors (raw_os 5/16/32/170) mean another program owns the port.
    let busy_kind = matches!(io_kind, Some(ErrorKind::ResourceBusy));
    let busy_text = lower.contains("access is denied")
        || lower.contains("acceso denegado")
        || lower.contains("in use")
        || lower.contains("busy")
        || lower.contains("sharing violation")
        || lower.contains("ocupado");
    if busy_os || busy_kind || busy_text {
        return OpenError::Busy(port_name.to_string());
    }
    let missing_kind = matches!(io_kind, Some(ErrorKind::NotFound));
    let missing_text = lower.contains("no such file")
        || lower.contains("not found")
        || lower.contains("cannot find the file")
        || lower.contains("no está");
    if missing_kind || missing_text {
        return OpenError::NotFound(port_name.to_string());
    }
    OpenError::Other(description.to_string())
}

/// `raw_os` de un error de serialport: su `ErrorKind::Io` no guarda el número,
/// así que sale del texto que el SO escribió en la descripción (`os error 5`).
/// Sin él, un `PermissionDenied` de Unix (EACCES=13) se confundía con «ocupado».
pub fn raw_os_from_error(kind: &serialport::ErrorKind, description: &str) -> Option<i32> {
    if matches!(kind, serialport::ErrorKind::NoDevice) {
        return Some(2); // ENOENT / ERROR_FILE_NOT_FOUND
    }
    description.split_once("os error ").and_then(|(_, rest)| {
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        digits.parse().ok()
    })
}

/// Abre el puerto de la FC. Es el único `serialport::new` del banco.
pub fn open(name: &str) -> Result<Box<dyn Transport>, OpenError> {
    let mut port = serialport::new(name, crate::drivers::betaflight::msp::MSP_BAUD)
        .timeout(Duration::from_millis(20))
        .open()
        .map_err(|e| {
            let (io_kind, raw_os) = match &e.kind {
                serialport::ErrorKind::Io(k) => {
                    (Some(*k), raw_os_from_error(&e.kind, &e.description))
                }
                serialport::ErrorKind::NoDevice => (Some(ErrorKind::NotFound), None),
                _ => (None, None),
            };
            classify_open_error(name, io_kind, raw_os, &e.description)
        })?;
    // DTR y RTS a falso (como `ports::abrir`): un pulso de DTR puede reiniciar
    // la FC o sacarla del modo en que esté. El VCP ignora ambos en marcha, así
    // que no perdemos nada y evitamos despertar la controladora por accidente.
    let _ = port.write_data_terminal_ready(false);
    let _ = port.write_request_to_send(false);
    Ok(Box::new(port))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench::mock::{MockFc, Scenario};
    use crate::drivers::betaflight::msp::{MspPacket, MspPacketData};
    use std::collections::VecDeque;

    /// Comandos de escritura o peligrosos que nunca deben salir.
    const DANGEROUS: [u16; 14] = [
        11,     // MSP_SET_NAME
        35,     // MSP_SET_MODE_RANGE
        37,     // MSP_SET_FEATURE_CONFIG
        68,     // MSP_REBOOT
        72,     // MSP_DATAFLASH_ERASE
        99,     // MSP_SET_ARMING_DISABLED
        200,    // MSP_SET_RAW_RC
        205,    // MSP_ACC_CALIBRATION
        208,    // MSP_RESET_CONF
        214,    // MSP_SET_MOTOR
        245,    // MSP_SET_PASSTHROUGH
        250,    // MSP_EEPROM_WRITE
        0x100A, // MSP2_COMMON_SET_SERIAL_CONFIG
        0x3003, // MSP2_SEND_DSHOT_COMMAND
    ];

    #[test]
    fn every_setter_and_dangerous_id_is_refused_before_the_port() {
        let fc = MockFc::new(Scenario::usb_only());
        let log = fc.log();
        let mut link = FcLink::new(Box::new(fc));
        let mut refused = 0;
        // Todo el rango v1, los setters 200-255 y unos cuantos v2.
        for code in (0..=255u16).chain([0x1000, 0x100A, 0x3000, 0x3003, 0xFFFF]) {
            if !is_allowed(code) {
                assert_eq!(
                    link.request(code, Duration::from_millis(1)),
                    Err(LinkError::Refused(code))
                );
                refused += 1;
            }
        }
        for code in DANGEROUS {
            assert!(!is_allowed(code), "{code} no puede estar permitido");
        }
        for code in 200..=255 {
            assert!(!is_allowed(code), "setter {code}");
        }
        assert!(log.lock().unwrap().received.is_empty(), "nada llegó al FC");
        assert_eq!(link.refused, refused);
        assert_eq!(link.sent, 0);
    }

    #[test]
    fn allowed_reads_reach_the_fc_and_unsolicited_frames_are_ignored() {
        let mut fc = MockFc::new(Scenario::usb_only());
        fc.push_displayport = true; // el OSD por MSP mete tramas sin pedir
        let log = fc.log();
        let mut link = FcLink::new(Box::new(fc));
        assert_eq!(link.handshake(), Ok((1, 46)));
        let d = link.request(cmd::FC_VARIANT, REPLY_TIMEOUT).unwrap();
        assert_eq!(d, b"BTFL");
        let received = log.lock().unwrap().received.clone();
        assert_eq!(received, [cmd::API_VERSION, cmd::FC_VARIANT]);
        assert!(received.iter().all(|c| is_allowed(*c)));
    }

    #[test]
    fn a_reply_split_across_reads_is_not_lost() {
        let mut fc = MockFc::new(Scenario::usb_only());
        fc.chunk = 3; // el mock entrega de 3 en 3 bytes
        let mut link = FcLink::new(Box::new(fc));
        let d = link.request(cmd::STATUS_EX, REPLY_TIMEOUT).unwrap();
        assert_eq!(super::super::proto::status(&d).unwrap().cycle_us, 309);
    }

    // The first request sees a disarmed board. It arms before the next request.
    // Delay that first reply without changing the mock's MSP framing.
    enum Delay {
        UntilRetry,
        Split,
        AfterAnotherReply,
        BlockingRead,
    }

    struct DelayedStatus {
        fc: MockFc,
        first: Option<Delay>,
        held: Vec<u8>,
    }

    impl Write for DelayedStatus {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            let n = self.fc.write(buf)?;
            self.fc.scenario.armed = true;
            Ok(n)
        }

        fn flush(&mut self) -> std::io::Result<()> {
            self.fc.flush()
        }
    }

    impl Read for DelayedStatus {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            match self.first.take() {
                Some(Delay::UntilRetry) => return Err(ErrorKind::TimedOut.into()),
                Some(Delay::Split) => return self.fc.read(&mut buf[..5]),
                Some(Delay::AfterAnotherReply) => {
                    let n = self.fc.read(buf)?;
                    self.held.extend_from_slice(&buf[..n]);
                    return Err(ErrorKind::TimedOut.into());
                }
                Some(Delay::BlockingRead) => std::thread::sleep(Duration::from_millis(10)),
                None => {}
            }
            let n = self.fc.read(buf)?;
            let end = n + self.held.len();
            buf[n..end].copy_from_slice(&self.held);
            self.held.clear();
            Ok(end)
        }
    }

    #[test]
    fn a_late_disarmed_status_never_confirms_the_next_request() {
        for v2 in [true, false] {
            for delay in [
                Delay::UntilRetry,
                Delay::Split,
                Delay::AfterAnotherReply,
                Delay::BlockingRead,
            ] {
                let fc = MockFc::new(Scenario::usb_only());
                let log = fc.log();
                let interleaved = matches!(delay, Delay::AfterAnotherReply);
                let timeout = match delay {
                    Delay::BlockingRead => Duration::from_millis(2),
                    _ => Duration::ZERO,
                };
                let mut link = FcLink::new(Box::new(DelayedStatus {
                    fc,
                    first: Some(delay),
                    held: Vec::new(),
                }));
                link.v2 = v2;
                assert_eq!(
                    link.request(cmd::STATUS_EX, timeout),
                    Err(LinkError::Timeout(cmd::STATUS_EX))
                );
                let mut expected = vec![cmd::STATUS_EX];
                if interleaved {
                    assert_eq!(
                        link.request(cmd::FC_VARIANT, REPLY_TIMEOUT).unwrap(),
                        b"BTFL"
                    );
                    expected.push(cmd::FC_VARIANT);
                }
                let fresh = link.request(cmd::STATUS_EX, REPLY_TIMEOUT).unwrap();
                assert!(super::super::proto::status(&fresh).unwrap().armed());
                expected.push(cmd::STATUS_EX);
                assert_eq!(log.lock().unwrap().received, expected);
                assert_eq!((link.sent, link.refused), (expected.len() as u64, 0));
            }
        }
    }

    #[test]
    fn a_missing_status_keeps_status_unknown_without_another_request() {
        let fc = MockFc::new(Scenario::usb_only());
        let log = fc.log();
        let mut link = FcLink::new(Box::new(fc));
        log.lock().unwrap().silent = true;
        let missing = Err(LinkError::Timeout(cmd::STATUS_EX));
        assert_eq!(link.request(cmd::STATUS_EX, Duration::ZERO), missing);
        log.lock().unwrap().silent = false;
        assert_eq!(
            link.request(cmd::STATUS_EX, Duration::from_millis(2)),
            missing
        );
        assert_eq!(
            link.request(cmd::FC_VARIANT, REPLY_TIMEOUT).unwrap(),
            b"BTFL"
        );
        assert_eq!(link.request(cmd::STATUS_EX, Duration::ZERO), missing);
        assert_eq!(
            log.lock().unwrap().received,
            [cmd::STATUS_EX, cmd::FC_VARIANT]
        );
        assert_eq!((link.sent, link.refused), (2, 0));
    }

    /// Transporte de test: entrega `pending` en la primera lectura tras el primer
    /// `write`; después se comporta como un puerto en silencio.
    struct DiscardFirst {
        pending: VecDeque<u8>,
        armed: bool,
        /// Devolver EOF (Ok(0)) en vez de TimedOut.
        eof: bool,
    }

    impl Read for DiscardFirst {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if !self.pending.is_empty() && self.armed {
                let n = buf.len().min(self.pending.len());
                for (dst, src) in buf.iter_mut().zip(self.pending.drain(..n)) {
                    *dst = src;
                }
                return Ok(n);
            }
            match self.eof {
                true => Ok(0),
                false => Err(std::io::Error::from(ErrorKind::TimedOut)),
            }
        }
    }

    impl Write for DiscardFirst {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.armed = true;
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// El parser se reinicia en cada petición. Las tramas que llegan MIENTRAS
    /// corre el `exchange` se descartan si no son del comando pedido, aunque vengan
    /// de la petición anterior (p. ej. el eco o un `MSP_DISPLAYPORT` suelto).
    #[test]
    fn a_foreign_reply_is_discarded_and_the_real_one_wins() {
        let mut transport = DiscardFirst {
            pending: VecDeque::new(),
            armed: false,
            eof: false,
        };
        // Respuesta atrasada de OTRO comando, seguida de la respuesta buena.
        for b in reply_bytes(cmd::DISPLAYPORT, &[0x01]).unwrap() {
            transport.pending.push_back(b);
        }
        let expected = reply_bytes(cmd::BATTERY_STATE, &[0xAA, 0xAA]).unwrap();
        for b in &expected {
            transport.pending.push_back(*b);
        }
        let mut link = FcLink::new(Box::new(transport));
        assert_eq!(
            link.request(cmd::BATTERY_STATE, Duration::from_millis(50)),
            Ok(vec![0xAA, 0xAA]),
            "solo vale la respuesta del comando pedido"
        );
    }

    /// Respuesta del FC (dirección `>`) en MSP v2: `encode_v2` escribe `<` (eco).
    fn reply_bytes(
        code: u16,
        payload: &[u8],
    ) -> Result<Vec<u8>, msp_protocol::msp::packet::MspPacketParseError> {
        let pkt = MspPacket {
            cmd: code,
            direction: MspPacketDirection::FromFlightController,
            data: MspPacketData::from(payload),
        };
        let mut out = vec![0u8; pkt.packet_size_bytes_v2()];
        pkt.serialize_v2(&mut out)?;
        Ok(out)
    }

    #[test]
    fn eof_does_not_busy_spin() {
        // Ok(0) sin pausa quema CPU al 100 % hasta el plazo; con la pausa de 1 ms
        // el hilo duerme y el resultado sigue siendo un timeout limpio.
        let transport = DiscardFirst {
            pending: VecDeque::new(),
            armed: false,
            eof: true,
        };
        let mut link = FcLink::new(Box::new(transport));
        let t0 = Instant::now();
        assert_eq!(
            link.request(cmd::FC_VARIANT, Duration::from_millis(20)),
            Err(LinkError::Timeout(cmd::FC_VARIANT))
        );
        assert!(t0.elapsed() >= Duration::from_millis(20));
    }

    #[test]
    fn raw_os_error_is_recovered_from_the_description() {
        let io = |e: std::io::Error| serialport::ErrorKind::Io(e.kind());
        let denied = io(std::io::Error::from_raw_os_error(5));
        assert_eq!(
            raw_os_from_error(&denied, "Access is denied. (os error 5)"),
            Some(5)
        );
        // Sin número en el texto no hay código que clasificar.
        let eacces = io(std::io::Error::new(
            ErrorKind::PermissionDenied,
            "permission denied",
        ));
        assert_eq!(raw_os_from_error(&eacces, "Permission denied"), None);
        // Windows: SHARING_VIOLATION (32) y ERROR_BUSY (170) llegan en el texto.
        for code in [5, 16, 32, 170] {
            let text = format!("X (os error {code})");
            assert_eq!(raw_os_from_error(&denied, &text), Some(code));
            let err = classify_open_error(
                "COM4",
                Some(ErrorKind::PermissionDenied),
                raw_os_from_error(&denied, &text),
                &text,
            );
            assert!(err.is_busy(), "os error {code} debe ser «ocupado»");
        }
    }

    #[test]
    fn handshake_falls_back_to_v1() {
        let mut fc = MockFc::new(Scenario::usb_only());
        fc.v1_only = true;
        let mut link = FcLink::new(Box::new(fc));
        assert_eq!(link.handshake(), Ok((1, 46)));
        assert!(!link.v2);
        // Un comando v2 no se puede codificar en v1: se rechaza, no se manda.
        assert_eq!(
            link.request(cmd::MSP2_COMMON_SERIAL_CONFIG, REPLY_TIMEOUT),
            Err(LinkError::Refused(cmd::MSP2_COMMON_SERIAL_CONFIG))
        );
    }

    #[test]
    fn unplugging_is_reported_as_gone() {
        let fc = MockFc::new(Scenario::usb_only());
        let log = fc.log();
        let mut link = FcLink::new(Box::new(fc));
        log.lock().unwrap().unplugged = true;
        assert!(matches!(
            link.request(cmd::STATUS_EX, REPLY_TIMEOUT),
            Err(LinkError::Gone(_))
        ));
    }

    #[test]
    fn serial_hash_is_short_and_stable() {
        let h = short_hash(b"0123456789AB");
        assert_eq!(h.len(), 12);
        assert_eq!(h, short_hash(b"0123456789AB"));
        assert_ne!(h, short_hash(b"0123456789AC"));
    }

    #[test]
    fn dataflash_read_requires_v2_and_dedicated_method() {
        let mut fc = MockFc::new(Scenario::usb_only());
        fc.v1_only = true;
        let mut link = FcLink::new(Box::new(fc));
        assert_eq!(link.handshake(), Ok((1, 46)));
        assert!(!link.v2);
        assert_eq!(
            link.read_dataflash_chunk(0, 4096, REPLY_TIMEOUT),
            Err(LinkError::Refused(cmd::DATAFLASH_READ))
        );
        // Incluso en v2, `request(DATAFLASH_READ)` sin payload se rechaza.
        let mut link_v2 = FcLink::new(Box::new(MockFc::new(Scenario::usb_only())));
        assert_eq!(
            link_v2.request(cmd::DATAFLASH_READ, REPLY_TIMEOUT),
            Err(LinkError::Refused(cmd::DATAFLASH_READ))
        );
    }

    #[test]
    fn a_macos_callout_and_dialin_are_one_candidate_even_after_renumbering() {
        let target = BenchPort {
            name: "/dev/cu.usbmodem101".into(),
            vid: 0x0483,
            pid: 0x5740,
            product: Some("Betaflight".into()),
            serial_hash: Some(short_hash(b"UNIT-A")),
        };
        let callout = BenchPort {
            name: "/dev/cu.usbmodem201".into(),
            ..target.clone()
        };
        let dialin = BenchPort {
            name: "/dev/tty.usbmodem201".into(),
            ..target.clone()
        };
        for pair in [
            [callout.clone(), dialin.clone()],
            [dialin.clone(), callout.clone()],
        ] {
            assert!(distinct_ports(&pair).eq([&callout]));
            assert_eq!(find_reopen_port(&target, &pair), Some(callout.clone()));
            assert_eq!(find_reopen_port(&dialin, &pair), Some(callout.clone()));
        }
        assert_eq!(
            find_reopen_port(&target, std::slice::from_ref(&dialin)),
            Some(dialin.clone())
        );
        // A second board with the very same serial still makes the choice
        // ambiguous, even if the original name happens to be present.
        let other = BenchPort {
            name: "/dev/tty.usbmodem101".into(),
            ..target.clone()
        };
        assert!(find_reopen_port(&target, &[target.clone(), dialin.clone()]).is_none());
        assert!(find_reopen_port(
            &target,
            &[callout.clone(), other, dialin.clone(), target.clone()]
        )
        .is_none());
        assert!(
            find_reopen_port(&target, &[callout.clone(), dialin.clone(), dialin.clone()]).is_none()
        );
        let different = BenchPort {
            product: Some("Other".into()),
            ..dialin
        };
        assert!(find_reopen_port(&target, &[callout, different]).is_none());
    }

    #[test]
    fn a_macos_alias_needs_the_entire_device_name_and_matching_usb_details() {
        let callout = BenchPort {
            name: "/dev/cu.usbmodem101".into(),
            vid: 0x0483,
            pid: 0x5740,
            product: None,
            serial_hash: None,
        };
        let dialin = BenchPort {
            name: "/dev/tty.usbmodem101".into(),
            ..callout.clone()
        };
        let other = BenchPort {
            name: "/dev/cu.usbmodem102".into(),
            ..callout.clone()
        };
        let ports = [dialin.clone(), other.clone(), callout.clone()];
        assert!(distinct_ports(&ports).eq([&other, &callout]));
        assert_eq!(find_reopen_port(&dialin, &ports), Some(callout.clone()));
        assert_eq!(find_reopen_port(&other, &ports), Some(other.clone()));
        let moved = BenchPort {
            name: "/dev/cu.usbmodem103".into(),
            ..callout.clone()
        };
        assert!(find_reopen_port(&moved, &ports).is_none());
        for mismatch in [
            BenchPort {
                vid: 0x2e3c,
                ..dialin.clone()
            },
            BenchPort {
                pid: 0x3256,
                ..dialin.clone()
            },
            BenchPort {
                serial_hash: Some(short_hash(b"UNIT-B")),
                ..dialin.clone()
            },
            BenchPort {
                name: "/dev/tty.usbmodem1011".into(),
                ..dialin.clone()
            },
            BenchPort {
                name: "/dev/tty.usbModem101".into(),
                ..dialin.clone()
            },
            callout.clone(),
        ] {
            let pair = [callout.clone(), mismatch];
            assert!(distinct_ports(&pair).eq(pair.iter()));
        }
        for suffix in ["", "usbmodem/101"] {
            let pair = [
                BenchPort {
                    name: format!("/dev/cu.{suffix}"),
                    ..callout.clone()
                },
                BenchPort {
                    name: format!("/dev/tty.{suffix}"),
                    ..dialin.clone()
                },
            ];
            assert!(distinct_ports(&pair).eq(pair.iter()));
        }
    }

    #[test]
    fn reopen_matches_by_serial_hash_then_vid_pid_across_renumbering() {
        let target = BenchPort {
            name: "COM5".into(),
            vid: 0x0483,
            pid: 0x5740,
            product: Some("Betaflight".into()),
            serial_hash: Some(short_hash(b"UNIT-A")),
        };
        let renumbered = BenchPort {
            name: "COM9".into(),
            vid: 0x0483,
            pid: 0x5740,
            product: Some("Betaflight".into()),
            serial_hash: Some(short_hash(b"UNIT-A")),
        };
        let other = BenchPort {
            name: "COM5".into(),
            vid: 0x0483,
            pid: 0x5740,
            product: Some("Betaflight".into()),
            serial_hash: Some(short_hash(b"UNIT-B")),
        };
        // Aunque otra placa ocupe COM5, elige COM9 por coincidencia de serie.
        let mut reused = target.clone();
        reused.serial_hash = None;
        assert!(find_reopen_port(&target, &[reused]).is_none());
        let mut wrong_pid = target.clone();
        wrong_pid.pid = 0x3256;
        assert!(find_reopen_port(&target, &[wrong_pid]).is_none());
        assert!(find_reopen_port(&target, &[target.clone(), renumbered.clone()]).is_none());
        assert_eq!(
            find_reopen_port(&target, &[other.clone(), renumbered.clone()]),
            Some(renumbered)
        );
        // Sin serie, reencuentra por único VID:PID aunque cambie de nombre COM.
        let no_serial_target = BenchPort {
            serial_hash: None,
            ..target.clone()
        };
        let single_vid_pid = BenchPort {
            name: "COM12".into(),
            serial_hash: None,
            ..target
        };
        assert_eq!(
            find_reopen_port(&no_serial_target, std::slice::from_ref(&single_vid_pid)),
            Some(single_vid_pid)
        );
    }

    #[test]
    fn open_errors_detect_busy_com_port() {
        // Windows: Betaflight Configurator tiene COM4 abierto -> Access is denied (5).
        let busy = classify_open_error(
            "COM4",
            Some(ErrorKind::PermissionDenied),
            Some(5),
            "Access is denied. (os error 5)",
        );
        assert!(busy.is_busy());
        assert!(busy.message().contains("Puerto ocupado (COM4)"));
        assert!(busy.message().contains("Betaflight Configurator"));

        // macOS/Linux: EBUSY (16)
        let busy_unix = classify_open_error(
            "/dev/cu.usbmodem14101",
            Some(ErrorKind::ResourceBusy),
            Some(16),
            "Resource busy",
        );
        assert!(busy_unix.is_busy());

        // Puerto desconectado
        let missing = classify_open_error(
            "COM4",
            Some(ErrorKind::NotFound),
            None,
            "The system cannot find the file specified",
        );
        assert_eq!(missing, OpenError::NotFound("COM4".into()));
    }
}
