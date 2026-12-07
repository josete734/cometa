//! DUML v1 framing, CRCs, recursive tunnel parsing, and incremental stream decoder.
//!
//! Port byte-for-byte de `ally_neo/duml.py` (Cometa 1.7.2). Formato del DJI Neo 1/2
//! sobre UDP 9003 (SWUDP) y BLE GATT 0xFFF0:
//!   [0]     0x55 SOF
//!   [1:3]   (version << 10) | length   (version = 1 -> bit 10; length = 13 + len(payload))
//!   [3]     CRC-8  (reflected poly 0x8C, init 0x77) sobre [0:3]
//!   [4]     sender
//!   [5]     receiver
//!   [6:8]   seq    (uint16 LE)
//!   [8]     cmd_type / attr (0x00 push, 0x40 request, 0x80/0xC0 response)
//!   [9]     cmd_set
//!   [10]    cmd_id
//!   [11:-2] payload
//!   [-2:]   CRC-16 (reflected poly 0x8408, init 0x3692) sobre [0:-2]

pub const SOF: u8 = 0x55;

const CRC8_TABLE: [u8; 256] = build_crc8_table();
const CRC16_TABLE: [u16; 256] = build_crc16_table();

const fn build_crc8_table() -> [u8; 256] {
    let mut table = [0u8; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u8;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0x8C } else { c >> 1 };
            k += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
}

const fn build_crc16_table() -> [u16; 256] {
    let mut table = [0u16; 256];
    let mut i = 0;
    while i < 256 {
        let mut v = i as u16;
        let mut k = 0;
        while k < 8 {
            v = if v & 1 != 0 {
                (v >> 1) ^ 0x8408
            } else {
                v >> 1
            };
            k += 1;
        }
        table[i] = v;
        i += 1;
    }
    table
}

/// Reflected CRC-8 (poly 0x31 / 0x8C, seed 0x77) para la cabecera DUML [0:3].
pub fn crc8(data: &[u8], seed: u8) -> u8 {
    let mut c = seed;
    for &b in data {
        c = CRC8_TABLE[(c ^ b) as usize];
    }
    c
}

/// Reflected CRC-16 (poly 0x1021 / 0x8408, seed 0x3692) para la trama DUML.
pub fn crc16(data: &[u8], seed: u16) -> u16 {
    let mut v = seed;
    for &b in data {
        v = (v >> 8) ^ CRC16_TABLE[((v ^ b as u16) & 0xFF) as usize];
    }
    v
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DumlPacket {
    pub sender: u8,
    pub receiver: u8,
    pub seq: u16,
    pub cmd_type: u8,
    pub cmd_set: u8,
    pub cmd_id: u8,
    pub payload: Vec<u8>,
    pub version: u8,
}

impl DumlPacket {
    pub fn new(
        sender: u8,
        receiver: u8,
        seq: u16,
        cmd_type: u8,
        cmd_set: u8,
        cmd_id: u8,
        payload: impl Into<Vec<u8>>,
    ) -> Self {
        Self {
            sender,
            receiver,
            seq,
            cmd_type,
            cmd_set,
            cmd_id,
            payload: payload.into(),
            version: 1,
        }
    }

    pub fn encode(&self) -> Result<Vec<u8>, String> {
        let length = 13 + self.payload.len();
        if length > 0x3FF {
            return Err(format!("DUML frame too long: {length} bytes"));
        }
        let len_ver = (((self.version as u16) & 0x3F) << 10) | (length as u16 & 0x3FF);
        let mut out = Vec::with_capacity(length);
        out.extend_from_slice(&[SOF, (len_ver & 0xFF) as u8, ((len_ver >> 8) & 0xFF) as u8]);
        out.push(crc8(&out[0..3], 0x77));
        out.extend_from_slice(&[
            self.sender,
            self.receiver,
            (self.seq & 0xFF) as u8,
            ((self.seq >> 8) & 0xFF) as u8,
            self.cmd_type,
            self.cmd_set,
            self.cmd_id,
        ]);
        out.extend_from_slice(&self.payload);
        let c = crc16(&out, 0x3692);
        out.push((c & 0xFF) as u8);
        out.push(((c >> 8) & 0xFF) as u8);
        Ok(out)
    }

    pub fn decode(raw: &[u8]) -> Result<Self, String> {
        if raw.len() < 13 || raw[0] != SOF {
            return Err("invalid DUML frame header".into());
        }
        let word = raw[1] as u16 | ((raw[2] as u16) << 8);
        let length = (word & 0x3FF) as usize;
        let version = (word >> 10) as u8;
        if length != raw.len() || length < 13 {
            return Err(format!(
                "DUML length mismatch: header={length} actual={}",
                raw.len()
            ));
        }
        if crc8(&raw[0..3], 0x77) != raw[3] {
            return Err("DUML header CRC-8 mismatch".into());
        }
        let tail = raw[raw.len() - 2] as u16 | ((raw[raw.len() - 1] as u16) << 8);
        if crc16(&raw[..raw.len() - 2], 0x3692) != tail {
            return Err("DUML frame CRC-16 mismatch".into());
        }
        Ok(Self {
            sender: raw[4],
            receiver: raw[5],
            seq: raw[6] as u16 | ((raw[7] as u16) << 8),
            cmd_type: raw[8],
            cmd_set: raw[9],
            cmd_id: raw[10],
            payload: raw[11..raw.len() - 2].to_vec(),
            version,
        })
    }
}

impl std::fmt::Display for DumlPacket {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{:#04x}->{:#04x} set={:#04x} id={:#04x} type={:#04x} seq={} payload={}",
            self.sender,
            self.receiver,
            self.cmd_set,
            self.cmd_id,
            self.cmd_type,
            self.seq,
            hex(&self.payload)
        )
    }
}

