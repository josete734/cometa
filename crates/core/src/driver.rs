//! Trait `DroneDriver`: el contrato multi-drone (plan sección 2).
//!
//! Diseñado moldeado a lo que el driver DJI Neo hace HOY (crates/core/src/drivers/neo.rs):
//! una sesión es un hilo propio con estado compartido (`Shared`) que publica un
//! `Snapshot` y acepta acciones thread-safe; la UI nunca toca el enlace. El trait
//! refleja exactamente eso y pone nombre genérico a cada pieza, para que los
//! drivers Betaflight/MSP y MAVLink (v0.3.1+, stubs en `drivers/`) encajen sin
//! tocar la UI. No hay `connect()` async: la conexión la hace el engine del driver
//! dentro de su hilo (el Neo la negocia en frío, byte a byte, en `run_engine`).
//!
//! Capacidades opcionales: cada driver declara qué soporta con `Capabilities`
//! y la UI solo muestra lo declarado (el Neo no tiene cámara térmica; Betaflight
//! no tiene batería celda a celda).

use std::sync::Arc;

use crate::session::Shared;

/// Qué soporta un driver. La UI muestra solo lo declarado.
/// Todos a false por defecto: cada driver enciende los suyos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Capabilities {
    /// Telemetría de vuelo (OSD, batería, GPS...) en el Snapshot.
    pub telemetry: bool,
    /// Sticks en vivo (vuelo con mando/teclado).
    pub sticks: bool,
    /// Despegue/aterrizaje comandable.
    pub commands: bool,
    /// Vídeo en directo decodificado en el frame slot del worker.
    pub video_stream: bool,
    /// RTH (return to home) con home point.
    pub rth: bool,
    /// Gimbal controlable.
    pub gimbal: bool,
    /// Grabación de vídeo desde el stream crudo (REC).
    pub recording: bool,
}

/// Un driver de dron: fábrica de sesiones de vuelo con la misma forma que
/// `neo::Session`. `Send + 'static` para cruzar hilos (lo guarda el Controller).
pub trait DroneDriver: Send + 'static {
    /// Nombre corto del modelo que este driver maneja ("dji-neo-1", "betaflight", "mavlink-ardupilot").
    fn model(&self) -> &str;

    /// Marca humana para la UI ("DJI Neo 1", "Betaflight / MSP").
    fn display_name(&self) -> &str;

    /// Qué soporta este driver (la UI solo muestra lo declarado).
    fn capabilities(&self) -> Capabilities;

    /// Puede este driver volar en este puesto (deps presentes, hardware viable)?
    /// true = el manejo normal; false = el driver aparece pero bloqueado.
    fn fly(&self) -> bool {
        true
    }

    /// Crea la sesión de vuelo (el equivalente exacto de crear `Session`):
    /// un motor conectado al dron con ese estado compartido. La conexión real
    /// ocurre dentro del hilo del engine cuando el Controller llama a `start()`.
    fn session(&self, cfg: crate::session::SessionConfig) -> Box<dyn DriverSession>;
}

/// Sesión de vuelo de un driver: la interfaz que la UI ya conoce del `Session`
/// del Neo (snapshot + acciones thread-safe + ciclo start/stop). Cada driver
/// la implementa; el driver Neo la delega en el `Session` real, intacto.
pub trait DriverSession: Send {
    /// Snapshot publicado por el hilo del engine (mismo contrato que neo::Session).
    fn snapshot(&self) -> crate::session::Snapshot;

    /// Estado compartido UI <-> hilo (controls, log, worker de vídeo...).
    fn shared(&self) -> Arc<Shared>;

    /// Arranca el hilo del engine (conexión y lazo incluidos).
    fn start(&mut self);

    /// Para el engine y cierra el enlace.
    fn stop(&mut self);

    /// Hilo del engine vivo?
    fn is_running(&self) -> bool;

    /// Despegue (valida y devuelve false con el motivo en el snapshot), si `commands`.
    fn request_takeoff(&self) -> bool;

    /// Aterrizaje seguro por throttle mínimo, si `commands`.
    fn request_land(&self) {}

    /// RTH, si `rth`.
    fn request_go_home(&self) {}

    /// Gimbal absoluto en grados (-90 = abajo), si `gimbal`.
    fn request_gimbal_abs(&self, _pitch_deg: f64) {}
}

/// Verificación del contrato en tiempo de compilación: el driver Neo lo cumple
/// por delegación y los stubs lo implementan vacío. Si un driver futuro deja de
/// cumplir la forma, el build se rompe aquí y no en la UI.
#[allow(dead_code)]
fn _contract_check(d: &dyn DroneDriver) -> &str {
    d.model()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `Capabilities` por defecto: todo apagado — cada driver enciende lo suyo.
    #[test]
    fn capabilities_default_is_all_off() {
        let cap = Capabilities::default();
        assert!(!cap.telemetry);
        assert!(!cap.sticks);
        assert!(!cap.commands);
        assert!(!cap.video_stream);
        assert!(!cap.rth);
        assert!(!cap.gimbal);
        assert!(!cap.recording);
    }
}
