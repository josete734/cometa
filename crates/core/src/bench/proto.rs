//! Decodificadores puros (sin E/S) de las respuestas MSP de lectura.
//!
//! Escritos a partir de `betaflight/betaflight@4.5.3`, `src/main/msp/msp.c`
//! (las líneas citadas son de esa etiqueta) y `msp_protocol.h`. No se fían del
//! mock antiguo (`drivers/betaflight_mock.rs`), cuyo `MSP_STATUS` está torcido.
//! Todo campo añadido en versiones recientes de la API es opcional: si la
//! respuesta es más corta, el campo queda en `None` en vez de fallar.

use serde::Serialize;

/// Códigos MSP de lectura que usa el banco (`msp_protocol.h` 4.5.3).
pub mod cmd {
    pub const API_VERSION: u16 = 1;
    pub const FC_VARIANT: u16 = 2;
    pub const FC_VERSION: u16 = 3;
    pub const BOARD_INFO: u16 = 4;
    pub const BUILD_INFO: u16 = 5;
    pub const NAME: u16 = 10;
    pub const BATTERY_CONFIG: u16 = 32;
    pub const MODE_RANGES: u16 = 34;
    pub const FEATURE_CONFIG: u16 = 36;
    pub const RX_CONFIG: u16 = 44;
    pub const CF_SERIAL_CONFIG: u16 = 54;
    pub const ARMING_CONFIG: u16 = 61;
    pub const DATAFLASH_SUMMARY: u16 = 70;
    /// Lectura de bloques de la caja negra (solo MSP v2, `compress = 0`).
    pub const DATAFLASH_READ: u16 = 71;
    pub const FAILSAFE_CONFIG: u16 = 75;
    pub const SENSOR_CONFIG: u16 = 96;
    pub const STATUS: u16 = 101;
    pub const RAW_IMU: u16 = 102;
    pub const MOTOR: u16 = 104;
    pub const RC: u16 = 105;
    pub const ATTITUDE: u16 = 108;
    pub const ALTITUDE: u16 = 109;
    pub const ANALOG: u16 = 110;
    pub const BOXNAMES: u16 = 116;
    pub const BOXIDS: u16 = 119;
    pub const SENSOR_ALIGNMENT: u16 = 126;
    pub const BATTERY_STATE: u16 = 130;
    pub const MOTOR_TELEMETRY: u16 = 139;
    pub const STATUS_EX: u16 = 150;
    pub const UID: u16 = 160;
    /// `msp_protocol_v2_common.h`: configuración serie con máscara de 32 bits.
    pub const MSP2_COMMON_SERIAL_CONFIG: u16 = 0x1009;
    /// Trama OSD que el FC empuja sin pedirla (`osd_displayport_device = MSP`).
    pub const DISPLAYPORT: u16 = 182;
}

/// LSB por °/s del giróscopo en `MSP_RAW_IMU`: `gyroRateDps()` devuelve
/// `gyroADCf / scale` con `scale = 2000/32768` (BMI270 a 2000 dps), es decir
/// LSB crudos (`gyro_init.c:737-739`, verificación adversarial del anexo C).
pub const GYRO_LSB_PER_DPS: f32 = 32768.0 / 2000.0;
/// LSB por G del acelerómetro (`acc_1G = 512 * 4` en el BMI270).
pub const ACC_LSB_PER_G: f32 = 2048.0;

/// Lector de un payload little-endian que no entra en pánico al acabarse.
struct Rd<'a>(&'a [u8]);

