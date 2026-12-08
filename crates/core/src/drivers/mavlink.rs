//! Stub del driver MAVLink (ArduPilot/PX4) (plan sección 4, v0.3.1+).
//!
//! Base prevista: crate `mavlink` 0.21 (dialectos ardupilotmega/common, async
//!runtime) con conexión serial/UDP/TCP. ArduPilot primero (SITL gratis de
//! banca), PX4 después. Alcance v0.3: telemetría + arm/disarm + land.
//!
//! `todo!()` en el cuerpo: implementación en v0.3.1+ — ver plan sección 4.

use crate::driver::{Capabilities, DriverSession, DroneDriver};
use crate::session::{SessionConfig, Shared};
use std::sync::Arc;

/// Fábrica del driver MAVLink (tipado, sin lógica todavía).
pub struct MavlinkDriver;

impl DroneDriver for MavlinkDriver {
    fn model(&self) -> &str {
        "mavlink"
    }

    fn display_name(&self) -> &str {
        "MAVLink (ArduPilot / PX4)"
    }

    fn capabilities(&self) -> Capabilities {
        // Plan sección 4: telemetría + arm/disarm + land; mission planning en v0.4.
        Capabilities {
            telemetry: true,
            sticks: true,
            commands: true,
            ..Capabilities::default()
        }
    }

    fn session(&self, _cfg: SessionConfig) -> Box<dyn DriverSession> {
        todo!("implementa en v0.3.1 — ver plan sección 4 (crate mavlink 0.21, ardupilotmega, SITL)")
    }
}

/// Sesión stub: nunca se construye en runtime (`MavlinkDriver::session` hace
/// `todo!()`); existe para dar forma tipada al trait sin runtime.
pub struct MavlinkSession;

#[allow(unused)]
impl DriverSession for MavlinkSession {
    fn snapshot(&self) -> crate::session::Snapshot {
        todo!("implementa en v0.3.1 — ver plan sección 4")
    }

    fn shared(&self) -> Arc<Shared> {
        todo!("implementa en v0.3.1 — ver plan sección 4")
    }

    fn start(&mut self) {
        todo!("implementa en v0.3.1 — ver plan sección 4")
    }

    fn stop(&mut self) {
        todo!("implementa en v0.3.1 — ver plan sección 4")
    }

    fn is_running(&self) -> bool {
        todo!("implementa en v0.3.1 — ver plan sección 4")
    }

    fn request_takeoff(&self) -> bool {
        todo!("implementa en v0.3.1 — ver plan sección 4")
    }

    fn request_land(&self) {
        todo!("implementa en v0.3.1 — ver plan sección 4")
    }
}
