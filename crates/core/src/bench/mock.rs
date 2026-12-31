//! Mock flight controller for USB bench tests.
//!
//! Contesta con los layouts de `msp.c` 4.5.3 (no con los del mock antiguo de
//! `drivers/betaflight_mock.rs`) y apunta cada código que recibe, para
//! comprobar que el banco nunca manda nada fuera de la lista blanca.

use super::proto::{cmd, feature, serial_fn, FAILSAFE_DROP, SERIALRX_CRSF};
use crate::drivers::betaflight::msp::{MspPacket, MspPacketData, MspPacketDirection, MspParser};
use std::collections::VecDeque;
use std::io::{Error, ErrorKind, Read, Write};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone)]
pub struct Scenario {
    pub acc_trim: [i16; 2],
    pub reject_calibration: bool,
    pub api: (u8, u8),
    pub version: (u8, u8, u8),
    pub flag_count: u8,
    pub arming_flags: u32,
    pub armed: bool,
    pub cells: u8,
    pub vbat_cv: u16,
    pub amps_ca: i16,
    pub acc: [i16; 3],
    pub gyro: [i16; 3],
    /// Roll y pitch en décimas de grado, yaw en grados.
    pub attitude: [i16; 3],
    pub cpu_temp_c: u16,
    pub load_pct: u16,
    pub cycle_us: u16,
    pub features: u32,
    /// (id permanente, aux, paso inicial, paso final).
    pub modes: Vec<[u8; 4]>,
    /// (identificador, funciones).
    pub serial: Vec<(u8, u16)>,
    pub failsafe_delay_ds: u8,
    pub failsafe_procedure: u8,
    pub flash_total: u32,
    pub flash_used: u32,
    /// Contenido simulado de la flash para `MSP_DATAFLASH_READ`.
    pub flash_data: Vec<u8>,
    /// Límite de respuesta de la FC por transacción (0 = 4096 B).
    pub flash_max_chunk: usize,
    pub rssi: u16,
    pub rc_channels: [u16; 16],
    pub box_ids: Vec<u8>,
    pub uid: [u8; 12],
    pub motors_invalid_centi_pct: u16,
    /// Only an ESC that sends its telemetry has one: 0 without it.
    pub esc_temp_c: u8,
    /// What measures the voltage and the current (0 = nothing, 2 = estimated).
    pub meters: [u8; 2],
    /// The board is picked up and the sticks move by themselves (see `moved`).
    pub live: bool,
}

impl Scenario {
    /// Dron en la mesa por USB, sin batería ni emisora: lo que dice el volcado.
    pub fn usb_only() -> Self {
        Self {
            acc_trim: [0; 2],
            reject_calibration: false,
            api: (1, 46),
            version: (4, 5, 3),
            flag_count: 26,
            // RXLOSS | DSHOT_TELEM
            arming_flags: (1 << 2) | (1 << 20),
            armed: false,
            cells: 0,
            vbat_cv: 69,
            amps_ca: 0,
            acc: [12, -20, 2050],
            gyro: [3, -2, 1],
            attitude: [4, -6, 87],
            cpu_temp_c: 48,
            load_pct: 35,
            cycle_us: 309,
            features: feature::RX_SERIAL | feature::OSD | feature::AIRMODE | feature::ANTI_GRAVITY,
            modes: vec![
                [0, 0, 32, 48],  // ARM AUX1 1700-2100
                [1, 1, 0, 16],   // ANGLE AUX2 900-1300
                [2, 1, 16, 32],  // HORIZON AUX2 1300-1700
                [13, 3, 32, 48], // BEEPER AUX4 1700-2100
                [35, 2, 32, 48], // FLIP OVER AFTER CRASH AUX3 1700-2100
            ],
            serial: vec![
                (20, serial_fn::MSP as u16),
                (0, 0),
                (2, serial_fn::RX_SERIAL as u16),
            ],
            failsafe_delay_ds: 15,
            failsafe_procedure: FAILSAFE_DROP,
            flash_total: 16_777_216,
            flash_used: 1_269_760,
            flash_data: Vec::new(),
            flash_max_chunk: 4096,
            rssi: 0,
            rc_channels: [1500; 16],
            box_ids: vec![0, 1, 2, 13, 35],
            uid: *b"MOCK-UID-001",
            motors_invalid_centi_pct: 10_000,
            esc_temp_c: 0,
            meters: [1, 1],
            live: false,
        }
    }

