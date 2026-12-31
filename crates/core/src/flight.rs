//! DJI Neo 1 WLM 0x51 handshake, tramas de vuelo/cámara/gimbal y decoders de telemetría.
//!
//! Port byte-for-byte de `ally_neo/flight.py` (Cometa 1.7.2, negociación en frío incluida),
//! verificado contra sesiones en vivo del DJI Neo 1 y los repos públicos de referencia.

use crate::duml::{hex, parse_frames, DumlPacket};
use serde::{Deserialize, Serialize};

// Límites de los canales de sticks: 11 bits por eje, centro 1024, rango útil 364..1684.
pub const CH_MIN: u16 = 364;
pub const CH_CENTER: u16 = 1024;
pub const CH_MAX: u16 = 1684;
pub const NEUTRAL_STICKS: [u16; 4] = [CH_CENTER; 4];
pub const THROTTLE_MIN_STICKS: [u16; 4] = [CH_CENTER, CH_CENTER, CH_MIN, CH_CENTER];

// FunctionControl (0x03/0x2A, envuelto en 0x51/0x01).
pub const AUTO_FLY: u8 = 0x01;
pub const AUTO_LANDING: u8 = 0x02; // NO desciende en el Neo 1: usar throttle=CH_MIN sostenido.
pub const HOMEPOINT_NOW: u8 = 0x03;
pub const GOHOME: u8 = 0x06;
pub const DROP_GOHOME: u8 = 0x0C;
pub const CONFIRM_LANDING: u8 = 0x1E;
pub const FORCE_LANDING: u8 = 0x1F;

// Modos de vuelo (0x03/0xF9).
pub const MODE_SPOTLIGHT: u8 = 0x01;
pub const MODE_DRONIE: u8 = 0x04;
pub const MODE_CIRCLE: u8 = 0x05;
pub const MODE_ROCKET: u8 = 0x06;
pub const MODE_MANUAL: u8 = 0x09;

/// SN de cliente de 19 caracteres por defecto (INIT capturado y WLM 0x51/0x06+0x13).
pub const DEFAULT_CLIENT_SN19: &str = "2020ee4d-6aca-466f-";

pub const DEFAULT_WLM_MODES: [u8; 5] = [4, 4, 4, 0, 0];
pub const COMMITTED_WLM_MODES: [u8; 5] = [5, 4, 4, 2, 1];

/// Hash WLM de 32 bits del trailer de 22 B del túnel 0x51/0x01.
/// Vectores públicos: '2020ee4d-6aca-466f-' -> 0xACD49900; 'TESTVECTOR000000000' -> 0x3A2B1AE1.
pub fn wlm_device_hash(sn19: &str) -> u32 {
    let mut v: u64 = 0;
    for b in sn19.as_bytes().iter().chain(b"_0".iter()) {
        v = (v * 256 + *b as u64) % 0xFFFF_FFFB;
    }
    v as u32
}

pub fn default_wlm_hash() -> u32 {
    wlm_device_hash(DEFAULT_CLIENT_SN19)
}

/// `04 02 00` + SN19 rellenado a 20 B con NUL (23 B de device_id propio).
pub fn own_wlm_device_id() -> [u8; 23] {
    let mut id = [0u8; 23];
    id[0] = 0x04;
    id[1] = 0x02;
    id[2] = 0x00;
    let sn = DEFAULT_CLIENT_SN19.as_bytes();
    id[3..3 + sn.len().min(19)].copy_from_slice(&sn[..sn.len().min(19)]);
    id
}

/// Hash de enrutado WLM para un serial de 20 B (hasta el primer NUL + '_0').
pub fn wlm_serial_hash(serial: &[u8]) -> u32 {
    let end = serial.iter().position(|&b| b == 0).unwrap_or(serial.len());
    let mut v: u64 = 0;
    for b in serial[..end].iter().chain(b"_0".iter()) {
        v = (v * 256 + *b as u64) % 0xFFFF_FFFB;
    }
    v as u32
}

/// `round()` de Python: medio a par (banker's), no away-from-zero como f64::round.
pub fn py_round(v: f64) -> i64 {
    let f = v.floor();
    let diff = v - f;
    if diff > 0.5 || (diff == 0.5 && (f as i64) % 2 != 0) {
        f as i64 + 1
    } else {
        f as i64
    }
}

/// Reescala [-1, 1] con zona muerta limpia alrededor de 0.
pub fn apply_deadzone(value: f64, deadzone: f64) -> f64 {
    let v = value.clamp(-1.0, 1.0);
    if v.abs() <= deadzone {
        return 0.0;
    }
    let sign = if v > 0.0 { 1.0 } else { -1.0 };
    sign * (v.abs() - deadzone) / (1.0 - deadzone)
}

/// Gas for a spring-centred stick, as an axis in [-1, 1]: fully down = 0 %,
/// released (centre) = `hover`, fully up = 100 %. Linear on each half.
pub fn hover_throttle(stick: f64, hover: f64) -> f64 {
    let v = stick.clamp(-1.0, 1.0);
    let h = hover.clamp(0.0, 1.0);
    let gas = if v <= 0.0 {
        h * (1.0 + v)
    } else {
        h + (1.0 - h) * v
    };
    2.0 * gas - 1.0
}

/// Eje normalizado [-1, +1] -> canal DJI de 11 bits [364..1684].
pub fn axis(x: f64) -> u16 {
    let x = x.clamp(-1.0, 1.0);
    py_round(CH_CENTER as f64 + x * (CH_MAX - CH_CENTER) as f64) as u16
}

/// Sticks Modo 2 -> canales (roll, pitch, throttle, yaw).
/// Izq X -> Yaw, Izq Y (+arriba) -> Throttle, Der X -> Roll, Der Y (+arriba) -> Pitch.
#[allow(clippy::too_many_arguments)]
pub fn mode2_to_channels(
    lx: f64,
    ly: f64,
    rx: f64,
    ry: f64,
    gain: f64,
    yaw_gain: f64,
    throttle_gain: f64,
    deadzone: f64,
) -> [u16; 4] {
    let yaw = axis(apply_deadzone(lx, deadzone) * yaw_gain);
    let throttle = axis(apply_deadzone(ly, deadzone) * throttle_gain);
    let roll = axis(apply_deadzone(rx, deadzone) * gain);
    let pitch = axis(apply_deadzone(ry, deadzone) * gain);
    [roll, pitch, throttle, yaw]
}

/// Etapa 1 (compartida): zona muerta, modo de sticks (1/2/3/4) e inversión de ejes
/// `[throttle, yaw, pitch, roll]`. Devuelve ejes normalizados `[-1, 1]` en orden
/// `[roll, pitch, throttle, yaw]` **sin** aplicar expo ni ganancia.
///
/// La usan tanto el perfil asistido / vuelo real (antes de `axes_to_channels`) como el
/// perfil whoop del simulador (que aplica después sus tasas ACTUAL sin doble expo).
pub fn pilot_axes(raw: [f64; 4], deadzone: f64, control_mode: u8, invert: [bool; 4]) -> [f64; 4] {
    let [lx, ly, rx, ry] = raw.map(|v| apply_deadzone(v, deadzone));
    // Modo 2 (por defecto): izq = (yaw, thr), der = (roll, pitch).
    // Modo 1 (Cometa):      izq = (roll, pitch), der = (yaw, thr).
    // Modos 3/4: solo en el helper puro; Ajustes/CRSF/drivers aceptan 1 y 2.
    let [mut roll, mut pitch, mut throttle, mut yaw] = match control_mode {
        1 => [lx, ly, ry, rx],
        3 => [lx, ry, ly, rx],
        4 => [rx, ly, ry, lx],
        _ => [rx, ry, ly, lx],
    };
    if invert[3] {
        roll = -roll;
    }
    if invert[2] {
        pitch = -pitch;
    }
    if invert[0] {
        throttle = -throttle;
    }
    if invert[1] {
        yaw = -yaw;
    }
    [roll, pitch, throttle, yaw]
}

