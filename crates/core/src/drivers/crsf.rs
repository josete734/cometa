//! Driver CRSF (Crossfire) por puerto serie/USB de un módulo ELRS externo:
//! BETAFPV ELRS Micro TX 2,4 GHz, RadioMaster Ranger, BetaFPV Nano TX, etc.
//!
//! **Qué es y qué no es.** El módulo ELRS es un enlace de radio, no un dron:
//! Cometa habla con el módulo y el módulo con el receptor del cuadricóptero.
//! Por eso este driver no tiene vídeo ni RTH, y el "armar" es el canal AUX del
//! modelo, no un comando del FC. La telemetría llega **de vuelta** por ELRS
//! (actitud, batería, estadísticas de enlace) y es la que se pinta.
//!
//! **Seguridad.** Los sticks solo se envían si `dry == false`; con SEGURO activo
//! van a neutro y el AUX de arm a caja (abajo). Si el módulo deja de responder
//! (o se desconecta el USB) se dejan de enviar tramas y ganan los failsafes del
//! FC y del módulo: aquí no se inventa un "aterrizaje" que el enlace no puede
//! ordenar.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serialport::SerialPortType;

use crate::crsf;
use crate::driver::{Capabilities, DriverSession, DroneDriver};
use crate::flight::apply_deadzone;
use crate::session::{LogSink, SessionConfig, Shared, Snapshot, Stage};

/// Intervalo de envío de canales. El módulo acepta hasta el ritmo del paquete
/// de radio (hasta 500 Hz); 100 Hz deja margen sin ahogar el puerto.
const SEND_INTERVAL_MS: u64 = 10;
/// Sin ninguna trama del módulo en este tiempo, el enlace se marca perdido.
const LINK_LOST: Duration = Duration::from_millis(500);
/// Sin tramas durante este tiempo se cierra la sesión (el módulo se apagó).
const LINK_GONE: Duration = Duration::from_secs(3);

/// Busca puertos que puedan ser un módulo ELRS por USB serie.
pub fn candidates() -> Vec<(String, String)> {
    let Ok(ports) = serialport::available_ports() else {
        return Vec::new();
    };
    ports
        .into_iter()
        .map(|p| {
            let label = match &p.port_type {
                SerialPortType::UsbPort(info) => {
                    let mut s = String::new();
                    if let Some(m) = &info.manufacturer {
                        s.push_str(m);
                    }
                    if let Some(prod) = &info.product {
                        if !s.is_empty() {
                            s.push(' ');
                        }
                        s.push_str(prod);
                    }
                    if s.is_empty() {
                        format!("USB {:04x}:{:04x}", info.vid, info.pid)
                    } else {
                        format!("{s} ({:04x}:{:04x})", info.vid, info.pid)
                    }
                }
                _ => "puerto serie".to_string(),
            };
            (p.port_name, label)
        })
        .collect()
}

/// Driver: fábrica de sesiones CRSF.
pub struct CrsfDriver {
    port: String,
    baud: u32,
    /// Canal AUX que hace de ARM en el modelo (1 = CH5, estilo Betaflight).
    arm_channel: u8,
}

impl CrsfDriver {
    pub fn new(port: impl Into<String>, baud: u32, arm_channel: u8) -> Self {
        Self {
            port: port.into(),
            baud: if baud == 0 { crsf::BAUD_DEFAULT } else { baud },
            // Índice de canal 0..15; CH5 = 4.
            arm_channel: arm_channel.clamp(1, 16) - 1,
        }
    }
}

impl DroneDriver for CrsfDriver {
    fn model(&self) -> &str {
        "elrs-crsf"
    }

    fn display_name(&self) -> &str {
        "ELRS / CRSF"
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            telemetry: true,
            sticks: true,
            // "Armar" aquí es el AUX del modelo: el módulo no despega nada.
            commands: false,
            video_stream: false,
            rth: false,
            gimbal: false,
            recording: false,
        }
    }

    fn session(&self, cfg: SessionConfig) -> Box<dyn DriverSession> {
        Box::new(CrsfSession::new(
            self.port.clone(),
            self.baud,
            self.arm_channel as usize,
            cfg,
        ))
    }
}