    /// Con batería 1S cargada: los ESC contestan y DSHOT_TELEM se va.
    pub fn with_battery() -> Self {
        Self {
            arming_flags: 1 << 2, // solo RXLOSS
            cells: 1,
            vbat_cv: 415,
            amps_ca: 12,
            motors_invalid_centi_pct: 0,
            esc_temp_c: 31,
            ..Self::usb_only()
        }
    }

    /// The transmitter on and linked, its sticks let go and the throttle there.
    pub fn with_radio(mut self, throttle: u16) -> Self {
        self.arming_flags &= !(1 << 2);
        self.rssi = 700;
        self.rc_channels[..5].copy_from_slice(&[1500, 1500, 1500, throttle, 1000]);
        self
    }

    /// The transmitter off: RXLOSS, and the throttle where Betaflight puts it.
    pub fn without_radio(mut self) -> Self {
        self.arming_flags |= 1 << 2;
        self.rssi = 0;
        self.rc_channels[..4].copy_from_slice(&[1500, 1500, 1500, 885]);
        self
    }

    /// For walking through the page: a charged battery, a recorded flight, a hand
    /// that tilts the board and a transmitter that goes off now and then.
    pub fn demo() -> Self {
        let header = b"H Product:Blackbox flight data recorder by Nicholas Sherlock\nH Log start datetime:2026-12-20T10:12:00\nH vbatref:420\n";
        let flash_data: Vec<u8> = header.iter().copied().chain(vec![7; 400_000]).collect();
        Self {
            live: true,
            flash_used: flash_data.len() as u32,
            flash_data,
            ..Self::with_battery()
        }
    }

    /// The demo at second `t`.
    fn moved(&self, t: f32) -> Self {
        let mut s = self.clone();
        // Level, right, left, nose up, nose down, then a turn and back.
        let poses: [[i16; 3]; 12] = [
            [0, 0, 87],
            [280, 0, 87],
            [0, 0, 87],
            [-280, 0, 87],
            [0, 0, 87],
            [0, 280, 87],
            [0, 0, 87],
            [0, -280, 87],
            [0, 0, 87],
            [0, 0, 127],
            [0, 0, 87],
            [0, 0, 47],
        ];
        s.attitude = poses[(t / 1.5) as usize % poses.len()];
        // The sticks go round, they are let go, and the transmitter goes off.
        match t % 16.0 {
            12.0.. => s.without_radio(),
            8.0.. => s.with_radio(988),
            _ => {
                s = s.with_radio(988);
                let at = |phase: f32| (1500.0 + 420.0 * (t * 1.3 + phase).sin()) as u16;
                s.rc_channels[..4].copy_from_slice(&[at(0.0), at(1.6), at(3.1), at(4.7)]);
                s
            }
        }
    }

    /// Alguien dejó el CLI abierto.
    pub fn cli_open() -> Self {
        Self {
            arming_flags: (1 << 2) | (1 << 13) | (1 << 20),
            ..Self::usb_only()
        }
    }

    /// Armado (ARM en las casillas de modo).
    pub fn armed() -> Self {
        Self {
            armed: true,
            arming_flags: 0,
            ..Self::with_battery()
        }
    }

    /// Firmware nuevo (2026.12.2, API 1.49): 30 banderas, ARMSWITCH en el 29.
    pub fn api_149() -> Self {
        Self {
            api: (1, 49),
            // CalVer: el byte mayor es el año menos 2000 (`msp.c:725-728` de 2026.12.2).
            version: (26, 12, 2),
            flag_count: 30,
            arming_flags: (1 << 2) | (1 << 20) | (1 << 29),
            ..Self::usb_only()
        }
    }
}

/// Lo que observa el test: códigos recibidos y si el cable está puesto.
#[derive(Debug, Default)]
pub struct MockLog {
    pub received: Vec<u16>,
    pub unplugged: bool,
    pub silent: bool,
    /// Commands that get no answer at all.
    pub mute: Vec<u16>,
    /// What the board does from now on.
    pub next: Option<Scenario>,
}

pub struct MockFc {
    pub scenario: Scenario,
    pub(super) shared: Arc<Mutex<MockLog>>,
    pub(super) born: std::time::Instant,
    parser: MspParser,
    out: VecDeque<u8>,
    /// Bytes por lectura (0 = todo lo pendiente).
    pub chunk: usize,
    pub v1_only: bool,
    pub push_displayport: bool,
}

impl MockFc {
    pub fn new(scenario: Scenario) -> Self {
        Self {
            scenario,
            shared: Arc::default(),
            born: std::time::Instant::now(),
            parser: MspParser::to_fc(),
            out: VecDeque::new(),
            chunk: 0,
            v1_only: false,
            push_displayport: false,
        }
    }

