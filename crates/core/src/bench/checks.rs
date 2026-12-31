//! Reglas del banco (anexo C §3.5, con los umbrales de la IMU en LSB como
//! corrige su verificación adversarial) y perfil esperado del dron.
//!
//! Funciones puras sobre [`Reading`]: no hablan con el puerto. Los textos van
//! en castellano llano; la UI los traduce con `ui.tsv`.

use super::axes::{AxisTest, AxisTestPhase};
use super::failsafe::{FailsafeTest, Signal};
use super::firmware::{self, FirmwareCheckState, ReleaseCatalog};
use super::proto::{
    self, feature, sensor, serial_fn, Analog, ArmingConfig, Attitude, BatteryConfig, BatteryState,
    BoardInfo, FailsafeConfig, FlashSummary, ModeRange, MotorTelemetry, RawImu, RxConfig,
    SerialPortConfig, Status,
};
use super::radio::{self, Radio};
use serde::Serialize;
use std::collections::VecDeque;

/// Valores esperados (no sensibles) del dron, sacados de su copia de seguridad.
#[derive(Debug, Clone, Copy)]
pub struct Profile {
    pub name: &'static str,
    pub firmware: (u8, u8, u8),
    pub board_id: &'static str,
    pub board_name: &'static str,
    pub modes: &'static [ModeRange],
    pub features: u32,
    /// Puerto del receptor (2 = UART3).
    pub rx_port: u8,
    pub serialrx_provider: u8,
    pub failsafe_procedure: u8,
    pub failsafe_delay_ds: u8,
    pub cells: u8,
}

const fn mode(permanent_id: u8, aux: u8, start_us: u16, end_us: u16) -> ModeRange {
    ModeRange {
        permanent_id,
        aux,
        start_us,
        end_us,
    }
}

/// BetaFPV Meteor75 Pro P1 / HD (`cli-diff-all.txt`, `cli-serial.txt`,
/// `cli-dump-all.txt` del 13-dic-2026; anexo C §2).
pub const METEOR75_PRO: Profile = Profile {
    name: "Meteor75 Pro P1 / HD",
    firmware: (4, 5, 3),
    board_id: "SG47",
    board_name: "BETAFPVG473",
    modes: &[
        mode(0, 0, 1700, 2100),  // ARM, AUX1
        mode(1, 1, 900, 1300),   // ANGLE, AUX2
        mode(2, 1, 1300, 1700),  // HORIZON, AUX2
        mode(13, 3, 1700, 2100), // BEEPER, AUX4
        mode(35, 2, 1700, 2100), // FLIP OVER AFTER CRASH (tortuga), AUX3
    ],
    features: feature::RX_SERIAL | feature::OSD | feature::AIRMODE | feature::ANTI_GRAVITY,
    rx_port: 2,
    serialrx_provider: proto::SERIALRX_CRSF,
    failsafe_procedure: proto::FAILSAFE_DROP,
    failsafe_delay_ds: 15,
    cells: 1,
};

/// Todo lo leído del FC. Solo guarda resúmenes de los identificadores.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Reading {
    pub variant: Option<String>,
    pub api: Option<(u8, u8)>,
    /// `true` si la sesión MSP negoció v2; `false` si cayó a v1.
    pub v2: Option<bool>,
    pub version: Option<(u8, u8, u8)>,
    pub board: Option<BoardInfo>,
    pub uid_hash: Option<String>,
    pub usb_serial_hash: Option<String>,
    pub status: Option<Status>,
    pub imu: Option<RawImu>,
    pub attitude: Option<Attitude>,
    pub rc: Option<Vec<u16>>,
    pub analog: Option<Analog>,
    pub battery: Option<BatteryState>,
    /// Seconds since the battery last answered: a silent board keeps the old figure.
    #[serde(skip)]
    pub power_age_s: f32,
    pub battery_config: Option<BatteryConfig>,
    pub flash: Option<FlashSummary>,
    pub features: Option<u32>,
    pub rx: Option<RxConfig>,
    pub failsafe: Option<FailsafeConfig>,
    pub modes: Option<Vec<ModeRange>>,
    pub box_ids: Option<Vec<u8>>,
    pub serial: Option<Vec<SerialPortConfig>>,
    pub arming: Option<ArmingConfig>,
    pub motors: Option<Vec<MotorTelemetry>>,
    /// Estado del test guiado de ejes (B13).
    pub axis_test: AxisTest,
    /// The guided failsafe check. Every status answer reaches it once.
    pub failsafe_test: FailsafeTest,
    /// What the receiver has given while there was a link.
    pub radio: Radio,
    /// Resultado de la comprobación opcional de firmware en GitHub (B03).
    #[serde(skip)]
    pub firmware_check: FirmwareCheckState,
    /// Segundos con los canales RC 1–4 congelados estando `RXLOSS` ausente.
    #[serde(skip)]
    pub rc_unchanged_s: f32,
    #[serde(skip)]
    pub(crate) rc_prev: Option<[u16; 4]>,
    /// Channels read since the last status answer: the next one says whether
    /// they came from the radio.
    #[serde(skip)]
    pub(crate) rc_since: Vec<Vec<u16>>,
    /// Seconds since the status, the channels and the IMU last answered.
    #[serde(skip)]
    pub(crate) status_age_s: f32,
    /// Elapsed polling time without a usable reply, not the age of an attempt.
    #[serde(skip)]
    pub(crate) status_missing_s: f32,
    #[serde(skip)]
    pub(crate) rc_age_s: f32,
    #[serde(skip)]
    pub(crate) imu_age_s: f32,
    /// DSHOT_TELEM has been on: bidirectional DShot is, and an ESC was silent.
    #[serde(skip)]
    pub(crate) dshot_telem_seen: bool,
    /// A battery has been in, and out since then: the board goes on giving the
    /// ESC frames from before, whatever they do now (`dshot.c`).
    #[serde(skip)]
    pub(crate) battery_seen: bool,
    #[serde(skip)]
    pub(crate) battery_swapped: bool,
    /// Últimas muestras de la IMU (ventana de reposo para B10 y B11).
    #[serde(skip)]
    pub imu_window: VecDeque<RawImu>,
    /// Segundos que lleva activa cada bandera de armado (0 = apagada).
    #[serde(skip)]
    pub flag_age_s: [f32; 32],
}

/// Muestras mínimas de la IMU para juzgar el reposo.
pub const IMU_MIN_SAMPLES: usize = 30;
/// Channels and IMU readings older than this are no longer how things are.
const STALE_S: f32 = 2.0;
/// The same for the battery, which is asked less often.
const OLD_POWER_S: f32 = 5.0;

impl Reading {
    pub fn api_or_default(&self) -> (u8, u8) {
        self.api.unwrap_or((1, 46))
    }

    /// Nombres de las banderas de armado activas.
    pub fn flags(&self) -> Vec<String> {
        self.status.as_ref().map_or_else(Vec::new, |s| {
            proto::active_flags(s.arming_flags, s.arming_flag_count, self.api_or_default())
        })
    }

    /// Edad de una bandera por nombre (0 si no está).
    pub fn flag_age(&self, name: &str) -> f32 {
        let Some(s) = &self.status else { return 0.0 };
        proto::arming_flag_names(s.arming_flag_count, self.api_or_default())
            .iter()
            .position(|n| n == name)
            .filter(|&i| s.arming_flags & (1 << i) != 0)
            .map_or(0.0, |i| self.flag_age_s[i].max(f32::MIN_POSITIVE))
    }

    pub fn has_flag(&self, name: &str) -> bool {
        self.flag_age(name) > 0.0
    }

    fn reported_spin(&self) -> Option<u32> {
        self.motors
            .as_ref()?
            .iter()
            .map(|m| m.rpm)
            .max()
            .filter(|&rpm| rpm > 0)
    }

