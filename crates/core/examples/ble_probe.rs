//! Probe BLE pasivo para diagnosticar el flujo fff4/fff5 del Neo cuando el
//! pairing 0x07/0x45 no recibe respuesta. Escucha pasiva primero; después
//! un GetWifiMac 0x07/0x0C, y cuenta las notificaciones que llegan.
//! Uso: cargo run --release --example ble_probe -p cometa-core

use btleplug::api::{
    bleuuid::uuid_from_u16, Central, Manager as _, Peripheral as _, ScanFilter, ValueNotification,
    WriteType,
};
use btleplug::platform::{Adapter, Manager, Peripheral};
use futures_core::stream::Stream as _;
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

async fn listen(
    stream: &mut std::pin::Pin<
        Box<dyn futures_core::stream::Stream<Item = ValueNotification> + Send>,
    >,
    secs: u64,
    label: &str,
) {
    let t0 = std::time::Instant::now();
    let mut count = 0usize;
    while t0.elapsed() < Duration::from_secs(secs) {
        let next = std::future::poll_fn(|cx| stream.as_mut().poll_next(cx));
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
                if count > 60 {
                    break;
                }
            }
            _ => {}
        }
    }
    println!("[{label}] total: {count} notificaciones");
}

#[tokio::main]
async fn main() {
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
    let names: Vec<_> = chars.iter().map(|c| format!("{}", c.uuid)).collect();
    println!("características: {names:?}");
    println!(
        "fff5 (write) presente: {} · fff4 (notify) presente: {}",
        writer.is_some(),
        notifier.is_some()
    );

    let mut stream = periph.notifications().await.expect("suscripción fff4");

    println!("--- PASO 1: escucha pasiva 8 s ---");
    listen(&mut stream, 8, "pasiva").await;

    if let Some(w) = writer {
        println!("--- PASO 2: GetWifiMac 0x07/0x0C a fff5, escucha 10 s ---");
        // Frame DUML corto con cabecera 0x55 0x1c sin CRC: el exchange real lo
        // rechazaría por CRC, pero sirve para ver si el dron responde algo.
        let g: Vec<u8> = vec![0x55, 0x1c, 0x07, 0x0c, 0x02, 0x07, 0x40, 0x00, 0x01, 0x00];
        println!("  frame: {:02x?}", g);
        let _ = periph.write(&w, &g, WriteType::WithoutResponse).await;
        listen(&mut stream, 10, "getmac").await;
    }
    let _ = periph.disconnect().await;
    println!("fin");
}
