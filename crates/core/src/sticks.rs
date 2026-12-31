//! Mapeo de sticks y botones: constantes XInput, lectura normalizada y gimbal por gatillos.
//! Port de la parte pura de `ally_neo/sticks.py`. El proveedor real (gilrs) vive en `gamepad.rs`.
//!
//! En XInput +32767 ya es ARRIBA: no se invierten LY/RY.

use crate::padmap::{PadInfo, PadMap};

// Máscaras de wButtons de XInput.
pub const XINPUT_DPAD_UP: u16 = 0x0001;
pub const XINPUT_DPAD_DOWN: u16 = 0x0002;
pub const XINPUT_DPAD_LEFT: u16 = 0x0004;
pub const XINPUT_DPAD_RIGHT: u16 = 0x0008;
pub const XINPUT_START: u16 = 0x0010;
pub const XINPUT_BACK: u16 = 0x0020;
pub const XINPUT_LEFT_THUMB: u16 = 0x0040;
pub const XINPUT_RIGHT_THUMB: u16 = 0x0080;
pub const XINPUT_LEFT_SHOULDER: u16 = 0x0100;
pub const XINPUT_RIGHT_SHOULDER: u16 = 0x0200;
pub const XINPUT_A: u16 = 0x1000;
pub const XINPUT_B: u16 = 0x2000;
pub const XINPUT_X: u16 = 0x4000;
pub const XINPUT_Y: u16 = 0x8000;

/// Nombre corto de cada botón (orden de la pantalla de prueba del mando).
pub const BUTTON_NAMES: [(u16, &str); 14] = [
    (XINPUT_A, "A"),
    (XINPUT_B, "B"),
    (XINPUT_X, "X"),
    (XINPUT_Y, "Y"),
    (XINPUT_LEFT_SHOULDER, "LB"),
    (XINPUT_RIGHT_SHOULDER, "RB"),
    (XINPUT_BACK, "Vista"),
    (XINPUT_START, "Menú"),
    (XINPUT_LEFT_THUMB, "L3"),
    (XINPUT_RIGHT_THUMB, "R3"),
    (XINPUT_DPAD_UP, "↑"),
    (XINPUT_DPAD_DOWN, "↓"),
    (XINPUT_DPAD_LEFT, "←"),
    (XINPUT_DPAD_RIGHT, "→"),
];

pub const TRIGGER_DEADZONE: f64 = 0.06;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GamepadReading {
    pub lx: f64,
    pub ly: f64,
    pub rx: f64,
    pub ry: f64,
    pub lt: f64,
    pub rt: f64,
    pub buttons: u16,
    /// Solo cambia cuando el mando manda algo nuevo (dwPacketNumber en XInput).
    pub packet: u32,
    /// Ranura: otra ranura es otro mando (pasa por el interbloqueo de neutral).
    pub slot: Option<u8>,
}

impl GamepadReading {
    /// Rueda trasera derecha (R3) como eje de gimbal además de los gatillos.
    ///
    /// En la Legion esa rueda es el «FPS wheel» del mando derecho: darle el
    /// gimbal es lo que un piloto espera al mirar por la cámara. Se suma a
    /// RT/LT para que los dos gestos sigan funcionando.
    pub fn gimbal_wheel(&self) -> f64 {
        let mut v = 0.0;
        if self.buttons & XINPUT_RIGHT_THUMB != 0 {
            v += 1.0;
        }
        if self.buttons & XINPUT_LEFT_THUMB != 0 {
            v -= 1.0;
        }
        v
    }

    /// Velocidad de pitch del gimbal [-1..+1]: RT/RB = arriba, LT/LB = abajo.
    pub fn gimbal_axis(&self) -> f64 {
        fn dz(t: f64) -> f64 {
            if t <= TRIGGER_DEADZONE {
                0.0
            } else {
                (t - TRIGGER_DEADZONE) / (1.0 - TRIGGER_DEADZONE)
            }
        }
        let mut v = dz(self.rt) - dz(self.lt);
        if self.buttons & XINPUT_RIGHT_SHOULDER != 0 {
            v = v.max(0.7);
        }
        if self.buttons & XINPUT_LEFT_SHOULDER != 0 {
            v = v.min(-0.7);
        }
        v.clamp(-1.0, 1.0)
    }
}

/// Lo primero que impide confirmar el neutral, como orden («suelta B», «centra la palanca derecha»).
pub fn neutral_culprit(buttons: u16, axes: [f64; 5]) -> String {
    for (mask, name) in BUTTON_NAMES {
        if buttons & mask != 0 {
            return format!("suelta {name}");
        }
    }
    let [lx, ly, rx, ry, triggers] = axes.map(|v| v.abs() > 0.25);
    if lx || ly {
        "centra la palanca izquierda"
    } else if rx || ry {
        "centra la palanca derecha"
    } else if triggers {
        "suelta los gatillos"
    } else {
        ""
    }
    .into()
}

/// One poll of one controller. The emergency chord must be independent of
/// remappable actions (for example a d-pad assigned to gimbal up and down).
#[derive(Clone, Copy)]
pub struct PadSample {
    pub at: std::time::Instant,
    pub reading: GamepadReading,
    pub cut_buttons: u16,
}