    /// What stops a guided check, shared by the worker and the page. A reading
    /// of RPM can be stale. It cannot certify that a motor is stationary.
    pub fn guided_block(&self) -> Option<&'static str> {
        match self.status.as_ref() {
            None => Some("La placa no ha dicho si está armada."),
            Some(s) if s.armed() => Some("El dron está armado."),
            Some(_) if self.reported_spin().is_some() => Some(SPIN),
            Some(_) => None,
        }
    }

    /// The axis exercise asks the pilot to pick up the aircraft by hand.
    pub fn axes_block(&self) -> Option<&'static str> {
        self.guided_block().or_else(|| match battery(self) {
            Err(USB_ONLY) => None,
            Err(why) => Some(why),
            Ok(_) => Some("La prueba de ejes requiere solo USB, sin batería."),
        })
    }

    /// Actualiza la edad de las banderas tras un `MSP_STATUS` nuevo.
    pub fn age_flags(&mut self, dt_s: f32) {
        // An answer that did not come does not lower any flag.
        let Some(flags) = self.status.as_ref().map(|s| s.arming_flags) else {
            return;
        };
        // The ESCs can only answer with a battery: theirs counts from then on.
        let powered = battery(self).is_ok();
        for (i, age) in self.flag_age_s.iter_mut().enumerate() {
            *age = if flags & (1 << i) != 0 && (i != 20 || powered) {
                *age + dt_s
            } else {
                0.0
            };
        }
        self.dshot_telem_seen |= flags & (1 << 20) != 0;
    }

    pub(crate) fn push_battery(&mut self, b: BatteryState) {
        (self.battery, self.power_age_s) = (Some(b), 0.0);
        match battery(self) {
            Ok(_) => self.battery_seen = true,
            Err(USB_ONLY) => self.battery_swapped |= self.battery_seen,
            Err(_) => {}
        }
    }

    /// A new status answer, or its absence. The channels read since the one
    /// before count for what both of them say about the link.
    pub(crate) fn push_status(&mut self, status: Option<Status>) {
        let dt_s = std::mem::take(&mut self.status_age_s);
        let channels = std::mem::take(&mut self.rc_since);
        self.status_missing_s = if status.is_none() {
            self.status_missing_s + dt_s
        } else {
            0.0
        };
        if status.as_ref().is_none_or(Status::armed) {
            self.axis_test.interrupt();
        }
        let testing = self.failsafe_test.is_running();
        let rssi = self.analog.map(|a| a.rssi);
        self.failsafe_test
            .observe(status.as_ref(), &channels, rssi, dt_s);
        let signal = status.as_ref().and_then(Signal::of);
        let centre_us = radio::centre(self.rx.as_ref());
        self.radio
            .observe(signal, &channels, centre_us, testing, dt_s);
        self.status = status;
    }

    /// A delayed STATUS_EX can still arrive. Never present an old reply as a
    /// new confirmation or guess the arming state from the other sensors.
    pub fn status_stalled(&self) -> bool {
        self.status.is_none() && self.status_missing_s >= 3.0
    }

    /// Channel pulses may survive a radio loss. Only the current board
    /// status can tell us whether they still come from the transmitter.
    pub fn receiver_lost(&self) -> Option<bool> {
        match self.status.as_ref().and_then(Signal::of)? {
            Signal::Lost => Some(true),
            Signal::Live => Some(false),
            Signal::Switch => None,
        }
    }

    /// The copy has the port to itself. Do not present an initial disarmed
    /// reading as live during the transfer or until the next status poll.
    pub(crate) fn forget_live(&mut self) {
        self.status = None;
        self.status_age_s = 0.0;
        self.status_missing_s = 0.0;
        (self.attitude, self.analog, self.battery, self.motors) = (None, None, None, None);
        (self.rc, self.rc_prev, self.rc_unchanged_s) = (None, None, 0.0);
        self.rc_since.clear();
        self.imu = None;
        self.imu_window.clear();
        self.axis_test.interrupt();
    }

    /// Forgets what has not been answered for a while: an old figure on screen
    /// would pass for a live one.
    pub(crate) fn drop_stale(&mut self) {
        if self.rc_age_s > STALE_S {
            (self.rc, self.rc_prev, self.rc_unchanged_s) = (None, None, 0.0);
        }
        if self.imu_age_s > STALE_S {
            self.imu = None;
            self.imu_window.clear();
        }
    }

    pub fn push_imu(&mut self, imu: RawImu) {
        self.imu_age_s = 0.0;
        self.imu = Some(imu);
        if self.imu_window.len() >= 150 {
            self.imu_window.pop_front();
        }
        self.imu_window.push_back(imu);
    }

    /// Registra una lectura `MSP_RC` y actualiza el contador de canales 1–4 congelados.
    pub fn push_rc(&mut self, channels: Vec<u16>, dt_s: f32) {
        let rxloss = self.has_flag("RXLOSS");
        if channels.len() >= 4 && !rxloss {
            let cur = [channels[0], channels[1], channels[2], channels[3]];
            let moved = self.rc_prev.is_some_and(|prev| {
                prev.iter()
                    .zip(cur.iter())
                    .any(|(a, b)| a.abs_diff(*b) >= 5)
            });
            if moved || self.rc_prev.is_none() {
                self.rc_unchanged_s = 0.0;
                // Accumulate small movements against the last meaningful sample.
                self.rc_prev = Some(cur);
            } else {
                self.rc_unchanged_s += dt_s.max(0.0);
            }
        } else {
            self.rc_unchanged_s = 0.0;
            self.rc_prev = None;
        }
        self.rc_age_s = 0.0;
        self.rc_since.push(channels.clone());
        self.rc = Some(channels);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Estado {
    /// No aplicable o sin datos.
    Na,
    Pass,
    Warn,
    Fail,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Check {
    pub id: &'static str,
    pub titulo: &'static str,
    pub estado: Estado,
    pub valor: String,
    pub explicacion: &'static str,
    pub accion: &'static str,
}

fn check(
    id: &'static str,
    titulo: &'static str,
    estado: Estado,
    valor: impl Into<String>,
    explicacion: &'static str,
    accion: &'static str,
) -> Check {
    Check {
        id,
        titulo,
        estado,
        valor: valor.into(),
        explicacion,
        accion,
    }
}

/// Aviso fijo de la página: el banco no protege del armado.
pub const NOTICE: &str =
    "Cometa no bloquea el armado. Quita las hélices antes de conectar la batería.";

const NO_DATA: &str = "Sin datos todavía.";
const USB_ONLY: &str = "Sin batería: solo USB.";
const WAIT_IMU: &str = "Faltan muestras: deja el dron quieto unos segundos.";
const OLD_POWER: &str = "La batería no da datos recientes";
const NO_VOLTAGE: &str = "La placa no mide la tensión: no sabe si hay batería.";
const MEASURING: &str = "La placa todavía está midiendo la batería.";
const NO_MOTORS: &str = "Sin telemetría de motores.";
const NO_ESC: &str = "Los ESC no dan ninguna señal: no se sabe si contestan.";
const SPIN: &str = "La placa desarmada indica giro de motor.";
const KEEP_CLEAR: &str = "Interrumpe la prueba y mantente lejos de las hélices.";
const RECHECK_ESC: &str = "Los datos de los ESC pueden ser de la batería anterior.";
const WAIT_ESC: &str = "Esperando a los ESC tras conectar la batería.";
const WAIT_FLAGS: &str = "Faltan datos para interpretar algunas banderas de armado.";
/// The DShot RPM Filtering guide gives 1 % as the upper limit.
const LOST_FRAMES_CENTI_PCT: u16 = 100;

/// Qué significa una bandera de armado en esta mesa (anexo C §3.4).
pub fn flag_verdict(name: &str, r: &Reading) -> (Estado, &'static str) {
    use Estado::*;
    let age = r.flag_age(name);
    match name {
        "NOGYRO" => (Fail, "No se detecta el giroscopio: así no puede volar."),
        "FAILSAFE" => (Warn, "El failsafe está activo: la placa ha perdido la emisora."),
        "RXLOSS" => (
            Pass,
            "No llega señal del receptor. Es normal sin emisora encendida y enlazada.",
        ),
        "NOT_DISARMED" => (Warn, "El receptor volvió con el interruptor de armado arriba: bájalo."),
        "BOXFAILSAFE" => (Warn, "Un interruptor tiene puesto el modo failsafe."),
        "RUNAWAY" => (
            Warn,
            "Saltó la protección contra despegue descontrolado. Desconecta y vuelve a conectar.",
        ),
        "CRASH" => (Warn, "La placa ha detectado un choque. Desenchúfala y vuelve a enchufarla."),
        "THROTTLE" if r.has_flag("RXLOSS") => (Pass, "Gas por encima del mínimo. Sin emisora no importa."),
        "THROTTLE" => (Warn, "El gas no está abajo del todo: bájalo en la emisora."),
        "ANGLE" => (Pass, "Demasiado inclinado para armar: ponlo plano."),
        "BOOTGRACE" if age < 10.0 => (Pass, "Recién encendido: espera unos segundos."),
        "BOOTGRACE" => (Warn, "Sigue en la espera de arranque más de lo normal."),
        "NOPREARM" => (Pass, "Falta el interruptor de prearmado (este dron no lo usa)."),
        "LOAD" => (Fail, "La CPU va demasiado cargada para volar."),
        "CALIB" if age < 10.0 => (Pass, "Calibrando el giroscopio: no lo muevas."),
        "CALIB" => (Fail, "No termina de calibrar: déjalo quieto sobre la mesa."),
        "CLI" => (
            Warn,
            "Hay un CLI abierto (lo dejó el Configurator u otro programa). Desenchufa el USB y vuelve a enchufarlo.",
        ),
        "CMS" => (Warn, "El menú del OSD está abierto."),
        "BST" | "GPS" | "RESC" => (Pass, "No aplica a este dron."),
        "MSP" => (
            Pass,
            "Otro programa ha pedido que no se arme. Cometa no bloquea el armado.",
        ),
        "PARALYZE" => (Warn, "El modo parálisis está puesto: hay que reiniciar."),
        "DSHOT_TELEM" => match battery(r) {
            Err(USB_ONLY) => (Pass, "Normal con solo USB: sin batería los ESC no contestan."),
            Err(why) => (Na, why),
            Ok(_) if age < 5.0 => (Na, WAIT_ESC),
            Ok(_) if age < 15.0 => (Warn, "Los ESC no contestan con la batería puesta."),
            Ok(_) => (Fail, "Los ESC siguen sin contestar con la batería puesta."),
        },
        "REBOOT_REQD" => (Warn, "Hay un cambio que exige reiniciar la placa."),
        "DSHOT_BBANG" => (Fail, "Falla la señal DShot hacia los motores."),
        "NO_ACC_CAL" => (Fail, "El acelerómetro no está calibrado."),
        "MOTOR_PROTO" => (Fail, "El protocolo de los motores está desactivado."),
        "ARMSWITCH" => (Pass, "El interruptor de armado está arriba mientras hay otras banderas."),
        "CRASHFLIP" | "ALTHOLD" | "POSHOLD" | "AUTOPILOT" => {
            (Warn, "Un interruptor de modo impide armar.")
        }
        _ => (Warn, "Bandera desconocida para esta versión de Betaflight."),
    }
}

fn v3(v: (u8, u8, u8)) -> String {
    proto::version_text(v)
}

/// Shown by the profile-specific checks when the board is not the profile's.
const OTHER_BOARD: &str = "Otra placa: la comprobación del perfil Meteor75 no se aplica.";

/// A known board that is not the profile's: the profile comparisons (B02,
/// B16 cells, B20-B22) say nothing about it and must not warn or fail.
fn other_board(r: &Reading, p: &Profile) -> bool {
    r.board.as_ref().is_some_and(|b| !board_is(b, p))
}

fn board_is(b: &BoardInfo, p: &Profile) -> bool {
    b.board_id == p.board_id && (b.board_name.is_empty() || b.board_name == p.board_name)
}

fn worst(it: impl IntoIterator<Item = Estado>) -> Estado {
    it.into_iter().max().unwrap_or(Estado::Na)
}

/// Estado global (semáforo): la peor comprobación aplicable. If the board has
/// not answered something, the rest cannot say that everything is well.
pub fn overall(checks: &[Check]) -> Estado {
    let silent = |c: &Check| {
        const UNKNOWN: [&str; 10] = [
            NO_DATA,
            WAIT_IMU,
            OLD_POWER,
            NO_VOLTAGE,
            MEASURING,
            NO_MOTORS,
            NO_ESC,
            WAIT_ESC,
            WAIT_FLAGS,
            RECHECK_ESC,
        ];
        c.estado == Estado::Na && UNKNOWN.contains(&c.explicacion)
    };
    match worst(checks.iter().map(|c| c.estado)) {
        Estado::Pass if checks.iter().any(silent) => Estado::Na,
        worst => worst,
    }
}

/// Todas las comprobaciones, en orden (B01–B22).
pub fn run(r: &Reading, p: &Profile) -> Vec<Check> {
    vec![
        b01(r),
        b02(r, p),
        b03(r),
        b04(r, p),
        b05(r),
        b06(r),
        b07(r),
        b08(r),
        b09(r),
        b10(r),
        b11(r),
        b12(r),
        b13(r),
        b14(r),
        b15(r),
        b16(r, p),
        b17(r),
        b18(r),
        b19(r),
        b20(r, p),
        b21(r, p),
        b22(r, p),
    ]
}

fn b01(r: &Reading) -> Check {
    let (id, t) = ("B01", "Conexión");
    let (Some(variant), Some(api)) = (&r.variant, r.api) else {
        return check(id, t, Estado::Na, "—", NO_DATA, "");
    };
    let valor = format!("{variant} · API {}.{}", api.0, api.1);
    if variant != "BTFL" {
        return check(
            id,
            t,
            Estado::Fail,
            valor,
            "No es Betaflight: el banco solo entiende Betaflight.",
            "",
        );
    }
    if !((1, 46)..=(1, 49)).contains(&api) {
        return check(
            id,
            t,
            Estado::Warn,
            valor,
            "Versión de la API que Cometa no conoce: algún dato puede leerse mal.",
            "Compáralo con el Configurator de Betaflight.",
        );
    }
    check(id, t, Estado::Pass, valor, "La placa contesta.", "")
}

fn b02(r: &Reading, p: &Profile) -> Check {
    let (id, t) = ("B02", "Firmware");
    let Some(v) = r.version else {
        return check(id, t, Estado::Na, "—", NO_DATA, "");
    };
    if other_board(r, p) {
        return check(id, t, Estado::Na, v3(v), OTHER_BOARD, "");
    }
    if v == p.firmware {
        return check(
            id,
            t,
            Estado::Pass,
            v3(v),
            "Es el firmware de la copia de seguridad.",
            "",
        );
    }
    check(
        id,
        t,
        Estado::Warn,
        v3(v),
        "Firmware distinto del de la copia de seguridad (4.5.3).",
        "Revisa la configuración en el Configurator antes de volar.",
    )
}

fn b03(r: &Reading) -> Check {
    let (id, t) = ("B03", "Versión más reciente");
    let Some(v) = r.version else {
        return check(id, t, Estado::Na, "—", NO_DATA, "");
    };
    let catalog = match &r.firmware_check {
        FirmwareCheckState::Offline => {
            return check(
                id,
                t,
                Estado::Na,
                "No comprobado (sin conexión)",
                "No comprobado (sin conexión).",
                "",
            );
        }
        FirmwareCheckState::Checked { catalog, .. } => catalog.clone(),
        FirmwareCheckState::NotChecked
        | FirmwareCheckState::Checking
        | FirmwareCheckState::Error(_) => ReleaseCatalog::reference(),
    };
    let cmp = firmware::compare_firmware(v, r.api, &catalog);
    let valor = firmware::summary_line(v, &cmp);
    if cmp.same_branch_update.is_some() {
        return check(
            id,
            t,
            Estado::Warn,
            valor,
            "Hay una versión más nueva de la misma rama.",
            "Actualizar es opcional y se hace en el Configurator.",
        );
    }
    if let Some((from_api, to_api)) = cmp.api_jump {
        let _ = (from_api, to_api);
        return check(
            id,
            t,
            Estado::Warn,
            valor,
            "Al día en su rama. Hay una versión mayor.",
            "Es un cambio grande: se hace en el Configurator, guardando antes tu configuración (diff all).",
        );
    }
    check(
        id,
        t,
        Estado::Pass,
        v3(v),
        "Al día con la última versión conocida.",
        "",
    )
}

fn b04(r: &Reading, p: &Profile) -> Check {
    let (id, t) = ("B04", "Placa");
    let Some(b) = &r.board else {
        return check(id, t, Estado::Na, "—", NO_DATA, "");
    };
    let mut valor = format!("{} · {}", b.board_name, b.board_id);
    if let Some(h) = &r.uid_hash {
        valor.push_str(&format!(" · UID #{h}"));
    }
    if board_is(b, p) {
        return check(id, t, Estado::Pass, valor, "Placa del perfil.", "");
    }
    // Another Betaflight board is not a defect: warn, and the profile checks
    // stand down.
    check(
        id,
        t,
        Estado::Warn,
        valor,
        "Placa distinta de la del perfil.",
        "Si es otra placa Betaflight, las comprobaciones del perfil Meteor75 no se aplican.",
    )
}

fn b05(r: &Reading) -> Check {
    let (id, t) = ("B05", "Sensores");
    let Some(s) = &r.status else {
        return check(id, t, Estado::Na, "—", NO_DATA, "");
    };
    let names: Vec<&str> = [
        (sensor::GYRO, "GYRO"),
        (sensor::ACC, "ACC"),
        (sensor::BARO, "BARO"),
        (sensor::MAG, "MAG"),
        (sensor::GPS, "GPS"),
        (sensor::RANGEFINDER, "RANGEFINDER"),
    ]
    .iter()
    .filter(|(b, _)| s.sensors & b != 0)
    .map(|(_, n)| *n)
    .collect();
    let valor = names.join(" ");
    let core = sensor::ACC | sensor::GYRO;
    if s.sensors & core != core || r.has_flag("NOGYRO") {
        return check(
            id,
            t,
            Estado::Fail,
            valor,
            "Falta el giroscopio o el acelerómetro.",
            "No vueles: revisa la placa en el Configurator.",
        );
    }
    if s.sensors & (sensor::BARO | sensor::MAG | sensor::GPS) != 0 {
        return check(
            id,
            t,
            Estado::Warn,
            valor,
            "Hay sensores que este dron no lleva (barómetro, brújula o GPS).",
            "",
        );
    }
    check(
        id,
        t,
        Estado::Pass,
        valor,
        "Giroscopio y acelerómetro presentes.",
        "",
    )
}

fn b06(r: &Reading) -> Check {
    let (id, t) = ("B06", "Ciclo y carga");
    let Some(s) = &r.status else {
        return check(id, t, Estado::Na, "—", NO_DATA, "");
    };
    let valor = format!(
        "{} µs · CPU {} % · I2C {}",
        s.cycle_us, s.load_pct, s.i2c_errors
    );
    // † Umbrales del anexo, a validar con el dron enchufado.
    if s.load_pct > 90 || r.has_flag("LOAD") {
        return check(
            id,
            t,
            Estado::Fail,
            valor,
            "CPU sobrecargada.",
            "Revisa la frecuencia del PID en el Configurator.",
        );
    }
    if !(280..=340).contains(&s.cycle_us) || s.i2c_errors > 0 || s.load_pct >= 70 {
        return check(
            id,
            t,
            Estado::Warn,
            valor,
            "Ciclo, carga o errores de I2C fuera de lo habitual.",
            "",
        );
    }
    check(
        id,
        t,
        Estado::Pass,
        valor,
        "Bucle de control y carga normales.",
        "",
    )
}

fn b07(r: &Reading) -> Check {
    let (id, t) = ("B07", "Temperatura");
    let Some(c) = r
        .status
        .as_ref()
        .and_then(|s| s.cpu_temp_c)
        .filter(|&c| c > 0)
    else {
        return check(
            id,
            t,
            Estado::Na,
            "—",
            "Este firmware no da la temperatura.",
            "",
        );
    };
    let valor = format!("{c} °C");
    match c {
        0..70 => check(
            id,
            t,
            Estado::Pass,
            valor,
            "Temperatura del procesador normal.",
            "",
        ),
        70..=85 => check(
            id,
            t,
            Estado::Warn,
            valor,
            "Procesador caliente.",
            "Dale aire o desconéctalo un rato.",
        ),
        _ => check(
            id,
            t,
            Estado::Fail,
            valor,
            "Procesador demasiado caliente.",
            "Desconecta y deja que se enfríe.",
        ),
    }
}

fn b08(r: &Reading) -> Check {
    let (id, t) = ("B08", "Banderas de armado");
    let Some(s) = &r.status else {
        return check(id, t, Estado::Na, "—", NO_DATA, "");
    };
    let flags = r.flags();
    let valor = if flags.is_empty() {
        "—".to_string()
    } else {
        flags.join(" ")
    };
    if s.armed() {
        return check(
            id,
            t,
            Estado::Fail,
            format!("ARMED {valor}"),
            "El dron está armado.",
            "Quita la batería ya, sin acercar las manos a las hélices.",
        );
    }
    if let Some(rpm) = r.reported_spin() {
        return check(id, t, Estado::Fail, format!("{rpm} rpm"), SPIN, KEEP_CLEAR);
    }
    let verdicts: Vec<Estado> = flags.iter().map(|f| flag_verdict(f, r).0).collect();
    match worst(verdicts.iter().copied()) {
        Estado::Fail => check(
            id,
            t,
            Estado::Fail,
            valor,
            "Hay banderas que impiden volar: mira la explicación de cada una.",
            "",
        ),
        Estado::Warn => check(
            id,
            t,
            Estado::Warn,
            valor,
            "Hay banderas que conviene revisar: mira la explicación de cada una.",
            "",
        ),
        _ if verdicts.contains(&Estado::Na) => check(id, t, Estado::Na, valor, WAIT_FLAGS, ""),
        _ => check(
            id,
            t,
            Estado::Pass,
            valor,
            "Solo las banderas normales en la mesa.",
            "",
        ),
    }
}

fn uncalibrated(r: &Reading) -> bool {
    r.has_flag("NO_ACC_CAL")
        || r.board
            .as_ref()
            .and_then(|b| b.config_problems)
            .is_some_and(|p| p & 1 != 0)
}

fn b09(r: &Reading) -> Check {
    let (id, t) = ("B09", "Acelerómetro calibrado");
    if r.status.is_none() {
        return check(id, t, Estado::Na, "—", NO_DATA, "");
    }
    // The flag only comes with a mode that needs it; this says it always.
    let problems = r.board.as_ref().and_then(|b| b.config_problems);
    if uncalibrated(r) {
        return check(
            id,
            t,
            Estado::Fail,
            "NO_ACC_CAL",
            "El acelerómetro no está calibrado.",
            "Calíbralo en el Configurator de Betaflight, sobre una superficie plana.",
        );
    }
    if problems.is_none() {
        return check(id, t, Estado::Na, "—", NO_DATA, "");
    }
    check(id, t, Estado::Pass, "OK", "Calibrado.", "")
}

/// (media, máximo) de una serie.
fn mean_max(v: impl Iterator<Item = f32> + Clone) -> (f32, f32) {
    let n = v.clone().count().max(1) as f32;
    (v.clone().sum::<f32>() / n, v.fold(0.0, f32::max))
}

fn b10(r: &Reading) -> Check {
    let (id, t) = ("B10", "Acelerómetro (1 G)");
    if r.imu_window.len() < IMU_MIN_SAMPLES {
        return check(id, t, Estado::Na, "—", WAIT_IMU, "");
    }
    let g = |i: &RawImu| {
        let [x, y, z] = i.acc_g();
        (x * x + y * y + z * z).sqrt()
    };
    let (mean, _) = mean_max(r.imu_window.iter().map(g));
    let valor = format!("{mean:.3} G");
    let off = (mean - 1.0).abs();
    let shake = r
        .imu_window
        .iter()
        .map(|i| (g(i) - 1.0).abs())
        .fold(0.0, f32::max);
    if off <= 0.03 && shake <= 0.1 {
        check(id, t, Estado::Pass, valor, "Mide 1 G en reposo.", "")
    } else if off <= 0.05 {
        check(
            id,
            t,
            Estado::Warn,
            valor,
            "Casi 1 G: ¿se está moviendo?",
            "Déjalo quieto sobre la mesa.",
        )
    } else {
        check(
            id,
            t,
            Estado::Fail,
            valor,
            "No mide 1 G en reposo.",
            "Déjalo quieto sobre la mesa; si sigue igual, revisa el sensor.",
        )
    }
}

fn b11(r: &Reading) -> Check {
    let (id, t) = ("B11", "Giroscopio en reposo");
    if r.imu_window.len() < IMU_MIN_SAMPLES {
        return check(id, t, Estado::Na, "—", WAIT_IMU, "");
    }
    // °/s = LSB / 16,384 (no LSB a pelo: un whoop quieto daría falsos avisos).
    let (mean, max) = mean_max(r.imu_window.iter().flat_map(|i| i.gyro_dps()).map(f32::abs));
    let valor = format!("{mean:.2} / {max:.2} °/s");
    if max >= 10.0 || r.flag_age("CALIB") >= 10.0 {
        check(
            id,
            t,
            Estado::Fail,
            valor,
            "Ruido o deriva del giroscopio demasiado altos.",
            "Déjalo quieto; si sigue igual, no vueles.",
        )
    } else if mean > 1.0 || max > 2.0 {
        check(
            id,
            t,
            Estado::Warn,
            valor,
            "Algo de movimiento: ¿se está moviendo?",
            "Déjalo quieto sobre la mesa.",
        )
    } else {
        check(
            id,
            t,
            Estado::Pass,
            valor,
            "Quieto: el giroscopio no deriva.",
            "",
        )
    }
}

fn b12(r: &Reading) -> Check {
    let (id, t) = ("B12", "Nivel");
    let Some(a) = r
        .attitude
        .filter(|a| a.roll_deg.is_finite() && a.pitch_deg.is_finite())
    else {
        return check(id, t, Estado::Na, "—", NO_DATA, "");
    };
    let valor = format!("roll {:.1}° · pitch {:.1}°", a.roll_deg, a.pitch_deg);
    let tilt = a.roll_deg.abs().max(a.pitch_deg.abs());
    // A repeat-measurement prompt, not a firmware limit or permission to fly.
    if uncalibrated(r) {
        check(
            id,
            t,
            Estado::Na,
            valor,
            "El acelerómetro no está calibrado.",
            "",
        )
    } else if tilt < 1.0 {
        check(id, t, Estado::Pass, valor, "Plano en reposo.", "")
    } else if tilt <= 8.0 {
        check(
            id,
            t,
            Estado::Warn,
            valor,
            "Algo inclinado.",
            "Repite en una mesa nivelada con el cable holgado. Gira el dron 180° y compara los dos ejes.",
        )
    } else {
        check(
            id,
            t,
            Estado::Fail,
            valor,
            "Muy inclinado con el acelerómetro calibrado.",
            "Comprueba el apoyo y el montaje de la placa antes de valorar una calibración.",
        )
    }
}

fn b13(r: &Reading) -> Check {
    let (id, t) = ("B13", "Prueba de ejes");
    match r.axis_test.phase {
        AxisTestPhase::Idle if r.axis_test.interrupted => check(
            id,
            t,
            Estado::Na,
            "—",
            "Prueba interrumpida. Comprueba el estado de la placa antes de repetirla.",
            "",
        ),
        AxisTestPhase::Idle => check(
            id,
            t,
            Estado::Na,
            "—",
            "Sin hacer: la prueba está en la pestaña Ejes.",
            "",
        ),
        AxisTestPhase::Running(step) => check(
            id,
            t,
            Estado::Na,
            format!("{}/6 · {}", step.index() + 1, step.label()),
            "Prueba de ejes en marcha: sigue las indicaciones.",
            "",
        ),
        AxisTestPhase::Finished => {
            let passed = r.axis_test.passed_count();
            let valor = format!("{passed}/6");
            if r.axis_test.has_no_response() {
                check(
                    id,
                    t,
                    Estado::Fail,
                    valor,
                    "Sin respuesta en algún eje al inclinar el dron.",
                    "Repite la prueba. Si sigue igual, revisa el giroscopio.",
                )
            } else if r.axis_test.has_misaligned() {
                check(
                    id,
                    t,
                    Estado::Warn,
                    valor,
                    "Algún eje está invertido o cruzado.",
                    "Revisa la alineación de la placa en el Configurator.",
                )
            } else if r.axis_test.has_not_moved() {
                check(
                    id,
                    t,
                    Estado::Na,
                    valor,
                    "Falta algún movimiento por ver. Repite la prueba.",
                    "",
                )
            } else {
                check(
                    id,
                    t,
                    Estado::Pass,
                    valor,
                    "Todos los ejes responden en el sentido esperado.",
                    "",
                )
            }
        }
    }
}

fn b14(r: &Reading) -> Check {
    let (id, t) = ("B14", "Canales del receptor");
    if r.status.is_none() {
        return check(id, t, Estado::Na, "—", NO_DATA, "");
    }
    if r.has_flag("RXLOSS") {
        return check(
            id,
            t,
            Estado::Na,
            "Sin emisora · no aplica",
            "Sin emisora · no aplica",
            "",
        );
    }
    let Some(rc) = &r.rc else {
        return check(id, t, Estado::Na, "—", NO_DATA, "");
    };
    if rc.len() < 4 {
        return check(
            id,
            t,
            Estado::Warn,
            format!("{} ch", rc.len()),
            "Faltan canales RC principales.",
            "Revisa el receptor y el mapeo de canales en el Configurator.",
        );
    }
    // MSP_RC has already been remapped to R/P/Y/T, unlike CRSF AETR.
    let valor = format!("R {} · P {} · T {} · Y {}", rc[0], rc[1], rc[3], rc[2]);
    let out_of_range = rc[..4].iter().any(|&v| !(885..=2115).contains(&v));
    if out_of_range {
        return check(
            id,
            t,
            Estado::Warn,
            valor,
            "Canales fuera de rango (885–2115 µs).",
            "Revisa los recorridos y el mapeo en la emisora.",
        );
    }
    if !r.radio.alerts(r.rx.as_ref()).is_empty() {
        return check(
            id,
            t,
            Estado::Warn,
            valor,
            "Hay algo que revisar en las palancas o en el enlace.",
            "Está explicado en la pestaña Receptor.",
        );
    }
    if r.rc_unchanged_s >= 5.0 {
        return check(
            id,
            t,
            Estado::Warn,
            valor,
            "Sin variación apreciable en 5 s. Puede ser normal en reposo.",
            "Mueve las palancas de la radio o revisa el enlace del receptor.",
        );
    }
    check(
        id,
        t,
        Estado::Pass,
        valor,
        "Llegan los canales y sus valores son válidos.",
        "",
    )
}

fn b15(r: &Reading) -> Check {
    let (id, t) = ("B15", "Señal del receptor");
    if r.status.is_none() {
        return check(id, t, Estado::Na, "—", NO_DATA, "");
    }
    if r.has_flag("RXLOSS") {
        return check(
            id,
            t,
            Estado::Na,
            "Sin emisora · no aplica",
            "Sin emisora · no aplica",
            "",
        );
    }
    let (Some(analog), Some(_)) = (r.analog, &r.rc) else {
        return check(id, t, Estado::Na, "—", NO_DATA, "");
    };
    let rssi = analog.rssi;
    let valor = format!("RSSI {rssi}");
    if rssi == 0 {
        return check(
            id,
            t,
            Estado::Warn,
            valor,
            "Llegan canales pero el RSSI es 0.",
            "",
        );
    }
    if rssi < 150 {
        return check(
            id,
            t,
            Estado::Warn,
            valor,
            "RSSI muy bajo.",
            "Acerca la emisora o revisa la antena del receptor.",
        );
    }
    // MSP gives one figure, without saying what it measures, and never the LQ.
    check(
        id,
        t,
        Estado::Pass,
        valor,
        "La placa recibe la emisora. Esta cifra no mide la calidad del enlace: mira el LQ en la emisora.",
        "",
    )
}

/// The battery as it is now, or why it cannot be judged.
fn battery(r: &Reading) -> Result<BatteryState, &'static str> {
    let b = r.battery.ok_or(NO_DATA)?;
    if r.power_age_s > OLD_POWER_S {
        return Err(OLD_POWER);
    }
    let blind = r.battery_config.is_some_and(|c| !c.measures_voltage());
    match (b.cells, b.state) {
        (1.., ..=proto::BATTERY_CRITICAL) => Ok(b),
        (0, _) if blind => Err(NO_VOLTAGE),
        (0, proto::BATTERY_NOT_PRESENT) if r.battery_config.is_some() => Err(USB_ONLY),
        _ => Err(MEASURING),
    }
}

fn b16(r: &Reading, p: &Profile) -> Check {
    let (id, t) = ("B16", "Batería");
    let b = match battery(r) {
        Ok(b) => b,
        Err(why) => {
            let measured =
                |_: &BatteryState| r.battery_config.is_some_and(|c| c.measures_voltage());
            let volts = |b: BatteryState| format!("{:.2} V", b.vbat_v);
            let battery = r.battery.filter(measured);
            let valor = battery.map_or_else(|| "—".to_string(), volts);
            return check(id, t, Estado::Na, valor, why, "");
        }
    };
    let cell = b.vbat_v / b.cells as f32;
    let valor = format!("{}S · {cell:.2} V/celda", b.cells);
    if !(3.3..=4.40).contains(&cell) {
        return check(
            id,
            t,
            Estado::Fail,
            valor,
            "Tensión fuera de lo seguro para una LiPo.",
            "No vueles con esta batería.",
        );
    }
    // Its own alarms also count the charge used, which the voltage hides.
    if b.state == proto::BATTERY_CRITICAL {
        return check(
            id,
            t,
            Estado::Fail,
            valor,
            "La placa da la batería por agotada.",
            "No vueles con esta batería.",
        );
    }
    if b.cells != p.cells && !other_board(r, p) {
        return check(
            id,
            t,
            Estado::Warn,
            valor,
            "Número de celdas distinto de 1: este dron es 1S.",
            "",
        );
    }
    if cell < 3.7 {
        return check(
            id,
            t,
            Estado::Warn,
            valor,
            "Batería baja.",
            "Cárgala antes de volar.",
        );
    }
    if b.state != proto::BATTERY_OK {
        return check(
            id,
            t,
            Estado::Warn,
            valor,
            "La placa avisa de que queda poca batería.",
            "Cárgala antes de volar.",
        );
    }
    let text = if cell >= 4.1 {
        "Batería cargada."
    } else {
        "Tensión correcta, pero no está llena."
    };
    check(id, t, Estado::Pass, valor, text, "")
}

fn b17(r: &Reading) -> Check {
    let (id, t) = ("B17", "Corriente en reposo");
    let ready = match &r.status {
        None => Err(NO_DATA),
        Some(s) if s.armed() => Err("Solo se mide con la placa desarmada."),
        Some(_) => battery(r),
    };
    if let Err(why) = ready {
        return check(id, t, Estado::Na, "—", why, "");
    }
    let (Some(analog), Some(config)) = (r.analog, r.battery_config) else {
        return check(id, t, Estado::Na, "—", NO_DATA, "");
    };
    if !config.measures_current() {
        let why = "La placa no mide la corriente: como mucho, la calcula.";
        return check(id, t, Estado::Na, "—", why, "");
    }
    let amps = analog.amps;
    let valor = format!("{amps:.2} A");
    if amps <= 0.0 {
        return check(
            id,
            t,
            Estado::Na,
            valor,
            "El medidor marca cero con la batería puesta: no está midiendo.",
            "Revisa el ajuste ibata_offset en el Configurator.",
        );
    }
    // † 0,3 A a validar con el dron enchufado.
    if amps < 0.3 {
        check(id, t, Estado::Pass, valor, "Consumo en reposo normal.", "")
    } else {
        check(
            id,
            t,
            Estado::Warn,
            valor,
            "Consumo alto en reposo.",
            "Revisa el ajuste ibata_offset en el Configurator.",
        )
    }
}

fn b18(r: &Reading) -> Check {
    let (id, t) = ("B18", "ESC y DShot");
    if r.status.is_none() {
        return check(id, t, Estado::Na, "—", NO_DATA, "");
    }
    if let Err(why) = battery(r) {
        let why = match why {
            USB_ONLY => "Normal con solo USB: sin batería los ESC no contestan.",
            other => other,
        };
        return check(id, t, Estado::Na, "—", why, "");
    }
    let Some(motors) = r.motors.as_ref().filter(|m| !m.is_empty()) else {
        return check(id, t, Estado::Na, "—", NO_MOTORS, "");
    };
    if let Some(rpm) = r
        .reported_spin()
        .filter(|_| r.status.as_ref().is_some_and(|s| !s.armed()))
    {
        return check(id, t, Estado::Fail, format!("{rpm} rpm"), SPIN, KEEP_CLEAR);
    }
    // With bidirectional DShot off the board also says "no lost frames": it
    // takes something only a talking ESC can give (`msp.c:1208-1276`).
    let two_way = r.dshot_telem_seen || motors.iter().any(|m| m.invalid_centi_pct > 0);
    let answers = |m: &&MotorTelemetry| {
        m.invalid_centi_pct < 10_000 && (two_way || m.rpm > 0 || m.temp_c > 0)
    };
    let (ok, total) = (motors.iter().filter(answers).count(), motors.len());
    let lost = motors
        .iter()
        .map(|m| m.invalid_centi_pct)
        .max()
        .unwrap_or(0);
    let mut valor = format!("{ok}/{total} ESC");
    let (estado, text) = if r.has_flag("DSHOT_TELEM") {
        flag_verdict("DSHOT_TELEM", r)
    } else if r.battery_swapped {
        return check(
            id,
            t,
            Estado::Na,
            "—",
            RECHECK_ESC,
            "Desconecta la batería y el USB para reiniciar la placa antes de repetir la lectura.",
        );
    } else if ok == 0 && !two_way {
        return check(
            id,
            t,
            Estado::Na,
            "—",
            NO_ESC,
            "Enchufa primero el USB y después la batería, sin hélices. Si sigue igual, el DShot bidireccional está apagado.",
        );
    } else if ok < total {
        (Estado::Warn, "No responden todos los ESC.")
    } else if lost > LOST_FRAMES_CENTI_PCT {
        valor = format!("{valor} · {:.2} %", f32::from(lost) / 100.0);
        (
            Estado::Warn,
            "Los ESC contestan, pero se pierden demasiadas tramas.",
        )
    } else {
        (Estado::Pass, "Los ESC contestan.")
    };
    let accion = match estado {
        Estado::Pass | Estado::Na => "",
        _ => "Quita la batería y revisa motores y DShot bidireccional en el Configurator.",
    };
    check(id, t, estado, valor, text, accion)
}

fn b19(r: &Reading) -> Check {
    let (id, t) = ("B19", "Caja negra");
    let Some(f) = r.flash else {
        return check(id, t, Estado::Na, "—", NO_DATA, "");
    };
    if !f.supported {
        return check(
            id,
            t,
            Estado::Na,
            "—",
            "Esta placa no tiene memoria para la caja negra.",
            "",
        );
    }
    let pct = f.used_pct();
    let mb = |b: u32| b as f32 / 1_048_576.0;
    let valor = format!(
        "{:.1} / {:.1} MB · {:.1} %",
        mb(f.used_bytes),
        mb(f.total_bytes),
        pct.unwrap_or(0.0)
    );
    if !f.ready {
        return check(id, t, Estado::Fail, valor, "La flash no está lista.", "");
    }
    let Some(pct) = pct else {
        return check(id, t, Estado::Na, "—", NO_DATA, "");
    };
    if f.used_bytes >= f.total_bytes {
        return check(
            id,
            t,
            Estado::Warn,
            valor,
            "Caja negra llena. No caben más datos.",
            "Descarga y verifica la copia antes de borrar la memoria en Betaflight.",
        );
    }
    if pct >= 75.0 {
        return check(
            id,
            t,
            Estado::Warn,
            valor,
            "Flash casi llena.",
            "Descarga y verifica la copia antes de borrar la memoria en Betaflight.",
        );
    }
    check(
        id,
        t,
        Estado::Pass,
        valor,
        "La memoria está lista y con espacio.",
        "",
    )
}

/// «ARM AUX1 1700-2100» por cada rango.
pub fn mode_text(m: &ModeRange) -> String {
    format!(
        "{} AUX{} {}-{}",
        proto::box_name(m.permanent_id),
        m.aux + 1,
        m.start_us,
        m.end_us
    )
}

fn b20(r: &Reading, p: &Profile) -> Check {
    let (id, t) = ("B20", "Modos");
    let Some(modes) = &r.modes else {
        return check(id, t, Estado::Na, "—", NO_DATA, "");
    };
    let valor = modes.iter().map(mode_text).collect::<Vec<_>>().join(" · ");
    if !modes.iter().any(|m| m.permanent_id == 0) {
        return check(
            id,
            t,
            Estado::Fail,
            valor,
            "No hay interruptor de armado.",
            "Revísalos en la pestaña Modos del Configurator.",
        );
    }
    if let Some(ids) = &r.box_ids {
        if !ids.is_empty() && modes.iter().any(|m| !ids.contains(&m.permanent_id)) {
            return check(
                id,
                t,
                Estado::Warn,
                valor,
                "Algún modo configurado no aparece en la lista de modos de la placa.",
                "Revísalos en la pestaña Modos del Configurator.",
            );
        }
    }
    if other_board(r, p) {
        return check(id, t, Estado::Na, valor, OTHER_BOARD, "");
    }
    let mut got = modes.clone();
    let mut want = p.modes.to_vec();
    got.sort_by_key(|m| (m.permanent_id, m.aux, m.start_us));
    want.sort_by_key(|m| (m.permanent_id, m.aux, m.start_us));
    if got != want {
        return check(
            id,
            t,
            Estado::Warn,
            valor,
            "Rangos distintos de los del perfil.",
            "Revísalos en la pestaña Modos del Configurator.",
        );
    }
    check(id, t, Estado::Pass, valor, "Igual que el perfil.", "")
}

fn b21(r: &Reading, p: &Profile) -> Check {
    let (id, t) = ("B21", "Receptor y puertos");
    let (Some(f), Some(rx), Some(serial)) = (r.features, r.rx, &r.serial) else {
        return check(id, t, Estado::Na, "—", NO_DATA, "");
    };
    let ports = serial
        .iter()
        .filter(|s| s.functions != 0)
        .map(|s| {
            let what = serial_fn::labels(s.functions).join("+");
            format!("{} {what}", proto::serial_port_name(s.identifier))
        })
        .collect::<Vec<_>>();
    let valor = format!(
        "{} · RX {} · {}",
        feature::names(f).join(" "),
        if rx.serialrx_provider == proto::SERIALRX_CRSF {
            "CRSF".to_string()
        } else {
            rx.serialrx_provider.to_string()
        },
        ports.join(" · ")
    );
    if f & feature::RX_MSP != 0 {
        return check(
            id,
            t,
            Estado::Fail,
            valor,
            "RX_MSP activo: el receptor ELRS no manda.",
            "Vuelve a poner RX_SERIAL en el Configurator.",
        );
    }
    let has = |id: u8, func: u32| {
        serial
            .iter()
            .any(|s| s.identifier == id && s.functions & func != 0)
    };
    // Comparamos las features sin exigir TELEMETRY apagada: activarla mejora el enlace ELRS.
    let base_features_match = (f & !feature::TELEMETRY) == (p.features & !feature::TELEMETRY);
    let as_profile = base_features_match
        && (f & feature::RX_SERIAL != 0)
        && rx.serialrx_provider == p.serialrx_provider
        && has(p.rx_port, serial_fn::RX_SERIAL)
        && has(proto::SERIAL_PORT_USB_VCP, serial_fn::MSP);
    if !as_profile {
        if other_board(r, p) {
            return check(id, t, Estado::Na, valor, OTHER_BOARD, "");
        }
        return check(
            id,
            t,
            Estado::Warn,
            valor,
            "Configuración distinta de la del perfil.",
            "Revisa Puertos y Configuración en el Configurator.",
        );
    }
    if f & feature::TELEMETRY == 0 {
        return check(
            id,
            t,
            Estado::Warn,
            valor,
            "Como el perfil, pero TELEMETRY está apagada: el dron no devolverá datos por radio.",
            "Para volar con Cometa por ELRS hará falta activarla en el Configurator.",
        );
    }
    check(
        id,
        t,
        Estado::Pass,
        valor,
        "Como el perfil: receptor en UART3 y USB.",
        "",
    )
}

fn b22(r: &Reading, p: &Profile) -> Check {
    let (id, t) = ("B22", "Failsafe");
    let valor = r.failsafe.map(|fs| {
        let name = match fs.procedure {
            0 => "LAND",
            1 => "DROP",
            2 => "GPS RESCUE",
            _ => "?",
        };
        format!("{name} · {:.1} s", fs.delay_ds as f32 / 10.0)
    });
    // The configuration may be correct or even missing. Neither can
    // overrule a failure we have already seen on this board.
    if r.failsafe_test.unresolved().is_some() {
        return check(
            id,
            t,
            Estado::Fail,
            valor.unwrap_or_else(|| "—".into()),
            "La prueba guiada ha fallado.",
            "No vueles: está explicado en la pestaña Failsafe.",
        );
    }
    let (Some(fs), Some(valor)) = (r.failsafe, valor) else {
        return check(id, t, Estado::Na, "—", NO_DATA, "");
    };
    if other_board(r, p) {
        return check(id, t, Estado::Na, valor, OTHER_BOARD, "");
    }
    if fs.procedure == p.failsafe_procedure && fs.delay_ds == p.failsafe_delay_ds {
        if matches!(
            r.failsafe_test.result,
            Some(super::failsafe::FailsafeResult::Inconclusive(_))
        ) {
            return check(
                id,
                t,
                Estado::Warn,
                valor,
                "La configuración coincide, pero la prueba quedó sin concluir.",
                "Repite la prueba en la pestaña Failsafe.",
            );
        }
        return check(
            id,
            t,
            Estado::Pass,
            valor,
            "La configuración de failsafe coincide con el perfil.",
            "",
        );
    }
    check(
        id,
        t,
        Estado::Warn,
        valor,
        "Failsafe distinto del perfil.",
        "Revísalo en la pestaña Failsafe del Configurator.",
    )
}

#[cfg(test)]
pub(crate) mod tests_support {
    use super::*;
    use crate::bench::mock::Scenario;

    /// Lectura completa del escenario, como la montaría el trabajador.
    pub fn reading(s: &Scenario) -> Reading {
        use crate::bench::link::FcLink;
        use crate::bench::mock::MockFc;
        let mut link = FcLink::new(Box::new(MockFc::new(s.clone())));
        let mut r = Reading::default();
        crate::bench::read_static(&mut link, &mut r).unwrap();
        for _ in 0..IMU_MIN_SAMPLES {
            crate::bench::read_live(&mut link, &mut r, 0, 0.0).unwrap();
        }
        crate::bench::read_live(&mut link, &mut r, 0, 0.0).unwrap();
        r
    }
}

#[cfg(test)]
mod tests {
    use super::super::failsafe::FailsafeResult;
    use super::tests_support::reading;
    use super::*;
    use crate::bench::axes::AxisStepOutcome;
    use crate::bench::mock::Scenario;

    fn by_id(checks: &[Check], id: &str) -> Check {
        checks.iter().find(|c| c.id == id).unwrap().clone()
    }

    #[test]
    fn usb_only_on_the_bench_is_all_green_or_not_applicable() {
        let r = reading(&Scenario::usb_only());
        let c = run(&r, &METEOR75_PRO);
        for (id, want) in [
            ("B01", Estado::Pass),
            ("B02", Estado::Pass),
            ("B03", Estado::Warn), // hay 4.5.5
            ("B04", Estado::Pass),
            ("B05", Estado::Pass),
            ("B06", Estado::Pass),
            ("B07", Estado::Pass),
            ("B08", Estado::Pass), // RXLOSS y DSHOT_TELEM son normales
            ("B09", Estado::Pass),
            ("B10", Estado::Pass),
            ("B11", Estado::Pass),
            ("B12", Estado::Pass),
            ("B13", Estado::Na), // test guiado sin iniciar
            ("B14", Estado::Na), // sin emisora
            ("B15", Estado::Na), // sin emisora
            ("B16", Estado::Na), // sin batería
            ("B17", Estado::Na),
            ("B18", Estado::Na),
            ("B19", Estado::Pass),
            ("B20", Estado::Pass),
            ("B21", Estado::Warn), // TELEMETRY apagada, como en el backup
            ("B22", Estado::Pass),
        ] {
            assert_eq!(by_id(&c, id).estado, want, "{id}: {:?}", by_id(&c, id));
        }
        assert_eq!(by_id(&c, "B08").valor, "RXLOSS DSHOT_TELEM");
        assert_eq!(by_id(&c, "B16").valor, "0.69 V");
        assert_eq!(overall(&c), Estado::Warn);
    }

    /// Any valid Betaflight board other than the Meteor75 is not a failure.
    #[test]
    fn another_betaflight_board_never_fails_the_profile_checks() {
        let mut r = reading(&Scenario::usb_only());
        r.board.as_mut().unwrap().board_id = "S405".into();
        r.board.as_mut().unwrap().board_name = "OTHERFC".into();
        r.version = Some((4, 4, 2));
        r.failsafe.as_mut().unwrap().procedure = 0;
        r.modes = Some(Vec::new());
        r.modes.as_mut().unwrap().push(ModeRange {
            permanent_id: 0,
            aux: 3,
            start_us: 1700,
            end_us: 2100,
        });
        let c = run(&r, &METEOR75_PRO);
        assert_eq!(by_id(&c, "B04").estado, Estado::Warn);
        for id in ["B02", "B20", "B22"] {
            assert_eq!(
                by_id(&c, id).estado,
                Estado::Na,
                "{id}: {:?}",
                by_id(&c, id)
            );
        }
        assert!(c.iter().all(|x| x.estado != Estado::Fail), "{c:?}");
        // The Meteor itself still flags the same differences.
        let mut m = reading(&Scenario::usb_only());
        m.failsafe.as_mut().unwrap().procedure = 0;
        assert_eq!(by_id(&run(&m, &METEOR75_PRO), "B22").estado, Estado::Warn);
    }

    #[test]
    fn with_battery_the_escs_answer() {
        let mut r = reading(&Scenario::with_battery());
        let c = run(&r, &METEOR75_PRO);
        assert_eq!(by_id(&c, "B16").estado, Estado::Pass);
        assert_eq!(by_id(&c, "B16").valor, "1S · 4.15 V/celda");
        assert_eq!(by_id(&c, "B17").estado, Estado::Pass);
        assert_eq!(by_id(&c, "B18").estado, Estado::Pass);
        assert_eq!(by_id(&c, "B18").valor, "4/4 ESC");
        // Three answering ESCs cannot be a pass even when DSHOT_TELEM is quiet.
        let mut partial = reading(&Scenario::with_battery());
        partial.motors.as_mut().unwrap()[3].invalid_centi_pct = 10_000;
        assert_eq!(b18(&partial).estado, Estado::Warn);
        assert_eq!(b18(&partial).valor, "3/4 ESC");
        // Batería puesta y DSHOT_TELEM que no se va: aviso a los 5 s, fallo a los 15 s.
        r.status.as_mut().unwrap().arming_flags |= 1 << 20;
        r.age_flags(6.0);
        assert_eq!(b18(&r).estado, Estado::Warn);
        assert_eq!(flag_verdict("DSHOT_TELEM", &r).0, Estado::Warn);
        r.age_flags(10.0);
        assert_eq!(b18(&r).estado, Estado::Fail);
        assert_eq!(b08(&r).estado, Estado::Fail);
    }

    #[test]
    fn a_cli_left_open_is_a_warning() {
        let r = reading(&Scenario::cli_open());
        assert_eq!(r.flags(), ["RXLOSS", "CLI", "DSHOT_TELEM"]);
        assert_eq!(flag_verdict("CLI", &r).0, Estado::Warn);
        assert_eq!(b08(&r).estado, Estado::Warn);
    }

    #[test]
    fn armed_is_a_failure() {
        let r = reading(&Scenario::armed());
        let c = b08(&r);
        assert_eq!(c.estado, Estado::Fail);
        assert!(c.valor.starts_with("ARMED"));
    }

    #[test]
    fn unknown_api_1_49_reads_the_new_flags() {
        let r = reading(&Scenario::api_149());
        assert_eq!(r.flags(), ["RXLOSS", "DSHOT_TELEM", "ARMSWITCH"]);
        let c = run(&r, &METEOR75_PRO);
        assert_eq!(by_id(&c, "B01").estado, Estado::Pass);
        assert_eq!(by_id(&c, "B02").estado, Estado::Warn);
        assert_eq!(by_id(&c, "B02").valor, "2026.12.2");
        assert_eq!(by_id(&c, "B03").estado, Estado::Pass);
        assert_eq!(by_id(&c, "B07").valor, "48 °C");
        let mut r = r;
        r.api = Some((1, 50));
        assert_eq!(b01(&r).estado, Estado::Warn);
    }

    #[test]
    fn imu_thresholds_are_in_lsb() {
        let mut r = Reading::default();
        // 0,5 °/s de ruido = 8 LSB: con umbrales en LSB habría salido WARN.
        for i in 0..IMU_MIN_SAMPLES {
            let n = if i % 2 == 0 { 8 } else { -8 };
            r.push_imu(RawImu {
                acc: [0, 0, 2048],
                gyro: [n, -n, n],
                mag: [0; 3],
            });
        }
        assert_eq!(b10(&r).estado, Estado::Pass);
        assert_eq!(b11(&r).estado, Estado::Pass);
        // 12 °/s (≈197 LSB): se está moviendo de verdad.
        r.push_imu(RawImu {
            acc: [0, 0, 2048],
            gyro: [197, 0, 0],
            mag: [0; 3],
        });
        assert_eq!(b11(&r).estado, Estado::Fail);
        // 0,9 G: fuera de tolerancia.
        let mut r = Reading::default();
        for _ in 0..IMU_MIN_SAMPLES {
            r.push_imu(RawImu {
                acc: [0, 0, 1843],
                gyro: [0; 3],
                mag: [0; 3],
            });
        }
        assert_eq!(b10(&r).estado, Estado::Fail);
        assert_eq!(b10(&Reading::default()).estado, Estado::Na);
    }

    #[test]
    fn level_flags_small_offsets_and_rejects_an_invalid_reference() {
        let mut r = reading(&Scenario::usb_only());
        for (roll, pitch, expected) in [
            (0.9, -0.9, Estado::Pass),
            (-1., 0., Estado::Warn),
            (0., 1., Estado::Warn),
            (2., -1., Estado::Warn),
            (0., f32::NAN, Estado::Na),
        ] {
            r.attitude = Some(Attitude {
                roll_deg: roll,
                pitch_deg: pitch,
                yaw_deg: 0.,
            });
            assert_eq!(b12(&r).estado, expected);
        }
        r.attitude = Some(Attitude::default());
        r.board.as_mut().unwrap().config_problems = Some(1);
        assert_eq!(b09(&r).estado, Estado::Fail);
        assert_eq!(b12(&r).estado, Estado::Na);
    }

    #[test]
    fn level_battery_and_config_rules() {
        let mut r = reading(&Scenario::usb_only());
        r.attitude = Some(Attitude {
            roll_deg: 5.0,
            pitch_deg: 0.0,
            yaw_deg: 0.0,
        });
        assert_eq!(b12(&r).estado, Estado::Warn);
        r.attitude.as_mut().unwrap().roll_deg = 12.0;
        assert_eq!(b12(&r).estado, Estado::Fail);

        let mut b = r.battery.unwrap();
        (b.cells, b.state) = (1, 0);
        b.vbat_v = 3.5;
        r.battery = Some(b);
        assert_eq!(b16(&r, &METEOR75_PRO).estado, Estado::Warn);
        r.battery.as_mut().unwrap().vbat_v = 4.5;
        assert_eq!(b16(&r, &METEOR75_PRO).estado, Estado::Fail);

        r.features = Some(r.features.unwrap() | feature::RX_MSP);
        assert_eq!(b21(&r, &METEOR75_PRO).estado, Estado::Fail);
        r.features = Some(METEOR75_PRO.features | feature::TELEMETRY);
        assert_eq!(
            b21(&r, &METEOR75_PRO).estado,
            Estado::Pass,
            "activar TELEMETRY sobre el perfil pasa a PASS"
        );
        r.features = Some(METEOR75_PRO.features | feature::GPS);
        assert_eq!(
            b21(&r, &METEOR75_PRO).estado,
            Estado::Warn,
            "features distintas del perfil"
        );

        r.modes.as_mut().unwrap().retain(|m| m.permanent_id != 0);
        assert_eq!(b20(&r, &METEOR75_PRO).estado, Estado::Fail);
        r.modes = Some(vec![mode(0, 0, 1800, 2100)]);
        assert_eq!(b20(&r, &METEOR75_PRO).estado, Estado::Warn);

        r.failsafe.as_mut().unwrap().delay_ds = 20;
        assert_eq!(b22(&r, &METEOR75_PRO).estado, Estado::Warn);

        let capacity = r.flash.unwrap().total_bytes;
        r.flash.as_mut().unwrap().used_bytes = capacity / 2;
        assert_eq!(b19(&r).estado, Estado::Pass);
        r.flash.as_mut().unwrap().used_bytes = capacity / 4 * 3;
        assert_eq!(b19(&r).estado, Estado::Warn);
        r.flash.as_mut().unwrap().used_bytes = capacity;
        assert_eq!(b19(&r).estado, Estado::Warn);
        r.flash.as_mut().unwrap().ready = false;
        assert_eq!(b19(&r).estado, Estado::Fail);
    }

    #[test]
    fn every_flag_has_a_verdict_and_calib_must_end() {
        let mut r = reading(&Scenario::usb_only());
        for name in proto::arming_flag_names(30, (1, 49)) {
            assert!(!flag_verdict(&name, &r).1.is_empty(), "{name}");
        }
        r.status.as_mut().unwrap().arming_flags |= 1 << 12; // CALIB
        r.age_flags(1.0);
        assert_eq!(flag_verdict("CALIB", &r).0, Estado::Pass);
        r.age_flags(10.0);
        assert_eq!(flag_verdict("CALIB", &r).0, Estado::Fail);
        assert_eq!(b11(&r).estado, Estado::Fail);
    }

    #[test]
    fn msp_rc_uses_internal_axis_order_and_accumulates_slow_movement() {
        let mut r = reading(&Scenario::usb_only());
        r.status.as_mut().unwrap().arming_flags &= !(1 << 2);
        for (values, expected) in [
            (
                [1500, 1500, 1500, 1000],
                "R 1500 · P 1500 · T 1000 · Y 1500",
            ),
            (
                [1510, 1470, 1640, 1030],
                "R 1510 · P 1470 · T 1030 · Y 1640",
            ),
            (
                [1320, 1840, 1020, 1990],
                "R 1320 · P 1840 · T 1990 · Y 1020",
            ),
        ] {
            for (dt, state) in [(0.1, Estado::Pass), (5.5, Estado::Warn)] {
                r.push_rc(values.to_vec(), dt);
                assert_eq!(b14(&r).valor, expected);
                assert_eq!(b14(&r).estado, state);
            }
        }
        for i in 0..=6 {
            r.push_rc(vec![1500 + i, 1500, 1500, 1000], 1.0);
            assert_eq!(b14(&r).estado, Estado::Pass);
        }
    }

    #[test]
    fn rc_elrs_axes_and_offline_firmware_rules() {
        let mut r = reading(&Scenario::usb_only());
        // Sin emisora (RXLOSS activo): B14 y B15 son N/A, no fallo.
        assert_eq!(b14(&r).estado, Estado::Na);
        assert_eq!(b14(&r).valor, "Sin emisora · no aplica");
        assert_eq!(b15(&r).estado, Estado::Na);
        assert_eq!(b15(&r).valor, "Sin emisora · no aplica");

        // Con emisora enlazada (sin RXLOSS) y RSSI bueno.
        r.status.as_mut().unwrap().arming_flags &= !(1 << 2);
        r.analog.as_mut().unwrap().rssi = 620;
        r.push_rc(vec![1500, 1500, 1500, 1000, 1000, 1000], 0.1);
        assert_eq!(b14(&r).estado, Estado::Pass);
        assert_eq!(b15(&r).estado, Estado::Pass);

        // Congelado 5 s con RXLOSS ausente -> WARN.
        r.push_rc(vec![1500, 1500, 1500, 1000, 1000, 1000], 5.5);
        assert_eq!(b14(&r).estado, Estado::Warn);
        // Al mover un stick vuelve a PASS.
        r.push_rc(vec![1520, 1500, 1500, 1000, 1000, 1000], 0.1);
        assert_eq!(b14(&r).estado, Estado::Pass);

        // RSSI muy bajo -> WARN.
        r.analog.as_mut().unwrap().rssi = 80;
        assert_eq!(b15(&r).estado, Estado::Warn);

        // B13: test guiado de ejes completo -> PASS.
        r.axis_test.start(Attitude::default());
        assert_eq!(b13(&r).estado, Estado::Na);
        for [roll_deg, pitch_deg, yaw_deg] in [
            [25.0, 0.0, 0.0],
            [0.0; 3],
            [-25.0, 0.0, 0.0],
            [0.0, 25.0, 0.0],
            [0.0, -25.0, 0.0],
            [0.0, 0.0, 30.0],
            [0.0, 0.0, 330.0],
        ] {
            let pose = Attitude {
                roll_deg,
                pitch_deg,
                yaw_deg,
            };
            (0..16).for_each(|_| r.axis_test.update(Attitude::default(), 0.04));
            (0..16).for_each(|_| r.axis_test.update(pose, 0.04));
        }
        assert_eq!(b13(&r).estado, Estado::Pass);
        assert_eq!(b13(&r).valor, "6/6");
        // A movement nobody made says nothing about the board.
        r.axis_test.outcomes[3] = AxisStepOutcome::NotMoved;
        assert_eq!(b13(&r).estado, Estado::Na);

        // B03 offline -> N/A limpio.
        r.firmware_check = FirmwareCheckState::Offline;
        let fw = b03(&r);
        assert_eq!(fw.estado, Estado::Na);
        assert_eq!(fw.valor, "No comprobado (sin conexión)");
    }

    /// A battery, and four seconds of a linked transmitter with its sticks let go.
    fn with_radio(throttle: u16) -> Reading {
        let mut r = reading(&Scenario::with_battery().with_radio(throttle));
        for i in 0..40 {
            // The aileron never sits quite still, or B14 would call it frozen.
            r.push_rc(vec![1500 + i % 2 * 6, 1500, 1500, throttle], 0.1);
            r.push_status(r.status.clone());
        }
        r
    }

    #[test]
    fn channels_are_judged_by_what_the_sticks_do() {
        let r = with_radio(988);
        assert_eq!(b14(&r).estado, Estado::Pass, "{:?}", b14(&r));
        // The limits it applies are the ones it names.
        for (us, estado) in [
            (884, Estado::Warn),
            (885, Estado::Pass),
            (2115, Estado::Pass),
            (2116, Estado::Warn),
        ] {
            let mut r = r.clone();
            r.push_rc(vec![1500, us, 1500, 988], 0.1);
            assert_eq!(b14(&r).estado, estado, "{us}");
            let named = b14(&r).explicacion.contains("885–2115");
            assert_eq!(named, estado == Estado::Warn, "{us}");
        }
        // A stick that does not come back to the centre.
        let mut r = r;
        for _ in 0..40 {
            r.push_rc(vec![1540, 1500, 1500, 988], 0.1);
            r.push_status(r.status.clone());
        }
        assert_eq!(b14(&r).estado, Estado::Warn);
        assert!(b14(&r).accion.contains("Receptor"));
    }

    #[test]
    fn the_receiver_figure_never_passes_for_link_quality() {
        let r = with_radio(988);
        let c = b15(&r);
        assert_eq!((c.estado, c.valor.as_str()), (Estado::Pass, "RSSI 700"));
        assert!(c.explicacion.contains("LQ"), "{}", c.explicacion);
        // Without the figure, or without channels, there is nothing to say.
        let no_figure = Reading {
            analog: None,
            ..r.clone()
        };
        let no_channels = Reading { rc: None, ..r };
        for r in [no_figure, no_channels] {
            assert_eq!(b15(&r).estado, Estado::Na);
        }
    }

    /// Every way of not knowing how the battery is, and what each one says.
    #[test]
    fn a_battery_that_is_old_missing_or_unmeasured_is_never_judged() {
        let good = reading(&Scenario::with_battery());
        let mut old = good.clone();
        old.power_age_s = 5.1;
        let mut never = good.clone();
        never.battery = None;
        let mut starting = good.clone();
        starting.battery.as_mut().unwrap().state = 4;
        // Between two of its tasks the board gives the cells of one battery and
        // the state of none.
        let mut landing = good.clone();
        landing.battery.as_mut().unwrap().state = 3;
        let mut blind = reading(&Scenario::usb_only());
        blind.battery_config.as_mut().unwrap().voltage_source = 0;
        for (r, says) in [
            (old, "recientes"),
            (never, "Sin datos"),
            (starting, "midiendo"),
            (landing, "midiendo"),
            (blind, "no mide la tensión"),
            (reading(&Scenario::usb_only()), "solo USB"),
        ] {
            for c in [b16(&r, &METEOR75_PRO), b17(&r), b18(&r)] {
                assert_eq!(c.estado, Estado::Na, "{says}: {c:?}");
                assert!(c.explicacion.contains(says), "{says}: {c:?}");
            }
            // Nor is a figure made up for it.
            let unread = ["Sin datos", "no mide la tensión"].contains(&says);
            assert_eq!(b16(&r, &METEOR75_PRO).valor == "—", unread, "{says}");
        }
    }

    #[test]
    fn the_battery_is_as_well_as_the_board_and_its_voltage_say() {
        let of = |volts: f32, cells: u8, state: u8| {
            let mut r = reading(&Scenario::with_battery());
            let b = r.battery.as_mut().unwrap();
            (b.vbat_v, b.cells, b.state) = (volts, cells, state);
            b16(&r, &METEOR75_PRO)
        };
        assert_eq!(of(4.15, 1, 0).explicacion, "Batería cargada.");
        let half = of(3.85, 1, 0);
        assert_eq!(half.estado, Estado::Pass);
        assert!(!half.explicacion.contains("cargada"), "{half:?}");
        // The alarms of the board rule over a voltage that looks good.
        assert_eq!(of(4.15, 1, 1).estado, Estado::Warn);
        assert_eq!(of(4.15, 1, 2).estado, Estado::Fail);
        assert_eq!(of(3.6, 1, 0).estado, Estado::Warn);
        assert_eq!(of(3.2, 1, 0).estado, Estado::Fail);
        // Two full cells are not a battery for this aircraft.
        assert_eq!(of(8.3, 2, 0).estado, Estado::Warn);
    }

    #[test]
    fn a_current_nobody_measures_at_rest_never_passes() {
        let good = reading(&Scenario::with_battery());
        assert_eq!(b17(&good).estado, Estado::Pass);
        let with = |change: fn(&mut Reading)| {
            let mut r = good.clone();
            change(&mut r);
            b17(&r).estado
        };
        let amps = |r: &mut Reading, amps| r.analog.as_mut().unwrap().amps = amps;
        // Estimated from the throttle, or no meter at all.
        assert_eq!(
            with(|r| r.battery_config.as_mut().unwrap().current_source = 2),
            Estado::Na
        );
        assert_eq!(
            with(|r| r.battery_config.as_mut().unwrap().current_source = 0),
            Estado::Na
        );
        assert_eq!(with(|r| r.battery_config = None), Estado::Na);
        assert_eq!(with(|r| r.analog = None), Estado::Na);
        // Armed, or nobody knows: that is not at rest.
        assert_eq!(
            with(|r| r.status.as_mut().unwrap().mode_flags = 1),
            Estado::Na
        );
        assert_eq!(with(|r| r.status = None), Estado::Na);
        for (value, estado) in [
            (-0.4, Estado::Na),
            (0.0, Estado::Na),
            (0.12, Estado::Pass),
            (0.3, Estado::Warn),
        ] {
            let mut r = good.clone();
            amps(&mut r, value);
            assert_eq!(b17(&r).estado, estado, "{value} A");
        }
    }

    /// `invalidPct = 0` is also what a board with bidirectional DShot off says.
    #[test]
    fn escs_need_a_sign_of_life_to_pass() {
        let mut mute = reading(&Scenario::with_battery());
        for m in mute.motors.as_mut().unwrap() {
            (m.temp_c, m.rpm, m.invalid_centi_pct) = (0, 0, 0);
        }
        assert_eq!(b18(&mute).estado, Estado::Na, "{:?}", b18(&mute));

        // The flag was on and went off: every ESC has answered (`dshot.c`).
        let mut seen = mute.clone();
        seen.status.as_mut().unwrap().arming_flags |= 1 << 20;
        seen.age_flags(0.1);
        seen.status.as_mut().unwrap().arming_flags &= !(1 << 20);
        seen.age_flags(0.1);
        assert_eq!(b18(&seen).valor, "4/4 ESC");
        assert_eq!(b18(&seen).estado, Estado::Pass);

        // Some frames lost: the others arrived.
        let mut lossy = mute.clone();
        lossy.motors.as_mut().unwrap()[2].invalid_centi_pct = 40;
        assert_eq!(b18(&lossy).estado, Estado::Pass);

        // Only one of them says anything.
        let mut one = mute.clone();
        one.motors.as_mut().unwrap()[0].temp_c = 29;
        assert_eq!(b18(&one).valor, "1/4 ESC");
        assert_eq!(b18(&one).estado, Estado::Warn);

        for motors in [None, Some(Vec::new())] {
            let none = Reading {
                motors,
                ..mute.clone()
            };
            assert_eq!(b18(&none).estado, Estado::Na);
        }
    }

    #[test]
    fn a_failed_guided_check_outranks_a_good_configuration() {
        use crate::bench::failsafe::FailsafeWhy;
        let mut r = reading(&Scenario::usb_only());
        for (result, estado) in [
            (FailsafeResult::Passed, Estado::Pass),
            (
                FailsafeResult::Inconclusive(FailsafeWhy::NoLoss),
                Estado::Warn,
            ),
            (
                FailsafeResult::Failed(FailsafeWhy::ThrottleUp),
                Estado::Fail,
            ),
        ] {
            r.failsafe_test.result = Some(result);
            assert_eq!(b22(&r, &METEOR75_PRO).estado, estado, "{result:?}");
        }
    }

    #[test]
    fn what_the_board_does_not_answer_is_never_all_in_order() {
        // A board with nothing to complain about.
        let mut r = reading(&Scenario::usb_only());
        r.version = Some((26, 12, 2));
        r.api = Some((1, 49));
        r.features = Some(METEOR75_PRO.features | feature::TELEMETRY);
        let mut profile = METEOR75_PRO;
        profile.firmware = (26, 12, 2);
        let verdict = |r: &Reading| overall(&run(r, &profile));
        assert_eq!(verdict(&r), Estado::Pass, "{:?}", run(&r, &profile));

        let silent: [fn(&mut Reading); 8] = [
            |r| r.status = None,
            |r| r.attitude = None,
            |r| r.imu_window.clear(),
            |r| r.flash = None,
            |r| r.modes = None,
            |r| r.serial = None,
            |r| r.failsafe = None,
            |r| r.power_age_s = 9.0,
        ];
        for (i, forget) in silent.iter().enumerate() {
            let mut r = r.clone();
            forget(&mut r);
            assert_eq!(verdict(&r), Estado::Na, "{i}");
        }
        assert_eq!(overall(&[]), Estado::Na);
    }

    #[test]
    fn what_stops_answering_does_not_stay_on_screen() {
        let mut r = with_radio(988);
        (r.rc_age_s, r.imu_age_s) = (1.9, 1.9);
        r.drop_stale();
        assert!(r.rc.is_some() && r.imu.is_some());
        (r.rc_age_s, r.imu_age_s) = (2.1, 2.1);
        r.drop_stale();
        assert!(r.rc.is_none() && r.imu.is_none() && r.imu_window.is_empty());
        for c in [b10(&r), b11(&r), b14(&r), b15(&r)] {
            assert_eq!(c.estado, Estado::Na, "{c:?}");
        }
    }
}