pub struct CrsfSession {
    shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
    port: String,
    baud: u32,
    arm_channel: usize,
    cfg: SessionConfig,
    handle: Option<std::thread::JoinHandle<()>>,
    tx_packets: Arc<AtomicU64>,
    rx_packets: Arc<AtomicU64>,
}

impl CrsfSession {
    fn new(port: String, baud: u32, arm_channel: usize, cfg: SessionConfig) -> Self {
        let controls = crate::drivers::neo::Controls {
            dry: cfg.dry,
            base_gain: cfg.gain.clamp(0.1, 1.0),
            sport_mode: false,
            expo: cfg.settings.expo,
            deadzone: cfg.settings.deadzone,
            invert: [
                cfg.settings.invert_throttle,
                cfg.settings.invert_yaw,
                cfg.settings.invert_pitch,
                cfg.settings.invert_roll,
            ],
            control_mode: cfg.settings.mode,
            batt_land_soc: cfg.settings.batt_land_soc,
            geofence_alt_m: cfg.settings.geofence_alt_m,
            geofence_dist_m: cfg.settings.geofence_dist_m,
            geofence_land: cfg.settings.geofence_land,
            gps_takeoff_min: cfg.settings.gps_takeoff_min,
            gps_stable_s: cfg.settings.gps_stable_s,
            allow_no_gps_flight: cfg.settings.allow_no_gps_flight,
            ui_modal: false,
            pending: Vec::new(),
            csv_request: None,
            capture_request: None,
        };
        let mut snap = Snapshot {
            dry: cfg.dry,
            gain: cfg.gain.clamp(0.1, 1.0),
            method: "crsf".into(),
            ..Default::default()
        };
        snap.status_text = "Desconectado".into();
        let shared = Arc::new(Shared {
            controls: Mutex::new(controls),
            snapshot: Mutex::new(snap),
            log: cfg.log.clone(),
            gamepad: cfg.gamepad.clone(),
            keyboard: Arc::new(Mutex::new([0.0; 5])),
            // CRSF no transporta vídeo: worker nulo para conservar la forma.
            worker: Arc::new(crate::video::VideoWorker::new(
                |stats| -> Box<dyn crate::video::Decoder> {
                    Box::new(crate::video::NullDecoder { stats })
                },
                1,
            )),
            dpad: Mutex::new(VecDeque::new()),
            rf: Mutex::new(None),
            media: Mutex::new(crate::drivers::neo::MediaState::empty()),
        });
        Self {
            shared,
            stop: Arc::new(AtomicBool::new(false)),
            port,
            baud,
            arm_channel,
            cfg,
            handle: None,
            tx_packets: Arc::new(AtomicU64::new(0)),
            rx_packets: Arc::new(AtomicU64::new(0)),
        }
    }
}

/// Canales CRSF (16 × 11 bits) a partir del mando/teclado y del estado de
/// control. Una sola implementación: antes estaba duplicada en la sesión y en
/// el lazo, y las dos podían divergir.
fn build_channels(shared: &Arc<Shared>, arm_channel: usize, land_hold: bool) -> [u16; 16] {
    let (dry, expo, deadzone, invert, control_mode, gain, sport) = {
        let c = shared.controls.lock().unwrap();
        (
            c.dry,
            c.expo,
            c.deadzone,
            c.invert,
            c.control_mode,
            c.base_gain,
            c.sport_mode,
        )
    };
    let mut ch = [crsf::CH_CENTER; 16];
    if dry {
        // SEGURO: ejes al centro y ARM abajo (el FC no arma sin el AUX).
        ch[arm_channel] = crsf::axis_to_channel(-1.0);
        return ch;
    }
    let pad = shared.gamepad.read_full();
    let keys = *shared.keyboard.lock().unwrap();
    let (lx, ly, rx, ry) = match &pad {
        Some(p) => (p.lx, p.ly, p.rx, p.ry),
        None => (keys[0], keys[1], keys[2], keys[3]),
    };
    let g = if sport { 1.0 } else { gain };
    let shape = |v: f64, rate: f64| apply_expo(apply_deadzone(v, deadzone) * rate, expo);
    let throttle = if land_hold {
        -1.0
    } else {
        apply_deadzone(ly, deadzone)
    };
    // AETR: roll, pitch, throttle, yaw.
    let mut axes = [shape(rx, g), shape(ry, g), throttle, shape(lx, g)];
    if invert[0] {
        axes[0] = -axes[0];
    }
    if invert[1] {
        axes[1] = -axes[1];
    }
    if invert[2] {
        axes[2] = -axes[2];
    }
    if invert[3] {
        axes[3] = -axes[3];
    }
    if control_mode == 1 {
        axes.swap(1, 2);
    }
    for (i, a) in axes.iter().enumerate() {
        ch[i] = crsf::axis_to_channel(*a);
    }
    ch[arm_channel] = crsf::axis_to_channel(1.0);
    ch
}

