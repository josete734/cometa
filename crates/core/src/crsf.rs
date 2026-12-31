//! Enlace CRSF (Crossfire) por UART/serie para módulos ELRS externos, como el
//! BETAFPV ELRS Micro TX de 2,4 GHz.
//!
//! Puerto de radio de la emisora (distinto del UART del controlador de vuelo).
//! Definiciones de referencia de ExpressLRS, src/include/crsf_protocol.h.
//!
//! Trama: `[sync] [len] [type] [payload] [crc8]`
//! - `len` cuenta tipo + payload + CRC.
//! - CRC-8 poly 0xD5, calculado desde el byte de tipo hasta el final del payload.
//! - Acepta sincronismo CRSF, módulo y la dirección de la emisora (0xEA).

pub const SYNC: [u8; 3] = [0xC8, 0xEE, 0xEA];
/// Tamaño máximo de una trama CRSF completa.
pub const MAX_FRAME: usize = 64;
/// Baudios del enlace de mando (UART del módulo ELRS).
///
/// **No son 420 000.** Ese valor es el de Crossfire clásico. El firmware ELRS
/// solo acepta `400000` (hasta 250 Hz) o `921600` (hasta 500 Hz) entre otros;
/// lo dice su propia tabla de baudios en `CRSFHandset.cpp`. Verificado el
/// 2026-12-10 contra el código de ExpressLRS y la guía de BETAFPV.
///
/// Por defecto 921 600: el puente USB del Micro TX es un CP2102 clásico, que
/// no genera 400 000 sino 460 800 (+15 %, tabla AN205 de Silicon Labs) y el
/// módulo no engancha. 921 600 sale exacto en CP210x, CH340 y FTDI.
pub const BAUD_DEFAULT: u32 = 921_600;
/// Valor por defecto de ELRS/EdgeTX en un UART nativo o un CP2102N.
pub const BAUD_ALT: u32 = 400_000;

pub const TYPE_GPS: u8 = 0x02;
pub const TYPE_BATTERY: u8 = 0x08;
pub const TYPE_LINK_STATS: u8 = 0x14;
pub const TYPE_CHANNELS: u8 = 0x16;
pub const TYPE_ATTITUDE: u8 = 0x1E;
pub const TYPE_FLIGHT_MODE: u8 = 0x21;
/// Tramas que solo emite el propio módulo (no el dron): información del
/// dispositivo, estado de ELRS y sincronismo de mezclador (cada 200 ms).
pub const TYPE_DEVICE_INFO: u8 = 0x29;
pub const TYPE_ELRS_STATUS: u8 = 0x2E;
pub const TYPE_RADIO_ID: u8 = 0x3A;
pub const TYPE_DEVICE_PING: u8 = 0x28;
pub const TYPE_PARAM_WRITE: u8 = 0x2D;
/// The two questions of the ELRS script of any radio, from the radio (0xEA) to
/// the module (0xEE). They answer 0x29 and 0x2E. Field 0 is no setting: writing
/// to it only asks for the status.
pub const ASK_NAME: (u8, &[u8]) = (TYPE_DEVICE_PING, &[0xEE, 0xEA]);
pub const ASK_STATUS: (u8, &[u8]) = (TYPE_PARAM_WRITE, &[0xEE, 0xEA, 0, 0]);

/// Centro de un canal CRSF (1500 µs).
pub const CH_CENTER: u16 = 992;
/// Recorrido útil por lado: 992 ± 820 ≈ 172..1811 (el ±100 % estándar).
pub const CH_SPAN: u16 = 820;

/// CRC-8 poly 0xD5 que usa CRSF (distinto del CRC-8 de DUML).
pub fn crc8(data: &[u8]) -> u8 {
    let mut crc = 0u8;
    for &b in data {
        crc ^= b;
        for _ in 0..8 {
            crc = if crc & 0x80 != 0 {
                (crc << 1) ^ 0xD5
            } else {
                crc << 1
            };
        }
    }
    crc
}

