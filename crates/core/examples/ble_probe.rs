//! Probe BLE A+B: prueba combinaciones de suscripción CCCD (notify/indicate) y
//! de escritura fff5 (withoutResponse/withResponse) para hallar la combinación
//! a la que el Neo 1 responde. Diagnóstico del "pairing sin respuesta".
//! Reutiliza el BleExchange del core para el listen & parse.
//! Uso: ble_probe.exe

use btleplug::api::{
    bleuuid::uuid_from_u16, Central, Manager as _, Peripheral as _, ScanFilter, WriteType,
};
use btleplug::platform::{Adapter, Manager, Peripheral};
use std::future::poll_fn;
use std::time::Duration;

async fn find_neo(adapter: &Adapter) -> Option<Peripheral> {
    adapter.start_scan(ScanFilter::default()).await.ok()?;
    tokio::time::sleep(Duration::from_secs(4)).await;
    for p in adapter.peripherals().await.ok()? {
        if let Ok(Some(props)) = p.properties().await {
            let name = props.local_name.unwrap_or_default();
            if name.contains("DJI") || name.contains("NEO") {
                return Some(p);
            }
        }
    }
    None
}

async fn listen_count(
    periph: &Peripheral,
    notifier: Option<&btleplug::api::Characteristic>,
    write: Option<&btleplug::api::Characteristic>,
    wtype: WriteType,
    seq: u16,
    secs: u64,
    label: &str,
) {
    // Suscribir de nuevo en cada combinación: desconexión previa garantiza CCCD limpio.
    let mut stream = periph.notifications().await.expect("notify");
    tokio::time::sleep(Duration::from_millis(200)).await;
    if let Some(w) = write {
        let pkt = cometa_core::ble::build_pair_pin_request(
            seq,
            "P000000000000000000000000000000A",
            cometa_core::ble::PAIR_MODEL_PRIMARY,
        )
        .unwrap();
        let raw = pkt.encode().unwrap();
        match periph.write(w, &raw, wtype).await {
            Ok(_) => println!("[{label}] write OK ({} B, {:?})", raw.len(), wtype),
            Err(e) => println!("[{label}] write FALLÓ: {e}"),
        }
    }
    let t0 = std::time::Instant::now();
    let mut count = 0usize;
    while t0.elapsed() < Duration::from_secs(secs) {
        let next = poll_fn(|cx| stream.as_mut().poll_next(cx));
        match tokio::time::timeout(Duration::from_millis(150), next).await {
            Ok(Some(n)) => {
                count += 1;
                println!(
                    "[{}][{:>5} ms] {} : {:02x?}",
                    label,
                    t0.elapsed().as_millis(),
                    n.uuid,
                    n.value
                );
                if count > 40 {
                    break;
                }
            }
            _ => {}
        }
    }
    println!("[{label}] total: {count} notificaciones");
    // unsubscribe para el siguiente intento
    if let Some(n) = notifier {
        let _ = periph.unsubscribe(n).await;
    }
}

#[tokio::main]
async fn main() {
    if std::env::args().nth(1).as_deref() == Some("--print-frame") {
        let pkt = cometa_core::ble::build_pair_pin_request(
            0x0100,
            "P000000000000000000000000000000A",
            cometa_core::ble::PAIR_MODEL_PRIMARY,
        )
        .unwrap();
        let raw = pkt.encode().unwrap();
        println!(
            "{}",
            raw.iter().map(|b| format!("{b:02x}")).collect::<String>()
        );
        return;
    }
    let manager = Manager::new().await.unwrap();
    let adapter = manager
        .adapters()
        .await
        .unwrap()
        .into_iter()
        .next()
        .unwrap();
    let Some(periph) = find_neo(&adapter).await else {
        eprintln!("no se encontró ningún DJI Neo cerca");
        return;
    };
    let props = periph.properties().await.unwrap().unwrap();
    println!("conectando a {:?} ({})", props.local_name, periph.address());
    periph.connect().await.unwrap();
    periph.discover_services().await.unwrap();

    let chars = periph.characteristics();
    let writer = chars
        .iter()
        .find(|c| c.uuid == uuid_from_u16(0xFFF5))
        .cloned();
    let notifier = chars
        .iter()
        .find(|c| c.uuid == uuid_from_u16(0xFFF4))
        .cloned();
    println!(
        "fff5 presente: {} · fff4 presente: {} · props fff4: {:?}",
        writer.is_some(),
        notifier.is_some(),
        notifier.as_ref().map(|c| c.properties)
    );

    // C1: CCCD notify + write sin respuesta (lo que la app hace hoy)
    listen_count(
        &periph,
        notifier.as_ref(),
        writer.as_ref(),
        WriteType::WithoutResponse,
        0x0111,
        8,
        "C1_nr",
    )
    .await;

    // C2: write CON respuesta (B)
    listen_count(
        &periph,
        notifier.as_ref(),
        writer.as_ref(),
        WriteType::WithResponse,
        0x0112,
        8,
        "C2_wr",
    )
    .await;

    let _ = periph.disconnect().await;
    println!("fin");
}
