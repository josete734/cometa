//! Protocolo binario del enlace de sensores (ALLY-POD v1 ↔ ALLY-BASE v1 Hub ↔ Cometa).
//!
//! Port de `ally_neo/sensor_link.py`. Formato de cable compartido con el firmware
//! (`pod_feather_c6`, `pod_nanoc6`, `hub_ally_base`). Sin transporte aquí: el BLE se hará
//! con `btleplug` cuando exista el hardware; el framing y el estado son puros y testeables.

use std::sync::Mutex;

pub const POD_MAGIC: u16 = 0x4C41; // "AL" little-endian
pub const POD_VERSION: u8 = 1;
pub const GW_SYNC: &[u8; 2] = b"\xAA\x55";

pub const TLV_TOF_FRONT: u8 = 0x01;
pub const TLV_TOF_DOWN: u8 = 0x02;
pub const TLV_RADAR_TRACK: u8 = 0x03;
pub const TLV_BATTERY: u8 = 0x05;
pub const TLV_STATUS: u8 = 0x07;

pub const TOF_INVALID_MM: u16 = 0xFFFF;
pub const STATUS_FRONT_OK: u16 = 0x01;
pub const STATUS_DOWN_OK: u16 = 0x02;
pub const STATUS_LOW_BAT: u16 = 0x04;

pub const SERVICE_UUID: &str = "6e400001-b5a3-f393-e0a9-e50e24dcca9e";
pub const CHAR_TX_UUID: &str = "6e400003-b5a3-f393-e0a9-e50e24dcca9e";

/// CRC-16/CCITT-FALSE (poly 0x1021, init 0xFFFF), idéntico al firmware C++.
pub fn crc16_ccitt(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &byte in data {
        crc ^= (byte as u16) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x1021
            } else {
                crc << 1
            };
        }
    }
    crc
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TofSample {
    pub dist_mm: Option<u16>,
    pub strength: u16,
    pub temp_c: f64,
}