/// Exponencial suave, igual que aplica el driver del Neo al mando.
fn apply_expo(v: f64, expo: f64) -> f64 {
    let v = v.clamp(-1.0, 1.0);
    let e = expo.clamp(0.0, 1.0);
    v * (1.0 - e) + v * v * v * e
}

impl DriverSession for CrsfSession {
    fn snapshot(&self) -> Snapshot {
        self.shared.snapshot.lock().unwrap().clone()
    }

    fn shared(&self) -> Arc<Shared> {
        self.shared.clone()
    }

    fn start(&mut self) {
        if self
            .handle
            .as_ref()
            .map(|h| !h.is_finished())
            .unwrap_or(false)
        {
            return;
        }
        self.stop.store(false, Ordering::SeqCst);
        let shared = self.shared.clone();
        let stop = self.stop.clone();
        let port_name = self.port.clone();
        let baud = self.baud;
        let arm_channel = self.arm_channel;
        let tx = self.tx_packets.clone();
        let rx = self.rx_packets.clone();
        let log = self.cfg.log.clone();
        let handle = std::thread::Builder::new()
            .name("cometa-crsf".into())
            .spawn(move || run_engine(shared, stop, port_name, baud, arm_channel, tx, rx, log));
        match handle {
            Ok(h) => self.handle = Some(h),
            Err(e) => {
                self.cfg
                    .log
                    .info(&format!("[crsf] no se pudo arrancar el hilo: {e}"));
            }
        }
    }

    fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
        let mut snap = self.shared.snapshot.lock().unwrap();
        if snap.stage != Stage::Error {
            snap.stage = Stage::Disconnected;
            snap.status_text = "Desconectado".into();
        }
    }

    fn is_running(&self) -> bool {
        self.handle
            .as_ref()
            .map(|h| !h.is_finished())
            .unwrap_or(false)
    }

    /// Despegar no es una acción de CRSF: el AUX de arm ya se envía con los
    /// sticks. Se devuelve false con el motivo visible en vez de fingir.
    fn request_takeoff(&self) -> bool {
        let why = "CRSF no puede despegar: arma con el AUX del modelo o el interruptor del mando";
        {
            let mut s = self.shared.snapshot.lock().unwrap();
            s.takeoff_refusal = why.into();
            s.status_text = why.into();
        }
        self.shared.log.info(&format!("[crsf] {why}"));
        false
    }

    fn request_land(&self) {
        self.shared
            .controls
            .lock()
            .unwrap()
            .pending
            .push(crate::drivers::neo::Action::Land);
    }
}

impl CrsfSession {
    /// Constructor para pruebas del protocolo: no abre ningún puerto; el lazo
    /// se ejecuta con `link_loop` sobre un transporte en memoria.
    pub fn for_test(cfg: SessionConfig) -> Self {
        Self::new(String::new(), crsf::BAUD_DEFAULT, 4, cfg)
    }