/// Trama CRSF lista para escribir en el puerto.
pub fn frame(ftype: u8, payload: &[u8]) -> Vec<u8> {
    let len = payload.len() + 2; // tipo + payload + crc
    let mut out = Vec::with_capacity(len + 2);
    out.push(SYNC[0]);
    out.push(len as u8);
    out.push(ftype);
    out.extend_from_slice(payload);
    out.push(crc8(&out[2..]));
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Packet {
    pub ftype: u8,
    pub payload: Vec<u8>,
}

/// Parser incremental: acumula bytes y devuelve tramas completas y válidas.
/// Los bytes basura se descartan uno a uno hasta encontrar un sync plausible,
/// que es como se recupera un UART de un arranque a mitad de trama.
#[derive(Debug, Default)]
pub struct Parser {
    buf: Vec<u8>,
    discarded: u64,
}

impl Parser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Bytes descartados por no ser trama válida (diagnóstico).
    pub fn discarded(&self) -> u64 {
        self.discarded
    }

    pub fn push(&mut self, bytes: &[u8]) -> Vec<Packet> {
        self.buf.extend_from_slice(bytes);
        let mut out = Vec::new();
        loop {
            let Some(start) = self.buf.iter().position(|b| SYNC.contains(b)) else {
                self.discarded += self.buf.len() as u64;
                self.buf.clear();
                break;
            };
            if start > 0 {
                self.discarded += start as u64;
                self.buf.drain(..start);
            }
            if self.buf.len() < 3 {
                break;
            }
            let len = self.buf[1] as usize;
            // len incluye tipo + payload + crc; el mínimo es tipo + crc = 2.
            if len < 2 || len + 2 > MAX_FRAME {
                self.discarded += 1;
                self.buf.remove(0);
                continue;
            }
            let total = len + 2;
            if self.buf.len() < total {
                break;
            }
            let candidate = &self.buf[..total];
            if crc8(&candidate[2..total - 1]) != candidate[total - 1] {
                self.discarded += 1;
                self.buf.remove(0);
                continue;
            }
            out.push(Packet {
                ftype: candidate[2],
                payload: candidate[3..total - 1].to_vec(),
            });
            self.buf.drain(..total);
        }
        out
    }
}

/// 16 canales de 11 bits desde el payload de 0x16 (22 bytes).
pub fn decode_channels(payload: &[u8]) -> Option<[u16; 16]> {
    if payload.len() < 22 {
        return None;
    }
    let mut ch = [0u16; 16];
    let mut bit = 0usize;
    for slot in ch.iter_mut() {
        let byte = bit / 8;
        let shift = bit % 8;
        // 11 bits siempre cruzan el byte actual, y con shift alto alcanzan un
        // tercero: hay que leer una ventana de 3 bytes (no 2) o los canales se
        // desalinean a partir del segundo.
        let mut raw = u32::from(payload[byte]);
        if byte + 1 < payload.len() {
            raw |= u32::from(payload[byte + 1]) << 8;
        }
        if byte + 2 < payload.len() {
            raw |= u32::from(payload[byte + 2]) << 16;
        }
        *slot = ((raw >> shift) & 0x7FF) as u16;
        bit += 11;
    }
    Some(ch)
}

/// Empaqueta 16 canales de 11 bits en 22 bytes, en el orden en que los lee
/// `decode_channels` (LSB primero, sin huecos de relleno).
pub fn encode_channels(ch: &[u16; 16]) -> [u8; 22] {
    let mut out = [0u8; 22];
    let mut bit = 0usize;
    for value in ch.iter() {
        let v = u32::from(*value) & 0x7FF;
        for k in 0..11 {
            if v >> k & 1 == 1 {
                let pos = bit + k;
                out[pos / 8] |= 1 << (pos % 8);
            }
        }
        bit += 11;
    }
    out
}

/// Actitud 0x1E: grados desde radianes × 10000. Betaflight manda el cabeceo
/// positivo con el morro ABAJO; aquí se devuelve positivo = morro arriba.
pub fn decode_attitude(payload: &[u8]) -> Option<(f64, f64, f64)> {
    if payload.len() < 6 {
        return None;
    }
    let rd = |o: usize| i16::from_be_bytes([payload[o], payload[o + 1]]) as f64 / 10_000.0;
    Some((
        -rd(0).to_degrees(), // pitch
        rd(2).to_degrees(),  // roll
        rd(4).to_degrees(),  // yaw
    ))
}