impl TofSample {
    pub fn dist_m(&self) -> Option<f64> {
        self.dist_mm.map(|d| d as f64 / 1000.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BatterySample {
    pub vbat_mv: u16,
    pub soc_pct: u8,
}

impl BatterySample {
    pub fn voltage_v(&self) -> f64 {
        self.vbat_mv as f64 / 1000.0
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PodPacket {
    pub version: u8,
    pub device_id: u8,
    pub seq: u8,
    pub t_pod_us: u32,
    pub tof_front: Option<TofSample>,
    pub tof_down: Option<TofSample>,
    pub status_flags: u16,
    pub battery: Option<BatterySample>,
    pub unknown_tlvs: Vec<(u8, Vec<u8>)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GatewayFrame {
    pub flags: u8,
    pub rssi_dbm: i8,
    pub t_gw_ms: u32,
    pub gateway_id: u8,
    pub pod: PodPacket,
    pub t_recv_monotonic: f64,
}

/// Codifica un paquete del pod (simulación, replay de banco y tests).
#[allow(clippy::too_many_arguments)]
pub fn encode_pod_packet(
    seq: u8,
    t_pod_us: u32,
    tof_front: Option<TofSample>,
    tof_down: Option<TofSample>,
    battery: Option<BatterySample>,
    status_flags: u16,
    device_id: u8,
    extra_tlvs: &[(u8, Vec<u8>)],
) -> Vec<u8> {
    let mut tlvs: Vec<(u8, Vec<u8>)> = Vec::new();
    for (tlv_type, sample) in [(TLV_TOF_FRONT, tof_front), (TLV_TOF_DOWN, tof_down)] {
        if let Some(s) = sample {
            let dist = s.dist_mm.unwrap_or(TOF_INVALID_MM);
            let temp_deci = (s.temp_c * 10.0).round() as i16;
            let mut v = Vec::new();
            v.extend_from_slice(&dist.to_le_bytes());
            v.extend_from_slice(&s.strength.to_le_bytes());
            v.extend_from_slice(&temp_deci.to_le_bytes());
            tlvs.push((tlv_type, v));
        }
    }
    if let Some(b) = battery {
        let mut v = Vec::new();
        v.extend_from_slice(&b.vbat_mv.to_le_bytes());
        v.push(b.soc_pct);
        tlvs.push((TLV_BATTERY, v));
    }
    tlvs.push((TLV_STATUS, status_flags.to_le_bytes().to_vec()));
    tlvs.extend_from_slice(extra_tlvs);

    let mut body = Vec::new();
    body.extend_from_slice(&POD_MAGIC.to_le_bytes());
    body.push(POD_VERSION);
    body.push(device_id);
    body.push(seq);
    body.extend_from_slice(&t_pod_us.to_le_bytes());
    body.push(tlvs.len() as u8);
    for (tlv_type, payload) in tlvs {
        body.push(tlv_type);
        body.push(payload.len() as u8);
        body.extend_from_slice(&payload);
    }
    body.extend_from_slice(&crc16_ccitt(&body).to_le_bytes());
    body
}

/// Valida el CRC16 y decodifica un paquete TLV del pod.
pub fn decode_pod_packet(raw: &[u8]) -> Result<PodPacket, String> {
    if raw.len() < 12 {
        return Err(format!("Pod packet too short: {} bytes", raw.len()));
    }
    let expected_crc = u16::from_le_bytes([raw[raw.len() - 2], raw[raw.len() - 1]]);
    let actual_crc = crc16_ccitt(&raw[..raw.len() - 2]);
    if expected_crc != actual_crc {
        return Err(format!(
            "Pod CRC mismatch: expected 0x{expected_crc:04X}, got 0x{actual_crc:04X}"
        ));
    }
    let magic = u16::from_le_bytes([raw[0], raw[1]]);
    if magic != POD_MAGIC {
        return Err(format!("Bad pod magic: 0x{magic:04X}"));
    }
    let version = raw[2];
    if version != POD_VERSION {
        return Err(format!("Unsupported pod protocol version: {version}"));
    }
    let (device_id, seq) = (raw[3], raw[4]);
    let t_pod_us = u32::from_le_bytes([raw[5], raw[6], raw[7], raw[8]]);
    let count = raw[9];

    let mut pos = 10usize;
    let end = raw.len() - 2;
    let mut tof_front = None;
    let mut tof_down = None;
    let mut battery = None;
    let mut status_flags = 0u16;
    let mut unknown = Vec::new();

    for _ in 0..count {
        if pos + 2 > end {
            return Err("Truncated TLV header".into());
        }
        let (tlv_type, tlv_len) = (raw[pos], raw[pos + 1] as usize);
        pos += 2;
        if pos + tlv_len > end {
            return Err("Truncated TLV payload".into());
        }
        let val = &raw[pos..pos + tlv_len];
        pos += tlv_len;

        if (tlv_type == TLV_TOF_FRONT || tlv_type == TLV_TOF_DOWN) && tlv_len == 6 {
            let dist_raw = u16::from_le_bytes([val[0], val[1]]);
            let strength = u16::from_le_bytes([val[2], val[3]]);
            let temp_x10 = i16::from_le_bytes([val[4], val[5]]);
            let sample = TofSample {
                dist_mm: (dist_raw != TOF_INVALID_MM).then_some(dist_raw),
                strength,
                temp_c: temp_x10 as f64 / 10.0,
            };
            if tlv_type == TLV_TOF_FRONT {
                tof_front = Some(sample);
            } else {
                tof_down = Some(sample);
            }
        } else if tlv_type == TLV_BATTERY && tlv_len == 3 {
            battery = Some(BatterySample {
                vbat_mv: u16::from_le_bytes([val[0], val[1]]),
                soc_pct: val[2],
            });
        } else if tlv_type == TLV_STATUS && tlv_len == 2 {
            status_flags = u16::from_le_bytes([val[0], val[1]]);
        } else {
            unknown.push((tlv_type, val.to_vec()));
        }
    }

    Ok(PodPacket {
        version,
        device_id,
        seq,
        t_pod_us,
        tof_front,
        tof_down,
        status_flags,
        battery,
        unknown_tlvs: unknown,
    })
}

/// Envuelve un paquete del pod en la trama serie del hub (`AA 55 ... CRC16`).
pub fn encode_gateway_frame(
    pod_payload: &[u8],
    rssi_dbm: i8,
    t_gw_ms: u32,
    gateway_id: u8,
    flags: u8,
) -> Vec<u8> {
    let body_len = (7 + pod_payload.len()) as u16;
    let mut inner = Vec::new();
    inner.extend_from_slice(&body_len.to_le_bytes());
    inner.push(flags);
    inner.push(rssi_dbm as u8);
    inner.extend_from_slice(&t_gw_ms.to_le_bytes());
    inner.push(gateway_id);
    inner.extend_from_slice(pod_payload);
    let mut out = GW_SYNC.to_vec();
    out.extend_from_slice(&inner);
    out.extend_from_slice(&crc16_ccitt(&inner).to_le_bytes());
    out
}

/// Parser incremental con resincronización para el stream serie del hub.
#[derive(Default)]
pub struct GatewayStreamDecoder {
    buf: Vec<u8>,
    pub frames_ok: u64,
    pub frames_bad_crc: u64,
}

impl GatewayStreamDecoder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn feed(&mut self, chunk: &[u8], now: f64) -> Vec<GatewayFrame> {
        self.buf.extend_from_slice(chunk);
        let mut out = Vec::new();
        loop {
            let Some(idx) = self.buf.windows(2).position(|w| w == GW_SYNC) else {
                if self.buf.len() > 1 {
                    let keep = self.buf[self.buf.len() - 1];
                    self.buf.clear();
                    self.buf.push(keep);
                }
                break;
            };
            if idx > 0 {
                self.buf.drain(..idx);
            }
            if self.buf.len() < 4 {
                break;
            }
            let body_len = u16::from_le_bytes([self.buf[2], self.buf[3]]) as usize;
            if !(19..=256).contains(&body_len) {
                self.buf.drain(..2);
                continue;
            }
            let total_len = 2 + 2 + body_len + 2; // sync + len + body + crc16
            if self.buf.len() < total_len {
                break;
            }
            let inner = self.buf[2..4 + body_len].to_vec();
            let expected_crc = u16::from_le_bytes([self.buf[4 + body_len], self.buf[5 + body_len]]);
            if crc16_ccitt(&inner) != expected_crc {
                self.frames_bad_crc += 1;
                self.buf.drain(..2);
                continue;
            }
            let flags = self.buf[4];
            let rssi = self.buf[5] as i8;
            let t_gw_ms = u32::from_le_bytes([self.buf[6], self.buf[7], self.buf[8], self.buf[9]]);
            let gw_id = self.buf[10];
            let pod_bytes = self.buf[11..4 + body_len].to_vec();
            self.buf.drain(..total_len);

            match decode_pod_packet(&pod_bytes) {
                Ok(pod) => {
                    self.frames_ok += 1;
                    out.push(GatewayFrame {
                        flags,
                        rssi_dbm: rssi,
                        t_gw_ms,
                        gateway_id: gw_id,
                        pod,
                        t_recv_monotonic: now,
                    });
                }
                Err(_) => self.frames_bad_crc += 1,
            }
        }
        out
    }
}

/// Último estado del pod, seguro entre hilos y con caducidad (para el HUD).
pub struct SensorStore {
    latest: Mutex<Option<GatewayFrame>>,
    stale_after_s: f64,
}

impl SensorStore {
    pub fn new(stale_after_s: f64) -> Self {
        Self {
            latest: Mutex::new(None),
            stale_after_s,
        }
    }

    pub fn update(&self, frame: GatewayFrame) {
        *self.latest.lock().unwrap() = Some(frame);
    }

    /// `None` si no hay datos o si el último frame es más viejo que la ventana.
    pub fn latest(&self, now: f64) -> Option<GatewayFrame> {
        let guard = self.latest.lock().unwrap();
        let frame = guard.as_ref()?;
        if now - frame.t_recv_monotonic > self.stale_after_s {
            return None;
        }
        Some(frame.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc16_ccitt_standard_vector() {
        assert_eq!(crc16_ccitt(b"123456789"), 0x29B1);
    }

    #[test]
    fn pod_packet_roundtrip_dual_tof_battery_and_unknown_tlv() {
        let raw = encode_pod_packet(
            42,
            12_345_678,
            Some(TofSample {
                dist_mm: Some(4320),
                strength: 1850,
                temp_c: 31.5,
            }),
            Some(TofSample {
                dist_mm: Some(1850),
                strength: 2100,
                temp_c: 30.0,
            }),
            Some(BatterySample {
                vbat_mv: 3940,
                soc_pct: 78,
            }),
            STATUS_FRONT_OK | STATUS_DOWN_OK,
            1,
            &[(0x20, vec![0xDE, 0xAD])],
        );
        let pkt = decode_pod_packet(&raw).unwrap();
        assert_eq!(pkt.seq, 42);
        assert_eq!(pkt.t_pod_us, 12_345_678);
        let front = pkt.tof_front.unwrap();
        assert_eq!(front.dist_mm, Some(4320));
        assert_eq!(front.dist_m(), Some(4.32));
        let down = pkt.tof_down.unwrap();
        assert_eq!(down.dist_mm, Some(1850));
        assert_eq!(down.temp_c, 30.0);
        let batt = pkt.battery.unwrap();
        assert_eq!(batt.vbat_mv, 3940);
        assert_eq!(batt.soc_pct, 78);
        assert!((batt.voltage_v() - 3.94).abs() < 1e-9);
        assert_eq!(pkt.status_flags, STATUS_FRONT_OK | STATUS_DOWN_OK);
        assert_eq!(pkt.unknown_tlvs, vec![(0x20, vec![0xDE, 0xAD])]);
    }

    #[test]
    fn pod_out_of_range_maps_to_none() {
        let raw = encode_pod_packet(
            1,
            100,
            Some(TofSample {
                dist_mm: None,
                strength: 12,
                temp_c: 25.0,
            }),
            Some(TofSample {
                dist_mm: Some(900),
                strength: 1400,
                temp_c: 26.5,
            }),
            None,
            STATUS_DOWN_OK,
            1,
            &[],
        );
        let pkt = decode_pod_packet(&raw).unwrap();
        assert_eq!(pkt.tof_front.unwrap().dist_mm, None);
        assert_eq!(pkt.tof_front.unwrap().dist_m(), None);
        assert_eq!(pkt.tof_down.unwrap().dist_mm, Some(900));
    }

    #[test]
    fn gateway_stream_decoder_recovers_from_noise_split_and_bad_crc() {
        let pod1 = encode_pod_packet(
            10,
            1000,
            Some(TofSample {
                dist_mm: Some(3100),
                strength: 1500,
                temp_c: 28.0,
            }),
            Some(TofSample {
                dist_mm: Some(1200),
                strength: 1700,
                temp_c: 27.5,
            }),
            None,
            STATUS_FRONT_OK | STATUS_DOWN_OK,
            1,
            &[],
        );
        let pod2 = encode_pod_packet(
            11,
            51000,
            Some(TofSample {
                dist_mm: Some(3050),
                strength: 1520,
                temp_c: 28.0,
            }),
            Some(TofSample {
                dist_mm: Some(1180),
                strength: 1710,
                temp_c: 27.5,
            }),
            None,
            STATUS_FRONT_OK | STATUS_DOWN_OK,
            1,
            &[],
        );
        let f1 = encode_gateway_frame(&pod1, -68, 5000, 1, 0x01);
        let mut bad = encode_gateway_frame(&pod1, -70, 5020, 1, 0x01);
        let n = bad.len();
        bad[n - 1] ^= 0xFF; // CRC corrupto
        let f2 = encode_gateway_frame(&pod2, -72, 5050, 2, 0x01);

        let mut stream = b"\x00\xFFgarbage".to_vec();
        stream.extend_from_slice(&f1);
        stream.extend_from_slice(&bad);
        stream.extend_from_slice(&f2);

        let mut dec = GatewayStreamDecoder::new();
        let mut frames = Vec::new();
        for chunk in stream.chunks(7) {
            frames.extend(dec.feed(chunk, 100.0));
        }
        assert_eq!(frames.len(), 2);
        assert_eq!(dec.frames_ok, 2);
        assert_eq!(dec.frames_bad_crc, 1);
        assert_eq!(frames[0].rssi_dbm, -68);
        assert_eq!(frames[0].pod.seq, 10);
        assert_eq!(frames[1].rssi_dbm, -72);
        assert_eq!(frames[1].gateway_id, 2);
        assert_eq!(frames[1].pod.seq, 11);
    }

    #[test]
    fn sensor_store_staleness() {
        let store = SensorStore::new(1.0);
        let pod = encode_pod_packet(
            1,
            0,
            Some(TofSample {
                dist_mm: Some(2500),
                strength: 1200,
                temp_c: 25.0,
            }),
            None,
            None,
            STATUS_FRONT_OK,
            1,
            &[],
        );
        let mut dec = GatewayStreamDecoder::new();
        let frames = dec.feed(&encode_gateway_frame(&pod, -60, 10, 1, 0x01), 50.0);
        store.update(frames.into_iter().next().unwrap());
        assert!(store.latest(50.5).is_some());
        assert!(store.latest(51.5).is_none());
    }
}
