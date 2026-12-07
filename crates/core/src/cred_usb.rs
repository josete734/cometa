//! Lectura de credenciales Wi-Fi del DJI Neo por USB-C: DUML sobre bulk (VID 0x2CA3).
//!
//! Port de `read_from_usb` en `ally_neo/cred.py` (pyusb → nusb). El dron expone una
//! interfaz bulk con DUML: se pregunta SSID (0x07/0x07), PSK (0x07/0x0E) y MAC
//! (0x07/0x0C) y se guardan. Requiere que otro conductor no tenga el dispositivo
//! secuestrado (en Windows, driver WinUSB/libusb; el dronEncendido por cable).

#[cfg(windows)]
use crate::cred::save_credentials;
use crate::cred::WifiCredentials;
#[cfg(windows)]
#[cfg(windows)]
use crate::duml::parse_frames;
#[cfg(any(windows, test))]
use crate::duml::DumlPacket;

#[cfg(windows)]
const DJI_USB_VID: u16 = 0x2CA3;
#[cfg(windows)]
const READ_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(8);

/// Trama de consulta DUML por USB: sender 0x0A → receiver 0x07, request con ese cmd_id.
#[cfg(any(windows, test))]
fn usb_query_frame(cmd_id: u8, seq: u16) -> Vec<u8> {
    DumlPacket::new(0x0A, 0x07, seq, 0x40, 0x07, cmd_id, Vec::new())
        .encode()
        .expect("trama de consulta válida")
}

/// Campo contado: `00 <len> <bytes>` recortado a NUL.
#[cfg_attr(not(windows), allow(dead_code))]
fn decode_counted_field(payload: &[u8]) -> String {
    if payload.len() < 2 || payload[0] != 0x00 {
        return String::new();
    }
    let ln = payload[1] as usize;
    let raw = payload
        .get(2..2 + ln)
        .unwrap_or(&payload[2.min(payload.len())..]);
    let s = String::from_utf8_lossy(raw);
    s.trim_end_matches('\0').trim().to_string()
}

/// MAC: `00 <6 bytes>` → `AA:BB:CC:DD:EE:FF`.
#[cfg_attr(not(windows), allow(dead_code))]
fn decode_mac_field(payload: &[u8]) -> String {
    if payload.len() >= 7 && payload[0] == 0x00 {
        payload[1..7]
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join(":")
    } else {
        String::new()
    }
}

/// Lee SSID, PSK y MAC de un DJI Neo enchufado por USB-C. Guarda las credenciales.
pub fn read_from_usb() -> Result<WifiCredentials, String> {
    #[cfg(not(windows))]
    {
        Err(
            "cometa-core compilado sin USB (cfg(windows)): el dron por cable se lee en la Legion"
                .into(),
        )
    }
    #[cfg(windows)]
    read_from_usb_windows()
}