    pub fn log(&self) -> Arc<Mutex<MockLog>> {
        self.shared.clone()
    }

    fn reply(&mut self, code: u16, req_data: &[u8], v2: bool) {
        if self.push_displayport {
            self.frame(cmd::DISPLAYPORT, &[3, 0, 0, 0, b'A'], v2);
        }
        let moved = self
            .scenario
            .live
            .then(|| self.scenario.moved(self.born.elapsed().as_secs_f32()));
        match payload(moved.as_ref().unwrap_or(&self.scenario), code, req_data) {
            Some(d) => self.frame(code, &d, v2),
            None => self.error(code, v2),
        }
    }

    fn frame(&mut self, code: u16, data: &[u8], v2: bool) {
        let pkt = MspPacket {
            cmd: code,
            direction: MspPacketDirection::FromFlightController,
            data: MspPacketData::from(data),
        };
        let mut buf = vec![
            0u8;
            match v2 {
                true => pkt.packet_size_bytes_v2(),
                false => pkt.packet_size_bytes(),
            }
        ];
        let _ = match v2 {
            true => pkt.serialize_v2(&mut buf),
            false => pkt.serialize(&mut buf),
        };
        self.out.extend(buf);
    }

    fn error(&mut self, code: u16, v2: bool) {
        let pkt = MspPacket {
            cmd: code,
            direction: MspPacketDirection::Unsupported,
            data: MspPacketData::new(),
        };
        let mut buf = vec![0u8; if v2 { 9 } else { 6 }];
        let _ = match v2 {
            true => pkt.serialize_v2(&mut buf),
            false => pkt.serialize(&mut buf),
        };
        self.out.extend(buf);
    }
}

impl Write for MockFc {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if crate::sync::lock(&self.shared).unplugged {
            return Err(Error::new(ErrorKind::BrokenPipe, "desenchufado"));
        }
        let v2 = buf.get(1) == Some(&b'X');
        for &b in buf {
            if let Ok(Some(pkt)) = self.parser.parse(b) {
                let deaf = {
                    let mut log = crate::sync::lock(&self.shared);
                    log.received.push(pkt.cmd);
                    if let Some(next) = log.next.take() {
                        self.scenario = next;
                    }
                    log.silent || log.mute.contains(&pkt.cmd)
                };
                if !((v2 && self.v1_only) || deaf) {
                    let req = pkt.data.as_slice().to_vec();
                    self.reply(pkt.cmd, &req, v2);
                }
            }
        }
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Read for MockFc {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if crate::sync::lock(&self.shared).unplugged {
            return Err(Error::new(ErrorKind::BrokenPipe, "desenchufado"));
        }
        if self.out.is_empty() {
            return Err(Error::new(ErrorKind::TimedOut, "sin datos"));
        }
        let n = match self.chunk {
            0 => buf.len(),
            c => c.min(buf.len()),
        }
        .min(self.out.len());
        for (dst, src) in buf.iter_mut().zip(self.out.drain(..n)) {
            *dst = src;
        }
        Ok(n)
    }
}

fn u16le(v: u16) -> [u8; 2] {
    v.to_le_bytes()
}