    /// SEGURO propio: el trait no lo declara, pero el Controller ya lo usa para
    /// el Neo. Con SEGURO los canales van al centro y el ARM abajo.
    pub fn set_dry(&self, dry: bool) {
        self.shared.controls.lock().unwrap().dry = dry;
        self.shared.log.info(if dry {
            "[crsf] SEGURO: canales al centro y ARM abajo"
        } else {
            "[crsf] control armado: ARM arriba"
        });
    }
}

/// Bucle del engine: abre el puerto y mantiene canales y telemetría.
#[allow(clippy::too_many_arguments)]
fn run_engine(
    shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
    port_name: String,
    baud: u32,
    arm_channel: usize,
    tx_packets: Arc<AtomicU64>,
    rx_packets: Arc<AtomicU64>,
    log: Arc<LogSink>,
) {
    let mut port = match serialport::new(&port_name, baud)
        .timeout(Duration::from_millis(5))
        .open()
    {
        Ok(p) => {
            log.info(&format!(
                "[crsf] puerto abierto: {port_name} @ {baud} baudios"
            ));
            p
        }
        Err(e) => {
            log.info(&format!("[crsf] no se pudo abrir {port_name}: {e}"));
            let mut s = shared.snapshot.lock().unwrap();
            s.stage = Stage::Error;
            s.status_text = format!("No se pudo abrir {port_name}: {e}");
            s.error = s.status_text.clone();
            return;
        }
    };
    link_loop(
        &shared,
        &stop,
        &mut port,
        arm_channel,
        &tx_packets,
        &rx_packets,
        &log,
    );
}

/// Lazo del enlace sobre cualquier transporte `Read + Write`. En producción es
/// el puerto serie; en las pruebas, un socketpair: así se ejercita el protocolo
/// entero sin hardware y sin depender de PTYs.
#[allow(clippy::too_many_arguments)]
pub fn link_loop<T: std::io::Read + std::io::Write>(
    shared: &Arc<Shared>,
    stop: &Arc<AtomicBool>,
    port: &mut T,
    arm_channel: usize,
    tx_packets: &Arc<AtomicU64>,
    rx_packets: &Arc<AtomicU64>,
    log: &Arc<LogSink>,
) {
    let t0 = Instant::now();
    let mut last_rx: Option<Instant> = None;
    let mut stats = crsf::LinkStats::default();
    let mut parser = crsf::Parser::new();
    let mut land_hold = false;

    let mut next_send = Instant::now();
    while !stop.load(Ordering::SeqCst) {
        let now = Instant::now();

        // --- RX: tramas del módulo (telemetría de vuelta y estado de ELRS).
        let mut buf = [0u8; 256];
        loop {
            match port.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    rx_packets.fetch_add(1, Ordering::Relaxed);
                    last_rx = Some(now);
                    for pkt in parser.push(&buf[..n]) {
                        // Las estadísticas de enlace son estado del módulo, no
                        // telemetría del dron: se guardan aquí y se publican.
                        if pkt.ftype == crsf::TYPE_LINK_STATS {
                            if let Some(st) = crsf::decode_link_stats(&pkt.payload) {
                                stats = st;
                            }
                        }
                        ingest(shared, &pkt);
                    }
                }
                // TimedOut es el caso normal del puerto serie (timeout de 5 ms);
                // WouldBlock el del transporte no bloqueante de las pruebas.
                Err(ref e)
                    if e.kind() == std::io::ErrorKind::TimedOut
                        || e.kind() == std::io::ErrorKind::WouldBlock =>
                {
                    break;
                }
                Err(_) => break,
            }
        }

        // --- Comandos pendientes (aterrizar = gas abajo hasta tocar).
        let actions: Vec<crate::drivers::neo::Action> = {
            let mut c = shared.controls.lock().unwrap();
            std::mem::take(&mut c.pending)
        };
        for a in actions {
            if let crate::drivers::neo::Action::Land = a {
                land_hold = true;
                log.info("[crsf] LAND: gas abajo hasta que el modelo aterrice");
            }
        }

        // --- TX: canales a 100 Hz.
        if now >= next_send {
            next_send = now + Duration::from_millis(SEND_INTERVAL_MS);
            let ch = build_channels(shared, arm_channel, land_hold);
            let payload = crsf::encode_channels(&ch);
            let frame = crsf::frame(crsf::TYPE_CHANNELS, &payload);
            if port.write_all(&frame).is_ok() {
                tx_packets.fetch_add(1, Ordering::Relaxed);
                let mut s = shared.snapshot.lock().unwrap();
                let a = &ch;
                s.last_sticks = [a[0], a[1], a[2], a[3]];
            }
            // Un módulo que no contesta no tiene por qué seguir recibiendo
            // órdenes: si está mudo se para el envío y manda su failsafe.
            let silent = last_rx
                .map(|t| now.duration_since(t) > LINK_GONE)
                .unwrap_or(t0.elapsed() > LINK_GONE);
            if silent {
                stop.store(true, Ordering::SeqCst);
                let mut s = shared.snapshot.lock().unwrap();
                s.stage = Stage::Error;
                s.status_text = "El módulo CRSF no responde (¿USB desconectado?)".into();
                s.error = s.status_text.clone();
            }
        }

        // --- Snapshot.
        publish_crsf(shared, tx_packets, rx_packets, now, t0, last_rx, stats);
        std::thread::sleep(Duration::from_millis(2));
    }

    // Al salir: canales al centro y ARM abajo UNA vez, para no dejar el modelo
    // armado si se cierra la app. Si el puerto ya falló, se ignora.
    let mut safe = [crsf::CH_CENTER; 16];
    safe[arm_channel] = crsf::axis_to_channel(-1.0);
    let _ = port.write_all(&crsf::frame(
        crsf::TYPE_CHANNELS,
        &crsf::encode_channels(&safe),
    ));
    let _ = port.flush();
    log.info("[crsf] engine parado · canales a neutro y ARM abajo");
}

