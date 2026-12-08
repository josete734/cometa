//! Stub del driver Betaflight/MSP (plan sección 3, v0.3.1).
//!
//! Base prevista: crate `msp_protocol` (parser streaming MSPv1/v2) +
//! `nusb` (ya en dependencias) para el USB serial. Capabilities del plan:
//! telemetría básica (attitude, sats, batería), sticks y land; sin failsafes
//! avanzados v1. Prerequisito: un FC Betaflight físico de banca.
//!
//! `todo!()` en el cuerpo: implementación en v0.3.1 — ver plan secciones 3.

use crate::driver::{Capabilities, DriverSession, DroneDriver};
use crate::session::{SessionConfig, Shared};
use std::sync::Arc;

/// Fábrica del driver Betaflight/MSP (tipado, sin lógica todavía).
pub struct BetaflightDriver;

impl DroneDriver for BetaflightDriver {
    fn model(&self) -> &str {
        "betaflight"
    }

    fn display_name(&self) -> &str {
        "Betaflight / MSP"
    }

    fn capabilities(&self) -> Capabilities {
        // Plan sección 3: telemetría básica + sticks + land (documentar sin failsafes).
        Capabilities {
            telemetry: true,
            sticks: true,
            commands: true,
            ..Capabilities::default()
        }
    }

    fn fly(&self) -> bool {
        // Sin FC de banca verificado, no vuela: el driver aparece bloqueado en la UI.
        false
    }

    fn session(&self, _cfg: SessionConfig) -> Box<dyn DriverSession> {
        todo!("implementa en v0.3.1 — ver plan sección 3 (driver_msp.rs con msp_protocol + nusb)")
    }
}

/// Sesión stub: nunca se construye en runtime (`BetaflightDriver::session` hace
/// `todo!()`); existe para dar forma tipada al trait sin runtime.
pub struct BetaflightSession;

#[allow(unused)]
impl DriverSession for BetaflightSession {
    fn snapshot(&self) -> crate::session::Snapshot {
        todo!("implementa en v0.3.1 — ver plan sección 3")
    }

    fn shared(&self) -> Arc<Shared> {
        todo!("implementa en v0.3.1 — ver plan sección 3")
    }

    fn start(&mut self) {
        todo!("implementa en v0.3.1 — ver plan sección 3")
    }

    fn stop(&mut self) {
        todo!("implementa en v0.3.1 — ver plan sección 3")
    }

    fn is_running(&self) -> bool {
        todo!("implementa en v0.3.1 — ver plan sección 3")
    }

    fn request_takeoff(&self) -> bool {
        todo!("implementa en v0.3.1 — ver plan sección 3")
    }

    fn request_land(&self) {
        todo!("implementa en v0.3.1 — ver plan sección 3")
    }
}
