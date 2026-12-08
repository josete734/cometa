//! Cometa RS — núcleo de vuelo para el DJI Neo 1 (port Rust de Cometa/ally-neo 1.7.2).
//!
//! Capas: `duml` (tramas), `swudp` (transporte fiable), `flight` (WLM 0x51 + mandos +
//! telemetría), `video` (reensamblado HEVC + worker), `decode` (FFmpeg), `ble`
//! (QuickConnect), `wifi` (AP oculto), `session` (motor de sesión), `gamepad` (gilrs).

pub mod ble;
pub mod cred;
pub mod cred_usb;
pub mod decode;
pub mod demo;
pub mod detect;
pub mod duml;
pub mod encounters;
pub mod flight;
#[cfg(any(test, feature = "firefight"))]
pub use session::firefight;
pub mod forest;
pub mod gamepad;
pub mod legion_hid;
pub mod link_health;
pub mod logbuf;
pub mod media;
pub mod replay;
pub mod sensor_link;
pub mod session;
pub mod settings;
pub mod sightings;
pub mod sticks;
pub mod swudp;
pub mod telemetry;
pub mod video;
pub mod wifi;
#[cfg(windows)]
pub mod winrt_ble;

pub use session::{Session, SessionConfig, Snapshot, Stage};
pub use settings::Settings;
pub use sticks::GamepadReading;

/// Nombre y versión de la app (marca Cometa; el paquete es cometa-rs).
pub const APP_NAME: &str = "Cometa";
pub const TAGLINE: &str = "Control de vuelo para el DJI Neo";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