/// OSD neutro para el primer paquete de telemetría CRSF.
fn neutral_osd() -> crate::flight::Osd {
    let mut o = crate::flight::decode_osd(&[0u8; 39]).unwrap_or_else(|| {
        // decode_osd con todo ceros es válido; el fallback es defensivo.
        unreachable!("decode_osd acepta 39 bytes")
    });
    o.motor_on = false;
    o
}

/// Aplica una trama recibida al snapshot.
fn ingest(shared: &Arc<Shared>, pkt: &crsf::Packet) {
    let mut s = shared.snapshot.lock().unwrap();
    match pkt.ftype {
        crsf::TYPE_ATTITUDE => {
            if let Some((pitch, roll, yaw)) = crsf::decode_attitude(&pkt.payload) {
                let mut osd = s.osd.take().unwrap_or_else(neutral_osd);
                osd.pitch = pitch;
                osd.roll = roll;
                osd.yaw = yaw;
                s.osd = Some(osd);
            }
        }
        crsf::TYPE_BATTERY => {
            if let Some((v, _a, _mah, pct)) = crsf::decode_battery(&pkt.payload) {
                s.batt = Some(crate::flight::Battery {
                    voltage_mv: (v * 1000.0) as u32,
                    current_ma: 0,
                    full_mah: 0,
                    remain_mah: 0,
                    temp_raw: 0,
                    cells: 0,
                    soc: pct,
                });
            }
        }
        // Las estadísticas las consume el lazo (no van al snapshot directamente).
        crsf::TYPE_LINK_STATS => {}
        crsf::TYPE_GPS => {
            if let Some((lat, lon, sats, alt)) = crsf::decode_gps(&pkt.payload) {
                let mut osd = s.osd.take().unwrap_or_else(neutral_osd);
                osd.lat = lat;
                osd.lon = lon;
                osd.sats = sats;
                osd.height_m = alt;
                s.osd = Some(osd);
            }
        }
        _ => {}
    }
}