/// Etapa 2 (solo perfil asistido y vuelo real DJI/ELRS): aplica expo cúbica y ganancia
/// a los ejes normalizados `[roll, pitch, throttle, yaw]` y los convierte a canales DJI
/// de 11 bits (`364..1684`).
pub fn axes_to_channels(axes: [f64; 4], expo: f64, gain: f64) -> [u16; 4] {
    let [mut roll, mut pitch, mut throttle, mut yaw] = axes;
    if expo > 0.0 {
        for v in [&mut roll, &mut pitch, &mut throttle, &mut yaw] {
            *v = (1.0 - expo) * *v + expo * *v * *v * *v;
        }
    }
    mode2_to_channels(
        yaw,
        throttle,
        roll,
        pitch,
        gain,
        (gain + 0.15).min(1.0),
        throttle_gain(gain),
        0.0,
    )
}

/// Pilot profile on raw sticks [lx, ly, rx, ry] (Mode 2 layout, +Y up): Stage 1
/// (dead zone, Mode 1/2/3/4, inversion [throttle, yaw, pitch, roll]) followed by
/// Stage 2 (expo and gain to DJI 11-bit channels). Shared by real flight and the
/// assisted demo profile.
pub fn pilot_channels(
    raw: [f64; 4],
    deadzone: f64,
    control_mode: u8,
    invert: [bool; 4],
    expo: f64,
    gain: f64,
) -> [u16; 4] {
    let axes = pilot_axes(raw, deadzone, control_mode, invert);
    axes_to_channels(axes, expo, gain)
}

/// How much of the throttle channel full stick reaches at this gain (`pilot_channels`).
pub fn throttle_gain(gain: f64) -> f64 {
    (gain + 0.10).min(1.0)
}

// ---------------------------------------------------------------------------
// Túnel WLM 0x51 y tramas de suscripción
// ---------------------------------------------------------------------------

/// Envuelve una trama DUML interior en el túnel 0x51/0x01 (trailer de 22 B).
/// Broadcast (0x51/0x13, 0x1C, 0x41): destination_hash=0xFFFFFFFF;
/// service-switch al peer (0x51/0x02, 0x08, 0x06): destination_hash=peer_hash.
pub fn wrap_5101(outer_seq: u32, inner: &[u8], device_hash: u32, destination_hash: u32) -> Vec<u8> {
    let mut payload = Vec::with_capacity(inner.len() + 22);
    payload.extend_from_slice(inner);
    payload.extend_from_slice(&device_hash.to_le_bytes());
    payload.push(2);
    payload.extend_from_slice(&outer_seq.to_le_bytes());
    payload.extend_from_slice(&destination_hash.to_le_bytes());
    payload.push(1);
    payload.push(0x82); // selector de enlace Wi-Fi (2 | (4 << 5))
    payload.extend_from_slice(&[0u8; 7]);
    DumlPacket::new(
        0x3B,
        0xE9,
        (outer_seq & 0xFFFF) as u16,
        0x00,
        0x51,
        0x01,
        payload,
    )
    .encode()
    .expect("tunnel frame within DUML limits")
}

fn hex_frame(h: &str) -> Vec<u8> {
    (0..h.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&h[i..i + 2], 16).expect("valid hex constant"))
        .collect()
}

/// Secuencia INIT de 8 tramas verificada en sesiones DJI Fly con Neo 1.
pub fn init_frames() -> Vec<Vec<u8>> {
    [
        "550d0433020e95e5400001981f",
        "551204c7022899e54000b70101000c0094e0",
        "552204ea02039ee540114a00000000000088d3c0000000000088d3c05f3b546af603",
        "550e04660228aae54000510654fa",
        "552504840207cde5400793012b230032303230656534642d366163612d343636662d000e2f",
        "553304c2eee90200405134000402000032303230656534642d366163612d343636662d00000000000000000000000000006b21",
        "55430474cec80000001837010200000000000000000000000000010000000000000000000000000000000000000000000000000000000000000000000000000000b506",
        "553d041ecec8000040183c0d000400010500000000000000000102000000000000000000000000010100000000000000000000000000000000000033a4",
    ]
    .iter()
    .map(|h| hex_frame(h))
    .collect()
}

// Tramas de liveview verificadas. NUNCA enviar 0x02/0xB3 (mata el stream del Neo 1).
pub fn cam_d8() -> Vec<u8> {
    hex_frame("551604fc0201efc64002d801000000000000000009fb")
}
pub fn cam_e8() -> Vec<u8> {
    hex_frame("550d04330201f2c64002e89f50")
}
pub fn cam_b5() -> Vec<u8> {
    hex_frame("5511049202010eca4002b500000000bf4d")
}
pub fn cam_eb() -> Vec<u8> {
    hex_frame("551e048a0201cbc94002eb00ff0b112700000a00030008007517d10722a9")
}
pub fn cam_oneshot() -> Vec<Vec<u8>> {
    vec![cam_b5()]
}
pub fn cam_keepalive() -> Vec<Vec<u8>> {
    vec![cam_d8(), cam_e8(), cam_eb()]
}

const SUB08_PRE: [u8; 3] = [0x00, 0x00, 0x1a];
const SUB13_CTR_OFFSET: usize = 39;

fn sub13_tpl() -> Vec<u8> {
    hex_frame(concat!(
        "0504020032303230656534642d366163612d343636662d000101010000000000000100000101010200",
        "0000b0a4180000008b2454000000"
    ))
}

fn sub_frame(cmd_id: u8, dseq: u16, cmd_type: u8, payload: Vec<u8>) -> Vec<u8> {
    DumlPacket::new(0xEE, 0xE9, dseq, cmd_type, 0x51, cmd_id, payload)
        .encode()
        .expect("sub frame within DUML limits")
}

/// Informe link24 0x07/0x93 (0x02 -> 0x07, 24 B): bootstrap Wi-Fi y tras 0x07/0x94.
pub fn wlm_link_report_frame(dseq: u16, port: u16) -> Vec<u8> {
    let mut payload = vec![0x01];
    payload.extend_from_slice(&port.to_le_bytes());
    payload.push(0x00);
    let mut sn = [0u8; 20];
    let src = DEFAULT_CLIENT_SN19.as_bytes();
    sn[..src.len().min(19)].copy_from_slice(&src[..src.len().min(19)]);
    payload.extend_from_slice(&sn);
    DumlPacket::new(0x02, 0x07, dseq, 0x40, 0x07, 0x93, payload)
        .encode()
        .expect("link report within DUML limits")
}

/// Informe wifi31 0x07/0x93 (0x02 -> 0x1B, 31 B) al observar 0x07/0x94 del host 0x07.
pub fn wlm_wifi_report_frame(dseq: u16, port: u16) -> Vec<u8> {
    let mut payload = vec![0x01];
    payload.extend_from_slice(&port.to_le_bytes());
    payload.extend_from_slice(&[0x04, 0x00, 0x00, 0x00]);
    let mut sn = [0u8; 24];
    let src = DEFAULT_CLIENT_SN19.as_bytes();
    sn[..src.len().min(19)].copy_from_slice(&src[..src.len().min(19)]);
    payload.extend_from_slice(&sn);
    DumlPacket::new(0x02, 0x1B, dseq, 0x40, 0x07, 0x93, payload)
        .encode()
        .expect("wifi report within DUML limits")
}

