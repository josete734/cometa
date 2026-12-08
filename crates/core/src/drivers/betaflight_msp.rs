//! Núcleo MSP del driver Betaflight (plan sección 3): framing v2/v1, serial USB y
//! handshake de identificación.
//!
//! Elección de crate (decisión 2026-12-08): [`msp_protocol`] 0.1.2 para el parser
//! streaming `MspParser` byte a byte y las structs tipadas (`packed_struct`);
//! `async_msp_lib` se descarta: no aporta typings extra y nuestro engine es un
//! hilo bloqueante (mismo patrón que `neo.rs`/`mavlink.rs`), no async.
//!
//! Referencia codec (docs betaflight.com + código msp.c):
//! - Frame v1: `$M<` len cmd ... crc8-xor. Frame v2: `$X<` flag cmd:u16
//!   len:u16 ... crc8-DVB-S2. El FC responde en el MISMO formato en que se le
//!   escribe: v2 si se escribe v2, v1 si se escribe v1.
//! - Handshake INAV-style: `MSP_API_VERSION` → `MSP_FC_VARIANT` ("BTFL") →
//!   `MSP_FC_VERSION`. Betaflight moderno responde v2 a un frame v2; si solo
//!   habla v1, responde al frame v1 y la sesión entera cae a v1.

pub(crate) use msp_protocol::msp::commands::MspCommandCode as Cmd;
pub(crate) use msp_protocol::msp::data::MspPacketData;
pub(crate) use msp_protocol::msp::packet::{MspPacket, MspPacketDirection};
pub(crate) use msp_protocol::msp::parser::MspParser;
pub(crate) use msp_protocol::msp::structs::{
    MspApiVersion, MspFlightControllerVariant, MspFlightControllerVersion,
};

use msp_protocol::msp::packet::MspPacketParseError;
use packed_struct::PackedStruct;
use serialport::SerialPort;

/// Baud convencional de los puertos MSP de Betaflight (el VCP ignora el valor).
pub const MSP_BAUD: u32 = 115_200;

// ---------------------------------------------------------------------------
// Framing
// ---------------------------------------------------------------------------

/// Frame v2 completo `$X<flag cmd len … crc` para un request.
pub fn encode_v2(cmd: u16, payload: &[u8]) -> Result<Vec<u8>, MspPacketParseError> {
    let pkt = MspPacket {
        cmd,
        direction: MspPacketDirection::ToFlightController,
        data: MspPacketData::from(payload),
    };
    let mut out = vec![0u8; pkt.packet_size_bytes_v2()];
    pkt.serialize_v2(&mut out)?;
    Ok(out)
}

/// Frame v1 completo `$M<len cmd … crc8-xor`.
pub fn encode_v1(cmd: u16, payload: &[u8]) -> Result<Vec<u8>, MspPacketParseError> {
    let pkt = MspPacket {
        cmd,
        direction: MspPacketDirection::ToFlightController,
        data: MspPacketData::from(payload),
    };
    let mut out = vec![0u8; pkt.packet_size_bytes()];
    pkt.serialize(&mut out)?;
    Ok(out)
}

/// Envía un request en el formato negociado (el helper `send_request` del crate
/// solo habla v1; el engine necesita v2 por defecto).
pub fn send_versioned(
    port: &mut dyn SerialPort,
    cmd: Cmd,
    payload: &[u8],
    v2: bool,
) -> Result<(), String> {
    // MspPacketParseError no implementa Display (crate 0.1.2): se formatea con Debug.
    let bytes = match v2 {
        true => encode_v2(cmd as u16, payload).map_err(|e| format!("{e:?}"))?,
        false => encode_v1(cmd as u16, payload).map_err(|e| format!("{e:?}"))?,
    };
    port.write_all(&bytes).map_err(|e| e.to_string())
}

