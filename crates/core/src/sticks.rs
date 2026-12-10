//! Mapeo de sticks y botones: constantes XInput, lectura normalizada y gimbal por gatillos.
//! Port de la parte pura de `ally_neo/sticks.py`. El proveedor real (gilrs) vive en `gamepad.rs`.
//!
//! En XInput +32767 ya es ARRIBA: no se invierten LY/RY.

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

/// Normaliza un thumbstick crudo de XInput a [-1, 1].
pub fn norm_thumb(raw: i16) -> f64 {
    (raw as f64 / 32767.0).clamp(-1.0, 1.0)
}

const AXIS_SIDES: [&str; 4] = [
    "stick izquierdo",
    "stick izquierdo",
    "stick derecho",
    "stick derecho",
];

/// Lo primero que impide confirmar el neutral, como orden («suelta B», «centra el stick derecho»).
pub fn neutral_culprit(buttons: u16, axes: [f64; 5]) -> String {
    for (mask, name) in BUTTON_NAMES {
        if buttons & mask != 0 {
            return format!("suelta {name}");
        }
    }
    for (side, v) in AXIS_SIDES.iter().zip(axes[..4].iter()) {
        if v.abs() > 0.25 {
            return format!("centra el {side}");
        }
    }
    if axes[4].abs() > 0.25 {
        return "suelta los gatillos".into();
    }
    String::new()
}

/// Proveedor de mando (gilrs en `gamepad.rs`; nulo en headless).
pub trait GamepadProvider: Send + Sync {
    fn read_full(&self) -> Option<GamepadReading>;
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
    fn thumb_normalization_no_invert() {
        assert_eq!(norm_thumb(32767), 1.0);
        assert_eq!(norm_thumb(-32768), -1.0);
        assert_eq!(norm_thumb(0), 0.0);
    }

    #[test]
    fn neutral_culprit_order() {
        assert_eq!(neutral_culprit(XINPUT_B, [0.0; 5]), "suelta B");
        assert_eq!(
            neutral_culprit(0, [0.9, 0.0, 0.0, 0.0, 0.0]),
            "centra el stick izquierdo"
        );
        assert_eq!(
            neutral_culprit(0, [0.0, 0.0, 0.0, -0.9, 0.0]),
            "centra el stick derecho"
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
