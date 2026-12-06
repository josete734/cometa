//! Oráculo con capturas REALES del DJI Neo 1 (fixtures del proyecto original):
//! port de port-base/tests/test_flight.py (baliza WLM, OSD golden, hashes, tramas).

use cometa_core::duml::{hex, parse_frames, DumlPacket};
use cometa_core::flight::*;

const BEACON: &str = include_str!("fixtures/beacon_0x51_13.hex");
const OSD_DGRAM: &str = include_str!("fixtures/osd_0x03_43.hex");

fn fixture(s: &str) -> Vec<u8> {
    let s = s.trim();
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

/// El datagrama real de la baliza con otro modo de enlace o emisor (CRC recalculado).
fn beacon_variant(modes: [u8; 3], sender: u8) -> Vec<u8> {
    let real = fixture(BEACON);
    let b = parse_frames(&real, true)
        .into_iter()
        .find(|f| (f.cmd_set, f.cmd_id) == (0x51, 0x13))
        .expect("beacon in fixture");
    let mut payload = b.payload[..24].to_vec();
    payload.extend_from_slice(&modes);
    payload.extend_from_slice(&b.payload[27..]);
    let mut out = real[..8].to_vec();
    out.extend_from_slice(
        &DumlPacket::new(sender, b.receiver, b.seq, b.cmd_type, 0x51, 0x13, payload)
            .encode()
            .unwrap(),
    );
    out
}

#[test]
fn authority_state_reads_the_real_drone_beacon() {
    let real = fixture(BEACON);
    let beacon = parse_frames(&real, true)
        .into_iter()
        .find(|f| (f.cmd_set, f.cmd_id) == (0x51, 0x13))
        .unwrap();
    assert_eq!(beacon.sender, 0xE9);
    assert_eq!(&beacon.payload[4..24], &[0u8; 20]); // serial anonimizado en la captura
    assert_eq!(authority_state(&real), Some(LinkState::Granted));
}

#[test]
fn authority_state_maps_sdr_and_ignores_unknown_or_foreign_beacons() {
    assert_eq!(
        authority_state(&beacon_variant([1, 1, 1], 0xE9)),
        Some(LinkState::Denied)
    );
    assert_eq!(authority_state(&beacon_variant([4, 4, 1], 0xE9)), None);
    assert_eq!(authority_state(&beacon_variant([5, 5, 5], 0xE9)), None);
    assert_eq!(authority_state(&beacon_variant([4, 4, 4], 0xEE)), None); // nuestra baliza no cuenta
    assert_eq!(authority_state(&sub13_frame(5)), None);
    assert_eq!(authority_state(&fixture(OSD_DGRAM)), None);
}

#[test]
fn peer_hash_and_device_id_from_real_capture() {
    let real = fixture(BEACON);
    assert_eq!(drone_peer_hash(&real, None), Some(0x9906_1E3D));
    let mut expect = vec![0x00, 0x00, 0x1a];
    expect.extend_from_slice(&[0u8; 20]);
    assert_eq!(drone_device_id(&real), Some(expect));
    assert_eq!(link_state(&[5, 4, 4]), None); // nunca visto: no da permiso de vuelo
}

#[test]
fn wlm_serial_hash_public_vector() {
    let mut serial = b"TESTVECTOR000000000".to_vec();
    serial.push(0);
    assert_eq!(wlm_serial_hash(&serial), 0x3A2B_1AE1);
}

#[test]
fn wrap_destination_routing() {
    let default = DumlPacket::decode(&wrap_5101(
        7,
        &sub02_frame(),
        default_wlm_hash(),
        0xFFFF_FFFF,
    ))
    .unwrap();
    let off = default.payload.len() - 13;
    assert_eq!(
        u32::from_le_bytes(default.payload[off..off + 4].try_into().unwrap()),
        0xFFFF_FFFF
    );
    let peer = DumlPacket::decode(&wrap_5101(
        7,
        &sub02_frame(),
        default_wlm_hash(),
        0x9906_1E3D,
    ))
    .unwrap();
    let off = peer.payload.len() - 13;
    assert_eq!(
        u32::from_le_bytes(peer.payload[off..off + 4].try_into().unwrap()),
        0x9906_1E3D
    );
}

#[test]
fn presence_layout_committed_modes() {
    let pres = DumlPacket::decode(&own_presence_frame(9, 0x4321, COMMITTED_WLM_MODES, 0)).unwrap();
    assert_eq!(pres.payload.len(), 55);
    assert_eq!(&pres.payload[1..24], &own_wlm_device_id());
    assert_eq!(&pres.payload[24..27], &[5, 4, 4]);
    assert_eq!(&pres.payload[52..54], &[2, 1]);
    assert_eq!(pres.payload[51], 0x04);
    assert_eq!(
        u32::from_le_bytes(pres.payload[39..43].try_into().unwrap()),
        9
    );
    assert_eq!(
        u16::from_le_bytes(pres.payload[49..51].try_into().unwrap()),
        0x4321
    );
}

#[test]
fn mode_follow_request_and_reply() {
    let mut req = vec![0x01, 0x00, 0x00];
    req.extend_from_slice(&0x9906_1E3Du32.to_le_bytes());
    req.extend_from_slice(&[0x02, 0x01, 0x01, 0x01, 0x00, 0x00]);
    req.extend_from_slice(&[0u8; 6]);
    assert_eq!(parse_mode_follow_request(&req), Some((2, [1, 1, 1, 0, 0])));
    let rep = DumlPacket::decode(&mode_follow_reply_frame(
        0x9050,
        2,
        [1, 1, 1, 0, 0],
        0,
        default_wlm_hash(),
    ))
    .unwrap();
    assert_eq!(
        (rep.cmd_set, rep.cmd_id, rep.cmd_type, rep.seq),
        (0x51, 0x1C, 0xC0, 0x9050)
    );
    assert_eq!(rep.payload.len(), 33);
    assert_eq!(&rep.payload[12..17], &[1, 1, 1, 0, 0]);
}

#[test]
fn capability_query_and_switch_frames() {
    let q41 = DumlPacket::decode(&capability_query_frame(0x1111, default_wlm_hash())).unwrap();
    assert_eq!(
        (q41.cmd_set, q41.cmd_id, q41.cmd_type, q41.seq),
        (0x51, 0x41, 0x40, 0x1111)
    );
    assert_eq!(&q41.payload[9..], &[0x06, 0x00, 0x0a, 0x00]);

    let mut peer_id = b"\x00\x00\x1a".to_vec();
    peer_id.extend_from_slice(b"1581F7F8248001234567");
    let s02 = DumlPacket::decode(&switch_request_frame(0x2222, DEFAULT_WLM_MODES)).unwrap();
    let s08 = DumlPacket::decode(&switch_ack_frame(0x08, 0x9123, &peer_id, 0)).unwrap();
    let s06 = DumlPacket::decode(&switch_completion_frame(
        0x3333,
        &peer_id,
        &own_wlm_device_id(),
        0,
        0,
    ))
    .unwrap();
    let s06_ack = DumlPacket::decode(&switch_ack_frame(0x06, 0x9234, &peer_id, 0)).unwrap();
    assert_eq!(hex(&s02.payload), "0504040000000200020000");
    assert_eq!((s08.cmd_id, s08.cmd_type, s08.seq), (0x08, 0xC0, 0x9123));
    let mut expect = peer_id.clone();
    expect.push(0);
    assert_eq!(s08.payload, expect);
    assert_eq!((s06.cmd_id, s06.cmd_type, s06.seq), (0x06, 0x40, 0x3333));
    let mut expect6 = own_wlm_device_id().to_vec();
    expect6.extend_from_slice(&peer_id);
    expect6.extend_from_slice(&[0u8; 5]);
    assert_eq!(s06.payload, expect6);
    assert_eq!(
        (s06_ack.cmd_id, s06_ack.cmd_type, s06_ack.seq),
        (0x06, 0xC0, 0x9234)
    );
    assert_eq!(s06_ack.payload, expect);
}

#[test]
fn link_and_wifi_reports() {
    let r24 = DumlPacket::decode(&wlm_link_report_frame(0x4444, 9003)).unwrap();
    let r31 = DumlPacket::decode(&wlm_wifi_report_frame(0x4445, 9003)).unwrap();
    assert_eq!(
        (
            r24.sender,
            r24.receiver,
            r24.cmd_set,
            r24.cmd_id,
            r24.payload.len()
        ),
        (0x02, 0x07, 0x07, 0x93, 24)
    );
    assert_eq!(
        (
            r31.sender,
            r31.receiver,
            r31.cmd_set,
            r31.cmd_id,
            r31.payload.len()
        ),
        (0x02, 0x1B, 0x07, 0x93, 31)
    );
    assert_eq!(&r31.payload[..4], &[0x01, 0x2b, 0x23, 0x04]);
}

#[test]
fn authority_gimbal_and_keyframe_frames() {
    let af = DumlPacket::decode(&authority_frame(10, 0x02, 0, 0, 1700000000)).unwrap();
    assert_eq!((af.cmd_set, af.cmd_id), (0x03, 0x20));
    assert_eq!(af.payload[0], 0x02);
    assert_eq!(i32::from_le_bytes(af.payload[1..5].try_into().unwrap()), 0);
    assert_eq!(i32::from_le_bytes(af.payload[5..9].try_into().unwrap()), 0);
    assert_eq!(
        u32::from_le_bytes(af.payload[9..13].try_into().unwrap()),
        1700000000
    );

    let gc = DumlPacket::decode(&gimbal_control_frame(11, 700, CH_CENTER, CH_CENTER)).unwrap();
    assert_eq!((gc.cmd_set, gc.cmd_id), (0x04, 0x01));
    assert_eq!(
        u16::from_le_bytes(gc.payload[0..2].try_into().unwrap()),
        700
    );
    assert_eq!(
        u16::from_le_bytes(gc.payload[2..4].try_into().unwrap()),
        CH_CENTER
    );
    assert_eq!(
        u16::from_le_bytes(gc.payload[4..6].try_into().unwrap()),
        CH_CENTER
    );

    let ga = DumlPacket::decode(&gimbal_abs_angle_frame(12, -30.0, 0x01, 5)).unwrap();
    assert_eq!((ga.cmd_set, ga.cmd_id), (0x04, 0x14));
    assert_eq!(
        i16::from_le_bytes(ga.payload[0..2].try_into().unwrap()),
        -300
    );
    assert_eq!(ga.payload[6], 1);
    assert_eq!(ga.payload[7], 5);

    let kf = DumlPacket::decode(&wifi_keyframe_request(13, 9)).unwrap();
    assert_eq!(
        (kf.sender, kf.receiver, kf.cmd_set, kf.cmd_id),
        (0x02, 0xE9, 0x18, 0x47)
    );
    assert_eq!(hex(&kf.payload), "00080900000001000000");
}

#[test]
fn stick_payload_centered_exact_bytes() {
    let p = stick_payload(CH_CENTER, CH_CENTER, CH_CENTER, CH_CENTER, 0x1234);
    assert_eq!(p.len(), 28);
    assert_eq!(hex(&p[3..9]), "000420000108");
    assert_eq!(p[9], 0x40);
    assert_eq!(u16::from_le_bytes(p[20..22].try_into().unwrap()), 0x1234);
}

#[test]
fn mode2_mapping_matches_dji_rc() {
    let [roll, pitch, throttle, yaw] = mode2_to_channels(1.0, 0.0, 0.0, 0.0, 0.5, 0.5, 0.5, 0.0);
    assert_eq!((roll, pitch, throttle), (CH_CENTER, CH_CENTER, CH_CENTER));
    assert!(yaw > CH_CENTER);
    let [roll, pitch, throttle, yaw] = mode2_to_channels(0.0, 1.0, 0.0, 0.0, 0.5, 0.5, 0.5, 0.0);
    assert!(throttle > CH_CENTER);
    assert_eq!((roll, pitch, yaw), (CH_CENTER, CH_CENTER, CH_CENTER));
    let [roll, pitch, throttle, yaw] = mode2_to_channels(0.0, 0.0, 1.0, -1.0, 0.5, 0.5, 0.5, 0.0);
    assert!(roll > CH_CENTER && pitch < CH_CENTER);
    assert_eq!((throttle, yaw), (CH_CENTER, CH_CENTER));
}

/// Muestra real `osd_aire_hover` (golden.txt, pcap 2026-12-05, t=44,0 s), lat/lon a cero.
const OSD_HOVER: &str = concat!(
    "000000000000000000000000000000000500000000000000f7ffe7ff060106011c518000010000109e053400010f8a20",
    "680000000000000000000000010000040800010000070000000068fcbbbc70685c3d0000"
);

#[test]
fn decode_osd_reads_battery_alarms_and_landing_reason() {
    let osd = decode_osd(&fixture(OSD_HOVER)).unwrap();
    assert_eq!(osd.bat_alarm1_pct, Some(15));
    assert_eq!(osd.bat_alarm2_pct, Some(10));
    assert_eq!(osd.gohome_landing_reason, Some(0));
}

#[test]
fn decode_osd_tolerates_payloads_without_the_alarm_bytes() {
    let full = fixture(OSD_HOVER);
    let short = decode_osd(&full[..46]).unwrap();
    assert_eq!(short.height_m, 0.5);
    assert!(short.bat_alarm1_pct.is_none());
    assert!(short.gohome_landing_reason.is_none());
}

#[test]
fn telemetry_decoders_and_home_sentinel() {
    let mut osd_pl = [0u8; 42];
    osd_pl[0..8].copy_from_slice(&2.17f64.to_radians().to_le_bytes());
    osd_pl[8..16].copy_from_slice(&41.38f64.to_radians().to_le_bytes());
    for (off, v) in [
        (16, 15i16),
        (18, 2),
        (20, -1),
        (22, 0),
        (24, 10),
        (26, -20),
        (28, 900),
    ] {
        osd_pl[off..off + 2].copy_from_slice(&v.to_le_bytes());
    }
    osd_pl[30] = 0x06; // GPS_Atti
    osd_pl[32..36].copy_from_slice(&(0x04u32 | 0x08 | 0x100).to_le_bytes());
    osd_pl[36] = 11;
    osd_pl[38] = 0x00;
    osd_pl[41] = 14;
    let osd = decode_osd(&osd_pl).unwrap();
    assert!((osd.lat - 41.38).abs() < 1e-4 && (osd.lon - 2.17).abs() < 1e-4);
    assert_eq!(osd.height_m, 1.5);
    assert!(osd.motor_on && osd.in_air && osd.mvo_used);
    assert_eq!(osd.sats, 11);
    assert_eq!(osd.ultrasonic_m, Some(1.4));
    assert_eq!(osd.flyc_state_name(), "GPS_Atti");

    let mut batt_pl = vec![0u8];
    batt_pl.extend_from_slice(&7750u32.to_le_bytes());
    batt_pl.extend_from_slice(&(-3200i32).to_le_bytes());
    batt_pl.extend_from_slice(&1435u32.to_le_bytes());
    batt_pl.extend_from_slice(&884u32.to_le_bytes());
    batt_pl.extend_from_slice(&310u16.to_le_bytes());
    batt_pl.push(2);
    batt_pl.push(64);
    let batt = decode_battery(&batt_pl).unwrap();
    assert_eq!(
        (batt.soc, batt.voltage_mv, batt.current_ma),
        (64, 7750, -3200)
    );

    let mut gim = Vec::new();
    gim.extend_from_slice(&(-450i16).to_le_bytes());
    gim.extend_from_slice(&0i16.to_le_bytes());
    gim.extend_from_slice(&10i16.to_le_bytes());
    assert_eq!(decode_gimbal(&gim).unwrap().pitch, -45.0);

    let mut bad_home = Vec::new();
    bad_home.extend_from_slice(&800000.0f64.to_le_bytes());
    bad_home.extend_from_slice(&800000.0f64.to_le_bytes());
    bad_home.extend_from_slice(&0.0f32.to_le_bytes());
    bad_home.extend_from_slice(&0u16.to_le_bytes());
    bad_home.extend_from_slice(&0u16.to_le_bytes());
    assert!(decode_home_point(&bad_home).is_none());
    let mut good_home = Vec::new();
    good_home.extend_from_slice(&2.17f64.to_radians().to_le_bytes());
    good_home.extend_from_slice(&41.38f64.to_radians().to_le_bytes());
    good_home.extend_from_slice(&12.5f32.to_le_bytes());
    good_home.extend_from_slice(&0x81u16.to_le_bytes());
    good_home.extend_from_slice(&30u16.to_le_bytes());
    let hp = decode_home_point(&good_home).unwrap();
    assert!(hp.homepoint_set && hp.has_go_home);
    assert_eq!(hp.go_home_height, 30);
}
