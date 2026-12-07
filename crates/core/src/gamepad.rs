//! Proveedor de mando con gilrs (XInput en Windows, IOKit en macOS, evdev en Linux).
//!
//! Port de `ally_neo/sticks.py` (AllySticksWin) sobre gilrs 0.11:
//!   - Hilo propio que drena eventos y mantiene la última lectura normalizada.
//!     gilrs ya entrega +Y ARRIBA (IS_Y_AXIS_REVERSED compensa el backend) y los
//!     gatillos como ejes [-1,1] con -1 = reposo: aquí pasan a [0,1].
//!   - Botones mapeados a las máscaras XInput de sticks.rs para reutilizar toda la
//!     lógica de flancos del original (A/B/X/Y, LB/RB, Vista/Menú, L3/R3, D-pad).
//!   - slot = id de gilrs: otra ranura es otro mando → interbloqueo de neutral.
//!   - rumble con force feedback de gilrs (donde esté soportado) y patrones.
//!   - GAMEPAD_HOGS (Windows): Steam Input convierte el mando en ratón/teclado y el
//!     XInput que ve Cometa se queda a cero: detectar steam.exe y ofrecer cerrarlo.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use gilrs::{Axis, Button, EventType, GamepadId, Gilrs};

use crate::sticks::{
    GamepadProvider, GamepadReading, XINPUT_A, XINPUT_B, XINPUT_BACK, XINPUT_DPAD_DOWN,
    XINPUT_DPAD_LEFT, XINPUT_DPAD_RIGHT, XINPUT_DPAD_UP, XINPUT_LEFT_SHOULDER, XINPUT_LEFT_THUMB,
    XINPUT_RIGHT_SHOULDER, XINPUT_RIGHT_THUMB, XINPUT_START, XINPUT_X, XINPUT_Y,
};

fn button_mask(b: Button) -> u16 {
    match b {
        Button::South => XINPUT_A,
        Button::East => XINPUT_B,
        Button::West => XINPUT_X,
        Button::North => XINPUT_Y,
        Button::LeftTrigger => XINPUT_LEFT_SHOULDER,
        Button::RightTrigger => XINPUT_RIGHT_SHOULDER,
        Button::Select => XINPUT_BACK,
        Button::Start => XINPUT_START,
        Button::LeftThumb => XINPUT_LEFT_THUMB,
        Button::RightThumb => XINPUT_RIGHT_THUMB,
        Button::DPadUp => XINPUT_DPAD_UP,
        Button::DPadDown => XINPUT_DPAD_DOWN,
        Button::DPadLeft => XINPUT_DPAD_LEFT,
        Button::DPadRight => XINPUT_DPAD_RIGHT,
        _ => 0, // Mode, C, Z, Unknown: sin equivalente XInput
    }
}

#[derive(Default, Clone, Copy)]
struct PadState {
    lx: f64,
    ly: f64,
    rx: f64,
    ry: f64,
    lt: f64,
    rt: f64,
    buttons: u16,
    packet: u32,
}

impl PadState {
    fn reading(&self, id: GamepadId) -> GamepadReading {
        GamepadReading {
            lx: self.lx,
            ly: self.ly,
            rx: self.rx,
            ry: self.ry,
            lt: self.lt,
            rt: self.rt,
            buttons: self.buttons,
            packet: self.packet,
            slot: Some(usize::from(id) as u8),
        }
    }

    fn is_moving(&self) -> bool {
        self.lx
            .abs()
            .max(self.ly.abs())
            .max(self.rx.abs())
            .max(self.ry.abs())
            > 0.2
            || self.lt > 0.2
            || self.rt > 0.2
            || self.buttons != 0
    }