/// Respuesta de cada lectura según `msp.c` 4.5.3 (las líneas, en `proto.rs`).
fn payload(s: &Scenario, code: u16, req_data: &[u8]) -> Option<Vec<u8>> {
    let mut d = Vec::new();
    match code {
        240 if req_data.is_empty() => d.extend(s.acc_trim.iter().flat_map(|x| x.to_le_bytes())),
        205 if req_data.is_empty() && !s.reject_calibration => {}
        cmd::API_VERSION => d.extend([0, s.api.0, s.api.1]),
        cmd::FC_VARIANT => d.extend(b"BTFL"),
        cmd::FC_VERSION => d.extend([s.version.0, s.version.1, s.version.2]),
        cmd::BOARD_INFO => {
            d.extend(b"SG47");
            d.extend([0, 0, 0, 0x01]);
            d.push(9);
            d.extend(b"STM32G47X");
            d.push(11);
            d.extend(b"BETAFPVG473");
            d.push(4);
            d.extend(b"BEFH");
            d.extend([0x5A; 32]); // firma: no debe acabar en ningún informe
            d.extend([16, 1]);
            d.extend(u16le(3236));
            d.extend(0u32.to_le_bytes());
            d.extend([1, 0]);
        }
        cmd::UID => d.extend(s.uid),
        cmd::STATUS | cmd::STATUS_EX => {
            d.extend(u16le(s.cycle_us));
            d.extend(u16le(0));
            d.extend(u16le(0x21));
            d.extend((s.armed as u32).to_le_bytes());
            d.push(0);
            d.extend(u16le(s.load_pct));
            d.extend([4, 0]);
            d.push(0);
            d.push(s.flag_count);
            d.extend(s.arming_flags.to_le_bytes());
            d.push(0);
            d.extend(u16le(s.cpu_temp_c));
            if s.api >= (1, 48) {
                d.extend([4, 3, 0]); // perfiles de tasas y de batería
            }
        }
        cmd::RAW_IMU => {
            for v in s.acc.iter().chain(&s.gyro).chain(&[0, 0, 0]) {
                d.extend(v.to_le_bytes());
            }
        }
        cmd::ATTITUDE => {
            for v in s.attitude {
                d.extend(v.to_le_bytes());
            }
        }
        cmd::ANALOG => {
            d.push((s.vbat_cv / 10) as u8);
            d.extend(u16le(0));
            d.extend(u16le(s.rssi));
            d.extend(s.amps_ca.to_le_bytes());
            d.extend(u16le(s.vbat_cv));
        }
        cmd::BATTERY_STATE => {
            d.push(s.cells);
            d.extend(u16le(300));
            d.push((s.vbat_cv / 10) as u8);
            d.extend(u16le(0));
            d.extend(s.amps_ca.to_le_bytes());
            d.push(if s.cells == 0 { 3 } else { 0 });
            d.extend(u16le(s.vbat_cv));
        }
        cmd::BATTERY_CONFIG => {
            d.extend([33, 44, 35]);
            d.extend(u16le(300));
            d.extend(s.meters);
            for v in [330, 440, 345] {
                d.extend(u16le(v));
            }
        }
        cmd::DATAFLASH_SUMMARY => {
            d.push(3);
            d.extend(256u32.to_le_bytes());
            d.extend(s.flash_total.to_le_bytes());
            d.extend(s.flash_used.to_le_bytes());
        }
        cmd::DATAFLASH_READ => {
            if req_data.len() < 7 {
                return None;
            }
            let addr = u32::from_le_bytes([req_data[0], req_data[1], req_data[2], req_data[3]]);
            let req_size = u16::from_le_bytes([req_data[4], req_data[5]]) as usize;
            let _compress = req_data[6];
            let max_chunk = if s.flash_max_chunk == 0 {
                4096
            } else {
                s.flash_max_chunk
            };
            let start = (addr as usize).min(s.flash_data.len());
            let avail = s.flash_data.len().saturating_sub(start);
            let len = req_size.min(max_chunk).min(avail);
            d.extend(addr.to_le_bytes());
            d.extend(u16le(len as u16));
            d.push(0); // compress = 0
            d.extend_from_slice(&s.flash_data[start..start + len]);
        }
        cmd::BOXIDS => {
            d.extend_from_slice(&s.box_ids);
        }
        cmd::FEATURE_CONFIG => d.extend(s.features.to_le_bytes()),
        cmd::RX_CONFIG => {
            d.push(SERIALRX_CRSF);
            for v in [1900, 1500, 1050] {
                d.extend(u16le(v));
            }
            d.extend([0u8; 30]);
        }
        cmd::FAILSAFE_CONFIG => {
            d.extend([s.failsafe_delay_ds, 4]);
            d.extend(u16le(1000));
            d.push(0);
            d.extend(u16le(100));
            d.push(s.failsafe_procedure);
        }
        cmd::MODE_RANGES => {
            for i in 0..20 {
                d.extend(s.modes.get(i).copied().unwrap_or([0; 4]));
            }
        }
        cmd::CF_SERIAL_CONFIG => {
            for &(id, f) in &s.serial {
                d.push(id);
                d.extend(u16le(f));
                d.extend([0, 0, 0, 0]);
            }
        }
        cmd::MSP2_COMMON_SERIAL_CONFIG => {
            d.push(u8::try_from(s.serial.len()).unwrap());
            for &(id, f) in &s.serial {
                d.push(id);
                d.extend((f as u32).to_le_bytes());
                d.extend([5, 0, 0, 0]);
            }
        }
        cmd::ARMING_CONFIG => d.extend([5, 0, 180]),
        cmd::MOTOR_TELEMETRY => {
            d.push(4);
            for _ in 0..4 {
                d.extend(0u32.to_le_bytes());
                d.extend(u16le(s.motors_invalid_centi_pct));
                d.push(s.esc_temp_c);
                d.extend([0u8; 6]);
            }
        }
        cmd::RC => {
            for v in s.rc_channels {
                d.extend(u16le(v));
            }
        }
        _ => return None,
    }
    Some(d)
}