fn publish_crsf(
    shared: &Arc<Shared>,
    tx: &AtomicU64,
    rx: &AtomicU64,
    now: Instant,
    t0: Instant,
    last_rx: Option<Instant>,
    stats: crsf::LinkStats,
) {
    let mut s = shared.snapshot.lock().unwrap();
    if s.stage == Stage::Error {
        return;
    }
    s.tx_packets = tx.load(Ordering::Relaxed);
    s.rx_packets = rx.load(Ordering::Relaxed);
    s.link_age_s = last_rx.map(|t| now.duration_since(t).as_secs_f64());
    s.session_age_s = Some(now.duration_since(t0).as_secs_f64());
    let live = s
        .link_age_s
        .map(|a| a <= LINK_LOST.as_secs_f64())
        .unwrap_or(false);
    if live {
        s.stage = Stage::Live;
        s.status_text = format!("ELRS {:.0} % · {} dBm", stats.uplink_lq, stats.rssi_dbm());
        // Salud del enlace con los datos que este transporte sí tiene: edad de
        // la última trama y calidad del módulo (LQ) como si fuera la cadencia.
        // Sin vídeo: los campos de vídeo/cola van a 0 a propósito.
        s.link_health = Some(crate::link_health::LinkHealth::evaluate(
            s.link_age_s,
            Some(stats.uplink_lq as f32),
            None,
            1, // hay enlace: no es «vídeo a cero»
            0,
            0,
            0,
            0,
            None,
            None,
        ));
    } else {
        s.stage = Stage::Connecting;
        s.status_text = "CRSF: esperando tramas del módulo".into();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sticks::NullSticks;

    fn session() -> CrsfSession {
        let log = Arc::new(LogSink::new(&std::env::temp_dir()));
        let mut cfg = SessionConfig::new(log, Arc::new(NullSticks));
        cfg.method = "crsf".into();
        CrsfSession::new("COM_TEST".into(), crsf::BAUD_DEFAULT, 4, cfg)
    }

    #[test]
    fn capabilities_are_honest_about_what_crsf_cannot_do() {
        let d = CrsfDriver::new("COM1", 0, 5);
        let c = d.capabilities();
        assert!(c.telemetry && c.sticks);
        assert!(!c.video_stream, "CRSF no lleva vídeo");
        assert!(!c.rth, "el enlace no puede volver a casa");
        assert!(!c.gimbal);
        assert!(!c.commands);
    }

    #[test]
    fn seguro_centers_sticks_and_drops_the_arm_channel() {
        let s = session();
        s.shared.controls.lock().unwrap().dry = true;
        let ch = build_channels(&s.shared, s.arm_channel, false);
        for v in &ch[..4] {
            assert_eq!(*v, crsf::CH_CENTER, "con SEGURO los ejes van al centro");
        }
        assert_eq!(
            ch[4],
            crsf::axis_to_channel(-1.0),
            "ARM debe quedar abajo con SEGURO"
        );
    }

    #[test]
    fn armed_channel_goes_up_when_control_is_live() {
        let s = session();
        s.shared.controls.lock().unwrap().dry = false;
        let ch = build_channels(&s.shared, s.arm_channel, false);
        assert_eq!(ch[4], crsf::axis_to_channel(1.0));
    }

    #[test]
    fn land_hold_pushes_throttle_to_minimum() {
        let s = session();
        s.shared.controls.lock().unwrap().dry = false;
        let ch = build_channels(&s.shared, s.arm_channel, true);
        assert!(ch[2] < crsf::CH_CENTER, "gas abajo al aterrizar");
    }

    #[test]
    fn takeoff_refusal_is_explained_not_silent() {
        let s = session();
        assert!(!s.request_takeoff());
        assert!(s.snapshot().takeoff_refusal.contains("CRSF"));
    }

    #[test]
    fn exocytosis_is_monotonic_and_bounded() {
        for e in [0.0, 0.3, 1.0] {
            assert!((apply_expo(1.0, e) - 1.0).abs() < 1e-9);
            assert!((apply_expo(-1.0, e) + 1.0).abs() < 1e-9);
            let mid = apply_expo(0.5, e);
            assert!(mid > 0.0 && mid < 1.0, "expo {e} → {mid}");
        }
    }
}