    fn set_axis(&mut self, axis: Axis, v: f32) {
        let v = v as f64;
        match axis {
            Axis::LeftStickX => self.lx = v.clamp(-1.0, 1.0),
            Axis::LeftStickY => self.ly = v.clamp(-1.0, 1.0),
            Axis::RightStickX => self.rx = v.clamp(-1.0, 1.0),
            Axis::RightStickY => self.ry = v.clamp(-1.0, 1.0),
            // Gatillos: gilrs los da en [-1,1] con -1 = reposo.
            Axis::LeftZ => self.lt = ((v + 1.0) / 2.0).clamp(0.0, 1.0),
            Axis::RightZ => self.rt = ((v + 1.0) / 2.0).clamp(0.0, 1.0),
            Axis::DPadX => {
                self.buttons &= !(XINPUT_DPAD_LEFT | XINPUT_DPAD_RIGHT);
                if v > 0.5 {
                    self.buttons |= XINPUT_DPAD_RIGHT;
                } else if v < -0.5 {
                    self.buttons |= XINPUT_DPAD_LEFT;
                }
            }
            Axis::DPadY => {
                self.buttons &= !(XINPUT_DPAD_UP | XINPUT_DPAD_DOWN);
                if v > 0.5 {
                    self.buttons |= XINPUT_DPAD_UP;
                } else if v < -0.5 {
                    self.buttons |= XINPUT_DPAD_DOWN;
                }
            }
            Axis::Unknown => {}
        }
    }
}

enum RumbleCmd {
    Pulse { strength: f64, ms: u32 },
    Pattern(Vec<(f64, u32)>),
}

pub struct GilrsSticks {
    latest: Arc<Mutex<Option<GamepadReading>>>,
    slots: Arc<Mutex<Vec<(u8, bool)>>>,
    rumble_tx: mpsc::Sender<RumbleCmd>,
    stop: Arc<AtomicBool>,
}

impl GilrsSticks {
    /// Arranca el hilo de eventos gilrs. Err si no hay subsistema de gamepad.
    pub fn new() -> Result<Self, String> {
        let latest = Arc::new(Mutex::new(None));
        let slots = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (rumble_tx, rumble_rx) = mpsc::channel::<RumbleCmd>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
        let latest2 = latest.clone();
        let slots2 = slots.clone();
        let stop2 = stop.clone();
        std::thread::Builder::new()
            .name("cometa-gamepad".into())
            .spawn(move || {
                let mut gilrs = match Gilrs::new() {
                    Ok(g) => {
                        let _ = ready_tx.send(Ok(()));
                        g
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(format!("gilrs: {e:?}")));
                        return;
                    }
                };
                run_event_loop(&mut gilrs, latest2, slots2, stop2, rumble_rx);
            })
            .map_err(|e| format!("hilo de mando: {e}"))?;
        match ready_rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(())) => Ok(Self {
                latest,
                slots,
                rumble_tx,
                stop,
            }),
            Ok(Err(e)) => Err(e),
            Err(_) => Err("gilrs no arrancó en 5 s".into()),
        }
    }

    /// Otras ranuras conectadas distintas de la activa: (slot, en_movimiento).
    pub fn other_slots(&self) -> Vec<(u8, bool)> {
        self.slots.lock().unwrap().clone()
    }
}

impl Drop for GilrsSticks {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

impl GamepadProvider for GilrsSticks {
    fn read_full(&self) -> Option<GamepadReading> {
        *self.latest.lock().unwrap()
    }

    fn rumble(&self, strength: f64, ms: u32) {
        let _ = self.rumble_tx.send(RumbleCmd::Pulse { strength, ms });
    }

    fn rumble_pattern(&self, pattern: &[(f64, u32)]) {
        let _ = self.rumble_tx.send(RumbleCmd::Pattern(pattern.to_vec()));
    }