impl<'a> Rd<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if self.0.len() < n {
            return None;
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Some(a)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }
    fn u16(&mut self) -> Option<u16> {
        self.take(2).map(|b| u16::from_le_bytes([b[0], b[1]]))
    }
    fn i16(&mut self) -> Option<i16> {
        self.u16().map(|v| v as i16)
    }
    fn u32(&mut self) -> Option<u32> {
        self.take(4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn text(&mut self, n: usize) -> Option<String> {
        self.take(n).map(|b| {
            String::from_utf8_lossy(b)
                .trim_end_matches('\0')
                .trim()
                .to_string()
        })
    }
    /// Cadena precedida de su longitud en un `u8`.
    fn pstr(&mut self) -> Option<String> {
        let n = self.u8()? as usize;
        self.text(n)
    }
}

/// `MSP_API_VERSION` (`msp.c:626-630`): protocolo, mayor, menor.
pub fn api_version(d: &[u8]) -> Option<(u8, u8)> {
    let mut r = Rd(d);
    let _proto = r.u8()?;
    Some((r.u8()?, r.u8()?))
}

/// `MSP_FC_VARIANT` (`msp.c:632-634`): 4 bytes ASCII, «BTFL» en Betaflight.
pub fn fc_variant(d: &[u8]) -> Option<String> {
    Rd(d).text(4)
}

/// `MSP_FC_VERSION` (`msp.c:636-640`).
pub fn fc_version(d: &[u8]) -> Option<(u8, u8, u8)> {
    let mut r = Rd(d);
    Some((r.u8()?, r.u8()?, r.u8()?))
}

/// «4.5.3» o, con CalVer (byte mayor = año − 2000), «2026.12.2».
pub fn version_text((a, b, c): (u8, u8, u8)) -> String {
    match a {
        0..=9 => format!("{a}.{b}.{c}"),
        _ => format!("{}.{b}.{c}", 2000 + a as u16),
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct BoardInfo {
    /// Identificador corto de 4 letras («SG47»).
    pub board_id: String,
    pub hardware_revision: u16,
    /// Bit 0 VCP, 1 softserial, 3 bootloader en flash, 6 bind del receptor.
    pub capabilities: u8,
    /// Objetivo de compilación («STM32G47X»).
    pub target: String,
    /// Nombre de placa con `USE_BOARD_INFO` («BETAFPVG473»).
    pub board_name: String,
    pub manufacturer: String,
    pub mcu_type: Option<u8>,
    pub gyro_rate_hz: Option<u16>,
    /// Bit 0: acelerómetro sin calibrar; bit 1: protocolo de motor apagado.
    pub config_problems: Option<u32>,
}

/// `MSP_BOARD_INFO` (`msp.c:642-747`). La firma de 32 bytes se salta sin
/// guardarla: identifica la unidad y el repositorio es público.
pub fn board_info(d: &[u8]) -> Option<BoardInfo> {
    let mut r = Rd(d);
    let mut b = BoardInfo {
        board_id: r.text(4)?,
        hardware_revision: r.u16()?,
        ..Default::default()
    };
    let _osd_type = r.u8()?;
    b.capabilities = r.u8()?;
    b.target = r.pstr()?;
    b.board_name = r.pstr().unwrap_or_default();
    b.manufacturer = r.pstr().unwrap_or_default();
    if r.take(32).is_some() {
        b.mcu_type = r.u8();
        let _config_state = r.u8();
        b.gyro_rate_hz = r.u16();
        b.config_problems = r.u32();
    }
    Some(b)
}

/// `MSP_UID` (`msp.c:771-775`): 3 × u32. Solo sirve para sacar un resumen.
pub fn uid(d: &[u8]) -> Option<[u8; 12]> {
    d.get(..12)?.try_into().ok()
}

/// Bits de `sensors` en `MSP_STATUS` (`msp.c:1092`).
pub mod sensor {
    pub const ACC: u16 = 1 << 0;
    pub const BARO: u16 = 1 << 1;
    pub const MAG: u16 = 1 << 2;
    pub const GPS: u16 = 1 << 3;
    pub const RANGEFINDER: u16 = 1 << 4;
    pub const GYRO: u16 = 1 << 5;
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Status {
    pub cycle_us: u16,
    pub i2c_errors: u16,
    pub sensors: u16,
    /// Primeros 32 bits de las casillas de modo activas (bit 0 = ARM).
    pub mode_flags: u32,
    pub pid_profile: u8,
    /// Carga media de la CPU, 0-100 %.
    pub load_pct: u16,
    /// Número de banderas de armado que declara el FC (26 en 4.5.3).
    pub arming_flag_count: u8,
    pub arming_flags: u32,
    pub reboot_required: bool,
    /// Temperatura del núcleo (API ≥ 1.46).
    pub cpu_temp_c: Option<u16>,
}

impl Status {
    /// El bit 0 de las casillas de modo es ARM (`boxes[]` de `msp_box.c`).
    pub fn armed(&self) -> bool {
        self.mode_flags & 1 != 0
    }
}

/// `MSP_STATUS_EX` y `MSP_STATUS` (`msp.c:1080-1129`): las banderas de modo
/// empiezan en el byte 6 (el driver de vuelo las leía en el 8). Los dos
/// comandos solo difieren en el significado de los 2 bytes tras la carga.
pub fn status(d: &[u8]) -> Option<Status> {
    let mut r = Rd(d);
    let mut s = Status {
        cycle_us: r.u16()?,
        i2c_errors: r.u16()?,
        sensors: r.u16()?,
        mode_flags: r.u32()?,
        pid_profile: r.u8()?,
        load_pct: r.u16()?,
        ..Default::default()
    };
    let _ex_or_gyro_cycle = r.u16()?;
    let extra = (r.u8()? & 0x0F) as usize;
    r.take(extra)?;
    // Every Betaflight declares how many it has. Without them the reply says
    // nothing, and an all-zero one would pass for disarmed and linked.
    s.arming_flag_count = r.u8().filter(|n| (1..=32).contains(n))?;
    s.arming_flags = r.u32()?;
    s.reboot_required = r.u8().is_some_and(|c| c & 1 != 0);
    s.cpu_temp_c = r.u16();
    Some(s)
}

/// Nombres de las banderas de armado (`runtime_config.c`), por número de
/// banderas y versión de API. En 4.5.3 (API 1.46) son 26 y ARMSWITCH es el
/// bit 25; desde la API 1.47 se insertan CRASHFLIP, ALTHOLD y POSHOLD, y en la
/// 1.48 AUTOPILOT (2026.12.2: 30 banderas, ARMSWITCH en el 29). El último bit
/// es siempre ARMSWITCH; lo que no se conozca se llama `BIT_n`.
pub fn arming_flag_names(count: u8, api: (u8, u8)) -> Vec<String> {
    const BASE: [&str; 25] = [
        "NOGYRO",
        "FAILSAFE",
        "RXLOSS",
        "NOT_DISARMED",
        "BOXFAILSAFE",
        "RUNAWAY",
        "CRASH",
        "THROTTLE",
        "ANGLE",
        "BOOTGRACE",
        "NOPREARM",
        "LOAD",
        "CALIB",
        "CLI",
        "CMS",
        "BST",
        "MSP",
        "PARALYZE",
        "GPS",
        "RESC",
        "DSHOT_TELEM",
        "REBOOT_REQD",
        "DSHOT_BBANG",
        "NO_ACC_CAL",
        "MOTOR_PROTO",
    ];
    let count = (count as usize).clamp(1, 32);
    let mut names: Vec<String> = BASE.iter().map(|s| s.to_string()).collect();
    if api >= (1, 47) {
        names.extend(["CRASHFLIP", "ALTHOLD", "POSHOLD"].map(String::from));
    }
    if api >= (1, 48) {
        names.push("AUTOPILOT".into());
    }
    names.truncate(count - 1);
    while names.len() < count - 1 {
        names.push(format!("BIT_{}", names.len()));
    }
    names.push("ARMSWITCH".into());
    names
}

/// Banderas activas por nombre, en orden de bit.
pub fn active_flags(flags: u32, count: u8, api: (u8, u8)) -> Vec<String> {
    arming_flag_names(count, api)
        .into_iter()
        .enumerate()
        .filter(|(i, _)| flags & (1 << i) != 0)
        .map(|(_, n)| n)
        .collect()
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct RawImu {
    /// LSB; 1 G = [`ACC_LSB_PER_G`].
    pub acc: [i16; 3],
    /// LSB crudos; °/s = valor / [`GYRO_LSB_PER_DPS`].
    pub gyro: [i16; 3],
    pub mag: [i16; 3],
}

impl RawImu {
    pub fn acc_g(&self) -> [f32; 3] {
        self.acc.map(|v| v as f32 / ACC_LSB_PER_G)
    }
    pub fn gyro_dps(&self) -> [f32; 3] {
        self.gyro.map(|v| v as f32 / GYRO_LSB_PER_DPS)
    }
}

/// `MSP_RAW_IMU` (`msp.c:1131-1152`).
pub fn raw_imu(d: &[u8]) -> Option<RawImu> {
    let mut r = Rd(d);
    let mut v = [0i16; 9];
    for x in &mut v {
        *x = r.i16()?;
    }
    Some(RawImu {
        acc: [v[0], v[1], v[2]],
        gyro: [v[3], v[4], v[5]],
        mag: [v[6], v[7], v[8]],
    })
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Attitude {
    pub roll_deg: f32,
    pub pitch_deg: f32,
    pub yaw_deg: f32,
}

/// `MSP_ATTITUDE` (`msp.c:1324-1328`): roll y pitch en décimas de grado, yaw en grados.
/// El cabeceo se niega: Betaflight lo da positivo con el morro abajo.
pub fn attitude(d: &[u8]) -> Option<Attitude> {
    let mut r = Rd(d);
    Some(Attitude {
        roll_deg: r.i16()? as f32 / 10.0,
        // Betaflight reports positive pitch as nose DOWN; the app uses nose up.
        pitch_deg: -(r.i16()? as f32) / 10.0,
        yaw_deg: r.i16()? as f32,
    })
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Analog {
    /// Tensión en voltios (el `u16` final, en 0,01 V).
    pub vbat_v: f32,
    pub mah_drawn: u16,
    /// 0-1023.
    pub rssi: u16,
    pub amps: f32,
}

/// `MSP_ANALOG` (`msp.c:757-763`): el primer byte es la tensión legada en
/// 0,1 V; la buena es el `u16` final en 0,01 V.
pub fn analog(d: &[u8]) -> Option<Analog> {
    let mut r = Rd(d);
    let _legacy_dv = r.u8()?;
    let mah_drawn = r.u16()?;
    let rssi = r.u16()?;
    let amps = r.i16()? as f32 / 100.0;
    let vbat_v = r.u16()? as f32 / 100.0;
    Some(Analog {
        vbat_v,
        mah_drawn,
        rssi,
        amps,
    })
}

/// What the board thinks of the battery (`battery.h`). 3 is "not there".
pub const BATTERY_OK: u8 = 0;
pub const BATTERY_CRITICAL: u8 = 2;
pub const BATTERY_NOT_PRESENT: u8 = 3;
pub const BATTERY_INIT: u8 = 4;

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct BatteryState {
    /// 0 = no hay batería.
    pub cells: u8,
    pub capacity_mah: u16,
    pub mah_drawn: u16,
    pub amps: f32,
    /// 0 OK, 1 aviso, 2 crítica, 3 no presente, 4 iniciando (`battery.h`).
    pub state: u8,
    pub vbat_v: f32,
}

/// `MSP_BATTERY_STATE` (`msp.c:789-804`).
pub fn battery_state(d: &[u8]) -> Option<BatteryState> {
    let mut r = Rd(d);
    let cells = r.u8()?;
    let capacity_mah = r.u16()?;
    let _legacy_dv = r.u8()?;
    let mah_drawn = r.u16()?;
    let amps = r.i16()? as f32 / 100.0;
    let state = r.u8()?;
    let vbat_v = r.u16()? as f32 / 100.0;
    Some(BatteryState {
        cells,
        capacity_mah,
        mah_drawn,
        amps,
        state,
        vbat_v,
    })
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct BatteryConfig {
    /// Umbrales por celda en 0,01 V.
    pub min_cell_cv: u16,
    pub max_cell_cv: u16,
    pub warning_cell_cv: u16,
    pub capacity_mah: u16,
    /// What measures each (`voltage.h` and `current.h`): 0 is nothing.
    pub voltage_source: u8,
    pub current_source: u8,
}

impl BatteryConfig {
    /// Without a meter it says 0 V, whatever is plugged in.
    pub fn measures_voltage(&self) -> bool {
        self.voltage_source != 0
    }

    /// The virtual meter (2) works the current out from the throttle.
    pub fn measures_current(&self) -> bool {
        !matches!(self.current_source, 0 | 2)
    }
}

/// `MSP_BATTERY_CONFIG` (`msp.c:898-908`): tres `u8` legados en 0,1 V y,
/// desde la API 1.41, los mismos umbrales en `u16` de 0,01 V al final.
pub fn battery_config(d: &[u8]) -> Option<BatteryConfig> {
    let mut r = Rd(d);
    let legacy = [r.u8()?, r.u8()?, r.u8()?];
    let capacity_mah = r.u16()?;
    let (voltage_source, current_source) = (r.u8()?, r.u8()?);
    let [min, max, warn] = legacy.map(|v| v as u16 * 10);
    Some(BatteryConfig {
        min_cell_cv: r.u16().unwrap_or(min),
        max_cell_cv: r.u16().unwrap_or(max),
        warning_cell_cv: r.u16().unwrap_or(warn),
        capacity_mah,
        voltage_source,
        current_source,
    })
}

/// `MSP_RC` (`msp.c:1318-1322`): un `u16` en µs por canal.
pub fn rc(d: &[u8]) -> Vec<u16> {
    d.as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect()
}

/// `MSP_MOTOR` (`msp.c:1191-1205`): 8 × `u16`; 0 = motor no habilitado.
pub fn motor(d: &[u8]) -> Vec<u16> {
    rc(d)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct MotorTelemetry {
    pub rpm: u32,
    /// Tramas DShot inválidas en centésimas de %, 10000 = ninguna válida.
    pub invalid_centi_pct: u16,
    pub temp_c: u8,
}

/// `MSP_MOTOR_TELEMETRY` (`msp.c:1208-1276`): n.º de motores y 13 bytes por motor.
pub fn motor_telemetry(d: &[u8]) -> Option<Vec<MotorTelemetry>> {
    let mut r = Rd(d);
    let n = r.u8()?;
    (0..n)
        .map(|_| {
            let rpm = r.u32()?;
            let invalid_centi_pct = r.u16()?;
            let temp_c = r.u8()?;
            r.take(6)?; // tensión, corriente y consumo del ESC
            Some(MotorTelemetry {
                rpm,
                invalid_centi_pct,
                temp_c,
            })
        })
        .collect()
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct FlashSummary {
    pub supported: bool,
    pub ready: bool,
    pub sectors: u32,
    pub total_bytes: u32,
    pub used_bytes: u32,
}

impl FlashSummary {
    pub fn used_pct(&self) -> Option<f32> {
        (self.total_bytes > 0).then(|| self.used_bytes as f32 * 100.0 / self.total_bytes as f32)
    }
}

/// `MSP_DATAFLASH_SUMMARY` (`msp.c:492-515`): banderas (1 = lista,
/// 2 = soportada, `msp.c:186-187`), sectores, tamaño y bytes usados.
pub fn dataflash_summary(d: &[u8]) -> Option<FlashSummary> {
    let mut r = Rd(d);
    let flags = r.u8()?;
    Some(FlashSummary {
        ready: flags & 1 != 0,
        supported: flags & 2 != 0,
        sectors: r.u32()?,
        total_bytes: r.u32()?,
        used_bytes: r.u32()?,
    })
}

/// Bloque devuelto por `MSP_DATAFLASH_READ` (cmd 71, `msp.c:523-566`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataflashChunk {
    pub address: u32,
    /// 0 = sin compresión (único modo aceptado por el banco).
    pub compress: u8,
    pub data: Vec<u8>,
}

/// Payload de petición `MSP_DATAFLASH_READ`: dirección (`u32`), tamaño (`u16`)
/// y bandera de compresión siempre a 0 (sin Huffman).
pub fn dataflash_read_request(address: u32, size: u16) -> [u8; 7] {
    let a = address.to_le_bytes();
    let s = size.to_le_bytes();
    [a[0], a[1], a[2], a[3], s[0], s[1], 0]
}

/// Decodifica la respuesta de `MSP_DATAFLASH_READ` (`msp.c:523-566`):
/// `address: u32 | dataSize: u16 | isCompressed: u8 | data[dataSize]`.
/// Respeta la longitud devuelta por el FC (que puede ser menor que la pedida).
pub fn dataflash_read_reply(d: &[u8]) -> Option<DataflashChunk> {
    let mut r = Rd(d);
    let address = r.u32()?;
    let len = r.u16()? as usize;
    let compress = r.u8()?;
    // Betaflight pads only legacy replies. A v2 read declares its exact
    // payload length (serializeDataflashReadReply, msp.c).
    if d.len() != 7 + len {
        return None;
    }
    let data = r.take(len)?.to_vec();
    Some(DataflashChunk {
        address,
        compress,
        data,
    })
}

/// `MSP_BOXIDS` (`msp.c:1395-1404`): un `u8` (id permanente) por cada bit de
/// `flightModeFlags` en `MSP_STATUS`.
pub fn box_ids(d: &[u8]) -> Vec<u8> {
    d.to_vec()
}

/// Bits de `features_e` (`config/feature.h` 4.5.3).
pub mod feature {
    pub const RX_PPM: u32 = 1 << 0;
    pub const RX_SERIAL: u32 = 1 << 3;
    pub const MOTOR_STOP: u32 = 1 << 4;
    pub const SOFTSERIAL: u32 = 1 << 6;
    pub const GPS: u32 = 1 << 7;
    pub const TELEMETRY: u32 = 1 << 10;
    pub const RX_PARALLEL_PWM: u32 = 1 << 13;
    pub const RX_MSP: u32 = 1 << 14;
    pub const LED_STRIP: u32 = 1 << 16;
    pub const OSD: u32 = 1 << 18;
    pub const AIRMODE: u32 = 1 << 22;
    pub const RX_SPI: u32 = 1 << 25;
    pub const ESC_SENSOR: u32 = 1 << 27;
    pub const ANTI_GRAVITY: u32 = 1 << 28;

    pub const NAMES: [(u32, &str); 14] = [
        (RX_PPM, "RX_PPM"),
        (RX_SERIAL, "RX_SERIAL"),
        (MOTOR_STOP, "MOTOR_STOP"),
        (SOFTSERIAL, "SOFTSERIAL"),
        (GPS, "GPS"),
        (TELEMETRY, "TELEMETRY"),
        (RX_PARALLEL_PWM, "RX_PARALLEL_PWM"),
        (RX_MSP, "RX_MSP"),
        (LED_STRIP, "LED_STRIP"),
        (OSD, "OSD"),
        (AIRMODE, "AIRMODE"),
        (RX_SPI, "RX_SPI"),
        (ESC_SENSOR, "ESC_SENSOR"),
        (ANTI_GRAVITY, "ANTI_GRAVITY"),
    ];

    /// Nombres de las features activas (las desconocidas, como `BIT_n`).
    pub fn names(mask: u32) -> Vec<String> {
        (0..32)
            .filter(|b| mask & (1 << b) != 0)
            .map(|b| {
                NAMES
                    .iter()
                    .find(|(m, _)| *m == 1 << b)
                    .map_or(format!("BIT_{b}"), |(_, n)| n.to_string())
            })
            .collect()
    }
}

/// `MSP_FEATURE_CONFIG` (`msp.c:777-779`).
pub fn feature_config(d: &[u8]) -> Option<u32> {
    Rd(d).u32()
}

/// `serialrx_provider` (`rx/rx.h`): 9 = CRSF.
pub const SERIALRX_CRSF: u8 = 9;

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct RxConfig {
    pub serialrx_provider: u8,
    pub maxcheck: u16,
    pub midrc: u16,
    pub mincheck: u16,
}

/// `MSP_RX_CONFIG` (`msp.c:1583-1643`): solo la cabecera; el resto (SPI,
/// suavizado y el UID de ELRS por SPI) no hace falta en el banco.
pub fn rx_config(d: &[u8]) -> Option<RxConfig> {
    let mut r = Rd(d);
    Some(RxConfig {
        serialrx_provider: r.u8()?,
        maxcheck: r.u16()?,
        midrc: r.u16()?,
        mincheck: r.u16()?,
    })
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct FailsafeConfig {
    /// Décimas de segundo.
    pub delay_ds: u8,
    pub off_delay_ds: u8,
    pub throttle: u16,
    pub switch_mode: u8,
    pub throttle_low_delay_ds: u16,
    /// 0 aterrizar, 1 DROP (caer), 2 rescate GPS (`failsafe.h`).
    pub procedure: u8,
}

pub const FAILSAFE_DROP: u8 = 1;

/// `MSP_FAILSAFE_CONFIG` (`msp.c:1645-1652`).
pub fn failsafe_config(d: &[u8]) -> Option<FailsafeConfig> {
    let mut r = Rd(d);
    Some(FailsafeConfig {
        delay_ds: r.u8()?,
        off_delay_ds: r.u8()?,
        throttle: r.u16()?,
        switch_mode: r.u8()?,
        throttle_low_delay_ds: r.u16()?,
        procedure: r.u8()?,
    })
}

/// Un rango de modo: casilla (id permanente), AUX y rango en µs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ModeRange {
    pub permanent_id: u8,
    /// 0 = AUX1 (canal 5).
    pub aux: u8,
    pub start_us: u16,
    pub end_us: u16,
}

/// `MSP_MODE_RANGES` (`msp.c:1406-1415`): 20 × (id, aux, paso inicial, paso
/// final); µs = 900 + 25 × paso (`rc_modes.h:98`). Un rango con inicio = fin
/// está vacío y se descarta.
pub fn mode_ranges(d: &[u8]) -> Vec<ModeRange> {
    d.as_chunks::<4>()
        .0
        .iter()
        .filter(|c| c[2] < c[3])
        .map(|c| ModeRange {
            permanent_id: c[0],
            aux: c[1],
            start_us: 900 + 25 * c[2] as u16,
            end_us: 900 + 25 * c[3] as u16,
        })
        .collect()
}

/// Nombre de una casilla por su id permanente (`msp_box.c:49-104`).
pub fn box_name(permanent_id: u8) -> String {
    const BOXES: [(u8, &str); 22] = [
        (0, "ARM"),
        (1, "ANGLE"),
        (2, "HORIZON"),
        (4, "ANTI GRAVITY"),
        (5, "MAG"),
        (6, "HEADFREE"),
        (12, "PASSTHRU"),
        (13, "BEEPER"),
        (17, "CALIB"),
        (19, "OSD DISABLE"),
        (20, "TELEMETRY"),
        (26, "BLACKBOX"),
        (27, "FAILSAFE"),
        (28, "AIR MODE"),
        (31, "BLACKBOX ERASE"),
        (35, "FLIP OVER AFTER CRASH"),
        (36, "PREARM"),
        (39, "VTX PIT MODE"),
        (45, "PARALYZE"),
        (46, "GPS RESCUE"),
        (50, "MSP OVERRIDE"),
        (52, "BEEPER MUTE"),
    ];
    BOXES
        .iter()
        .find(|(id, _)| *id == permanent_id)
        .map_or(format!("BOX {permanent_id}"), |(_, n)| n.to_string())
}

/// Funciones de puerto serie (`io/serial.h`).
pub mod serial_fn {
    pub const MSP: u32 = 1 << 0;
    pub const GPS: u32 = 1 << 1;
    pub const TELEMETRY_FRSKY: u32 = 1 << 2;
    pub const TELEMETRY_HOTT: u32 = 1 << 3;
    pub const TELEMETRY_LTM: u32 = 1 << 4;
    pub const TELEMETRY_SMARTPORT: u32 = 1 << 5;
    pub const RX_SERIAL: u32 = 1 << 6;
    pub const BLACKBOX: u32 = 1 << 7;
    pub const ESC_SENSOR: u32 = 1 << 10;
    pub const VTX_SMARTAUDIO: u32 = 1 << 11;
    pub const VTX_TRAMP: u32 = 1 << 13;
    pub const VTX_MSP: u32 = 1 << 17;

    /// Etiquetas cortas de las funciones activas en un puerto serie.
    pub fn labels(mask: u32) -> Vec<String> {
        const KNOWN: [(u32, &str); 12] = [
            (MSP, "MSP"),
            (GPS, "GPS"),
            (TELEMETRY_FRSKY, "FRSKY"),
            (TELEMETRY_HOTT, "HOTT"),
            (TELEMETRY_LTM, "LTM"),
            (TELEMETRY_SMARTPORT, "SMARTPORT"),
            (RX_SERIAL, "RX"),
            (BLACKBOX, "BLACKBOX"),
            (ESC_SENSOR, "ESC"),
            (VTX_SMARTAUDIO, "VTX_SA"),
            (VTX_TRAMP, "VTX_TRAMP"),
            (VTX_MSP, "VTX_MSP"),
        ];
        let mut out = Vec::new();
        let mut rem = mask;
        for (bit, name) in KNOWN {
            if rem & bit != 0 {
                out.push(name.to_string());
                rem &= !bit;
            }
        }
        if rem != 0 {
            out.push(format!("0x{rem:X}"));
        }
        out
    }
}

/// Identificador del VCP USB en la configuración serie (`io/serial.h`).
pub const SERIAL_PORT_USB_VCP: u8 = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SerialPortConfig {
    /// 0 = UART1, 2 = UART3, 20 = VCP USB.
    pub identifier: u8,
    pub functions: u32,
}

/// `MSP_CF_SERIAL_CONFIG` (`msp.c:1669-1680`): 7 bytes por puerto disponible
/// con la máscara de funciones en 16 bits.
pub fn cf_serial_config(d: &[u8]) -> Vec<SerialPortConfig> {
    let (ports, trailing) = d.as_chunks::<7>();
    if !trailing.is_empty() {
        return Vec::new();
    }
    ports
        .iter()
        .map(|c| SerialPortConfig {
            identifier: c[0],
            functions: u16::from_le_bytes([c[1], c[2]]) as u32,
        })
        .collect()
}

/// Betaflight MSP2_COMMON_SERIAL_CONFIG has a count byte, then 9 bytes per
/// port. Reject a partial list so the caller can try the legacy MSP request.
pub fn msp2_serial_config(d: &[u8]) -> Vec<SerialPortConfig> {
    let Some((&count, body)) = d.split_first() else {
        return Vec::new();
    };
    let (ports, trailing) = body.as_chunks::<9>();
    if !trailing.is_empty() || ports.len() != usize::from(count) {
        return Vec::new();
    }
    ports
        .iter()
        .map(|c| SerialPortConfig {
            identifier: c[0],
            functions: u32::from_le_bytes([c[1], c[2], c[3], c[4]]),
        })
        .collect()
}

/// Nombre legible de un puerto serie del FC.
pub fn serial_port_name(identifier: u8) -> String {
    match identifier {
        0..=9 => format!("UART{}", identifier + 1),
        SERIAL_PORT_USB_VCP => "VCP".into(),
        30 | 31 => format!("SOFTSERIAL{}", identifier - 29),
        40 => "LPUART1".into(),
        n => format!("PORT {n}"),
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct ArmingConfig {
    pub auto_disarm_delay_s: u8,
    pub small_angle_deg: u8,
}

/// `MSP_ARMING_CONFIG` (`msp.c:1353-1357`).
pub fn arming_config(d: &[u8]) -> Option<ArmingConfig> {
    let mut r = Rd(d);
    let auto_disarm_delay_s = r.u8()?;
    let _unused = r.u8()?;
    Some(ArmingConfig {
        auto_disarm_delay_s,
        small_angle_deg: r.u8()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `MSP_STATUS_EX` de 4.5.3 montado a mano según `msp.c:1080-1129`, con los
    /// datos de `cli-status.txt` del dron: ciclo 309 µs, ACC+GYRO, carga 35 %,
    /// 26 banderas, RXLOSS|CLI|DSHOT_TELEM y 48 °C.
    const STATUS_EX_453: [u8; 24] = [
        0x35, 0x01, // ciclo 309 µs
        0x00, 0x00, // errores I2C
        0x21, 0x00, // sensores: ACC (bit 0) | GYRO (bit 5)
        0x00, 0x00, 0x00, 0x00, // casillas de modo: nada (desarmado)
        0x00, // perfil PID
        0x23, 0x00, // carga 35 %
        0x04, 0x00, // EX: 4 perfiles PID, perfil de tasas 0
        0x00, // bytes extra de casillas
        0x1A, // 26 banderas
        0x04, 0x20, 0x10, 0x00, // 0x00102004
        0x00, // sin reinicio pendiente
        0x30, 0x00, // 48 °C
    ];

    #[test]
    fn status_ex_golden_4_5_3() {
        let s = status(&STATUS_EX_453).unwrap();
        assert_eq!(s.cycle_us, 309);
        assert_eq!(s.sensors, sensor::ACC | sensor::GYRO);
        assert_eq!(s.load_pct, 35);
        assert!(!s.armed());
        assert_eq!(s.arming_flag_count, 26);
        assert_eq!(s.arming_flags, 0x0010_2004);
        assert_eq!(s.cpu_temp_c, Some(48));
        assert_eq!(
            active_flags(s.arming_flags, s.arming_flag_count, (1, 46)),
            ["RXLOSS", "CLI", "DSHOT_TELEM"]
        );
    }

    #[test]
    fn status_reads_mode_flags_at_byte_six_and_skips_extra_box_bytes() {
        let mut d = STATUS_EX_453.to_vec();
        d[6] = 0x01; // ARM
        d.splice(16..16, [0xAA, 0xBB]); // dos bytes extra de casillas
        d[15] = 0x02;
        let s = status(&d).unwrap();
        assert!(s.armed());
        assert_eq!(s.arming_flags, 0x0010_2004);
        assert_eq!(s.cpu_temp_c, Some(48));
    }

    #[test]
    fn old_mock_layout_is_rejected_as_disarmed() {
        // Regresión de H1: el mock viejo ponía ARM en el byte 8; leído bien,
        // ese byte es el perfil/carga, nunca las casillas de modo.
        let mut d = STATUS_EX_453.to_vec();
        d[8] = 0x01;
        assert!(!status(&d).unwrap().armed());
    }

    #[test]
    fn status_without_cpu_temp_is_still_decoded() {
        let s = status(&STATUS_EX_453[..22]).unwrap();
        assert_eq!(s.cpu_temp_c, None);
        assert!(status(&STATUS_EX_453[..12]).is_none());
    }

    #[test]
    fn arming_flag_names_follow_count_and_api() {
        let v453 = arming_flag_names(26, (1, 46));
        assert_eq!(v453.len(), 26);
        assert_eq!(v453[2], "RXLOSS");
        assert_eq!(v453[20], "DSHOT_TELEM");
        assert_eq!(v453[25], "ARMSWITCH");
        let v149 = arming_flag_names(30, (1, 49));
        assert_eq!(v149[25], "CRASHFLIP");
        assert_eq!(v149[28], "AUTOPILOT");
        assert_eq!(v149[29], "ARMSWITCH");
        // Un FC con una bandera más de las conocidas no inventa nombres.
        let odd = arming_flag_names(31, (1, 50));
        assert_eq!(odd[29], "BIT_29");
        assert_eq!(odd[30], "ARMSWITCH");
        assert_eq!(
            active_flags(1 << 29, 30, (1, 49)),
            ["ARMSWITCH"],
            "API 1.49: ARMSWITCH es el bit 29"
        );
    }

    #[test]
    fn raw_imu_is_raw_lsb() {
        // Reposo plano: acc Z = 2048 LSB (1 G); gyro X = 164 LSB ≈ 10 °/s.
        let d = [
            0, 0, 0, 0, 0x00, 0x08, 0xA4, 0x00, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ];
        let imu = raw_imu(&d).unwrap();
        assert_eq!(imu.acc_g(), [0.0, 0.0, 1.0]);
        assert!((imu.gyro_dps()[0] - 10.0).abs() < 0.05);
    }

    #[test]
    fn analog_uses_the_trailing_centivolt_field() {
        // 0,69 V por USB (cli-status: «69 * 0.01V»): el byte legado en 0,1 V es 7.
        let d = [7, 0, 0, 0, 0, 0x0A, 0x00, 0x45, 0x00];
        let a = analog(&d).unwrap();
        assert!((a.vbat_v - 0.69).abs() < 1e-6);
        assert!((a.amps - 0.10).abs() < 1e-6);
    }

    #[test]
    fn battery_state_without_battery() {
        let d = [0, 0, 0, 7, 0, 0, 0, 0, 3, 0x45, 0];
        let b = battery_state(&d).unwrap();
        assert_eq!(b.cells, 0);
        assert_eq!(b.state, 3);
        assert!((b.vbat_v - 0.69).abs() < 1e-6);
    }

    #[test]
    fn battery_config_says_what_measures_it() {
        let mut d = vec![33, 44, 35, 0x2C, 0x01, 1, 2];
        let old = battery_config(&d).unwrap();
        assert!(old.measures_voltage() && !old.measures_current());
        assert_eq!((old.min_cell_cv, old.capacity_mah), (330, 300));
        d.extend([0x4A, 0x01, 0xB8, 0x01, 0x59, 0x01]);
        assert_eq!(battery_config(&d).unwrap().warning_cell_cv, 345);
    }

    #[test]
    fn flash_summary_of_the_backup() {
        // W25Q128: 16 MiB, 1 269 760 B usados (cli-flash_info.txt).
        let mut d = vec![3];
        d.extend(256u32.to_le_bytes());
        d.extend(16_777_216u32.to_le_bytes());
        d.extend(1_269_760u32.to_le_bytes());
        let f = dataflash_summary(&d).unwrap();
        assert!(f.supported && f.ready);
        assert!((f.used_pct().unwrap() - 7.57).abs() < 0.01);
    }

    #[test]
    fn board_info_skips_the_signature() {
        let mut d = b"SG47".to_vec();
        d.extend([0, 0, 0, 0x41]);
        d.push(9);
        d.extend(b"STM32G47X");
        d.push(11);
        d.extend(b"BETAFPVG473");
        d.push(4);
        d.extend(b"BEFH");
        d.extend([0xEE; 32]);
        d.extend([16, 1, 0xA0, 0x0C, 0, 0, 0, 0, 1, 0]);
        let b = board_info(&d).unwrap();
        assert_eq!(b.board_id, "SG47");
        assert_eq!(b.target, "STM32G47X");
        assert_eq!(b.board_name, "BETAFPVG473");
        assert_eq!(b.manufacturer, "BEFH");
        assert_eq!(b.gyro_rate_hz, Some(3232));
        assert_eq!(b.config_problems, Some(0));
        assert_eq!(b.capabilities & 1, 1);
    }

    #[test]
    fn mode_ranges_of_the_meteor75() {
        // aux 0 0 0 1700 2100 → pasos 32-48; los rangos vacíos se descartan.
        let mut d = vec![0, 0, 32, 48, 1, 1, 0, 16];
        d.extend([0u8; 4 * 18]);
        let m = mode_ranges(&d);
        assert_eq!(
            m,
            [
                ModeRange {
                    permanent_id: 0,
                    aux: 0,
                    start_us: 1700,
                    end_us: 2100
                },
                ModeRange {
                    permanent_id: 1,
                    aux: 1,
                    start_us: 900,
                    end_us: 1300
                }
            ]
        );
        assert_eq!(box_name(35), "FLIP OVER AFTER CRASH");
    }

    #[test]
    fn features_of_the_meteor75() {
        // `features:272891912` de la cabecera del .bbl.
        assert_eq!(
            feature::names(272_891_912),
            ["RX_SERIAL", "OSD", "AIRMODE", "ANTI_GRAVITY"]
        );
    }

    #[test]
    fn serial_and_failsafe_configs() {
        let d = [2, 64, 0, 5, 0, 0, 0, 20, 1, 0, 5, 0, 0, 0];
        assert_eq!(
            cf_serial_config(&d),
            [
                SerialPortConfig {
                    identifier: 2,
                    functions: serial_fn::RX_SERIAL
                },
                SerialPortConfig {
                    identifier: 20,
                    functions: serial_fn::MSP
                }
            ]
        );
        assert_eq!(serial_port_name(2), "UART3");
        let f = failsafe_config(&[15, 4, 0xE8, 0x03, 0, 100, 0, 1]).unwrap();
        assert_eq!((f.delay_ds, f.procedure), (15, FAILSAFE_DROP));
    }

    #[test]
    fn msp2_serial_config_decodes_32bit_masks() {
        // VCP con MSP (bit 0) + UART1 con VTX_MSP (bit 17) + UART3 con RX_SERIAL (bit 6).
        let mut d = vec![3];
        for (id, mask) in [
            (20u8, serial_fn::MSP),
            (0u8, serial_fn::VTX_MSP),
            (2u8, serial_fn::RX_SERIAL),
        ] {
            d.push(id);
            d.extend(mask.to_le_bytes());
            d.extend([5, 0, 0, 0]);
        }
        let ports = msp2_serial_config(&d);
        assert!(msp2_serial_config(&d[1..]).is_empty());
        assert!(msp2_serial_config(&d[..d.len() - 1]).is_empty());
        assert!(msp2_serial_config(&d[..d.len() - 9]).is_empty());
        d[0] = 2;
        assert!(msp2_serial_config(&d).is_empty());
        assert!(cf_serial_config(&[2, 64, 0, 5, 0, 0, 0, 20]).is_empty());
        assert_eq!(
            ports,
            [
                SerialPortConfig {
                    identifier: 20,
                    functions: serial_fn::MSP,
                },
                SerialPortConfig {
                    identifier: 0,
                    functions: serial_fn::VTX_MSP,
                },
                SerialPortConfig {
                    identifier: 2,
                    functions: serial_fn::RX_SERIAL,
                },
            ]
        );
        assert_eq!(
            serial_fn::labels(serial_fn::MSP | serial_fn::VTX_MSP),
            ["MSP", "VTX_MSP"]
        );
    }

    #[test]
    fn dataflash_read_request_and_reply_roundtrip() {
        let req = dataflash_read_request(0x0000_4000, 4096);
        assert_eq!(req, [0x00, 0x40, 0x00, 0x00, 0x00, 0x10, 0x00]);
        let mut reply = Vec::new();
        reply.extend(0x0000_4000u32.to_le_bytes());
        reply.extend(5u16.to_le_bytes());
        reply.push(0); // compress = 0
        reply.extend(b"H Pro");
        let chunk = dataflash_read_reply(&reply).unwrap();
        assert_eq!(chunk.address, 0x4000);
        assert_eq!(chunk.compress, 0);
        assert_eq!(chunk.data, b"H Pro");
        // Truncado antes de completar los 5 bytes declarados -> None.
        assert!(dataflash_read_reply(&reply[..reply.len() - 1]).is_none());
        reply.push(0);
        assert!(dataflash_read_reply(&reply).is_none());
    }

    #[test]
    fn box_ids_returns_permanent_ids() {
        assert_eq!(box_ids(&[0, 1, 2, 13, 35]), vec![0, 1, 2, 13, 35]);
    }

    /// Betaflight: positive pitch = nose DOWN on the wire; the bench uses nose up.
    #[test]
    fn attitude_negates_betaflight_pitch_and_drives_the_axis_test() {
        use crate::bench::axes::{AxisStep, AxisStepOutcome, AxisTest, AxisTestPhase};
        let msp = |roll: i16, pitch: i16, yaw: i16| {
            let mut d = Vec::new();
            for v in [roll, pitch, yaw] {
                d.extend(v.to_le_bytes());
            }
            attitude(&d).unwrap()
        };
        // A pose is held for the readings it takes to believe it.
        let hold = |t: &mut AxisTest, at| (0..16).for_each(|_| t.update(at, 0.04));
        let mut t = AxisTest::default();
        t.start(msp(0, 0, 0));
        hold(&mut t, msp(0, 0, 0));
        hold(&mut t, msp(250, 0, 0));
        hold(&mut t, msp(0, 0, 0));
        hold(&mut t, msp(-250, 0, 0));
        assert_eq!(t.phase, AxisTestPhase::Running(AxisStep::PitchUp));
        // Nose raised 25 deg: BF reports -250.
        let up = msp(0, -250, 0);
        assert_eq!(up.pitch_deg, 25.0);
        hold(&mut t, msp(0, 0, 0));
        hold(&mut t, up);
        assert_eq!(t.outcomes[2], AxisStepOutcome::Pass);
        // Nose lowered 25 deg: BF reports +250.
        hold(&mut t, msp(0, 0, 0));
        hold(&mut t, msp(0, 250, 0));
        assert_eq!(t.outcomes[3], AxisStepOutcome::Pass);
    }
}