/// Baliza de presencia WLM v5 APP de 55 B (0xEE -> 0xE9, 0x51/0x13, flags=0x04 sin V3/nego).
pub fn own_presence_frame(counter: u32, nonce: u16, modes: [u8; 5], dseq: u16) -> Vec<u8> {
    let mut payload = [0u8; 55];
    payload[0] = 5;
    payload[1..24].copy_from_slice(&own_wlm_device_id());
    payload[24..27].copy_from_slice(&modes[..3]);
    payload[33..39].copy_from_slice(&[0x00, 0x00, 0x01, 0x00, 0x00, 0x01]);
    payload[39..43].copy_from_slice(&counter.to_le_bytes());
    let nonce16 = if nonce == 0 { 1 } else { nonce };
    payload[49..51].copy_from_slice(&nonce16.to_le_bytes());
    payload[51] = 0x04;
    payload[52..54].copy_from_slice(&modes[3..5]);
    sub_frame(0x13, dseq, 0x00, payload.to_vec())
}

/// Decodifica un ModeFollowRequest 0x51/0x1C de 19 B -> (scene, modos[5]).
pub fn parse_mode_follow_request(payload: &[u8]) -> Option<(u8, [u8; 5])> {
    if payload.len() != 19 {
        return None;
    }
    let version = payload[0];
    let dev_type = payload[2];
    let dev_hash = u32::from_le_bytes(payload[3..7].try_into().ok()?);
    if dev_type != 0 || dev_hash == 0 || version > 1 {
        return None;
    }
    let scene = payload[7];
    let (cmd_m, lv_m, cd_m) = (payload[8], payload[9], payload[10]);
    let (lv_svc, dl_svc) = if version != 0 {
        (payload[11], payload[12])
    } else {
        (u8::from(lv_m == 3), u8::from(cd_m == 4))
    };
    if cmd_m > 7 || lv_m > 7 || cd_m > 7 || lv_svc > 2 || dl_svc > 1 {
        return None;
    }
    Some((scene, [cmd_m, lv_m, cd_m, lv_svc, dl_svc]))
}

/// ModeFollowReply 0x51/0x1C de 33 B (0xEE -> 0xE9, cmd_type=0xC0, eco del seq).
pub fn mode_follow_reply_frame(
    seq: u16,
    scene: u8,
    modes: [u8; 5],
    result: i32,
    own_hash: u32,
) -> Vec<u8> {
    let mut payload = vec![0x01, 0x02, 0x04];
    payload.extend_from_slice(&own_hash.to_le_bytes());
    payload.push(scene);
    payload.extend_from_slice(&result.to_le_bytes());
    payload.extend_from_slice(&modes);
    payload.extend_from_slice(&[0u8; 16]);
    sub_frame(0x1C, seq, 0xC0, payload)
}

/// Lectura de capacidades del módulo WLM 0x51/0x41 de 13 B (CAP6 + CAP10).
pub fn capability_query_frame(dseq: u16, own_hash: u32) -> Vec<u8> {
    let mut body = vec![0x20, 0x01, 0x00];
    body.extend_from_slice(&own_hash.to_le_bytes());
    body.extend_from_slice(&[0x04, 0x00, 0x06, 0x00, 0x0a, 0x00]);
    sub_frame(0x41, dseq, 0x40, body)
}

/// Disparador de conmutación a Wi-Fi 0x51/0x02 de 11 B (envolver con destination_hash=peer_hash).
pub fn switch_request_frame(dseq: u16, modes: [u8; 5]) -> Vec<u8> {
    let body = vec![5, 4, 4, 0, 0, 0x00, 0x02, 0, 2, modes[3], modes[4]];
    sub_frame(0x02, dseq, 0x40, body)
}

/// ACK bilateral de conmutación 0x51/0x08 o 0x51/0x06 de 24 B (cmd_type=0xC0, eco del seq).
pub fn switch_ack_frame(cmd_id: u8, seq: u16, producer_id: &[u8], status: u8) -> Vec<u8> {
    assert!(
        cmd_id == 0x06 || cmd_id == 0x08,
        "switch ACK cmd_id must be 0x06 or 0x08"
    );
    assert_eq!(producer_id.len(), 23, "producer_id must be 23 bytes");
    let mut payload = producer_id.to_vec();
    payload.push(status);
    sub_frame(cmd_id, seq, 0xC0, payload)
}

/// Completado bilateral de conmutación 0x51/0x06 de 51 B (destination_hash=peer_hash).
pub fn switch_completion_frame(
    dseq: u16,
    peer_id: &[u8],
    own_id: &[u8; 23],
    status: u8,
    detail: u32,
) -> Vec<u8> {
    assert_eq!(
        peer_id.len(),
        23,
        "WLM switch completion requires 23-byte peer_id"
    );
    let mut body = own_id.to_vec();
    body.extend_from_slice(peer_id);
    body.push(status);
    body.extend_from_slice(&detail.to_le_bytes());
    sub_frame(0x06, dseq, 0x40, body)
}

pub fn sub02_frame() -> Vec<u8> {
    switch_request_frame(0x0072, DEFAULT_WLM_MODES)
}

pub fn sub06_frame(serial: &[u8]) -> Vec<u8> {
    assert_eq!(serial.len(), 20, "drone serial must be 20 bytes");
    let mut peer = SUB08_PRE.to_vec();
    peer.extend_from_slice(serial);
    switch_completion_frame(0x0074, &peer, &own_wlm_device_id(), 0, 0)
}

pub fn sub08_frame(serial: &[u8]) -> Vec<u8> {
    assert_eq!(serial.len(), 20, "drone serial must be 20 bytes");
    let mut producer = SUB08_PRE.to_vec();
    producer.extend_from_slice(serial);
    switch_ack_frame(0x08, 0x0000, &producer, 0)
}

pub fn sub13_frame(counter: u32) -> Vec<u8> {
    let mut tpl = sub13_tpl();
    tpl[SUB13_CTR_OFFSET..SUB13_CTR_OFFSET + 4].copy_from_slice(&counter.to_le_bytes());
    sub_frame(0x13, 0x0074, 0x00, tpl)
}

/// device_id WLM de 23 B del peer (type/index/model + serial 20 B) desde tramas 0x51.
pub fn drone_device_id(datagram: &[u8]) -> Option<Vec<u8>> {
    for f in parse_frames(datagram, true) {
        if f.cmd_set == 0x51 && f.sender == 0xE9 {
            if f.cmd_id == 0x13 && f.payload.len() >= 24 {
                return Some(f.payload[1..24].to_vec());
            }
            if (f.cmd_id == 0x08 || f.cmd_id == 0x06) && f.cmd_type == 0x40 && f.payload.len() >= 23
            {
                return Some(f.payload[..23].to_vec());
            }
        }
    }
    None
}

/// Serial real de 20 B del dron desde 0x51/0x08 o 0x51/0x13 (sender=0xE9).
pub fn drone_serial(datagram: &[u8]) -> Option<Vec<u8>> {
    for f in parse_frames(datagram, true) {
        if f.cmd_set == 0x51 && f.sender == 0xE9 {
            if f.cmd_id == 0x08 && f.payload.len() >= 23 {
                return Some(f.payload[3..23].to_vec());
            }
            if f.cmd_id == 0x13 && f.payload.len() >= 24 {
                return Some(f.payload[4..24].to_vec());
            }
        }
    }
    None
}

