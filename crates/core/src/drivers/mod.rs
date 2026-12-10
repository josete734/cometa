//! Módulo de drivers multi-drone (plan sección 2).
//!
//! - [`neo`]: driver DJI Neo 1, el único verificado en campo (la sesión completa
//!   vive aquí, movida desde `session.rs` sin cambiar la lógica).
//! - [`betaflight`] y [`mavlink`]: stubs tipados para v0.3.1+ (plan secciones 3/4).
//! - [`test_driver`]: driver de prueba para `--demo`/banca — sin hardware.
//!
//! El trait [`crate::driver::DroneDriver`] define el contrato; la UI solo habla
//! con [`crate::driver::DriverSession`].

pub mod betaflight;
#[cfg(feature = "ffmpeg")]
pub mod capture;
pub mod crsf;
pub mod mavlink;
pub mod neo;
pub mod test_driver;

pub use crate::driver::{Capabilities, DriverSession, DroneDriver};
pub use betaflight::BetaflightDriver;
pub use crsf::CrsfDriver;
pub use mavlink::MavlinkDriver;
pub use neo::{NeoDriver, Session};
pub use test_driver::TestDriver;
