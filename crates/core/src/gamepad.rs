//! Proveedor de mando con gilrs (XInput en Windows, IOKit en macOS, evdev en Linux).
//!
//! Port de `ally_neo/sticks.py` (AllySticksWin) sobre gilrs:
//!   - Hilo propio que drena eventos gilrs y mantiene la última lectura normalizada
//!     [-1,1] con +Y = ARRIBA (gilrs ya lo da así; NO invertir como hacía falta en SDL).
//!   - Botones mapeados a las máscaras XInput de sticks.rs (A/B/X/Y, LB/RB, Back/Start,
//!     L3/R3, D-pad) para reutilizar toda la lógica de flancos del original.
//!   - slot = id de gilrs (otra ranura es otro mando → interbloqueo de neutral).
//!   - packet: contador que solo cambia cuando el mando manda algo nuevo.
//!   - rumble(strength, ms) y rumble_pattern (despegue/aterrizaje/avisos).
//!   - other_slots(): ranuras presentes para la pantalla de prueba del mando.
//!   - GAMEPAD_HOGS (Windows): Steam Input convierte el mando en ratón/teclado y el
//!     XInput que ve Cometa se queda a cero: detectar steam.exe con tasklist y ofrecer
//!     cerrarlo (steam.exe -shutdown, ruta del registro HKCU\Software\Valve\Steam).

use crate::sticks::{GamepadProvider, GamepadReading};

pub struct GilrsSticks {
    // El port completo guarda aquí el estado compartido con el hilo de eventos.
    _private: (),
}

impl GilrsSticks {
    /// Arranca el hilo de eventos gilrs. Err si no hay subsistema de gamepad.
    pub fn new() -> Result<Self, String> {
        Err("gilrs pendiente de implementar".into())
    }

    /// Ranuras presentes (id, conectado) para la pantalla de prueba del mando.
    pub fn other_slots(&self) -> Vec<(u8, bool)> {
        Vec::new()
    }
}

impl GamepadProvider for GilrsSticks {
    fn read_full(&self) -> Option<GamepadReading> {
        None
    }
    fn rumble(&self, _strength: f64, _ms: u32) {}
}

/// Programas que se quedan el mando de la Legion (Windows): Steam Input lo convierte
/// en ratón y teclado. Vacío fuera de Windows o si falla.
pub fn running_gamepad_hogs() -> Vec<String> {
    Vec::new()
}

/// Pide a Steam que se cierre (`steam.exe -shutdown`, ruta del registro). False si no se pudo.
pub fn shutdown_steam() -> bool {
    false
}