/// Batería 0x08: (voltios, amperios, mAh consumidos, % restante).
pub fn decode_battery(payload: &[u8]) -> Option<(f64, f64, u32, u8)> {
    if payload.len() < 8 {
        return None;
    }
    let v = u16::from_be_bytes([payload[0], payload[1]]) as f64 / 10.0;
    let a = u16::from_be_bytes([payload[2], payload[3]]) as f64 / 10.0;
    let mah = u32::from_be_bytes([0, payload[4], payload[5], payload[6]]);
    let pct = payload[7].min(100);
    Some((v, a, mah, pct))
}

/// Estadísticas de enlace 0x14 de ELRS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LinkStats {
    /// Raw active antenna byte. CRSF uses magnitude, some ELRS TXs send signed dBm.
    pub uplink_rssi_dbm: u8,
    /// Calidad de enlace de subida en %.
    pub uplink_lq: u8,
    pub uplink_snr: i8,
    /// Packet rate, as an index whose meaning depends on the version of ELRS.
    pub rf_mode: u8,
    /// Potencia de transmisión del módulo: índice del enum de ELRS.
    pub tx_power_idx: u8,
    pub downlink_lq: u8,
}

impl LinkStats {
    /// dBm real (negativo), como lo espera el resto de la app.
    pub fn rssi_dbm(&self) -> i16 {
        // ELRS 4.x negates the seven-bit OTA magnitude at the transmitter.
        // Widen before abs so the signed boundary cannot overflow.
        -i16::from(self.uplink_rssi_dbm as i8).abs()
    }

    /// Potencia en mW según el enum de ELRS (0 = 0 mW y no «10 mW»).
    pub fn tx_power_mw(&self) -> u32 {
        match self.tx_power_idx {
            0 => 0,
            1 => 10,
            2 => 25,
            3 => 100,
            4 => 500,
            5 => 1000,
            6 => 2000,
            7 => 250,
            8 => 50,
            _ => 0,
        }
    }
}

pub fn decode_link_stats(payload: &[u8]) -> Option<LinkStats> {
    // 0x14 incluye DOS antenas antes de LQ, aunque el receptor sea simple.
    if payload.len() < 10 || payload[2] > 100 || payload[8] > 100 {
        return None;
    }
    Some(LinkStats {
        uplink_rssi_dbm: payload[usize::from(payload[4] == 1)],
        uplink_lq: payload[2],
        uplink_snr: payload[3] as i8,
        rf_mode: payload[5],
        tx_power_idx: payload[6],
        downlink_lq: payload[8],
    })
}

/// Name and firmware of an ELRS module (0x29). None for any other device: the
/// receiver answers the same frame, and only ELRS signs it like this.
pub fn decode_module_name(payload: &[u8]) -> Option<(String, [u8; 3])> {
    let text = payload.strip_prefix(&[0xEA, 0xEE])?;
    let end = text.iter().position(|b| *b == 0)?;
    let (name, rest) = (&text[..end], &text[end + 1..]);
    let printable = |b: &u8| b.is_ascii_graphic() || *b == b' ';
    if rest.len() < 12 || &rest[..4] != b"ELRS" || !name.iter().all(printable) {
        return None;
    }
    Some((
        String::from_utf8_lossy(name).into_owned(),
        [rest[9], rest[10], rest[11]],
    ))
}

/// What an ELRS module read from USB in its last whole second (0x2E).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModuleStatus {
    /// Frames that did not add up.
    pub bad: u8,
    pub good: u16,
    /// 1 linked · 4 another model · 8 armed · 32 and up: errors.
    pub flags: u8,
}

pub fn decode_module_status(payload: &[u8]) -> Option<ModuleStatus> {
    let &[0xEA, 0xEE, bad, high, low, flags, ..] = payload else {
        return None;
    };
    Some(ModuleStatus {
        bad,
        good: u16::from_be_bytes([high, low]),
        flags,
    })
}

/// Betaflight 4.5 and 2026.12 encode the FC state in CRSF frame 0x21.
/// A suffix is meaningful only on a known base name. In particular, !FS!
/// is a complete fault token, not a disarmed report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FcArm {
    Armed,
    Ready,
    Inhibited,
    RescueUnavailable,
    Failsafe,
    Unknown,
}

#[derive(Clone, Copy, Debug)]
pub struct FcMode<'a> {
    pub name: &'a str,
    pub arm: FcArm,
}