#[cfg(windows)]
fn read_from_usb_windows() -> Result<WifiCredentials, String> {
    use nusb::descriptors::TransferType;
    use nusb::transfer::{Buffer, Bulk, In, Out};
    use nusb::MaybeFuture;

    let Some(device) = nusb::list_devices()
        .wait()
        .map_err(|e| e.to_string())?
        .find(|d| d.vendor_id() == DJI_USB_VID)
    else {
        return Err("No se encontró ningún dron DJI (VID 0x2CA3) conectado por USB.".into());
    };
    let device = device
        .open()
        .wait()
        .map_err(|e| format!("abrir USB: {e}"))?;

    // Primera interfaz con extremos bulk in+out (la DUML).
    let mut found: Option<(nusb::Interface, u8, u8)> = None;
    'configs: for cfg in device.configurations() {
        for intf in cfg.interfaces() {
            let (mut out_addr, mut in_addr) = (None, None);
            for setting in intf.alt_settings() {
                for ep in setting.endpoints() {
                    if ep.transfer_type() != TransferType::Bulk {
                        continue;
                    }
                    match ep.direction() {
                        nusb::transfer::Direction::Out => out_addr = Some(ep.endpoint_address()),
                        nusb::transfer::Direction::In => in_addr = Some(ep.endpoint_address()),
                    }
                }
                if out_addr.is_some() && in_addr.is_some() {
                    break;
                }
            }
            if let (Some(out), Some(in_)) = (out_addr, in_addr) {
                let claimed = device
                    .claim_interface(intf.interface_number())
                    .wait()
                    .map_err(|e| format!("reclamar interfaz: {e}"))?;
                found = Some((claimed, out, in_));
                break 'configs;
            }
        }
    }
    let Some((interface, out_addr, in_addr)) = found else {
        return Err("No se encontró interfaz bulk DUML en el dispositivo USB DJI.".into());
    };
    let mut ep_out = interface
        .endpoint::<Bulk, Out>(out_addr)
        .map_err(|e| format!("endpoint OUT: {e}"))?;
    let mut ep_in = interface
        .endpoint::<Bulk, In>(in_addr)
        .map_err(|e| format!("endpoint IN: {e}"))?;

    let mut results: std::collections::HashMap<u8, Vec<u8>> = Default::default();
    for (idx, cmd_id) in [0x07u8, 0x0E, 0x0C].into_iter().enumerate() {
        let frame = usb_query_frame(cmd_id, (idx + 1) as u16);
        ep_out
            .transfer_blocking(frame.into(), READ_TIMEOUT)
            .into_result()
            .map_err(|e| format!("escribir USB: {e}"))?;
        for _ in 0..8 {
            let Ok(buf) = ep_in
                .transfer_blocking(Buffer::new(512), READ_TIMEOUT)
                .into_result()
            else {
                break;
            };
            let mut hit = None;
            for pkt in parse_frames(&buf, false) {
                if pkt.cmd_set == 0x07 && pkt.cmd_id == cmd_id && (pkt.cmd_type & 0x80) != 0 {
                    hit = Some(pkt.payload);
                    break;
                }
            }
            if let Some(payload) = hit {
                results.insert(cmd_id, payload);
                break;
            }
        }
    }

    let ssid = decode_counted_field(results.get(&0x07).map(|v| v.as_slice()).unwrap_or(&[]));
    let psk = decode_counted_field(results.get(&0x0E).map(|v| v.as_slice()).unwrap_or(&[]));
    let mac = decode_mac_field(results.get(&0x0C).map(|v| v.as_slice()).unwrap_or(&[]));
    if ssid.is_empty() || psk.is_empty() {
        return Err("El dron no devolvió SSID/PSK por USB (comprueba encendido y driver).".into());
    }
    let creds = WifiCredentials {
        ssid,
        passphrase: psk,
        mac,
    };
    save_credentials(&creds, None).map_err(|e| e.to_string())?;
    Ok(creds)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::duml::parse_frames;

    #[test]
    fn query_frame_is_the_duml_request() {
        let f = usb_query_frame(0x07, 1);
        assert_eq!(f[0], 0x55); // SOF
        let pkt = parse_frames(&f, false);
        assert_eq!(pkt.len(), 1);
        assert_eq!(pkt[0].sender, 0x0A);
        assert_eq!(pkt[0].receiver, 0x07);
        assert_eq!(pkt[0].cmd_type, 0x40);
        assert_eq!(pkt[0].cmd_set, 0x07);
        assert_eq!(pkt[0].cmd_id, 0x07);
        assert!(pkt[0].payload.is_empty());
    }

    #[test]
    fn counted_field_parsing_matches_the_original() {
        assert_eq!(
            decode_counted_field(&[0x00, 0x08, b'D', b'J', b'I', b'-', b'N', b'E', b'O', 0x00]),
            "DJI-NEO"
        );
        assert_eq!(decode_counted_field(&[0x00, 0xFF, b'A', b'B']), "AB"); // len miente: lo que hay
        assert_eq!(decode_counted_field(&[0x01, 0x02]), "");
        assert_eq!(decode_counted_field(&[]), "");
    }

    #[test]
    fn mac_field_formatting() {
        assert_eq!(
            decode_mac_field(&[0x00, 0xAA, 0xBB, 0xCC, 0x01, 0x02, 0x03, 0xFF]),
            "AA:BB:CC:01:02:03"
        );
        assert_eq!(decode_mac_field(&[0x00, 0xAA]), "");
    }
}
