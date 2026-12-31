//! Cometa — núcleo de vuelo para el DJI Neo 1 y trait de drivers multi-dron (port Rust de Cometa/ally-neo 1.7.2).
//!
//! Capas: `duml` (tramas), `swudp` (transporte fiable), `flight` (WLM 0x51 + mandos +
//! telemetría), `video` (reensamblado HEVC + worker), `decode` (FFmpeg), `ble`
//! (QuickConnect), `wifi` (AP oculto), `drivers` (trait DroneDriver + driver Neo,
//! era `session`), `gamepad` (gilrs).

pub mod atlas;
pub mod audio;
pub mod awake;
pub mod batteries;
/// Banco USB de solo lectura para FC Betaflight (página «Banco»).
pub mod bench;
pub mod bgwriter;
pub mod ble;
pub mod cloud;
pub mod cred;
pub mod cred_usb;
pub mod crsf;
pub mod decode;
pub mod demo;
pub mod demo_guide;
pub mod demo_ortho;
pub mod demo_sim;
pub mod demo_video;
pub mod demo_workshop;
pub mod demo_world;
pub mod detect;
pub mod driver;
pub mod drivers;
pub mod duml;
pub mod emit;
pub mod enaire;
pub mod encounters;
pub mod file_set;
pub mod flight;
pub mod interiors;
#[cfg(any(test, feature = "firefight"))]
pub use drivers::neo::firefight;
pub mod forest;
pub mod gamepad;
pub mod legion_hid;
pub mod link_health;
pub mod llm;
pub mod logbuf;
pub mod media;
pub mod mission_plan;
#[cfg(feature = "ffmpeg")]
pub mod mp4;
pub mod mp4_reader;
pub mod padmap;
pub mod ports;
pub mod position;
pub mod proc;
pub mod replay;
pub mod runtime;
pub mod sensor_link;
/// Compatibilidad v0.1/v0.2: `session` era el motor del Neo; ahora vive en
/// `drivers::neo` (trait `DroneDriver`, plan 2026-12-08 sección 2). Este alias
/// mantiene todos los usos (`cometa_core::session::Session`) intactos.
pub mod session {
    pub use crate::drivers::neo::*;
}
pub mod settings;
pub mod sightings;
pub mod sticks;
pub mod swudp;
pub mod sync;
pub mod telemetry;
pub mod traffic;
pub mod transfer;
pub mod update;
pub mod video;
pub mod visual_motion;
pub mod visual_watch;
pub mod voice;
pub mod weather;
pub mod wifi;
#[cfg(windows)]
pub mod winrt_ble;

pub use driver::{Capabilities, DriverSession, DroneDriver};
pub use drivers::{NeoDriver, TestDriver};
pub use session::{Session, SessionConfig, Snapshot, Stage};
pub use settings::Settings;
pub use sticks::GamepadReading;

/// Marca y versión de la app (Cometa a secas; el paquete/carpeta de datos es cometa-rs, alias de compatibilidad).
pub const APP_NAME: &str = "Cometa";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