/// Proveedor de mando (gilrs en `gamepad.rs`; nulo en headless).
pub trait GamepadProvider: Send + Sync {
    fn read_full(&self) -> Option<GamepadReading>;
    /// Only a pinned, spring-centred controller with an independent physical
    /// disarm chord can opt in. Never infer it from an axis value or UI mode.
    fn full_travel_descent(&self) -> bool {
        false
    }
    /// Require recent, level ANGLE telemetry for a new arming request.
    fn check_angle_level(&self) -> bool {
        false
    }
    /// Time of the actual poll, not the last change of button state. Cached
    /// providers must override this so a frozen poll cannot complete a hold.
    fn read_sample(&self) -> Option<PadSample> {
        self.read_full().map(|reading| PadSample {
            at: std::time::Instant::now(),
            cut_buttons: reading.buttons,
            reading,
        })
    }
    fn rumble(&self, strength: f64, ms: u32);
    /// Vibración con patrón (despegue/aterrizaje/avisos); por defecto un pulso simple.
    fn rumble_pattern(&self, pattern: &[(f64, u32)]) {
        for &(strength, ms) in pattern {
            self.rumble(strength, ms);
        }
    }
    /// Otras ranuras conectadas distintas de la activa: (slot, en_movimiento).
    fn other_slots(&self) -> Vec<(u8, bool)> {
        Vec::new()
    }
    /// Connected controllers, the active one marked.
    fn pads(&self) -> Vec<PadInfo> {
        Vec::new()
    }
    /// Fly with another connected controller (the session asks for neutral first).
    fn select(&self, _slot: u8) {}
    /// The controller wizard is open: the pad reads neutral and its raw inputs queue
    /// up. Call it every frame: it lapses a second after the last call.
    fn set_capture(&self, _on: bool) {}
    /// Raw inputs of the active controller since the last call: native code, value in [-1, 1].
    fn drain_raw(&self) -> Vec<(u32, f64)> {
        Vec::new()
    }
    /// Saves (or with None removes) a controller's own map.
    fn set_map(&self, _key: &str, _map: Option<PadMap>) -> Result<(), String> {
        Err("sin mando".into())
    }
}

/// Proveedor nulo: sin mando (macOS/headless sin gilrs o sin dispositivo).
pub struct NullSticks;

impl GamepadProvider for NullSticks {
    fn read_full(&self) -> Option<GamepadReading> {
        None
    }
    fn rumble(&self, _strength: f64, _ms: u32) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(lt: f64, rt: f64, buttons: u16) -> GamepadReading {
        GamepadReading {
            lx: 0.0,
            ly: 0.0,
            rx: 0.0,
            ry: 0.0,
            lt,
            rt,
            buttons,
            packet: 0,
            slot: Some(0),
        }
    }

    #[test]
    fn gimbal_axis_triggers_and_bumpers() {
        assert_eq!(reading(0.0, 0.0, 0).gimbal_axis(), 0.0);
        assert_eq!(reading(0.0, 0.05, 0).gimbal_axis(), 0.0); // holgura en reposo
        assert!((reading(0.0, 1.0, 0).gimbal_axis() - 1.0).abs() < 1e-9);
        assert!((reading(1.0, 0.0, 0).gimbal_axis() + 1.0).abs() < 1e-9);
        assert_eq!(reading(0.0, 0.0, XINPUT_RIGHT_SHOULDER).gimbal_axis(), 0.7);
        assert_eq!(reading(0.0, 0.0, XINPUT_LEFT_SHOULDER).gimbal_axis(), -0.7);
        // RB gana a LT (max), LB gana a RT (min) — como el original.
        assert_eq!(reading(1.0, 0.0, XINPUT_RIGHT_SHOULDER).gimbal_axis(), 0.7);
    }

    #[test]
    fn neutral_culprit_order() {
        assert_eq!(neutral_culprit(XINPUT_B, [0.0; 5]), "suelta B");
        assert_eq!(
            neutral_culprit(0, [0.9, 0.0, 0.0, 0.0, 0.0]),
            "centra la palanca izquierda"
        );
        assert_eq!(
            neutral_culprit(0, [0.0, 0.0, 0.0, -0.9, 0.0]),
            "centra la palanca derecha"
        );
        assert_eq!(
            neutral_culprit(0, [0.0, 0.0, 0.0, 0.0, 0.5]),
            "suelta los gatillos"
        );
        assert_eq!(neutral_culprit(0, [0.0; 5]), "");
    }
}

#[cfg(test)]
mod wheel_tests {
    use super::*;

    fn reading(buttons: u16) -> GamepadReading {
        GamepadReading {
            lx: 0.0,
            ly: 0.0,
            rx: 0.0,
            ry: 0.0,
            lt: 0.0,
            rt: 0.0,
            buttons,
            packet: 1,
            slot: Some(0),
        }
    }

    /// La rueda trasera derecha (R3) mueve el gimbal: es lo que el piloto
    /// espera al mirar por la cámara, y en la Legion es el «FPS wheel».
    #[test]
    fn the_rear_wheel_drives_the_gimbal() {
        assert_eq!(reading(0).gimbal_wheel(), 0.0, "suelta, sin movimiento");
        assert_eq!(reading(XINPUT_RIGHT_THUMB).gimbal_wheel(), 1.0);
        assert_eq!(reading(XINPUT_LEFT_THUMB).gimbal_wheel(), -1.0);
        // Pulsar las dos a la vez no deja el eje colgado.
        assert_eq!(
            reading(XINPUT_RIGHT_THUMB | XINPUT_LEFT_THUMB).gimbal_wheel(),
            0.0
        );
    }
}