    fn other_slots(&self) -> Vec<(u8, bool)> {
        self.slots.lock().unwrap().clone()
    }
}

fn run_event_loop(
    gilrs: &mut Gilrs,
    latest: Arc<Mutex<Option<GamepadReading>>>,
    slots: Arc<Mutex<Vec<(u8, bool)>>>,
    stop: Arc<AtomicBool>,
    rumble_rx: mpsc::Receiver<RumbleCmd>,
) {
    use gilrs::ff::{BaseEffect, BaseEffectType, EffectBuilder, Envelope, Replay, Ticks};

    let mut pads: HashMap<GamepadId, PadState> = HashMap::new();
    let mut current: Option<GamepadId> = None;
    // Efectos activos con su fecha de parada, y pulsos pendientes de patrón.
    let mut active: Vec<(gilrs::ff::Effect, Instant)> = Vec::new();
    let mut pending: Vec<(Instant, f64, u32)> = Vec::new();

    let publish = |pads: &HashMap<GamepadId, PadState>, current: Option<GamepadId>| {
        let reading = current.and_then(|id| pads.get(&id).map(|p| p.reading(id)));
        *latest.lock().unwrap() = reading;
    };
    let refresh_slots =
        |gilrs: &Gilrs, pads: &HashMap<GamepadId, PadState>, current: Option<GamepadId>| {
            let mut s: Vec<(u8, bool)> = pads
                .iter()
                .filter(|&(&id, _)| Some(id) != current && gilrs.gamepad(id).is_connected())
                .map(|(&id, pad)| (usize::from(id) as u8, pad.is_moving()))
                .collect();
            s.sort_by_key(|&(slot, _)| slot);
            *slots.lock().unwrap() = s;
        };

    // Sembrar mandos ya conectados al arrancar (p. ej. controles integrados de la Legion Go):
    // gilrs no garantiza emitir EventType::Connected para dispositivos previos a Gilrs::new().
    for (id, gp) in gilrs.gamepads() {
        if gp.is_connected() {
            pads.entry(id).or_default();
            if current.is_none() || usize::from(id) < usize::from(current.unwrap()) {
                current = Some(id);
            }
        }
    }
    if !pads.is_empty() {
        refresh_slots(gilrs, &pads, current);
        publish(&pads, current);
    }

    while !stop.load(Ordering::SeqCst) {
        while let Some(ev) = gilrs.next_event() {
            let id = ev.id;
            match ev.event {
                EventType::Connected => {
                    pads.entry(id).or_default();
                    // F1.6: no robar slot en vuelo. Solo se toma el mando si no hay
                    // ninguno activo; si una ranura fantasma reconecta, no cambia el
                    // activo (la sesión ya interbloquea neutral al cambiar slot).
                    if current.is_none() {
                        current = Some(id);
                    }
                    refresh_slots(gilrs, &pads, current);
                }
                EventType::Disconnected => {
                    pads.remove(&id);
                    if current == Some(id) {
                        current = pads.keys().copied().min_by_key(|id| usize::from(*id));
                    }
                    refresh_slots(gilrs, &pads, current);
                    publish(&pads, current);
                    continue;
                }
                EventType::ButtonPressed(b, _) => {
                    let is_new = !pads.contains_key(&id);
                    let p = pads.entry(id).or_default();
                    p.buttons |= button_mask(b);
                    if b == Button::LeftTrigger2 {
                        p.lt = 1.0;
                    }
                    if b == Button::RightTrigger2 {
                        p.rt = 1.0;
                    }
                    p.packet = p.packet.wrapping_add(1);
                    if current.is_none() {
                        current = Some(id);
                    }
                    if is_new || Some(id) != current {
                        refresh_slots(gilrs, &pads, current);
                    }
                }
                EventType::ButtonReleased(b, _) => {
                    let is_new = !pads.contains_key(&id);
                    let p = pads.entry(id).or_default();
                    p.buttons &= !button_mask(b);
                    if b == Button::LeftTrigger2 {
                        p.lt = 0.0;
                    }
                    if b == Button::RightTrigger2 {
                        p.rt = 0.0;
                    }
                    p.packet = p.packet.wrapping_add(1);
                    if current.is_none() {
                        current = Some(id);
                    }
                    if is_new || Some(id) != current {
                        refresh_slots(gilrs, &pads, current);
                    }
                }
                EventType::ButtonChanged(b, v, _) => {
                    let is_new = !pads.contains_key(&id);
                    let p = pads.entry(id).or_default();
                    // Gatillos analógicos como botón: btn_value ya viene en [0,1].
                    if b == Button::LeftTrigger2 {
                        p.lt = (v as f64).clamp(0.0, 1.0);
                    } else if b == Button::RightTrigger2 {
                        p.rt = (v as f64).clamp(0.0, 1.0);
                    }
                    p.packet = p.packet.wrapping_add(1);
                    if current.is_none() {
                        current = Some(id);
                    }
                    if is_new || Some(id) != current {
                        refresh_slots(gilrs, &pads, current);
                    }
                }
                EventType::AxisChanged(a, v, _) => {
                    let is_new = !pads.contains_key(&id);
                    let p = pads.entry(id).or_default();
                    p.set_axis(a, v);
                    p.packet = p.packet.wrapping_add(1);
                    if current.is_none() {
                        current = Some(id);
                    }
                    if is_new || Some(id) != current {
                        refresh_slots(gilrs, &pads, current);
                    }
                }
                _ => {}
            }
            if Some(id) == current {
                publish(&pads, current);
            }
        }

        // Rumble: pulsos pedidos y patrones diferidos.
        while let Ok(cmd) = rumble_rx.try_recv() {
            match cmd {
                RumbleCmd::Pulse { strength, ms } => pending.push((Instant::now(), strength, ms)),
                RumbleCmd::Pattern(steps) => {
                    let mut t = Instant::now();
                    for (strength, ms) in steps {
                        if strength > 0.0 {
                            pending.push((t, strength, ms));
                        }
                        t += Duration::from_millis(ms as u64);
                    }
                }
            }
        }
        let now = Instant::now();
        pending.retain(|&(t, strength, ms)| {
            if t > now {
                return true;
            }
            if strength <= 0.0 {
                return false;
            }
            if let Some(id) = current {
                if gilrs.gamepad(id).is_ff_supported() {
                    let base = BaseEffect {
                        kind: BaseEffectType::Strong {
                            magnitude: (strength.clamp(0.0, 1.0) * 65535.0) as u16,
                        },
                        scheduling: Replay {
                            after: Ticks::from_ms(0),
                            play_for: Ticks::from_ms(ms.max(1)),
                            with_delay: Ticks::from_ms(0),
                        },
                        envelope: Envelope::default(),
                    };
                    if let Ok(effect) = EffectBuilder::new()
                        .add_effect(base)
                        .gamepads(&[id])
                        .finish(gilrs)
                    {
                        if effect.play().is_ok() {
                            active.push((effect, now + Duration::from_millis(ms as u64 + 20)));
                        }
                    }
                }
            }
            false
        });
        active.retain(|(effect, until)| {
            if now >= *until {
                let _ = effect.stop();
                false
            } else {
                true
            }
        });

        std::thread::sleep(Duration::from_millis(5));
    }
    for (effect, _) in active {
        let _ = effect.stop();
    }
}

/// Programas que se quedan el mando de la Legion (Windows): Steam Input lo convierte
/// en ratón y teclado. Vacío fuera de Windows o si falla.
pub fn running_gamepad_hogs() -> Vec<String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        match std::process::Command::new("tasklist")
            .args(["/FO", "CSV", "/NH"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            Ok(o) if o.status.success() => {
                let text = String::from_utf8_lossy(&o.stdout).to_lowercase();
                if text.contains("\"steam.exe\"") {
                    vec!["Steam".to_string()]
                } else {
                    Vec::new()
                }
            }
            _ => Vec::new(),
        }
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Pide a Steam que se cierre (`steam.exe -shutdown`, ruta del registro). False si no se pudo.
pub fn shutdown_steam() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::System::Registry::{
            RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY_CURRENT_USER, KEY_READ,
        };
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        fn wide(s: &str) -> Vec<u16> {
            s.encode_utf16().chain(std::iter::once(0)).collect()
        }
        unsafe {
            let mut hkey = std::ptr::null_mut();
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                wide("Software\\Valve\\Steam").as_ptr(),
                0,
                KEY_READ,
                &mut hkey,
            ) != 0
            {
                return false;
            }
            let mut buf = [0u16; 512];
            let mut len = (buf.len() * 2) as u32;
            let rc = RegQueryValueExW(
                hkey,
                wide("SteamExe").as_ptr(),
                std::ptr::null(),
                std::ptr::null_mut(),
                buf.as_mut_ptr() as *mut u8,
                &mut len,
            );
            RegCloseKey(hkey);
            if rc != 0 {
                return false;
            }
            let n = (len as usize / 2).min(buf.len());
            let end = buf[..n].iter().position(|&c| c == 0).unwrap_or(n);
            let exe = String::from_utf16_lossy(&buf[..end]);
            if exe.is_empty() {
                return false;
            }
            std::process::Command::new(exe)
                .arg("-shutdown")
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .is_ok()
        }
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn button_masks_match_xinput() {
        assert_eq!(button_mask(Button::South), XINPUT_A);
        assert_eq!(button_mask(Button::East), XINPUT_B);
        assert_eq!(button_mask(Button::West), XINPUT_X);
        assert_eq!(button_mask(Button::North), XINPUT_Y);
        assert_eq!(button_mask(Button::Select), XINPUT_BACK);
        assert_eq!(button_mask(Button::Start), XINPUT_START);
        assert_eq!(button_mask(Button::Mode), 0);
    }