/// Hash de enrutado WLM de 32 B del dron: trailer 0x51/0x01 del peer o serial de 20 B.
pub fn drone_peer_hash(datagram: &[u8], serial: Option<&[u8]>) -> Option<u32> {
    for outer in parse_frames(datagram, false) {
        if (outer.sender, outer.receiver, outer.cmd_set, outer.cmd_id) == (0x27, 0xEE, 0x51, 0x01)
            && outer.payload.len() >= 35
        {
            let body = &outer.payload[..outer.payload.len() - 22];
            if parse_frames(body, false)
                .iter()
                .any(|inner| inner.sender == 0xE9)
            {
                let off = outer.payload.len() - 22;
                let h = u32::from_le_bytes(outer.payload[off..off + 4].try_into().ok()?);
                if h != 0 && h != 0xFFFF_FFFF {
                    return Some(h);
                }
            }
        }
    }
    if let Some(sn) = serial {
        if sn.iter().any(|&b| b != 0) {
            return Some(wlm_serial_hash(sn));
        }
    }
    if let Some(dev_id) = drone_device_id(datagram) {
        if dev_id[3..23].iter().any(|&b| b != 0) {
            return Some(wlm_serial_hash(&dev_id[3..23]));
        }
    }
    None
}

/// payload[24:27] de la baliza 0x51/0x13 del dron (sender 0xE9): modo de enlace por camino.
pub fn beacon_modes(datagram: &[u8]) -> Option<[u8; 3]> {
    for f in parse_frames(datagram, true) {
        if f.cmd_set == 0x51 && f.cmd_id == 0x13 && f.sender == 0xE9 && f.payload.len() >= 27 {
            return Some([f.payload[24], f.payload[25], f.payload[26]]);
        }
    }
    None
}

