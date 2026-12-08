//! Driver de prueba: cumple el trait sin hardware, para banca y para que
//! `--demo`/`--firefight` sigan funcionando sin refactor. Reutiliza el motor
//! real del Neo con el mismo camino de siempre (la demo ya monta su Snapshot
//! sintético en `demo.rs`); aquí solo damos nombre de driver a ese modo.
//!
//! El dato clave: `--demo` y `--firefight` NO crean `Session` del driver Neo
//! (no hay dron) — mueven Snapshots sintéticos. Este driver declara eso y
//! devuelve la sesión real solo si se pide explícitamente (banca UDP loopback).

use crate::driver::{Capabilities, DriverSession, DroneDriver};
use crate::session::{Session, SessionConfig, Shared};
use std::sync::Arc;

/// Driver de prueba (banca/loopback): misma sesión real del Neo, sin exigir
/// BLE/Wi-Fi previos — el operador entra a mano por UDP (el camino de
/// `e2e_loopback.rs`). En la práctica vuela en seco con `dry = true`.
pub struct TestDriver;

impl DroneDriver for TestDriver {
    fn model(&self) -> &str {
        "test-loopback"
    }

    fn display_name(&self) -> &str {
        "Banca (UDP loopback)"
    }

    fn capabilities(&self) -> Capabilities {
        // Vuela en seco: todo el motor del Neo, sin dron.
        Capabilities {
            telemetry: true,
            sticks: true,
            commands: true,
            video_stream: true,
            ..Capabilities::default()
        }
    }

    fn session(&self, cfg: SessionConfig) -> Box<dyn DriverSession> {
        Box::new(Session::new(cfg))
    }
}

/// Sesión de test: el `Session` real del Neo (mismo motor verificado).
pub type TestSession = Session;

/// Acceso directo al `Shared` de una sesión de test (los tests de banca lo usan
/// para inyectar OSD sintético, igual que `controller.rs` en modo demo).
pub fn shared_of(s: &TestSession) -> Arc<Shared> {
    s.shared()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver::{DriverSession, DroneDriver};
    use crate::session::{LogSink, SessionConfig};
    use crate::sticks::NullSticks;
    use std::path::PathBuf;

    fn cfg() -> SessionConfig {
        let dir = std::env::temp_dir().join(format!("cometa-driver-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        SessionConfig::new(
            Arc::new(LogSink::new(&dir)),
            Arc::new(NullSticks) as Arc<dyn crate::sticks::GamepadProvider>,
        )
    }

    /// El driver de test cumple el contrato completo: sesión real, snapshot,
    /// ciclo start/stop en seco sin colgar.
    #[test]
    fn test_driver_builds_and_drives_a_real_session() {
        let driver = TestDriver;
        assert_eq!(driver.model(), "test-loopback");
        assert!(driver.fly());
        assert!(driver.capabilities().telemetry);
        let _ = PathBuf::from("unused");
        let mut s = driver.session(cfg());
        let shared = DriverSession::shared(&*s);
        assert!(!DriverSession::is_running(&*s));
        DriverSession::start(&mut *s); // dry: sin dron, el engine vive con tx_errors
        std::thread::sleep(std::time::Duration::from_millis(30));
        assert!(DriverSession::is_running(&*s));
        let snap = DriverSession::snapshot(&*s);
        assert!(
            matches!(
                snap.stage,
                crate::session::Stage::Idle | crate::session::Stage::Connecting
            ),
            "stage={:?}",
            snap.stage
        );
        assert!(Arc::ptr_eq(&shared, &DriverSession::shared(&*s)));
        DriverSession::stop(&mut *s);
        assert!(!DriverSession::is_running(&*s));
    }

    /// El driver Neo declara el modelo y capabilities verificados en campo,
    /// y su sesión delega sin romper el contrato del trait.
    #[test]
    fn neo_driver_declares_field_verified_capabilities() {
        let driver = crate::drivers::NeoDriver;
        assert_eq!(driver.model(), "dji-neo-1");
        assert_eq!(driver.display_name(), "DJI Neo 1");
        let cap = driver.capabilities();
        assert!(cap.telemetry && cap.sticks && cap.commands && cap.video_stream && cap.rth);
        // fly() por defecto: el Neo es el driver canónico, siempre "puede volar".
        assert!(driver.fly());
    }
}