/// Lee frames del puerto hasta recibir la respuesta al `cmd` pedido.
///
/// El helper del crate (`read_until_response`) es v1-only y bloquea para siempre
/// si el FC contesta en v2; esta variante parsera ambos encabezados y respeta
/// timeout. El puerto debe tener timeout de lectura corto (la batería de tests
/// usa puertos UDP virtuales, el FC real es un VCP con timeout ~5 ms).
pub fn read_response(
    port: &mut dyn SerialPort,
    cmd: u16,
    timeout: std::time::Duration,
) -> Option<MspPacket> {
    let mut parser = MspParser::from_fc();
    let mut buf = [0u8; 256];
    let t0 = std::time::Instant::now();
    loop {
        match port.read(&mut buf) {
            Ok(0) => {}
            Ok(n) => {
                for &b in &buf[..n] {
                    if let Ok(Some(pkt)) = parser.parse(b) {
                        if pkt.cmd == cmd {
                            return Some(pkt);
                        }
                    }
                }
            }
            Err(_) => return None,
        }
        if t0.elapsed() >= timeout {
            return None;
        }
    }
}

/// Response con struct tipado (el decode_as del crate, envuelto en Option).
pub fn decode_as<T: PackedStruct>(pkt: &MspPacket) -> Option<T> {
    pkt.decode_as::<T>().ok()
}

// ---------------------------------------------------------------------------
// Identificación del FC
// ---------------------------------------------------------------------------

/// Qué FC hay detrás del puerto, según el handshake API/FC_VARIANT/FC_VERSION.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FcIdentity {
    /// Identificador ASCII de 4 bytes de MSP_FC_VARIANT ("BTFL", "INAV", …).
    pub variant: String,
    /// MSP_API_VERSION: (api_major, api_minor, msp_protocol_version).
    pub api_version: (u8, u8, u8),
    /// MSP_FC_VERSION: (major, minor, patch).
    pub fc_version: Option<(u8, u8, u8)>,
    /// MSP v2 operativo (false = la sesión entera cae a v1).
    pub is_v2: bool,
}

/// Handshake: API_VERSION en v2; si no responde, en v1 (fallback documentado:
/// "forzar v2 y dejar v1 como fallback"). Luego FC_VARIANT y FC_VERSION.
pub fn identify(port: &mut dyn SerialPort) -> Option<FcIdentity> {
    let mut is_v2 = true;
    let api = match ask_struct::<MspApiVersion>(port, Cmd::MSP_API_VERSION, true) {
        Some(a) => (a.api_version_major, a.api_version_minor, a.protocol_version),
        None => {
            is_v2 = false;
            let a = ask_struct::<MspApiVersion>(port, Cmd::MSP_API_VERSION, false)?;
            (a.api_version_major, a.api_version_minor, a.protocol_version)
        }
    };
    let variant = ask_struct::<MspFlightControllerVariant>(port, Cmd::MSP_FC_VARIANT, is_v2)?;
    let variant = String::from_utf8_lossy(&variant.identifier)
        .trim_end_matches('\0')
        .to_string();
    let fc_version = ask_struct::<MspFlightControllerVersion>(port, Cmd::MSP_FC_VERSION, is_v2)
        .map(|v| (v.major, v.minor, v.patch));
    Some(FcIdentity {
        variant,
        api_version: api,
        fc_version,
        is_v2,
    })
}

/// Petición + respuesta tipada de un comando MSP sin payload.
fn ask_struct<T: PackedStruct>(port: &mut dyn SerialPort, cmd: Cmd, v2: bool) -> Option<T> {
    send_versioned(port, cmd, &[], v2).ok()?;
    let pkt = read_response(port, cmd as u16, IDENT_TIMEOUT)?;
    decode_as::<T>(&pkt)
}

// ---------------------------------------------------------------------------
// Enumeración de puertos USB (VID:PID reales de FC Betaflight)
// ---------------------------------------------------------------------------