    #[test]
    fn axis_normalization_and_triggers() {
        let mut p = PadState::default();
        assert!(!p.is_moving());
        p.set_axis(Axis::LeftStickY, 0.15);
        assert!(!p.is_moving()); // ruido por debajo de 0.2 no cuenta como movimiento fantasma
        p.set_axis(Axis::LeftStickY, 1.0);
        assert!(p.is_moving());
        assert_eq!(p.ly, 1.0); // +Y arriba, sin invertir
        p.set_axis(Axis::LeftStickY, 0.0);
        p.set_axis(Axis::LeftZ, -1.0);
        assert_eq!(p.lt, 0.0); // gatillo en reposo
        assert!(!p.is_moving());
        p.set_axis(Axis::RightZ, 1.0);
        assert_eq!(p.rt, 1.0);
        assert!(p.is_moving());
        p.set_axis(Axis::RightZ, -1.0);
        p.set_axis(Axis::DPadX, 1.0);
        assert_eq!(p.buttons & XINPUT_DPAD_RIGHT, XINPUT_DPAD_RIGHT);
        assert!(p.is_moving());
        p.set_axis(Axis::DPadX, 0.0);
        assert_eq!(p.buttons & XINPUT_DPAD_RIGHT, 0);
        assert!(!p.is_moving());
    }

    #[test]
    fn provider_starts_or_reports_error_without_panicking() {
        // Sin mando físico: read_full None y slots vacíos; con mando, lectura válida.
        match GilrsSticks::new() {
            Ok(pad) => {
                let r = pad.read_full();
                if let Some(r) = r {
                    assert!(r.lx.abs() <= 1.0 && r.ly.abs() <= 1.0);
                    assert!((0.0..=1.0).contains(&r.lt));
                }
                pad.rumble(0.5, 50);
                pad.rumble_pattern(&[(0.6, 60), (0.0, 40), (0.6, 60)]);
                let _ = pad.other_slots();
            }
            Err(e) => eprintln!("gilrs no disponible en este entorno: {e}"),
        }
        assert!(running_gamepad_hogs().is_empty() || cfg!(windows));
    }
}
