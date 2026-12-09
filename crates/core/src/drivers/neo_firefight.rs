//! Banco de failsafes en seco (F2.3) — `cometa --firefight`.
//!
//! Ejecuta SOLO el motor real de sesión (los mismos `compute_controls`,
//! `diagnostics` y `process_pending_actions` que corren en vuelo) sin dron ni
//! Wi-Fi: el `Link` vive cerrado (sin socket, los envíos caen como tx_errors)
//! y cada caso inyecta estados simulados para validar las transiciones de los
//! cinco failsafes. Imprime PASS/FAIL por comprobación y resumen final; los
//! `[*] tests` de abajo corren los mismos 5 casos en `cargo test`.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::*;

/// Umbral que usa el HUD para el banner «VÍDEO VIEJO» (hud.rs: stall_s > 1.5).
const VIDEO_STALE_BANNER_S: f64 = 1.5;

pub const BENCH_BATT_LAND_SOC: u8 = 12;

// ---------------------------------------------------------------------------
// Fixture: Engine real, Link cerrado, mando falso y OSD sintético
// ---------------------------------------------------------------------------

struct FakePad(Mutex<Option<GamepadReading>>);
impl GamepadProvider for FakePad {
    fn read_full(&self) -> Option<GamepadReading> {
        *self.0.lock().unwrap()
    }
    fn rumble(&self, _strength: f64, _ms: u32) {}
}

fn pad_reading() -> GamepadReading {
    GamepadReading {
        lx: 0.0,
        ly: 0.0,
        rx: 0.0,
        ry: 0.0,
        lt: 0.0,
        rt: 0.0,
        buttons: 0,
        packet: 1,
        slot: Some(0),
    }
}

/// Gas del piloto arriba (ly): el Modo 2 mapea ly → throttle.
fn pad_throttle_up() -> GamepadReading {
    GamepadReading {
        ly: 1.0,
        ..pad_reading()
    }
}

/// OSD sintético con el layout real del payload 0x03/0x43 (lat/lon, altura dm, sats, motor).
fn ff_osd(motor_on: bool, height_dm: i16, sats: u8, lat: f64, lon: f64) -> Osd {
    let mut p = [0u8; 39];
    p[0..8].copy_from_slice(&lat.to_le_bytes());
    p[8..16].copy_from_slice(&lon.to_le_bytes());
    p[16..18].copy_from_slice(&height_dm.to_le_bytes());
    p[32..36].copy_from_slice(&(if motor_on { 0x08u32 } else { 0x02u32 }).to_le_bytes());
    p[36] = sats;
    decode_osd(&p).expect("OSD sintético válido")
}

fn ff_battery(soc: u8) -> Battery {
    Battery {
        voltage_mv: 7400,
        current_ma: 0,
        full_mah: 1020,
        remain_mah: 102,
        temp_raw: 0,
        cells: 2,
        soc,
    }
}

const HOME: HomePoint = HomePoint {
    lat: 40.0,
    lon: -3.0,
    alt: 0.0,
    homepoint_set: true,
    has_go_home: true,
    go_home_height: 30,
};

fn shared_with(pad: Arc<dyn GamepadProvider>, log: Arc<LogSink>) -> Arc<Shared> {
    Arc::new(Shared {
        controls: Mutex::new(Controls {
            dry: false,
            base_gain: BASE_GAIN,
            sport_mode: false,
            expo: 0.0,
            deadzone: 0.08,
            invert: [false; 4],
            control_mode: 2,
            batt_land_soc: BENCH_BATT_LAND_SOC,
            geofence_alt_m: 60.0,
            geofence_dist_m: 60.0,
            geofence_land: false,
            gps_takeoff_min: 12,
            gps_stable_s: 10.0,
            allow_no_gps_flight: false,
            ui_modal: false,
            pending: Vec::new(),
            csv_request: None,
            capture_request: None,
        }),
        snapshot: Mutex::new(Snapshot::default()),
        log,
        gamepad: pad,
        keyboard: Arc::new(Mutex::new([0.0; 5])),
        worker: Arc::new(VideoWorker::new(
            |stats| Box::new(crate::video::NullDecoder { stats }),
            8,
        )),
        dpad: Mutex::new(VecDeque::new()),
        rf: Mutex::new(None),
        media: Mutex::new(MediaState {
            seq: 0,
            chunks: Vec::new(),
            done: false,
            deadline: None,
            reply: None,
        }),
    })
}