/// Vendors usados por las placas de vuelo, según las reglas udev oficiales de
/// Betaflight (docs betaflight.com building/docker) y el configurator.
/// `None` PID = todos los productos del vendor.
pub const FC_VID_PIDS: &[(u16, Option<u16>)] = &[
    (0x0483, Some(0x5740)), // STM32 VCP (F4/F7/H7)
    (0x0483, Some(0xDF11)), // STM32 DFU
    (0x28E9, Some(0x0189)), // GD32 DFU
    (0x28E9, Some(0x018A)), // GD32 VCP
    (0x2E3C, Some(0x5740)), // AT32 VCP
    (0x2E3C, Some(0xDF11)), // AT32 DFU
    (0x314B, Some(0x0106)), // APM32 DFU
    (0x3997, Some(0x5740)), // X32 VCP
    (0x396A, Some(0x1000)), // UM32 VCP
    (0x2E8A, Some(0x0009)), // RP2350 VCP
    (0x2E8A, Some(0x000F)), // RP2350 BOOTSEL
    // Puentes USB→UART de placas antiguas y adaptadores externos:
    (0x0483, None),         // resto de STMicro
    (0x28E9, None),         // resto de GD32
    (0x2E3C, None),         // resto de AT32
    (0x314B, None),         // resto de APM32
    (0x10C4, Some(0xEA60)), // Silicon Labs CP210x
    (0x10C4, Some(0xEA70)), // Silicon Labs CP2105
    (0x10C4, Some(0xEA71)), // Silicon Labs CP2108
    (0x0403, None),         // FTDI FT232/2232/4232/230x
    (0x1A86, None),         // WCH CH340/341/9102
    (0x067B, None),         // Prolific PL2303
    (0x04D8, Some(0x00DD)), // Microchip MCP2221
    (0x04D8, Some(0x00DF)), // Microchip MCP2200
    (0x303A, Some(0x1001)), // Espressif ESP32-S3/C3 USB-Serial/JTAG
];

/// Un puerto USB candidato a ser FC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SerialCandidate {
    pub name: String,
    pub vid: u16,
    pub pid: u16,
}

/// Puertos serie USB plausiblemente FC (VID:PID de la lista `FC_VID_PIDS`).
/// Si `preferred` está fijado (ajuste `betaflight_serial`), devuelve solo ese.
pub fn list_candidate_ports(preferred: &str) -> Vec<SerialCandidate> {
    let preferred = preferred.trim();
    let mut out = Vec::new();
    let Ok(ports) = serialport::available_ports() else {
        return out;
    };
    for p in ports {
        let serialport::SerialPortType::UsbPort(info) = p.port_type else {
            continue;
        };
        if !preferred.is_empty() {
            if p.port_name == preferred {
                out.push(SerialCandidate {
                    name: p.port_name,
                    vid: info.vid,
                    pid: info.pid,
                });
            }
            continue;
        }
        if let Some((_, want_pid)) = FC_VID_PIDS.iter().find(|(v, _)| *v == info.vid) {
            let matches = match want_pid {
                Some(w) => info.pid == *w,
                None => true,
            };
            if matches {
                out.push(SerialCandidate {
                    name: p.port_name,
                    vid: info.vid,
                    pid: info.pid,
                });
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Constantes de protocolo
// ---------------------------------------------------------------------------

/// Timeout de identificación (generoso: los VCP arrancan lento tras el boot).
pub const IDENT_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(400);
/// Centro de sticks en µs (Betaflight rango clásico 1000–2000).
pub const US_CENTER: u16 = 1500;
pub const US_MIN: u16 = 1000;
pub const US_MAX: u16 = 2000;
/// Sticks neutros de banco: AETR con throttle abajo (1000) y el resto a 1500.
pub const US_NEUTRAL_STICKS: [u16; 4] = [US_CENTER, US_CENTER, US_MIN, US_CENTER];

/// Eje [-1, 1] → µs ([1000, 2000], centro 1500).
pub fn us_axis(v: f64) -> u16 {
    (US_CENTER as f64 + v.clamp(-1.0, 1.0) * 500.0)
        .round()
        .clamp(US_MIN as f64, US_MAX as f64) as u16
}