impl<'a> FcMode<'a> {
    pub fn parse(raw: &'a str) -> Self {
        if raw.starts_with("!FS!") {
            return Self {
                name: "!FS!",
                arm: FcArm::Failsafe,
            };
        }
        let (name, state) = match raw.as_bytes().last() {
            Some(b'*') => (&raw[..raw.len() - 1], FcArm::Ready),
            Some(b'!') => (&raw[..raw.len() - 1], FcArm::Inhibited),
            Some(b'?') => (&raw[..raw.len() - 1], FcArm::RescueUnavailable),
            _ => (raw, FcArm::Armed),
        };
        let arm = match name {
            "ANGL" | "POSH" | "PHFL" | "ALTH" | "PASS" | "CHIR" | "HOR" | "RTH" | "AIR"
            | "ACRO" => state,
            "STAB" | "MANU" if matches!(state, FcArm::Armed | FcArm::Ready) => state,
            "WAIT" if state == FcArm::Ready => state,
            _ => FcArm::Unknown,
        };
        Self { name, arm }
    }

    pub fn armed(self) -> Option<bool> {
        match self.arm {
            FcArm::Armed => Some(true),
            FcArm::Ready | FcArm::Inhibited | FcArm::RescueUnavailable => Some(false),
            FcArm::Failsafe | FcArm::Unknown => None,
        }
    }

    fn manual(self) -> bool {
        matches!(self.name, "STAB" | "ANGL" | "HOR" | "AIR" | "ACRO")
    }

    pub fn can_arm(self) -> bool {
        self.arm == FcArm::Ready && self.manual()
    }

    pub fn can_start(self, angle_only: bool) -> bool {
        self.arm == FcArm::Armed
            && self.manual()
            && (!angle_only || matches!(self.name, "STAB" | "ANGL"))
    }
}

/// Decode the transport independently of the flight mode vocabulary.
pub fn decode_flight_mode(payload: &[u8]) -> Option<String> {
    let text = payload.split(|&b| b == 0).next()?;
    (!text.is_empty() && text.len() <= 16 && text.iter().all(|b| b.is_ascii_graphic()))
        .then(|| String::from_utf8_lossy(text).into_owned())
}

/// GPS 0x02. Speed and course are those of its path over the ground.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GpsFix {
    pub lat: f64,
    pub lon: f64,
    pub speed_ms: f64,
    pub course_deg: f64,
    pub alt_m: f64,
    pub sats: u8,
}

pub fn decode_gps(payload: &[u8]) -> Option<GpsFix> {
    if payload.len() < 15 {
        return None;
    }
    let short = |at: usize| f64::from(u16::from_be_bytes([payload[at], payload[at + 1]]));
    let fix = GpsFix {
        lat: i32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]) as f64 / 1e7,
        lon: i32::from_be_bytes([payload[4], payload[5], payload[6], payload[7]]) as f64 / 1e7,
        speed_ms: short(8) / 36., // Tenths of km/h.
        course_deg: (short(10) / 100.).rem_euclid(360.),
        alt_m: short(12) - 1000.,
        sats: payload[14],
    };
    (fix.lat.abs() <= 90.0 && fix.lon.abs() <= 180.0).then_some(fix)
}

/// Posición de un eje normalizado (-1..1) al valor CRSF de 11 bits.
pub fn axis_to_channel(v: f64) -> u16 {
    let v = v.clamp(-1.0, 1.0);
    (f64::from(CH_CENTER) + v * f64::from(CH_SPAN)).round() as u16
}