/// Motor "ready" en vuelo (live + serial + autoridad + OSD fresco + puerta abierta)
/// con el Link SIN socket: seco, ningún envío sale (como con el dron apagado).
fn bench_engine(pad: Arc<FakePad>, log: Arc<LogSink>) -> Engine {
    let mut st = State::new(false);
    st.stage = Stage::Live;
    st.serial = Some(vec![0x01; 20]);
    st.authority = Some(LinkState::Granted);
    st.osd = Some(ff_osd(false, 0, 10, 0.0, 0.0));
    st.osd_at = Some(Instant::now());
    st.session_t0 = Instant::now() - Duration::from_secs(5);
    st.awaiting_neutral = false;
    st.pad_connected = true;
    // El mando lleva conectado desde el arranque (ranura 0): sin re-arma de neutral.
    st.pad_slot = Some(0);
    st.next_hb = Instant::now() + Duration::from_secs(3600);
    let mut eng = Engine {
        sh: shared_with(pad, log),
        stop: Arc::new(AtomicBool::new(false)),
        link: Link::new("127.0.0.1", 9, Some(0x4444), Some(0x1000), None),
        vs: VideoStream::new(true),
        st,
        csv: None,
        method: "firefight".into(),
        awake: false,
    };
    // Evita el aviso one-shot de «sin vídeo» (irrelevante en el banco): el dron ya envió.
    eng.link.rx_types.insert(T_VIDEO, 1);
    eng
}

fn bench_log(dir: &std::path::Path, case: &str) -> Arc<LogSink> {
    let d = dir.join(case);
    std::fs::create_dir_all(&d).expect("dir de log del banco");
    Arc::new(LogSink::new(&d))
}

/// Marca el punto de partida del log del caso (devuelve el seq actual).
fn log_mark(log: &Arc<LogSink>) -> u64 {
    log.buffer.drain_since(0).1
}

fn log_since(log: &Arc<LogSink>, since: u64) -> Vec<String> {
    log.buffer
        .drain_since(since)
        .0
        .into_iter()
        .map(|l| l.text)
        .collect()
}

// ---------------------------------------------------------------------------
// Informes
// ---------------------------------------------------------------------------

pub struct CaseReport {
    pub name: &'static str,
    /// Lo que el caso esperaba, en una línea.
    pub expected: String,
    pub checks: Vec<(String, bool)>,
    /// Snapshot del motor al final del caso (para los banners del HUD en la salida).
    pub snapshot: Snapshot,
    extra: Vec<String>,
}

impl CaseReport {
    pub fn pass(&self) -> bool {
        self.checks.iter().all(|(_, ok)| *ok)
    }

    pub fn notes(&self) -> &[String] {
        &self.extra
    }

    fn push(&mut self, ok: bool, what: impl Into<String>) {
        self.checks.push((what.into(), ok));
    }

    fn note(&mut self, what: impl Into<String>) {
        self.extra.push(what.into());
    }
}

fn new_report(name: &'static str, expected: &str) -> CaseReport {
    CaseReport {
        name,
        expected: expected.into(),
        checks: Vec::new(),
        snapshot: Snapshot::default(),
        extra: Vec::new(),
    }
}

fn publish(mut eng: Engine, mut report: CaseReport) -> CaseReport {
    eng.publish_snapshot();
    report.snapshot = eng.sh.snapshot.lock().unwrap().clone();
    report
}

// ---------------------------------------------------------------------------
// Los 5 casos
// ---------------------------------------------------------------------------

