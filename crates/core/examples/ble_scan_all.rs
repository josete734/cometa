use btleplug::api::{Central, Manager as _, Peripheral as _, ScanFilter};
use btleplug::platform::Manager;
use std::time::Duration;

#[tokio::main]
async fn main() {
    let manager = Manager::new().await.unwrap();
    for adapter in manager.adapters().await.unwrap() {
        println!("adapter ok");
        adapter.start_scan(ScanFilter::default()).await.unwrap();
        tokio::time::sleep(Duration::from_secs(5)).await;
        for p in adapter.peripherals().await.unwrap() {
            if let Ok(Some(props)) = p.properties().await {
                println!(
                    "  {} rssi={:?} name={:?}",
                    p.address(),
                    props.rssi,
                    props.local_name
                );
            }
        }
    }
}