/// payload[51] de la baliza 0x51/0x13 de 55 B del dron (bit 0x40 = negociación de capacidades).
pub fn beacon_flags(datagram: &[u8]) -> Option<u8> {
    for f in parse_frames(datagram, true) {
        if f.cmd_set == 0x51 && f.cmd_id == 0x13 && f.sender == 0xE9 && f.payload.len() >= 52 {
            return Some(f.payload[51]);
        }
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkState {
    Granted,
    Denied,
}

/// 'granted' = Wi-Fi (04 04 04), 'denied' = SDR (01 01 01). Es el modo de enlace del dron,
/// no un permiso de control: la prueba de que obedece es el ACK de AUTO_FLY y el modo en telemetría.
pub fn link_state(modes: &[u8; 3]) -> Option<LinkState> {
    match modes {
        [4, 4, 4] => Some(LinkState::Granted),
        [1, 1, 1] => Some(LinkState::Denied),
        _ => None,
    }
}

pub fn authority_state(datagram: &[u8]) -> Option<LinkState> {
    beacon_modes(datagram).and_then(|m| link_state(&m))
}

// ---------------------------------------------------------------------------
// Tramas de vuelo, gimbal y cámara
// ---------------------------------------------------------------------------

/// Payload de 28 B para sticks 0x01/0x0A (4x11-bit LE + timestamp uint16 ms).
pub fn stick_payload(roll: u16, pitch: u16, throttle: u16, yaw: u16, counter_ms: u16) -> Vec<u8> {
    let chans = (roll as u64 & 0x7FF)
        | ((pitch as u64 & 0x7FF) << 11)
        | ((throttle as u64 & 0x7FF) << 22)
        | ((yaw as u64 & 0x7FF) << 33);
    let mut out = vec![0x01, 0x0d, 0x00];
    out.extend_from_slice(&chans.to_le_bytes()[..6]);
    out.extend_from_slice(&[
        0x40, 0x00, 0x02, 0x00, 0x00, 0x06, 0x55, 0x01, 0x04, 0x56, 0x08,
    ]);
    out.extend_from_slice(&counter_ms.to_le_bytes());
    out.extend_from_slice(&[0u8; 6]);
    out
}

pub fn stick_frame(dseq: u16, chans: [u16; 4], counter_ms: u16) -> Vec<u8> {
    DumlPacket::new(
        0x02,
        0xA9,
        dseq,
        0x00,
        0x01,
        0x0A,
        stick_payload(chans[0], chans[1], chans[2], chans[3], counter_ms),
    )
    .encode()
    .expect("stick frame within DUML limits")
}

pub fn unix_now_ms() -> u16 {
    (std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
        & 0xFFFF) as u16
}

/// 0x03/0x20 SendGpsToFlyc (raw, 1 Hz). state=0x02 sin GPS, 0x03 con GPS.
pub fn authority_frame(dseq: u16, state: u8, lat_e6: i32, lon_e6: i32, ts: u32) -> Vec<u8> {
    let (lat_e6, lon_e6) = if state == 0x02 {
        (0, 0)
    } else {
        (lat_e6, lon_e6)
    };
    let mut payload = vec![state];
    payload.extend_from_slice(&lat_e6.to_le_bytes());
    payload.extend_from_slice(&lon_e6.to_le_bytes());
    payload.extend_from_slice(&ts.to_le_bytes());
    DumlPacket::new(0x02, 0x03, dseq, 0x40, 0x03, 0x20, payload)
        .encode()
        .expect("authority frame within DUML limits")
}

/// 0x03/0xF9 modo de vuelo (0x09 = Manual). Envolver en 0x51/0x01 a 10 Hz.
pub fn mode_frame(dseq: u16, mode: u8) -> Vec<u8> {
    let mut payload = hex_frame("878867a3");
    payload.extend_from_slice(&[mode, 0, 0, 0]);
    DumlPacket::new(0x02, 0x17, dseq, 0x40, 0x03, 0xF9, payload)
        .encode()
        .expect("mode frame within DUML limits")
}

/// 0x03/0x2A FunctionControl (AUTO_FLY=1, FORCE_LANDING=0x1F). Envolver en 0x51/0x01.
pub fn funcctrl_frame(dseq: u16, action: u8) -> Vec<u8> {
    DumlPacket::new(0x02, 0x03, dseq, 0x40, 0x03, 0x2A, [action])
        .encode()
        .expect("funcctrl frame within DUML limits")
}

/// 0x04/0x01 velocidad de gimbal (verificado en Neo 1). 1024 = parar; envolver en 0x51/0x01.
pub fn gimbal_control_frame(dseq: u16, v_pitch: u16, v_roll: u16, v_yaw: u16) -> Vec<u8> {
    let mut body = Vec::with_capacity(6);
    body.extend_from_slice(&v_pitch.to_le_bytes());
    body.extend_from_slice(&v_roll.to_le_bytes());
    body.extend_from_slice(&v_yaw.to_le_bytes());
    DumlPacket::new(0x02, 0x04, dseq, 0x40, 0x04, 0x01, body)
        .encode()
        .expect("gimbal frame within DUML limits")
}

/// Velocidad de gimbal [-0.5..+0.5] (+ = arriba) para llevar el pitch medido al objetivo; 0 = llegado.
/// Neo 1 (pcap 2026-12-05): en tierra ignora 0x04/0x14 y 0x04/0x01; en vuelo 0x04/0x01 sí mueve.
pub fn gimbal_seek_speed(target_deg: f64, pitch_deg: f64) -> f64 {
    let err = target_deg - pitch_deg;
    if err.abs() <= 1.5 {
        return 0.0;
    }
    let v = err / 40.0;
    let v = if v.abs() >= 0.12 {
        v
    } else {
        v.signum() * 0.12
    };
    v.clamp(-0.5, 0.5)
}

/// 0x04/0x14 ángulo absoluto de gimbal (décimas de grado, negativo=abajo). Envolver en 0x51/0x01.
pub fn gimbal_abs_angle_frame(dseq: u16, pitch_deg: f64, flags: u8, duration_ds: u8) -> Vec<u8> {
    let pitch10 = py_round(pitch_deg * 10.0).clamp(-900, 600) as i16;
    let mut body = Vec::with_capacity(8);
    body.extend_from_slice(&pitch10.to_le_bytes());
    body.extend_from_slice(&0i16.to_le_bytes());
    body.extend_from_slice(&0i16.to_le_bytes());
    body.push(flags);
    body.push(duration_ds);
    DumlPacket::new(0x02, 0x04, dseq, 0x40, 0x04, 0x14, body)
        .encode()
        .expect("gimbal abs frame within DUML limits")
}

/// 0x18/0x47 petición de keyframe SDK Wi-Fi (0x02 -> 0xE9). Alternativa segura a 0x02/0xB3.
pub fn wifi_keyframe_request(dseq: u16, ssfn: u32) -> Vec<u8> {
    let mut payload = vec![0x00, 0x08];
    payload.extend_from_slice(&ssfn.to_le_bytes());
    payload.extend_from_slice(&[0x01, 0x00, 0x00, 0x00]);
    DumlPacket::new(0x02, 0xE9, dseq, 0x00, 0x18, 0x47, payload)
        .encode()
        .expect("keyframe request within DUML limits")
}

// ---------------------------------------------------------------------------
// Decoders de telemetría (OSD 0x03/0x43, Batería 0x0D/0x02, Gimbal 0x04/0x05, Home 0x03/0x44)
// ---------------------------------------------------------------------------

pub fn flyc_state_name(v: u8) -> String {
    match v {
        0x00 => "Manual".into(),
        0x01 => "Atti".into(),
        0x02 => "Atti_CL".into(),
        0x03 => "Atti_Hover".into(),
        0x04 => "Hover".into(),
        0x05 => "GPS_Brake".into(),
        0x06 => "GPS_Atti".into(),
        0x07 => "GPS_CL".into(),
        0x08 => "GPS_HomeLock".into(),
        0x09 => "GPS_HotPoint".into(),
        0x0A => "AssistedTakeoff".into(),
        0x0B => "AutoTakeoff".into(),
        0x0C => "AutoLanding".into(),
        0x0D => "AttiLanding".into(),
        0x0E => "NaviGo".into(),
        0x0F => "GoHome".into(),
        0x10 => "ClickGo".into(),
        0x11 => "Joystick".into(),
        0x1E => "FPV".into(),
        0x1F => "SPORT".into(),
        0x20 => "NOVICE".into(),
        0x21 => "FORCE_LANDING".into(),
        _ => format!("0x{v:02x}"),
    }
}

pub fn gohome_state_name(v: u8) -> &'static str {
    match v {
        0 => "STANDBY",
        1 => "PREASCENDING",
        2 => "ALIGN",
        3 => "ASCENDING",
        4 => "CRUISE",
        5 => "BRAKING",
        6 => "BYPASSING",
        7 => "OTHER",
        _ => "?",
    }
}

pub fn start_fail_text(v: u8) -> String {
    match v {
        0x00 => "OK".into(),
        0x01 => "Error de brújula".into(),
        0x02 => "Conectado a DJI Assistant".into(),
        0x03 => "Dispositivo bloqueado".into(),
        0x04 => "Aterrizado fuera del radio límite".into(),
        0x05 => "IMU sin calibrar".into(),
        0x09 => "Error de actitud".into(),
        0x0A => "Modo principiante sin GPS".into(),
        0x0D => "Batería muy baja".into(),
        0x12 => "Batería no lista".into(),
        0x16 => "Dron sin activar en la app de DJI".into(),
        0x17 => "Zona restringida".into(),
        0x19 => "Fallo en un variador (ESC)".into(),
        0x1A => "IMU iniciando".into(),
        0x1B => "Actualización en curso".into(),
        0x1E => "Inclinación excesiva".into(),
        0x29 => "Número de serie no válido".into(),
        0x2D => "GPS desconectado".into(),
        _ => format!("0x{v:02x}"),
    }
}

fn rd_i16(p: &[u8], off: usize) -> i16 {
    i16::from_le_bytes(p[off..off + 2].try_into().unwrap())
}
fn rd_u16(p: &[u8], off: usize) -> u16 {
    u16::from_le_bytes(p[off..off + 2].try_into().unwrap())
}
fn rd_u32(p: &[u8], off: usize) -> u32 {
    u32::from_le_bytes(p[off..off + 4].try_into().unwrap())
}
fn rd_i32(p: &[u8], off: usize) -> i32 {
    i32::from_le_bytes(p[off..off + 4].try_into().unwrap())
}
fn rd_f64(p: &[u8], off: usize) -> f64 {
    f64::from_le_bytes(p[off..off + 8].try_into().unwrap())
}
fn rd_f32(p: &[u8], off: usize) -> f32 {
    f32::from_le_bytes(p[off..off + 4].try_into().unwrap())
}

/// Datum of an altitude reading. Never compare or merge values with different
/// references: the same number means different heights on each driver.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AltitudeReference {
    /// Height above the takeoff point (DJI Neo OSD).
    RelativeTakeoff,
    /// Height above the home point (MAVLink `relative_alt`).
    RelativeHome,
    /// Metres above mean sea level.
    Amsl,
    /// Metres above the WGS84 ellipsoid.
    Ellipsoid,
    /// Driver does not declare the datum (legacy CSV, CRSF GPS, barometer).
    #[default]
    Unknown,
}

impl AltitudeReference {
    pub fn label_es(self) -> &'static str {
        match self {
            Self::RelativeTakeoff => "sobre despegue",
            Self::RelativeHome => "sobre home",
            Self::Amsl => "MSL",
            Self::Ellipsoid => "elipsoide",
            Self::Unknown => "sin referencia",
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::RelativeTakeoff => "relative_takeoff",
            Self::RelativeHome => "relative_home",
            Self::Amsl => "amsl",
            Self::Ellipsoid => "ellipsoid",
            Self::Unknown => "unknown",
        }
    }

    pub fn from_code(code: &str) -> Self {
        match code.trim() {
            "relative_takeoff" => Self::RelativeTakeoff,
            "relative_home" => Self::RelativeHome,
            "amsl" => Self::Amsl,
            "ellipsoid" => Self::Ellipsoid,
            _ => Self::Unknown,
        }
    }
}

/// A height paired with the datum it is measured against.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Altitude {
    pub meters: f64,
    pub reference: AltitudeReference,
}

impl std::fmt::Display for Altitude {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:.1} m {}", self.meters, self.reference.label_es())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Osd {
    pub lat: f64,
    pub lon: f64,
    pub flyc_state: u8,
    pub latest_cmd: u8,
    pub on_ground: bool,
    pub in_air: bool,
    pub motor_on: bool,
    pub usonic_on: bool,
    pub gohome_state: u8,
    pub mvo_used: bool,
    pub batt_req_land: bool,
    pub gps_used: bool,
    pub gps_level: u8,
    pub start_fail_reason: u8,
    pub start_fail_happened: bool,
    pub height_m: f64,
    /// Datum declared by the driver for `height_m`; never assumed from the number.
    pub height_ref: AltitudeReference,
    /// AMSL altitude when the driver reports it separately (MAVLink).
    pub amsl_m: Option<f64>,
    pub vgx: f64,
    pub vgy: f64,
    pub vgz: f64,
    pub pitch: f64,
    pub roll: f64,
    pub yaw: f64,
    pub sats: u8,
    pub ultrasonic_m: Option<f64>,
    pub gohome_landing_reason: Option<u8>,
    pub bat_alarm1_pct: Option<u8>,
    pub bat_alarm2_pct: Option<u8>,
}