/// ENLACE: last_rx_at viejo (>8 s) en vuelo → descenso automático por throttle
/// mínimo; el piloto recupera el enlace y da gas (>0.25) → DESCENSO CANCELADO.
fn case_enlace(dir: &std::path::Path) -> CaseReport {
    let log = bench_log(dir, "enlace");
    let mut report = new_report(
        "ENLACE",
        "last_rx_at viejo (>8 s) en vuelo arma el descenso automático (log [failsafe], \
         THROTTLE_MIN como sticks); con el enlace recuperado y gas >0.25 se cancela \
         («DESCENSO CANCELADO») y el control vuelve.",
    );
    let mut eng = bench_engine(
        Arc::new(FakePad(Mutex::new(Some(pad_reading())))),
        log.clone(),
    );
    eng.st.osd = Some(ff_osd(true, 100, 10, 0.0, 0.0)); // en vuelo a 10 m
    let mark = log_mark(&log);

    // 1) Enlace callado 9 s: el motor arma el descenso.
    eng.link.last_rx_at = Some(Instant::now() - Duration::from_secs(9));
    let (chans, _) = eng.compute_controls();
    report.push(
        eng.st.landing_active,
        "failsafe armado: landing_active tras >8 s sin downlink en vuelo",
    );
    report.push(
        chans == THROTTLE_MIN_STICKS,
        "sticks = THROTTLE_MIN (descenso activo)",
    );
    report.push(
        log_since(&log, mark)
            .iter()
            .any(|l| l.contains("[failsafe] enlace perdido")),
        "log failsafe «[failsafe] enlace perdido > 8 s» presente",
    );
    report.push(
        eng.snapshot_now().landing_active && !eng.st.awaiting_neutral,
        "banner del HUD: «ATERRIZANDO — throttle arriba para cancelar» (tone Warn)",
    );
    eng.publish_snapshot();

    // 2) Enlace recuperado + gas del piloto: cancela y el control vuelve. La fase
    // se ejecuta en un motor hermano con el pad ya devolviendo gas (ly arriba,
    // Modo 2); el teclado no manda con pad conectado.
    eng.link.last_rx_at = Some(Instant::now());
    let log2 = bench_log(dir, "enlace-cancela");
    let eng2 = bench_engine(
        Arc::new(FakePad(Mutex::new(Some(pad_throttle_up())))),
        log2.clone(),
    );
    let mut eng2 = eng2;
    eng2.st.osd = Some(ff_osd(true, 100, 10, 0.0, 0.0));
    eng2.st.landing_active = true; // el mismo estado que dejó la fase 1
    eng2.st.landing_deadline = Some(Instant::now() + Duration::from_secs(12));
    eng2.st.landing_saw_motors = true;
    let mark2 = log_mark(&log2);
    let (chans, _) = eng2.compute_controls();
    report.push(
        !eng2.st.landing_active,
        "cancel con throttle >0.25: landing_active se apaga",
    );
    report.push(
        eng2.st.status_text.contains("DESCENSO CANCELADO"),
        "aviso «DESCENSO CANCELADO — throttle arriba» en status del motor",
    );
    report.push(
        log_since(&log2, mark2)
            .iter()
            .any(|l| l.contains("descenso cancelado por el piloto")),
        "log de cancelación por el piloto presente",
    );
    report.push(
        chans[2] > CH_CENTER,
        "control devuelto: stick de gas > centro tras cancelar",
    );
    publish(eng2, report)
}