/// Canal CRSF a posición normalizada, para pintar los sticks de vuelta.
pub fn channel_to_axis(ch: u16) -> f64 {
    (f64::from(ch) - f64::from(CH_CENTER)) / f64::from(CH_SPAN)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flight_mode_and_every_elrs_power_level_decode() {
        assert_eq!(decode_flight_mode(b"STAB*\0").as_deref(), Some("STAB*"));
        assert_eq!(decode_flight_mode(b"!ERR*\0junk").as_deref(), Some("!ERR*"));
        assert_eq!(decode_flight_mode(b"ACRO").as_deref(), Some("ACRO"));
        assert_eq!(decode_flight_mode(b"\0"), None);
        assert_eq!(decode_flight_mode(&[0xFF, b'A', 0]), None);
        let mw = |idx| {
            LinkStats {
                tx_power_idx: idx,
                ..Default::default()
            }
            .tx_power_mw()
        };
        let all: Vec<u32> = (0..=9).map(mw).collect();
        assert_eq!(all, [0, 10, 25, 100, 500, 1000, 2000, 250, 50, 0]);
    }

    #[test]
    fn crc8_matches_the_reference_implementation() {
        // poly 0xD5, init 0. Valores calculados con la implementación de
        // referencia (el mismo algoritmo que usa ELRS).
        assert_eq!(crc8(&[]), 0);
        assert_eq!(crc8(&[0x16]), 0xD3);
        assert_eq!(crc8(&[0x16, 0x00]), 0x8A);
    }

    #[test]
    fn a_frame_round_trips_through_the_parser() {
        let bytes = frame(TYPE_CHANNELS, &[0xAA; 22]);
        assert_eq!(bytes[0], SYNC[0]);
        assert_eq!(bytes[1], 24); // 1 tipo + 22 payload + 1 crc
        let mut p = Parser::new();
        let out = p.push(&bytes);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].ftype, TYPE_CHANNELS);
        assert_eq!(out[0].payload, vec![0xAA; 22]);
        assert_eq!(p.discarded(), 0);
    }

    #[test]
    fn parser_resyncs_after_garbage_and_split_reads() {
        let bytes = frame(TYPE_LINK_STATS, &[10, 20, 30, 0, 1, 2, 3, 4]);
        let mut p = Parser::new();
        assert!(p.push(&[0xFF, 0x00, 0x12]).is_empty());
        // Trama partida en dos lecturas del puerto.
        assert!(p.push(&bytes[..4]).is_empty());
        let out = p.push(&bytes[4..]);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].ftype, TYPE_LINK_STATS);
        assert!(p.discarded() >= 3);
    }

    #[test]
    fn a_corrupt_frame_is_rejected_not_delivered() {
        let mut bytes = frame(TYPE_ATTITUDE, &[1, 2, 3, 4, 5, 6]);
        let n = bytes.len();
        bytes[n - 1] ^= 0xFF;
        let mut p = Parser::new();
        assert!(p.push(&bytes).is_empty(), "CRC malo no debe entregarse");
    }

    #[test]
    fn channels_pack_and_unpack_without_drift() {
        // Valores de los extremos y del centro, que es donde un bit mal puesto
        // se nota: si el empaquetado se desalinea, 172 y 1811 se mezclan.
        let mut ch = [CH_CENTER; 16];
        ch[0] = 172;
        ch[1] = 1811;
        ch[15] = 2047;
        let packed = encode_channels(&ch);
        assert_eq!(decode_channels(&packed).unwrap(), ch);
    }

    #[test]
    fn attitude_and_battery_use_big_endian_units() {
        // pitch = 0.5 rad ≈ 28.6°, roll = -0.25 rad, yaw = 0
        let raw = |v: f64| ((v * 10_000.0).round() as i16).to_be_bytes();
        let mut p = Vec::new();
        p.extend_from_slice(&raw(0.5));
        p.extend_from_slice(&raw(-0.25));
        p.extend_from_slice(&raw(0.0));
        let (pitch, roll, _) = decode_attitude(&p).unwrap();
        assert!((pitch + 28.65).abs() < 0.05, "pitch {pitch}"); // BF: + is nose down
        assert!((roll + 14.32).abs() < 0.05, "roll {roll}");

        // Voltaje y corriente en decivoltios/decamperios, como los envía el FC
        // por CRSF: 125 = 12.5 V, 100 = 10.0 A.
        let batt = [0x00, 0x7D, 0x00, 0x64, 0x00, 0x01, 0x02, 87];
        let (v, a, mah, pct) = decode_battery(&batt).unwrap();
        assert!((v - 12.5).abs() < 0.01, "voltaje {v}");
        assert!((a - 10.0).abs() < 0.01, "corriente {a}");
        assert_eq!(mah, 258);
        assert_eq!(pct, 87);
    }

    #[test]
    fn link_stats_accept_both_rssi_sign_conventions_on_either_antenna() {
        for db in 1..=127u8 {
            for antenna in [0, 1] {
                for wire in [db, db.wrapping_neg()] {
                    let mut packet = [0, 0, 99, 13, antenna, 27, 8, 0, 100, 0];
                    packet[antenna as usize] = wire;
                    let stats = decode_link_stats(&packet).unwrap();
                    assert_eq!(stats.rssi_dbm(), -i16::from(db));
                    assert_eq!(stats.uplink_lq, 99);
                }
            }
        }
        assert_eq!(
            decode_link_stats(&[128, 0, 0, 0, 0, 0, 0, 0, 0, 0])
                .unwrap()
                .rssi_dbm(),
            -128
        );
    }

    #[test]
    fn link_stats_translate_power_and_rssi() {
        let p = [62, 75, 98, 9, 0, 1, 3, 67, 90, 2];
        let mut bytes = frame(TYPE_LINK_STATS, &p);
        bytes[0] = 0xea;
        assert_eq!(Parser::new().push(&bytes).len(), 1);
        assert!(decode_link_stats(&p[..9]).is_none());
        let mut other = p;
        other[4] = 1;
        assert_eq!(decode_link_stats(&other).unwrap().rssi_dbm(), -75);
        let s = decode_link_stats(&p).unwrap();
        assert_eq!(s.rssi_dbm(), -62);
        assert_eq!(s.uplink_lq, 98);
        assert_eq!(s.uplink_snr, 9);
        assert_eq!(s.rf_mode, 1);
        assert_eq!(s.tx_power_mw(), 100);
        assert_eq!(s.downlink_lq, 90);
    }

    #[test]
    fn the_module_says_its_firmware_and_how_many_frames_it_missed() {
        // Laid out as sendDeviceInformationPacket and sendELRSstatus of ELRS 4.1.0.
        let mut named = b"\xEA\xEEMicro TX\0ELRS\0\0\0\0\0\x04\x01\0".to_vec();
        named.extend([40, 0]);
        let told = Some(("Micro TX".to_string(), [4, 1, 0]));
        assert_eq!(decode_module_name(&named), told);
        let receiver = [&b"\xEA\xEC"[..], &named[2..]].concat();
        let other_maker = [&named[..11], b"TBS1", &named[15..]].concat();
        for wrong in [&receiver, &other_maker, &named[..18].to_vec(), &vec![]] {
            assert_eq!(decode_module_name(wrong), None, "{wrong:?}");
        }
        let status = [0xEA, 0xEE, 2, 0x01, 0x2C, 0b101, 0];
        assert_eq!(
            decode_module_status(&status),
            Some(ModuleStatus {
                bad: 2,
                good: 300,
                flags: 5
            })
        );
        assert_eq!(decode_module_status(&status[..5]), None);
        assert_eq!(decode_module_status(&[0xEA, 0xEC, 2, 1, 44, 5]), None);
    }

    #[test]
    fn gps_heading_is_not_altitude() {
        // 36.0 km/h towards 90.00°, at 50 m.
        let p = [
            0, 0, 0, 0, 0, 0, 0, 0, 0x01, 0x68, 0x23, 0x28, 0x04, 0x1a, 12,
        ];
        let fix = GpsFix {
            lat: 0.,
            lon: 0.,
            speed_ms: 10.,
            course_deg: 90.,
            alt_m: 50.,
            sats: 12,
        };
        assert_eq!(decode_gps(&p), Some(fix));
    }

    #[test]
    fn axes_map_to_the_standard_range() {
        assert_eq!(axis_to_channel(0.0), CH_CENTER);
        assert_eq!(axis_to_channel(1.0), CH_CENTER + CH_SPAN);
        assert_eq!(axis_to_channel(-1.0), CH_CENTER - CH_SPAN);
        // Fuera de rango se recorta, no se desborda.
        assert_eq!(axis_to_channel(5.0), CH_CENTER + CH_SPAN);
        assert!((channel_to_axis(CH_CENTER) - 0.0).abs() < 1e-9);
    }

    #[test]
    fn short_payloads_never_panic() {
        assert!(decode_channels(&[0; 21]).is_none());
        assert!(decode_attitude(&[0; 5]).is_none());
        assert!(decode_battery(&[0; 7]).is_none());
        assert!(decode_link_stats(&[0; 6]).is_none());
        assert!(decode_gps(&[0; 14]).is_none());
    }
}