impl Osd {
    pub fn flyc_state_name(&self) -> String {
        flyc_state_name(self.flyc_state)
    }
    pub fn start_fail_text(&self) -> String {
        start_fail_text(self.start_fail_reason)
    }
    pub fn motors_running(&self) -> bool {
        self.motor_on || self.in_air
    }
    pub fn altitude(&self) -> Altitude {
        Altitude {
            meters: self.height_m,
            reference: self.height_ref,
        }
    }
}

/// OSD General 0x03/0x43. Nota: on_ground y batt_remain no son fiables en el Neo 1.
pub fn decode_osd(payload: &[u8]) -> Option<Osd> {
    if payload.len() < 39 {
        return None;
    }
    let cs = rd_u32(payload, 32);
    let mut lon = rd_f64(payload, 0);
    let mut lat = rd_f64(payload, 8);
    if lat.abs() <= std::f64::consts::FRAC_PI_2 && lon.abs() <= std::f64::consts::PI {
        lat = lat.to_degrees();
        lon = lon.to_degrees();
    }
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        return None;
    }
    let mut osd = Osd {
        lat,
        lon,
        flyc_state: payload[30] & 0x7F,
        latest_cmd: payload[31],
        on_ground: cs & 0x02 != 0,
        in_air: cs & 0x04 != 0,
        motor_on: cs & 0x08 != 0,
        usonic_on: cs & 0x10 != 0,
        gohome_state: ((cs >> 5) & 0x7) as u8,
        mvo_used: cs & 0x100 != 0,
        batt_req_land: cs & 0x400 != 0,
        gps_used: cs & 0x8000 != 0,
        gps_level: ((cs >> 18) & 0xF) as u8,
        start_fail_reason: payload[38] & 0x7F,
        start_fail_happened: payload[38] & 0x80 != 0,
        height_m: rd_i16(payload, 16) as f64 / 10.0,
        height_ref: AltitudeReference::RelativeTakeoff,
        amsl_m: None,
        vgx: rd_i16(payload, 18) as f64 / 10.0,
        vgy: rd_i16(payload, 20) as f64 / 10.0,
        vgz: rd_i16(payload, 22) as f64 / 10.0,
        pitch: rd_i16(payload, 24) as f64 / 10.0,
        roll: rd_i16(payload, 26) as f64 / 10.0,
        yaw: rd_i16(payload, 28) as f64 / 10.0,
        sats: payload[36],
        ultrasonic_m: None,
        gohome_landing_reason: None,
        bat_alarm1_pct: None,
        bat_alarm2_pct: None,
    };
    if payload.len() >= 42 {
        osd.ultrasonic_m = Some(payload[41] as f64 / 10.0);
    }
    if payload.len() >= 47 {
        osd.gohome_landing_reason = Some(payload[37]);
        osd.bat_alarm1_pct = Some(payload[45] & 0x7F);
        osd.bat_alarm2_pct = Some(payload[46] & 0x7F);
    }
    Some(osd)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Battery {
    pub voltage_mv: u32,
    pub current_ma: i32,
    pub full_mah: u32,
    pub remain_mah: u32,
    pub temp_raw: u16,
    pub cells: u8,
    pub soc: u8,
}

impl Battery {
    // Preserve the existing integral driver layout. MAVLink may report only
    // part of the pack. These two values cannot occur on its wire.
    pub(crate) const UNKNOWN_CURRENT: i32 = i32::MIN;
    pub(crate) const UNKNOWN_PERCENT: u8 = u8::MAX;

    pub fn percent(self) -> Option<u8> {
        (self.soc <= 100).then_some(self.soc)
    }

    pub fn measured_voltage_mv(self) -> Option<u32> {
        (self.voltage_mv > 0).then_some(self.voltage_mv)
    }

    pub fn measured_current_ma(self) -> Option<i32> {
        (self.current_ma != Self::UNKNOWN_CURRENT).then_some(self.current_ma)
    }
}

