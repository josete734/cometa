//! Cometa: controlador y visor del DJI Neo 1 con UI egui. Port de ally-neo 1.7.2.
//!
//! Arranque: CLI → (selftest/demo) → instancia única → recuperación de perfiles Wi-Fi →
//! ajustes → ventana (o modo headless). Nunca se vuelca argv al registro: lleva la PSK.
//!
//! En release el exe es de subsistema GUI (sin consola detrás de la ventana): `--version`,
//! `--selftest` y `--headless` escriben en stdout solo si se redirige, y PowerShell no los
//! espera con `&` (usar `Start-Process -Wait` o un .bat).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod chat;
mod cli;
mod controller;
mod forest_cli;
mod format;
mod hud;
mod menu;
mod single_instance;
mod theme;
mod widgets;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use cometa_core::cred;
use cometa_core::logbuf::install_crash_hook;
use cometa_core::session::LogSink;
use cometa_core::settings::Settings;

use app::{AppOptions, CometaApp};
use controller::{ConnectEvent, ConnectKind, Controller};

fn main() {
    let code = run();
    std::process::exit(code);
}

/// Icono de la ventana (taskbar y barra de título): el dron-ámbar del original.
fn window_icon() -> egui::IconData {
    const PNG: &[u8] = include_bytes!("../assets/icon.png");
    let img = image::load_from_memory(PNG)
        .expect("icon.png embebido")
        .to_rgba8();
    let (w, h) = img.dimensions();
    egui::IconData {
        rgba: img.into_raw(),
        width: w,
        height: h,
    }
}

fn run() -> i32 {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    if raw.first().map(String::as_str) == Some("forest") {
        return forest_cli::run(&raw[1..]);
    }
    if raw.iter().any(|a| a == "--help" || a == "-h") {
        println!("{}", cli::HELP);
        return 0;
    }
    if raw.iter().any(|a| a == "--version" || a == "-V") {
        println!(
            "Cometa {} (Cometa, paquete cometa-rs)",
            cometa_core::VERSION
        );
        return 0;
    }
    let args = match cli::parse(raw) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("Cometa: {e}");
            return 2;
        }
    };
    let config = cred::config_dir();
    install_crash_hook(&config);
    let log = Arc::new(LogSink::new(&config));
    cometa_core::wifi::set_log_sink(log.buffer.clone());
    // Lector del HID de la Legion (solo Windows): alimenta el aviso de MANDO MUDO.
    #[cfg(windows)]
    {
        let _hid = cometa_core::legion_hid::spawn_reader();
    }
    log.info(&format!(
        "=== Cometa {} arranque | {} {} | dry={} | udp={}:{} ===",
        cometa_core::VERSION,
        std::env::consts::OS,
        std::env::consts::ARCH,
        args.dry,
        args.ip,
        args.port
    ));

    if args.selftest {
        return selftest();
    }

    // Banco de failsafes en seco (F2.3): motor real sin dron, para la Legion.
    // La feature `firefight` la activa siempre la dependencia del workspace.
    if args.firefight {
        let ok = cometa_core::session::firefight::print_report(
            &mut std::io::stdout(),
            &cometa_core::session::firefight::run_cases(),
        );
        return if ok { 0 } else { 1 };
    }

    if args.usb {
        return match cometa_core::cred_usb::read_from_usb() {
            Ok(creds) => {
                println!(
                    "Credenciales leídas: SSID={} · MAC={} (guardadas en {})",
                    creds.ssid,
                    if creds.mac.is_empty() {
                        "—"
                    } else {
                        &creds.mac
                    },
                    cometa_core::cred::credentials_path().display()
                );
                0
            }
            Err(e) => {
                eprintln!("Cometa --usb: {e}");
                1
            }
        };
    }

    let settings_path = config.join("settings.json");
    let settings = Settings::load(&settings_path);
    if args.sw_decode {
        cometa_core::decode::force_sw(true);
        log.info("[video] decodificación HEVC forzada a software (--sw-decode)");
    }
    cometa_core::cred::set_flights_dir_override(
        settings
            .flights_dir_override
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from),
    );
    let flights = cometa_core::cred::flights_dir();
    log.info(&format!(
        "[datos] datos de vuelo → {} ({})",
        flights.display(),
        if settings.flights_dir_override.is_some() {
            "override manual"
        } else if cfg!(any(windows, unix)) && cometa_core::cred::flights_dir_on_removable() {
            "unidad extraíble"
        } else {
            "fallback local"
        }
    ));
    log.info(&format!("[ajustes] {}", settings.summary()));
    let mut controller = Controller::new(log.clone());
    controller.ble_address = args.ble_address.clone();
    controller.wake_ap = args.wake_ap;
    controller.record_path = args.record.clone();

    if args.demo {
        return run_gui(args, controller, settings, settings_path);
    }

    // Tras actualizar, la versión anterior tarda en cerrarse: su apagado espera
    // hasta 15 s al hilo de Wi-Fi y a los remux pendientes.
    let after_update = std::env::var_os("COMETA_AFTER_UPDATE").is_some();
    let mut guard = single_instance::acquire(&config);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(45);
    while after_update && guard.is_none() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(250));
        guard = single_instance::acquire(&config);
    }
    if let Ok(exe) = std::env::current_exe() {
        cometa_core::update::cleanup_old(&exe);
    }
    let _guard = match guard {
        Some(g) => g,
        None => {
            let msg =
                "Cometa ya está abierta: usa la ventana que tienes. Si no responde, ciérrala \
                       desde el Administrador de tareas y vuelve a abrir Cometa.";
            log.info(&format!("[app] {msg}"));
            eprintln!("Cometa: {msg}");
            if !args.headless && !after_update {
                let _ = rfd::MessageDialog::new()
                    .set_title("Cometa ya está abierta")
                    .set_description(msg)
                    .set_level(rfd::MessageLevel::Warning)
                    .show();
            }
            return 3;
        }
    };
    #[cfg(windows)]
    {
        let restored =
            cometa_core::wifi::restore_orphaned_profiles(&config.join("paused_profiles.json"));
        if !restored.is_empty() {
            // Solo el número: los nombres de las redes de casa no van al registro.
            log.info(&format!(
                "[wifi] perfiles restaurados tras cierre brusco: {}",
                restored.len()
            ));
        }
    }
    if args.headless {
        return run_headless(args, controller, settings, log);
    }
    run_gui(args, controller, settings, settings_path)
}