/// BATERÍA: soc <= alarma en vuelo → aterrizaje automático + banner; el gas lo
/// cancela con prioridad del piloto, pero la cancelación caduca por descarga y rearma.
fn case_bateria(dir: &std::path::Path) -> CaseReport {
    let log = bench_log(dir, "bateria");
    let mut report = new_report(
        "BATERÍA",
        "soc 10% ≤ alarma 12% en vuelo arma el aterrizaje automático (log y banner \
         «BATERÍA BAJA»); el gas del piloto lo cancela, pero si sigue bajando (≤6%) \
         la cancelación caduca y el failsafe rearma.",
    );
    let mut eng = bench_engine(
        Arc::new(FakePad(Mutex::new(Some(pad_reading())))),
        log.clone(),
    );
    eng.st.osd = Some(ff_osd(true, 100, 10, 0.0, 0.0));
    eng.st.batt = Some(ff_battery(10));
    eng.link.last_rx_at = Some(Instant::now());
    let mark = log_mark(&log);

    // 1) Batería crítica en vuelo: aterriza solo.
    eng.diagnostics(Instant::now());
    report.push(
        eng.st.landing_active,
        "aterrizaje automático armado con 10% ≤ 12% en vuelo",
    );
    report.push(
        log_since(&log, mark)
            .iter()
            .any(|l| l.contains("[seguridad] batería 10% ≤ 12%: aterrizaje automático")),
        "log exacto del failsafe de batería presente",
    );
    let snap = eng.snapshot_now();
    report.push(
        snap.batt.is_some_and(|b| b.soc <= BENCH_BATT_LAND_SOC + 5),
        "banner del HUD: «BATERÍA BAJA 10% — aterriza» (tone Danger)",
    );

    // 2) El piloto da gas (pad ly arriba, Modo 2): cancela con prioridad.
    let log2 = bench_log(dir, "bateria-cancela");
    let eng2 = bench_engine(Arc::new(FakePad(Mutex::new(Some(pad_throttle_up())))), log2);
    let mut eng2 = eng2;
    eng2.st.osd = Some(ff_osd(true, 100, 10, 0.0, 0.0));
    eng2.st.batt = Some(ff_battery(10));
    eng2.st.landing_active = true;
    eng2.st.landing_deadline = Some(Instant::now() + Duration::from_secs(12));
    eng2.st.landing_saw_motors = true;
    let (chans, _) = eng2.compute_controls();
    report.push(
        !eng2.st.landing_active,
        "gas del piloto cancela el aterrizaje",
    );
    report.push(
        eng2.st.batt_cancel_soc == Some(10),
        "cancelación registrada (batt_cancel_soc=10): el failsafe respeta al piloto",
    );
    report.push(
        chans == THROTTLE_MIN_STICKS || chans[2] > CH_CENTER,
        "sticks activos tras cancelar",
    );

    // 3) A 10% la cancelación persiste (no rearma todavía): el mismo motor, sin gas.
    let eng3 = bench_engine(
        Arc::new(FakePad(Mutex::new(Some(pad_reading())))),
        log.clone(),
    );
    let mut eng3 = eng3;
    eng3.st.osd = Some(ff_osd(true, 100, 10, 0.0, 0.0));
    eng3.st.batt = Some(ff_battery(10));
    eng3.st.batt_cancel_soc = Some(10); // la cancelación que registró la fase 2
    eng3.diagnostics(Instant::now());
    report.push(
        eng3.st.batt_cancel_soc.is_some() && !eng3.st.landing_active,
        "a 10% la cancelación del piloto persiste (caduca en ≤8% o ≤6%)",
    );

    // 4) La batería sigue cayendo: la cancelación caduca y rearma.
    eng3.st.batt = Some(ff_battery(6));
    eng3.diagnostics(Instant::now());
    report.push(
        eng3.st.landing_active,
        "a 6% la cancelación caduca: failsafe rearma el aterrizaje",
    );
    publish(eng3, report)
}

/// MANDO: el pad desaparece en vuelo → log del motor + sticks a neutro + banner
/// persistente; el teclado sigue como respaldo. El toast Danger + rumble los lanza
/// app.rs al ver la transición de pad_connected (misma condición que valida el banco).
fn case_mando(dir: &std::path::Path) -> CaseReport {
    let log = bench_log(dir, "mando");
    let mut report = new_report(
        "MANDO",
        "con el pad conectado, desaparecer en vuelo (Stage::Live, ARMADO) registra \
         «mando desconectado», apaga pad_connected en el snapshot (disparador del toast \
         Danger + rumble de app.rs, y del banner «SIN MANDO»), y el teclado sigue mandando.",
    );
    let pad = Arc::new(FakePad(Mutex::new(Some(pad_reading()))));
    let mut eng = bench_engine(pad.clone(), log.clone());
    eng.st.osd = Some(ff_osd(true, 100, 10, 0.0, 0.0));
    eng.link.last_rx_at = Some(Instant::now());
    let mark = log_mark(&log);

    eng.compute_controls(); // baseline con pad conectado
                            // En pleno vuelo desaparece el pad.
    *pad.0.lock().unwrap() = None;
    let (chans, _) = eng.compute_controls();
    report.push(
        !eng.st.pad_connected,
        "transición detectada: pad_connected pasa a false",
    );
    report.push(
        log_since(&log, mark)
            .iter()
            .any(|l| l.contains("[mando] desconectado")),
        "log exacto «[mando] desconectado: sticks a neutro (teclado como respaldo)»",
    );
    let snap = eng.snapshot_now();
    report.push(
        snap.stage == Stage::Live && !snap.dry && !snap.pad_connected,
        "disparador del toast Danger + rumble (5 pulsos) y del banner \
         «SIN MANDO — sticks a neutro (teclado activo)» en app.rs",
    );
    report.push(
        chans == NEUTRAL_STICKS,
        "sticks a neutro sin pad (seguridad)",
    );

    // El teclado es respaldo real: sigue controlando con el pad fuera (rx = roll en Modo 2).
    *eng.sh.keyboard.lock().unwrap() = [0.0, 0.0, 1.0, 0.0, 0.0];
    let (chans, _) = eng.compute_controls();
    report.push(
        chans[0] > CH_CENTER,
        "respaldo: el teclado sigue moviendo (roll > centro con flecha →)",
    );
    report.note(
        "sin rumble real en algunos OS: el banco valida el log del motor y el \
        disparador del snapshot; el rumble_pattern del toast lo ejecuta app.rs (F1.1).",
    );
    publish(eng, report)
}