/// Battery Dynamic Data 0x0D/0x02 (% real y voltios mV en el Neo 1).
pub fn decode_battery(payload: &[u8]) -> Option<Battery> {
    if payload.len() < 21 {
        return None;
    }
    Some(Battery {
        voltage_mv: rd_u32(payload, 1),
        current_ma: rd_i32(payload, 5),
        full_mah: rd_u32(payload, 9),
        remain_mah: rd_u32(payload, 13),
        temp_raw: rd_u16(payload, 17),
        cells: payload[19],
        soc: payload[20],
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GimbalPos {
    pub pitch: f64,
    pub roll: f64,
    pub yaw: f64,
}

/// Gimbal Push Position 0x04/0x05 (décimas de grado).
pub fn decode_gimbal(payload: &[u8]) -> Option<GimbalPos> {
    if payload.len() < 6 {
        return None;
    }
    Some(GimbalPos {
        pitch: rd_i16(payload, 0) as f64 / 10.0,
        roll: rd_i16(payload, 2) as f64 / 10.0,
        yaw: rd_i16(payload, 4) as f64 / 10.0,
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HomePoint {
    pub lat: f64,
    pub lon: f64,
    pub alt: f32,
    pub homepoint_set: bool,
    pub has_go_home: bool,
    pub go_home_height: u16,
}

/// Home Point 0x03/0x44; rechaza el sentinela vacío 800000.0 de DJI por rango.
pub fn decode_home_point(payload: &[u8]) -> Option<HomePoint> {
    if payload.len() < 24 {
        return None;
    }
    let mut lon = rd_f64(payload, 0);
    let mut lat = rd_f64(payload, 8);
    if lat.abs() <= std::f64::consts::FRAC_PI_2 && lon.abs() <= std::f64::consts::PI {
        lat = lat.to_degrees();
        lon = lon.to_degrees();
    }
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        return None;
    }
    let state = rd_u16(payload, 20);
    let homepoint_set = state & 0x01 != 0;
    if lat == 0.0 && lon == 0.0 && !homepoint_set {
        return None;
    }
    Some(HomePoint {
        lat,
        lon,
        alt: rd_f32(payload, 16),
        homepoint_set,
        has_go_home: state & 0x80 != 0,
        go_home_height: rd_u16(payload, 22),
    })
}

/// Resumen hex seguro para el log: nunca el serial ni la posición (el log se comparte).
pub fn duml_dump(cmd_set: u8, cmd_id: u8, payload: &[u8], serial: Option<&[u8]>) -> String {
    let serial_frames = [(0x51, 0x01), (0x51, 0x08), (0x51, 0x13), (0x07, 0x94)];
    let has_serial_text = payload.windows(14).any(|w| {
        w.iter()
            .all(|&b| b.is_ascii_uppercase() || b.is_ascii_digit())
    });
    if cmd_set == 0x51
        || serial_frames.contains(&(cmd_set, cmd_id))
        || serial
            .map(|s| !s.is_empty() && payload.windows(s.len()).any(|w| w == s))
            .unwrap_or(false)
        || has_serial_text
    {
        return "redacted_reason=serial".into();
    }
    if (cmd_set, cmd_id) == (0x03, 0x43) || (cmd_set, cmd_id) == (0x03, 0x44) {
        return "redacted_reason=position".into();
    }
    hex(&payload[..payload.len().min(32)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::duml::parse_frames;

    #[test]
    fn released_spring_stick_commands_hover_gas_not_half() {
        let gas = |stick, hover| (hover_throttle(stick, hover) + 1.0) / 2.0;
        for h in [0.15, 0.35, 0.7] {
            assert!(gas(-1.0, h).abs() < 1e-9, "abajo = 0 %");
            assert!((gas(0.0, h) - h).abs() < 1e-9, "suelto = flotar");
            assert!((gas(1.0, h) - 1.0).abs() < 1e-9, "arriba = 100 %");
            let mut last = -1.0;
            for i in -100..=100 {
                let v = hover_throttle(f64::from(i) / 100.0, h);
                assert!(v >= last, "monótono");
                last = v;
            }
        }
        // 50 % de flotar = el mapeo lineal de siempre.
        assert!((hover_throttle(0.3, 0.5) - 0.3).abs() < 1e-9);
    }

    #[test]
    fn device_hash_public_vectors() {
        assert_eq!(wlm_device_hash("2020ee4d-6aca-466f-"), 0xACD4_9900);
        assert_eq!(wlm_device_hash("TESTVECTOR000000000"), 0x3A2B_1AE1);
    }

    #[test]
    fn mode_manual_exact_capture_bytes() {
        let raw = mode_frame(0xD2E4, MODE_MANUAL);
        assert_eq!(hex(&raw), "551504a90217e4d24003f9878867a3090000003d10");
    }

    #[test]
    fn recursive_tunnel_parse() {
        let inner = mode_frame(0x0102, MODE_MANUAL);
        let outer = wrap_5101(7, &inner, default_wlm_hash(), 0xFFFF_FFFF);
        let parsed = parse_frames(&outer, true);
        assert_eq!(parsed.len(), 2);
        assert_eq!((parsed[0].cmd_set, parsed[0].cmd_id), (0x51, 0x01));
        assert_eq!(
            (parsed[1].cmd_set, parsed[1].cmd_id, parsed[1].seq),
            (0x03, 0xF9, 0x0102)
        );
    }

    #[test]
    fn init_frames_all_valid() {
        for fr in init_frames() {
            assert!(
                DumlPacket::decode(&fr).is_ok(),
                "INIT frame invalid: {}",
                hex(&fr)
            );
        }
        for fr in cam_keepalive().into_iter().chain(cam_oneshot()) {
            assert!(DumlPacket::decode(&fr).is_ok());
        }
    }

    #[test]
    fn stick_payload_layout() {
        let p = stick_payload(1024, 1024, 1024, 1024, 0x1234);
        assert_eq!(p.len(), 28);
        assert_eq!(&p[..3], &[0x01, 0x0d, 0x00]);
        // 4 canales de 11 bits centrados: 1024 | 1024<<11 | 1024<<22 | 1024<<33
        let mut cb = [0u8; 8];
        cb[..6].copy_from_slice(&p[3..9]);
        let chans = u64::from_le_bytes(cb);
        let expect = 1024u64 | (1024 << 11) | (1024 << 22) | (1024 << 33);
        assert_eq!(chans, expect);
        assert_eq!(rd_u16(&p, 20), 0x1234);
    }

    #[test]
    fn axis_and_deadzone() {
        assert_eq!(axis(0.0), CH_CENTER);
        assert_eq!(axis(1.0), CH_MAX);
        assert_eq!(axis(-1.0), CH_MIN);
        assert_eq!(apply_deadzone(0.05, 0.08), 0.0);
        assert!((apply_deadzone(0.54, 0.08) - 0.5).abs() < 1e-9);
        assert_eq!(py_round(0.5), 0);
        assert_eq!(py_round(1.5), 2);
        assert_eq!(py_round(2.5), 2);
        assert_eq!(py_round(-0.5), 0);
        assert_eq!(py_round(-1.5), -2);
    }

    #[test]
    fn pilot_axes_stage1_handles_modes_inversion_and_skips_expo_gain() {
        // Raw sticks [lx, ly, rx, ry] with distinct values on all four axes.
        let raw = [0.2, 0.4, 0.6, 0.8];
        // Mode 2: [roll=rx, pitch=ry, throttle=ly, yaw=lx], no expo or gain applied.
        assert_eq!(pilot_axes(raw, 0.0, 2, [false; 4]), [0.6, 0.8, 0.4, 0.2]);
        // Mode 1: swaps sticks [roll=lx, pitch=ly, throttle=ry, yaw=rx].
        assert_eq!(pilot_axes(raw, 0.0, 1, [false; 4]), [0.2, 0.4, 0.8, 0.6]);
        // Mode 3 & 4: swap horizontal / vertical respectively.
        assert_eq!(pilot_axes(raw, 0.0, 3, [false; 4]), [0.2, 0.8, 0.4, 0.6]);
        assert_eq!(pilot_axes(raw, 0.0, 4, [false; 4]), [0.6, 0.4, 0.8, 0.2]);
        // Inversion [throttle, yaw, pitch, roll] flips each logical axis independently.
        assert_eq!(
            pilot_axes(raw, 0.0, 2, [true, false, false, false]),
            [0.6, 0.8, -0.4, 0.2]
        );
        assert_eq!(
            pilot_axes(raw, 0.0, 2, [false, true, false, false]),
            [0.6, 0.8, 0.4, -0.2]
        );
        assert_eq!(
            pilot_axes(raw, 0.0, 2, [false, false, true, false]),
            [0.6, -0.8, 0.4, 0.2]
        );
        assert_eq!(
            pilot_axes(raw, 0.0, 2, [false, false, false, true]),
            [-0.6, 0.8, 0.4, 0.2]
        );
        // Mode 1 + inversion together: inverting throttle flips ry (the Mode 1 throttle).
        assert_eq!(
            pilot_axes(raw, 0.0, 1, [true, false, false, true]),
            [-0.2, 0.4, -0.8, 0.6]
        );
        // Stage 1 + Stage 2 equals pilot_channels across settings.
        let ch = pilot_channels(raw, 0.08, 1, [true, false, true, false], 0.35, 0.6);
        let ch2 = axes_to_channels(
            pilot_axes(raw, 0.08, 1, [true, false, true, false]),
            0.35,
            0.6,
        );
        assert_eq!(ch, ch2);
    }

    #[test]
    fn presence_frame_layout() {
        let fr = own_presence_frame(0x0102_0304, 0x248B, DEFAULT_WLM_MODES, 0);
        let pkt = DumlPacket::decode(&fr).unwrap();
        assert_eq!(
            (pkt.sender, pkt.receiver, pkt.cmd_set, pkt.cmd_id),
            (0xEE, 0xE9, 0x51, 0x13)
        );
        let p = &pkt.payload;
        assert_eq!(p.len(), 55);
        assert_eq!(p[0], 5);
        assert_eq!(&p[1..24], &own_wlm_device_id());
        assert_eq!(&p[24..27], &[4, 4, 4]);
        assert_eq!(rd_u32(p, 39), 0x0102_0304);
        assert_eq!(rd_u16(p, 49), 0x248B);
        assert_eq!(p[51], 0x04);
        assert_eq!(&p[52..54], &[0, 0]);
    }

    #[test]
    fn mode_follow_request_roundtrip() {
        let mut p = [0u8; 19];
        p[0] = 1;
        p[2] = 0;
        p[3..7].copy_from_slice(&0x1234_5678u32.to_le_bytes());
        p[7] = 3;
        p[8] = 5;
        p[9] = 4;
        p[10] = 4;
        p[11] = 2;
        p[12] = 1;
        assert_eq!(parse_mode_follow_request(&p), Some((3, [5, 4, 4, 2, 1])));
        p[2] = 9; // dev_type != 0
        assert_eq!(parse_mode_follow_request(&p), None);
        assert_eq!(parse_mode_follow_request(&p[..18]), None);
    }

    #[test]
    fn switch_frames_lengths() {
        let serial = [0x41u8; 20];
        assert_eq!(
            DumlPacket::decode(&sub06_frame(&serial))
                .unwrap()
                .payload
                .len(),
            51
        );
        assert_eq!(
            DumlPacket::decode(&sub08_frame(&serial))
                .unwrap()
                .payload
                .len(),
            24
        );
        assert_eq!(
            DumlPacket::decode(&sub02_frame()).unwrap().payload.len(),
            11
        );
        assert_eq!(
            DumlPacket::decode(&capability_query_frame(1, default_wlm_hash()))
                .unwrap()
                .payload
                .len(),
            13
        );
        let reply = mode_follow_reply_frame(7, 0, COMMITTED_WLM_MODES, 0, default_wlm_hash());
        assert_eq!(DumlPacket::decode(&reply).unwrap().payload.len(), 33);
    }

    #[test]
    fn serial_extraction_from_beacon() {
        // Baliza 0x51/0x13 del dron con serial en payload[4:24].
        let mut payload = vec![0u8; 55];
        payload[1..4].copy_from_slice(&[0x04, 0x02, 0x00]);
        payload[4..24].copy_from_slice(&[0x31u8; 20]);
        payload[24..27].copy_from_slice(&[4, 4, 4]);
        payload[51] = 0x40;
        let fr = DumlPacket::new(0xE9, 0xEE, 0x0074, 0x00, 0x51, 0x13, payload)
            .encode()
            .unwrap();
        assert_eq!(drone_serial(&fr), Some(vec![0x31u8; 20]));
        assert_eq!(beacon_modes(&fr), Some([4, 4, 4]));
        assert_eq!(beacon_flags(&fr), Some(0x40));
        assert_eq!(link_state(&[4, 4, 4]), Some(LinkState::Granted));
        assert_eq!(link_state(&[1, 1, 1]), Some(LinkState::Denied));
        assert_eq!(link_state(&[0, 0, 0]), None);
        assert_eq!(
            drone_peer_hash(&fr, None),
            Some(wlm_serial_hash(&[0x31u8; 20]))
        );
    }

    #[test]
    fn osd_decode_minimal() {
        let mut p = vec![0u8; 39];
        // lat/lon en radianes (<= 1.6) -> grados
        p[0..8].copy_from_slice(&(-0.0646f64).to_le_bytes()); // lon ~ -3.70
        p[8..16].copy_from_slice(&(0.7054f64).to_le_bytes()); // lat ~ 40.42
        p[16..18].copy_from_slice(&124i16.to_le_bytes()); // 12.4 m
        p[30] = 0x0B; // AutoTakeoff
        p[32..36].copy_from_slice(&0x0002_000Cu32.to_le_bytes()); // motor_on | in_air | usonic? 0x0C = in_air|motor_on
        p[36] = 14;
        p[38] = 0x00;
        let osd = decode_osd(&p).unwrap();
        assert!((osd.height_m - 12.4).abs() < 1e-9);
        assert_eq!(osd.height_ref, AltitudeReference::RelativeTakeoff);
        assert!(osd.amsl_m.is_none());
        assert!(osd.motor_on && osd.in_air);
        assert_eq!(osd.flyc_state_name(), "AutoTakeoff");
        assert_eq!(osd.sats, 14);
        assert!((osd.lat - 40.4168).abs() < 0.01);
        assert!(decode_osd(&p[..38]).is_none());
        // Near the equator latitude alone is ambiguous; longitude disambiguates.
        let mut deg = vec![0u8; 39];
        deg[0..8].copy_from_slice(&100.0f64.to_le_bytes()); // lon degrees
        deg[8..16].copy_from_slice(&0.5f64.to_le_bytes()); // lat degrees
        let osd = decode_osd(&deg).unwrap();
        assert!((osd.lat - 0.5).abs() < 1e-9 && (osd.lon - 100.0).abs() < 1e-9);
        // Out-of-range coordinates reject the frame instead of publishing nonsense.
        let mut bad = vec![0u8; 39];
        bad[0..8].copy_from_slice(&300.0f64.to_le_bytes());
        assert!(decode_osd(&bad).is_none());
    }

    #[test]
    fn battery_decode() {
        let mut p = vec![0u8; 21];
        p[1..5].copy_from_slice(&7650u32.to_le_bytes());
        p[5..9].copy_from_slice(&(-1200i32).to_le_bytes());
        p[19] = 2;
        p[20] = 62;
        let b = decode_battery(&p).unwrap();
        assert_eq!(
            (b.voltage_mv, b.current_ma, b.cells, b.soc),
            (7650, -1200, 2, 62)
        );
        assert!(decode_battery(&p[..20]).is_none());
    }

    #[test]
    fn home_point_rejects_sentinel() {
        let mut p = vec![0u8; 24];
        p[0..8].copy_from_slice(&800000.0f64.to_le_bytes());
        p[8..16].copy_from_slice(&800000.0f64.to_le_bytes());
        assert!(decode_home_point(&p).is_none());
        // Empty (0, 0) is not a home point unless the aircraft flags it set.
        let mut empty = vec![0u8; 24];
        assert!(decode_home_point(&empty).is_none());
        empty[20..22].copy_from_slice(&0x0001u16.to_le_bytes());
        assert!(decode_home_point(&empty).is_some());
        p[0..8].copy_from_slice(&(-3.7040f64).to_le_bytes());
        p[8..16].copy_from_slice(&40.4172f64.to_le_bytes());
        p[20..22].copy_from_slice(&0x0081u16.to_le_bytes());
        p[22..24].copy_from_slice(&30u16.to_le_bytes());
        let h = decode_home_point(&p).unwrap();
        assert!(h.homepoint_set && h.has_go_home);
        assert_eq!(h.go_home_height, 30);
    }

    #[test]
    fn gimbal_seek() {
        assert_eq!(gimbal_seek_speed(-18.0, -18.0), 0.0);
        assert_eq!(gimbal_seek_speed(-18.0, -17.0), 0.0); // |err| <= 1.5
        let v = gimbal_seek_speed(0.0, -40.0);
        assert!((v - 0.5).abs() < 1e-9); // err/40 = 1 -> clamp 0.5
        let v = gimbal_seek_speed(-20.0, -18.0);
        assert!((v - (-0.12)).abs() < 1e-9); // mínimo 0.12 con signo
    }

    #[test]
    fn duml_dump_hides_serial_and_position() {
        assert!(duml_dump(0x51, 0x34, b"anything", None).contains("serial"));
        assert!(duml_dump(0x03, 0x43, &[0u8; 40], None).contains("position"));
        let serial = b"1581F7F8248001234567";
        assert!(duml_dump(0x00, 0x01, serial, Some(serial)).contains("serial"));
        assert_eq!(duml_dump(0x00, 0x01, &[0xAB, 0xCD], None), "abcd");
    }
}