fn selftest() -> i32 {
    println!(
        "[selftest] Cometa {} ({})",
        cometa_core::VERSION,
        std::env::consts::OS
    );
    let udp = cometa_core::swudp::udp_loopback_check();
    let video = cometa_core::decode::video_convert_check();
    let wlan = cometa_core::wifi::wlan_selftest();
    match &udp {
        Ok(line) => println!("[selftest] UDP: {line}"),
        Err(e) => println!("[selftest] UDP: FALLO: {e}"),
    }
    println!("[selftest] VÍDEO: {video}");
    println!("[selftest] WLAN: {wlan}");
    println!("[selftest] DET: {}", cometa_core::detect::selftest_line());
    println!(
        "[selftest] HID Legion: {}",
        cometa_core::legion_hid::status_line()
    );
    println!("[selftest] FUENTES: Geist embebida (proporcional y monoespaciada)");
    println!(
        "[selftest] DIRS: config={} · vuelos={} · extraíble={}",
        cred::config_dir().display(),
        cred::flights_dir().display(),
        cred::flights_dir_on_removable()
    );
    if udp.is_ok() {
        println!("[selftest] OK");
        0
    } else {
        println!("[selftest] FALLO");
        1
    }
}

fn run_gui(
    args: cli::Args,
    controller: Controller,
    settings: Settings,
    settings_path: PathBuf,
) -> i32 {
    let screenshot = std::env::var_os("COMETA_SCREENSHOT").map(PathBuf::from);
    let start_menu = std::env::var("COMETA_MENU")
        .ok()
        .and_then(|v| match v.as_str() {
            "conexion" => Some(menu::Tab::Connection),
            "ajustes" => Some(menu::Tab::Settings),
            "registro" => Some(menu::Tab::Log),
            "replay" => Some(menu::Tab::Replay),
            "mando" => Some(menu::Tab::Pad),
            "fauna" => Some(menu::Tab::Fauna),
            "asistente" => Some(menu::Tab::Assistant),
            _ => None,
        });
    let start_replay = std::env::var_os("COMETA_REPLAY").map(PathBuf::from);
    let demo_close_s = std::env::var("COMETA_DEMO_CLOSE")
        .ok()
        .and_then(|v| v.trim().parse::<f64>().ok());
    // COMETA_SIZE=960x600 permite comprobar la UI en la ventana mínima sin
    // tocar el ratón (mismo truco que COMETA_SCREENSHOT para verificar diseño).
    let inner_size = std::env::var("COMETA_SIZE")
        .ok()
        .and_then(|v| {
            let (w, h) = v.split_once('x')?;
            Some([w.trim().parse::<f32>().ok()?, h.trim().parse::<f32>().ok()?])
        })
        .unwrap_or([1280.0, 800.0]);
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Cometa")
        .with_app_id("cometa-rs")
        .with_inner_size(inner_size)
        .with_min_inner_size([960.0, 600.0])
        .with_icon(window_icon());
    if cfg!(windows) {
        // La Legion es una consola: sin barra de título ni de tareas (F11 lo alterna).
        viewport = viewport.with_fullscreen(true);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    let result = eframe::run_native(
        "Cometa",
        options,
        Box::new(move |cc| {
            Ok(Box::new(CometaApp::new(
                cc,
                AppOptions {
                    args,
                    settings,
                    controller,
                    screenshot,
                    demo_close_s,
                    settings_path,
                    start_menu,
                    start_replay,
                },
            )))
        }),
    );
    match result {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("Cometa: no se pudo abrir la ventana: {e}");
            1
        }
    }
}