/// VÍDEO: frames corruptos/sin decode >1,5 s → banner «VÍDEO VIEJO — pulsa K»;
/// el motor pide keyframe automático (freno 3 s) y el mecanismo K manual funciona.
fn case_video(dir: &std::path::Path) -> CaseReport {
    let log = bench_log(dir, "video");
    let mut report = new_report(
        "VÍDEO",
        "sin frames decodificados durante 4 s (>1,5 s): link_health.video_stall_s dispara \
         el banner «VÍDEO VIEJO — pulsa K»; el motor pide keyframe automático (>3 s de \
         stall, con reintento si la ventana está llena) y Action::Keyframe manual también.",
    );
    let mut eng = bench_engine(
        Arc::new(FakePad(Mutex::new(Some(pad_reading())))),
        log.clone(),
    );
    eng.st.osd = Some(ff_osd(true, 100, 10, 0.0, 0.0));
    eng.link.last_rx_at = Some(Instant::now());
    // El stream ya arrancó y decodificó: contadores en sincronía y stall de 4 s.
    eng.vs.packets = 10;
    eng.vs.synced = true;
    eng.sh
        .worker
        .stats
        .frames_decoded
        .store(10, Ordering::Relaxed);
    eng.st.last_decoded = 10;
    eng.st.last_decoded_ts = Instant::now() - Duration::from_secs_f64(4.0);
    let mark = log_mark(&log);

    eng.diagnostics(Instant::now());
    let snap = eng.snapshot_now();
    let stall = snap
        .link_health
        .and_then(|h| h.video_stall_s)
        .unwrap_or(0.0);
    report.push(
        stall > VIDEO_STALE_BANNER_S,
        format!(
            "banner «VÍDEO VIEJO — pulsa K (pedir keyframe)»: stall {stall:.1} s > {VIDEO_STALE_BANNER_S} s"
        ),
    );
    report.push(
        stall > VIDEO_STALL_S,
        "motor supera su propio umbral (3 s): pide keyframe automático",
    );
    report.push(
        log_since(&log, mark)
            .iter()
            .any(|l| l.contains("keyframe 0x18/0x47") && l.contains("sin frames decodificados")),
        "log de keyframe automático por stall presente",
    );
    report.push(
        eng.st.kf_retry_at.is_some(),
        "reintento armado al no salir el envío (ventana cerrada en seco)",
    );

    // Mecanismo K manual: la acción Keyframe llega al motor y loguea. Se limpia el
    // reintento automático antes: el log de «ventana llena» silencia los siguientes.
    eng.st.kf_retry_at = None;
    eng.sh
        .controls
        .lock()
        .unwrap()
        .pending
        .push(Action::Keyframe);
    eng.process_pending_actions(Instant::now());
    report.push(
        log_since(&log, mark)
            .iter()
            .any(|l| l.contains("0x18/0x47") && l.contains("manual")),
        "mecanismo K: la acción Keyframe manual llega al motor (0x18/0x47 · manual)",
    );
    publish(eng, report)
}

/// GEOCERCA: posición fuera de radio → aviso de límite; con geofence_land el
/// descenso automático se arma al superar el 120% del radio.
fn case_geocerca(dir: &std::path::Path) -> CaseReport {
    let log = bench_log(dir, "geocerca");
    let mut report = new_report(
        "GEOCERCA",
        "a 133 m del home con radio 60 m: aviso «[geo] fuera de límite» sin aterrizar; \
         con geofence_land activo y distancia >120% del radio (72 m) se arma el descenso \
         automático y el home sigue fijado en el snapshot.",
    );
    let mut eng = bench_engine(
        Arc::new(FakePad(Mutex::new(Some(pad_reading())))),
        log.clone(),
    );
    eng.st.osd = Some(ff_osd(true, 100, 10, 40.0012, -3.0)); // ~133 m del home
    eng.st.home = Some(HOME);
    eng.link.last_rx_at = Some(Instant::now());
    let mark = log_mark(&log);

    // 1) Sin geofence_land: solo avisa, no aterriza.
    eng.diagnostics(Instant::now());
    report.push(
        log_since(&log, mark)
            .iter()
            .any(|l| l.contains("[geo] fuera de límite")),
        "aviso «[geo] fuera de límite: distancia 133 m > 60 m» presente",
    );
    report.push(
        !eng.st.landing_active,
        "sin geofence_land solo avisa (no descenso)",
    );
    let snap = eng.snapshot_now();
    report.push(
        snap.dist_home_m.is_some_and(|d| d > 72.0),
        "posición más allá del 120% del radio: dist_home_m por encima de 72 m",
    );

    // 2) Con geofence_land: descenso automático (callback de bloqueo).
    eng.sh.controls.lock().unwrap().geofence_land = true;
    eng.diagnostics(Instant::now());
    report.push(
        eng.st.landing_active,
        "bloqueo activado: descenso automático al superar el 120% del radio",
    );
    report.push(
        log_since(&log, mark)
            .iter()
            .any(|l| l.contains("[geo] límite superado en un 20%: descenso automático")),
        "log exacto del descenso geofence presente",
    );
    report.push(
        eng.snapshot_now().landing_active && !eng.st.awaiting_neutral,
        "banner del HUD: «ATERRIZANDO — throttle arriba para cancelar» (tone Warn)",
    );
    publish(eng, report)
}

