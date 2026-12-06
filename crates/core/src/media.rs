//! QuickTransfer de medios del dron: lista DUML 0x00/0x26/0x27 y descarga HTTP /v1.
//! Port de `ally_neo/media.py` (protocolo verificado contra KonradIT/osmosis).
//! En el Neo 1 la lista se rechaza con d6; se porta para cuando haya captura de DJI Fly.

pub const HEADER: usize = 10;
pub const CHUNK0_EXTRA: usize = 8;
pub const FINAL_FLAG: u16 = 0x1000;

pub const SUB_QUERY: u8 = 0x00;
pub const SUB_REPLY: u8 = 0x01;
pub const SUB_PROCEED: u8 = 0x02;
pub const SUB_STATE: u8 = 0x03;
pub const SUB_RELEASE: u8 = 0x04;

/// Captura de referencia (osmosis §28); seq y cursor se sobrescriben.
const QUERY: &str = "4a0021100c0000000000010000002d000d0100ffffffffffffffff000100000000";

fn hex_bytes(h: &str) -> Vec<u8> {
    (0..h.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap())
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaFile {
    pub file_index: u32,
    pub size: u32,
    pub duration_s: u16,
    pub mtime_raw: u32,
    pub fps_code: u8,
    pub res_code: u8,
}

impl MediaFile {
    pub fn is_video(&self) -> bool {
        self.duration_s > 0
    }
    pub fn name(&self) -> String {
        let folder = (self.file_index >> 16) & 0x3FFF;
        let number = self.file_index & 0xFFFF;
        let ext = if self.is_video() { "MP4" } else { "JPG" };
        format!("DJI_{folder:03}_{number:04}.{ext}")
    }
}

#[derive(Debug, Clone)]
pub struct Chunk {
    pub seq: u16,
    pub index: u32,
    pub final_: bool,
    pub count: i64,
    pub total_bytes: i64,
    pub data: Vec<u8>,
}

pub fn build_list_query(seq: u16, cursor: u32, page_size: u8) -> Vec<u8> {
    let mut p = hex_bytes(QUERY);
    p[4] = (seq & 0xFF) as u8;
    p[5] = (seq >> 8) as u8;
    p[10..14].copy_from_slice(&cursor.to_le_bytes());
    p[14] = page_size;
    p
}

pub fn build_proceed(seq: u16) -> Vec<u8> {
    let mut p = vec![0u8; 15];
    p[0] = 0x4A;
    p[1] = SUB_PROCEED;
    p[2] = 0x0F;
    p[3] = 0x10;
    p[4..6].copy_from_slice(&seq.to_le_bytes());
    p
}

pub fn build_release(seq: u16) -> Vec<u8> {
    let mut p = vec![0u8; 14];
    p[0] = 0x4A;
    p[1] = SUB_RELEASE;
    p[2] = 0x0E;
    p[3] = 0x10;
    p[4..6].copy_from_slice(&seq.to_le_bytes());
    p[10] = 0x01;
    p
}

/// (subtype, seq) de un payload 0x4a, o None si no lo es.
pub fn envelope_subtype(payload: &[u8]) -> Option<(u8, u16)> {
    if payload.len() < 6 || payload[0] != 0x4A {
        return None;
    }
    Some((payload[1], u16::from_le_bytes([payload[4], payload[5]])))
}

/// Parsea un reply de lista (subtype 0x01); valida la longitud declarada.
pub fn parse_chunk(payload: &[u8]) -> Option<Chunk> {
    if payload.len() < HEADER || payload[0] != 0x4A || payload[1] != SUB_REPLY {
        return None;
    }
    let raw = u16::from_le_bytes([payload[2], payload[3]]);
    if (raw & 0x0FFF) as usize != payload.len() {
        return None;
    }
    let seq = u16::from_le_bytes([payload[4], payload[5]]);
    let index = u32::from_le_bytes(payload[6..10].try_into().ok()?);
    let final_ = raw & FINAL_FLAG != 0;
    if index == 0 {
        if payload.len() < HEADER + CHUNK0_EXTRA {
            return None;
        }
        let count = u32::from_le_bytes(payload[10..14].try_into().ok()?);
        let total = u32::from_le_bytes(payload[14..18].try_into().ok()?);
        Some(Chunk {
            seq,
            index: 0,
            final_,
            count: count as i64,
            total_bytes: total as i64,
            data: payload[HEADER + CHUNK0_EXTRA..].to_vec(),
        })
    } else {
        Some(Chunk {
            seq,
            index,
            final_,
            count: -1,
            total_bytes: -1,
            data: payload[HEADER..].to_vec(),
        })
    }
}

/// Concatena chunks por índice (dedup) -> (blob, count, total_bytes).
pub fn assemble(chunks: &[Chunk]) -> (Vec<u8>, i64, i64) {
    let mut by_index: std::collections::BTreeMap<u32, Vec<u8>> = std::collections::BTreeMap::new();
    let mut count = 0i64;
    let mut total = 0i64;
    for c in chunks {
        by_index.entry(c.index).or_insert_with(|| c.data.clone());
        if c.index == 0 && c.count >= 0 {
            count = c.count;
            total = c.total_bytes;
        }
    }
    let blob: Vec<u8> = by_index.into_values().flatten().collect();
    (blob, count, total)
}

pub fn stride_of(count: i64, total_bytes: i64) -> Option<usize> {
    if count <= 0 {
        return None;
    }
    let stride = ((total_bytes - 8) / count) as usize;
    if (20..=512).contains(&stride) {
        Some(stride)
    } else {
        None
    }
}

/// Decodifica el manifiesto (8 B de cabecera + count * stride).
pub fn decode_records(blob: &[u8], count: i64, total_bytes: i64) -> Vec<MediaFile> {
    let Some(stride) = stride_of(count, total_bytes) else {
        return Vec::new();
    };
    let body = &blob[8.min(blob.len())..];
    if body.len() < stride * count as usize {
        return Vec::new();
    }
    let mut files = Vec::new();
    for i in 0..count as usize {
        let rec = &body[i * stride..(i + 1) * stride];
        if rec.len() < 16 {
            break;
        }
        let mtime = u32::from_le_bytes(rec[0..4].try_into().unwrap());
        let size = u32::from_le_bytes(rec[4..8].try_into().unwrap());
        let index = u32::from_le_bytes(rec[8..12].try_into().unwrap());
        let duration = u16::from_le_bytes(rec[12..14].try_into().unwrap());
        let fps = rec[14];
        let res = rec[15];
        if index == 0 {
            continue;
        }
        files.push(MediaFile {
            file_index: index,
            size,
            duration_s: duration,
            mtime_raw: mtime,
            fps_code: fps,
            res_code: res,
        });
    }
    files
}

pub fn http_url(file_index: u32, host: &str, subtype: u32) -> String {
    format!("http://{host}/v1?file_index={file_index}&file_subtype={subtype}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_layout() {
        let q = build_list_query(0x1234, 7, 45);
        assert_eq!(q.len(), 33);
        assert_eq!(q[0], 0x4A);
        assert_eq!(u16::from_le_bytes([q[4], q[5]]), 0x1234);
        assert_eq!(u32::from_le_bytes(q[10..14].try_into().unwrap()), 7);
        assert_eq!(q[14], 45);
    }

    #[test]
    fn chunk_parse_and_assemble() {
        // chunk 0: count=2, total=8+2*94=196, datos "AB"
        let mut p0 = vec![0u8; 20];
        p0[0] = 0x4A;
        p0[1] = SUB_REPLY;
        p0[2..4].copy_from_slice(&(20u16 | FINAL_FLAG).to_le_bytes());
        p0[4..6].copy_from_slice(&9u16.to_le_bytes());
        p0[10..14].copy_from_slice(&2u32.to_le_bytes());
        p0[14..18].copy_from_slice(&196u32.to_le_bytes());
        p0[18..20].copy_from_slice(b"AB");
        let c0 = parse_chunk(&p0).unwrap();
        assert!(c0.final_);
        assert_eq!((c0.count, c0.total_bytes), (2, 196));
        // chunk 1: datos "CD"
        let mut p1 = vec![0u8; 12];
        p1[0] = 0x4A;
        p1[1] = SUB_REPLY;
        p1[2..4].copy_from_slice(&12u16.to_le_bytes());
        p1[6..10].copy_from_slice(&1u32.to_le_bytes());
        p1[10..12].copy_from_slice(b"CD");
        let c1 = parse_chunk(&p1).unwrap();
        let (blob, count, total) = assemble(&[c1, c0.clone(), c0]);
        assert_eq!(blob, b"ABCD");
        assert_eq!((count, total), (2, 196));
        // Longitud declarada incorrecta: None.
        p1[2] = 0xFF;
        assert!(parse_chunk(&p1).is_none());
    }

    #[test]
    fn records_decode() {
        let stride = 94usize;
        let count = 2i64;
        let total = 8 + stride as i64 * count;
        let mut blob = vec![0u8; 8];
        for i in 1..=2u32 {
            let mut rec = vec![0u8; stride];
            rec[4..8].copy_from_slice(&(1000 * i).to_le_bytes());
            rec[8..12].copy_from_slice(&((0x0064 << 16) | i).to_le_bytes());
            rec[12..14].copy_from_slice(&if i == 1 { 30u16 } else { 0u16 }.to_le_bytes());
            blob.extend_from_slice(&rec);
        }
        let files = decode_records(&blob, count, total);
        assert_eq!(files.len(), 2);
        assert!(files[0].is_video());
        assert!(!files[1].is_video());
        assert_eq!(files[0].name(), "DJI_100_0001.MP4");
        assert_eq!(files[1].name(), "DJI_100_0002.JPG");
        assert_eq!(stride_of(0, 100), None);
        assert_eq!(stride_of(2, 196), Some(94));
    }

    #[test]
    fn envelope_and_url() {
        assert_eq!(
            envelope_subtype(&[0x4A, 0x03, 0, 0, 0x34, 0x12]),
            Some((3, 0x1234))
        );
        assert_eq!(envelope_subtype(&[0x00; 6]), None);
        assert_eq!(
            http_url(0x00640001, "192.168.2.1", 0),
            "http://192.168.2.1/v1?file_index=6553601&file_subtype=0"
        );
    }
}