/// Hex en minúsculas sin separadores (como `bytes.hex()` de Python).
pub fn hex(data: &[u8]) -> String {
    let mut s = String::with_capacity(data.len() * 2);
    for b in data {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

pub fn encode(
    sender: u8,
    receiver: u8,
    seq: u16,
    cmd_type: u8,
    cmd_set: u8,
    cmd_id: u8,
    payload: &[u8],
) -> Vec<u8> {
    DumlPacket::new(sender, receiver, seq, cmd_type, cmd_set, cmd_id, payload)
        .encode()
        .expect("frame length checked by caller")
}

/// Toda trama DUML v1 válida en `buf`, recursando en túneles 0x51/0x01 (depth < 2).
pub fn parse_frames(buf: &[u8], recurse_tunnel: bool) -> Vec<DumlPacket> {
    let mut out = Vec::new();
    parse_into(buf, recurse_tunnel, 0, &mut out);
    out
}

fn parse_into(buf: &[u8], recurse: bool, depth: u8, out: &mut Vec<DumlPacket>) {
    let n = buf.len();
    let mut i = 0usize;
    while i < n {
        if buf[i] != SOF {
            i += 1;
            continue;
        }
        if i + 4 > n {
            break;
        }
        let word = buf[i + 1] as u16 | ((buf[i + 2] as u16) << 8);
        let length = (word & 0x3FF) as usize;
        if length < 13 || i + length > n || crc8(&buf[i..i + 3], 0x77) != buf[i + 3] {
            i += 1;
            continue;
        }
        let chunk = &buf[i..i + length];
        let tail = chunk[length - 2] as u16 | ((chunk[length - 1] as u16) << 8);
        if crc16(&chunk[..length - 2], 0x3692) != tail {
            i += 1;
            continue;
        }
        let pkt = DumlPacket {
            sender: chunk[4],
            receiver: chunk[5],
            seq: chunk[6] as u16 | ((chunk[7] as u16) << 8),
            cmd_type: chunk[8],
            cmd_set: chunk[9],
            cmd_id: chunk[10],
            payload: chunk[11..length - 2].to_vec(),
            version: (word >> 10) as u8,
        };
        let is_tunnel = pkt.cmd_set == 0x51 && pkt.cmd_id == 0x01 && depth < 2;
        let inner = pkt.payload.clone();
        out.push(pkt);
        if recurse && is_tunnel {
            parse_into(&inner, true, depth + 1, out);
        }
        i += length;
    }
}

pub fn parse_all(buf: &[u8]) -> Vec<DumlPacket> {
    parse_frames(buf, true)
}

/// Decoder incremental acotado de tramas DUML v1 (notificaciones BLE fragmentadas).
pub struct DumlStreamDecoder {
    max_buffer: usize,
    buffer: Vec<u8>,
    pub discarded_bytes: usize,
}

impl DumlStreamDecoder {
    pub fn new(max_buffer: usize) -> Self {
        assert!(
            max_buffer >= 1024,
            "max_buffer must hold at least one max DUML frame"
        );
        Self {
            max_buffer,
            buffer: Vec::new(),
            discarded_bytes: 0,
        }
    }

    pub fn feed(&mut self, data: &[u8]) -> Vec<DumlPacket> {
        self.buffer.extend_from_slice(data);
        if self.buffer.len() > self.max_buffer {
            // Tirar el prefijo viejo antes que atascar el receptor BLE; nunca pánico si data > max_buffer.
            let overflow = self.buffer.len() - self.max_buffer;
            self.discarded_bytes += overflow;
            self.buffer.drain(..overflow);
        }
        let mut frames = Vec::new();
        while !self.buffer.is_empty() {
            let marker = match self.buffer.iter().position(|&b| b == SOF) {
                Some(m) => m,
                None => {
                    self.discarded_bytes += self.buffer.len();
                    self.buffer.clear();
                    break;
                }
            };
            if marker > 0 {
                self.discarded_bytes += marker;
                self.buffer.drain(..marker);
            }
            if self.buffer.len() < 4 {
                break;
            }
            let word = self.buffer[1] as u16 | ((self.buffer[2] as u16) << 8);
            let length = (word & 0x3FF) as usize;
            let version = (word >> 10) as u8;
            if length < 13 || crc8(&self.buffer[0..3], 0x77) != self.buffer[3] {
                self.buffer.remove(0);
                self.discarded_bytes += 1;
                continue;
            }
            if self.buffer.len() < length {
                break;
            }
            let candidate = self.buffer[..length].to_vec();
            let decoded = if version == 1 {
                DumlPacket::decode(&candidate).ok()
            } else {
                None
            };
            match decoded {
                Some(pkt) => {
                    self.buffer.drain(..length);
                    frames.push(pkt);
                }
                None => {
                    // Falso inicio: se suelta solo ese byte, o se llevaría por delante
                    // la trama buena de detrás.
                    self.buffer.remove(0);
                    self.discarded_bytes += 1;
                }
            }
        }
        frames
    }
}

impl Default for DumlStreamDecoder {
    fn default() -> Self {
        Self::new(4096)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_fly_exact_capture_bytes() {
        let raw = DumlPacket::new(0x02, 0x03, 0x8865, 0x40, 0x03, 0x2A, [0x01])
            .encode()
            .unwrap();
        assert_eq!(hex(&raw), "550e04660203658840032a01df87");
        let pkt = DumlPacket::decode(&raw).unwrap();
        assert_eq!(
            (
                pkt.sender,
                pkt.receiver,
                pkt.seq,
                pkt.cmd_type,
                pkt.cmd_set,
                pkt.cmd_id,
                pkt.payload
            ),
            (0x02, 0x03, 0x8865, 0x40, 0x03, 0x2A, vec![0x01])
        );
    }

    #[test]
    fn crc_mismatch_rejected() {
        let mut raw = encode(0x02, 0x07, 1, 0x40, 0x07, 0x07, b"");
        let last = raw.len() - 1;
        raw[last] ^= 0xFF;
        assert!(DumlPacket::decode(&raw).unwrap_err().contains("CRC-16"));
        assert!(parse_frames(&raw, true).is_empty());

        let mut bad_hdr = encode(0x02, 0x07, 1, 0x40, 0x07, 0x07, b"");
        bad_hdr[3] ^= 0x01;
        assert!(DumlPacket::decode(&bad_hdr).unwrap_err().contains("CRC-8"));
    }

    #[test]
    fn stream_decoder_fragmented_with_noise() {
        let f1 = encode(0x07, 0x02, 0x0101, 0xC0, 0x07, 0x45, b"\x00\x02");
        let f2 = encode(0x07, 0x02, 0x0102, 0x40, 0x07, 0x46, b"\x01");
        let mut stream = vec![0xAA, 0xBB, 0x55, 0x00, 0x00, 0x00];
        stream.extend_from_slice(&f1);
        stream.push(0xFF);
        stream.extend_from_slice(&f2);
        let mut dec = DumlStreamDecoder::default();
        let mut got = Vec::new();
        for chunk in stream.chunks(5) {
            got.extend(dec.feed(chunk));
        }
        assert_eq!(got.len(), 2);
        assert_eq!(
            (got[0].cmd_id, got[0].payload.as_slice()),
            (0x45, b"\x00\x02".as_slice())
        );
        assert_eq!(
            (got[1].cmd_id, got[1].payload.as_slice()),
            (0x46, b"\x01".as_slice())
        );
        assert!(dec.discarded_bytes >= 7);
        assert_eq!(crc8(&f1[0..3], 0x77), f1[3]);
        assert_eq!(
            crc16(&f1[..f1.len() - 2], 0x3692),
            f1[f1.len() - 2] as u16 | ((f1[f1.len() - 1] as u16) << 8)
        );
    }

    #[test]
    fn stream_decoder_keeps_real_frame_behind_false_start() {
        // Un 0x55 suelto con cabecera válida por azar no puede tragarse la trama buena.
        let mut fake = vec![0x55, 30, 0x04];
        fake.push(crc8(&fake, 0x77));
        let real = DumlPacket::new(0x02, 0x07, 7, 0x40, 0x07, 0x45, b"hola".to_vec())
            .encode()
            .unwrap();
        let mut buf = fake;
        buf.extend_from_slice(&real);
        buf.extend_from_slice(&[0u8; 20]);
        let mut dec = DumlStreamDecoder::default();
        let got = dec.feed(&buf);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].payload, b"hola");
    }

    #[test]
    fn too_long_frame_rejected() {
        let pkt = DumlPacket::new(0x02, 0x03, 1, 0x40, 0x03, 0x2A, vec![0u8; 1024]);
        assert!(pkt.encode().is_err());
    }

    #[test]
    fn stream_decoder_chunk_larger_than_max_buffer_recovers_without_panic() {
        let mut dec = DumlStreamDecoder::new(1024);
        let real = DumlPacket::new(0x02, 0x07, 42, 0x40, 0x07, 0x45, b"ok".to_vec())
            .encode()
            .unwrap();
        let mut big = vec![0xEE; 5000];
        big.extend_from_slice(&real);
        let got = dec.feed(&big);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].payload, b"ok");
        assert!(dec.discarded_bytes >= 5000 - 1024);
    }
}