fn run_headless(
    args: cli::Args,
    mut controller: Controller,
    settings: Settings,
    _log: Arc<LogSink>,
) -> i32 {
    let kind = if args.ble {
        ConnectKind::Ble
    } else if args.no_wifi {
        ConnectKind::Udp
    } else if !args.ssid.is_empty() && !args.psk.is_empty() {
        ConnectKind::Wifi {
            ssid: args.ssid.clone(),
            psk: args.psk.clone(),
        }
    } else {
        eprintln!("[error] En --headless indica --ble, --no-wifi o --ssid/--psk.");
        return 2;
    };
    controller.connect(kind, args.ip.clone(), args.port);
    let mut last_banner = String::new();
    let mut last_print = Instant::now() - Duration::from_secs(2);
    loop {
        std::thread::sleep(Duration::from_millis(200));
        for event in controller.poll_connect() {
            match event {
                ConnectEvent::Done(ok) => {
                    controller.start_session(
                        *ok,
                        &args.ip,
                        args.port,
                        // Siempre SEGURO: en headless no hay forma de quitarlo con
                        // confirmación, así que nunca manda mandos al dron.
                        true,
                        settings.gain,
                        &settings,
                        args.record.clone(),
                    );
                }
                ConnectEvent::Failed(msg) => {
                    println!("[error] {msg}");
                    controller.disconnect(false);
                    return 1;
                }
            }
        }
        controller.poll_retry();
        let (stage, text) = controller.banner();
        let line = format!("[{stage}] {text}");
        if line != last_banner && !text.is_empty() {
            println!("{line}");
            last_banner = line;
        }
        if stage == "error" {
            controller.disconnect(false);
            return 1;
        }
        if last_print.elapsed() >= Duration::from_secs(1) {
            last_print = Instant::now();
            if let Some(s) = controller.snapshot() {
                let batt = s
                    .batt
                    .map(|b| format!("{}%", b.soc))
                    .unwrap_or_else(|| "—".into());
                let alt = s
                    .osd
                    .as_ref()
                    .map(|o| format!("{:.1}m", o.height_m))
                    .unwrap_or_else(|| "—".into());
                println!(
                    "[{}] {} | tx={} rx={} vid_pkts={} kept={} dec={} bat={} alt={}",
                    s.stage.as_str(),
                    s.status_text,
                    s.tx_packets,
                    s.rx_packets,
                    s.video_packets,
                    s.video_kept,
                    s.video_decoded,
                    batt,
                    alt
                );
                if s.stage == cometa_core::session::Stage::Error {
                    controller.disconnect(false);
                    return 1;
                }
            }
        }
        let done = controller
            .session
            .as_ref()
            .map(|s| !s.is_running())
            .unwrap_or(false);
        if done {
            controller.disconnect(false);
            return 0;
        }
    }
}