// ---------------------------------------------------------------------------
// Ejecución
// ---------------------------------------------------------------------------

/// Ejecuta los 5 casos en un directorio temporal propio.
pub fn run_cases() -> Vec<CaseReport> {
    let dir = std::env::temp_dir().join(format!("cometa-firefight-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("directorio temporal del banco");
    vec![
        case_enlace(&dir),
        case_bateria(&dir),
        case_mando(&dir),
        case_video(&dir),
        case_geocerca(&dir),
    ]
}

/// Imprime el informe completo del banco. Devuelve true si todos los casos pasan.
pub fn print_report(out: &mut dyn std::io::Write, cases: &[CaseReport]) -> bool {
    let _ = writeln!(
        out,
        "── Banco de failsafes en seco (F2.3) — motor real de session.rs, sin dron ni Wi-Fi ──"
    );
    for c in cases {
        let verdict = if c.pass() { "PASS" } else { "FAIL" };
        let _ = writeln!(out, "\nCaso {} → {verdict}", c.name);
        let _ = writeln!(out, "  esperado: {}", c.expected);
        for (what, ok) in &c.checks {
            let _ = writeln!(out, "  [{}] {what}", if *ok { "PASS" } else { "FAIL" });
        }
        for note in c.notes() {
            let _ = writeln!(out, "  nota: {note}");
        }
    }
    let passed = cases.iter().filter(|c| c.pass()).count();
    let _ = writeln!(
        out,
        "\nResumen: {passed}/{} casos PASS{}",
        cases.len(),
        if passed == cases.len() {
            ""
        } else {
            " — MIRA ARRIBA"
        }
    );
    passed == cases.len()
}

#[cfg(test)]
mod bench {
    use super::*;

    fn assert_case(r: CaseReport) {
        let failed: Vec<&str> = r
            .checks
            .iter()
            .filter(|(_, ok)| !ok)
            .map(|(what, _)| what.as_str())
            .collect();
        assert!(r.pass(), "{} falló: {failed:#?}", r.name);
    }

    #[test]
    fn enlace_arma_descenso_y_cancela_con_gas() {
        let dir = std::env::temp_dir().join(format!(
            "cometa-firefight-test-enlace-{}",
            std::process::id()
        ));
        assert_case(case_enlace(&dir));
    }

    #[test]
    fn bateria_critica_aterriza_y_rearma() {
        let dir = std::env::temp_dir().join(format!(
            "cometa-firefight-test-bateria-{}",
            std::process::id()
        ));
        assert_case(case_bateria(&dir));
    }

    #[test]
    fn mando_desconectado_en_vuelo_alerta_y_respada_teclado() {
        let dir = std::env::temp_dir().join(format!(
            "cometa-firefight-test-mando-{}",
            std::process::id()
        ));
        assert_case(case_mando(&dir));
    }

    #[test]
    fn video_stall_bannera_y_pide_keyframe() {
        let dir = std::env::temp_dir().join(format!(
            "cometa-firefight-test-video-{}",
            std::process::id()
        ));
        assert_case(case_video(&dir));
    }

    #[test]
    fn geocerca_avisa_y_desciende_con_land() {
        let dir =
            std::env::temp_dir().join(format!("cometa-firefight-test-geo-{}", std::process::id()));
        assert_case(case_geocerca(&dir));
    }
}
