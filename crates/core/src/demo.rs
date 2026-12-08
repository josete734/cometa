//! Modo demo: HUD completo con una sesión simulada, sin dron ni Wi-Fi ni Bluetooth.
//! Port de `ally_neo/demo.py`. La UI abre el mismo camino de vídeo con frames sintéticos.

use crate::flight::{decode_battery, decode_gimbal, decode_home_point, decode_osd, LinkState};
use crate::session::{Snapshot, Stage};
use crate::video::RgbFrame;

/// Snapshot de la sesión simulada (mismos valores que la demo del original).
pub fn demo_snapshot() -> Snapshot {
    let mut osd_payload = [0u8; 39];
    osd_payload[0..8].copy_from_slice(&(-3.7038f64).to_le_bytes());
    osd_payload[8..16].copy_from_slice(&40.4168f64.to_le_bytes());
    osd_payload[16..18].copy_from_slice(&124i16.to_le_bytes()); // 12.4 m
    osd_payload[18..20].copy_from_slice(&22i16.to_le_bytes()); // vgx 2.2
    osd_payload[20..22].copy_from_slice(&(-14i16).to_le_bytes()); // vgy -1.4
    osd_payload[22..24].copy_from_slice(&(-3i16).to_le_bytes()); // vgz -0.3 (NED: subiendo)
    osd_payload[24..26].copy_from_slice(&(-40i16).to_le_bytes()); // pitch -4.0
    osd_payload[26..28].copy_from_slice(&90i16.to_le_bytes()); // roll 9.0
    osd_payload[28..30].copy_from_slice(&2750i16.to_le_bytes()); // yaw 275.0
    osd_payload[30] = 0x01; // Atti
    osd_payload[32..36].copy_from_slice(&0x0000_0008u32.to_le_bytes()); // motor_on
    osd_payload[36] = 14; // sats
    let osd = decode_osd(&osd_payload);

    let mut batt_payload = [0u8; 21];
    batt_payload[1..5].copy_from_slice(&7650u32.to_le_bytes());
    batt_payload[19] = 2;
    batt_payload[20] = 62;
    let batt = decode_battery(&batt_payload);

    let mut gimbal_payload = [0u8; 6];
    gimbal_payload[0..2].copy_from_slice(&(-180i16).to_le_bytes());
    let gimbal = decode_gimbal(&gimbal_payload);

    let mut home_payload = [0u8; 24];
    home_payload[0..8].copy_from_slice(&(-3.7040f64).to_le_bytes());
    home_payload[8..16].copy_from_slice(&40.4172f64.to_le_bytes());
    home_payload[20..22].copy_from_slice(&0x0001u16.to_le_bytes());
    let home = decode_home_point(&home_payload);

    Snapshot {
        stage: Stage::Live,
        method: "ble".into(),
        status_text: "Vídeo HEVC activo".into(),
        serial_hex: "1581f7f8248001234567".into(),
        authority: Some(LinkState::Granted),
        osd,
        batt,
        gimbal,
        home,
        video_synced: true,
        gps_streak_s: 12,
        video_packets: 1200,
        video_kept: 300,
        video_decoded: 298,
        pad_connected: true,
        gain: 0.60,
        last_sticks: [1100, 1024, 1150, 950],
        speed_ms: Some(2.6),
        vspeed_ms: Some(0.3),
        dist_home_m: Some(48.0),
        heading_deg: Some(275.0),
        flight_time_s: Some(83.0),
        link_age_s: Some(0.012),
        session_age_s: Some(83.0),
        osd_age_s: Some(0.012),
        tx_packets: 900,
        rx_packets: 1500,
        recording: true,
        ..Default::default()
    }
}

/// Frame sintético RGB24 en degradado (como el de la demo original).
pub fn gradient_frame(w: u32, h: u32) -> RgbFrame {
    let mut rgb = vec![0u8; (w * h * 3) as usize];
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 3) as usize;
            rgb[i] = (x * 255 / w.max(1)) as u8;
            rgb[i + 1] = (y * 255 / h.max(1)) as u8;
            rgb[i + 2] = 90;
        }
    }
    RgbFrame {
        rgb,
        width: w,
        height: h,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_snapshot_is_live_and_ready() {
        let s = demo_snapshot();
        assert_eq!(s.stage, Stage::Live);
        assert!(s.control_ready());
        assert_eq!(s.osd.as_ref().unwrap().sats, 14);
        assert!((s.osd.as_ref().unwrap().height_m - 12.4).abs() < 1e-9);
        assert_eq!(s.batt.unwrap().soc, 62);
        assert!(s.home.unwrap().homepoint_set);
        assert!((s.dist_home_m.unwrap() - 48.0).abs() < 5.0);
    }

    #[test]
    fn gradient_frame_layout() {
        let f = gradient_frame(64, 32);
        assert_eq!(f.rgb.len(), 64 * 32 * 3);
        assert_eq!(f.rgb[2], 90);
        assert_eq!(f.rgb[0], 0);
        let last = ((31 * 64 + 63) * 3) as usize;
        assert_eq!(f.rgb[last], 251);
        assert_eq!(f.rgb[last + 1], 247);
    }
}
