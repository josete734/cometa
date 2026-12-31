//! Cometa: estación de tierra para drones. Port de ally-neo 1.7.2.
//!
//! Arranque: CLI → (selftest/demo) → instancia única → recuperación de perfiles Wi-Fi →
//! ajustes → ventana (o modo headless). Nunca se vuelca argv al registro: lleva la PSK.
//!
//! En release el exe es de subsistema GUI (sin consola detrás de la ventana): `--version`,
//! `--selftest` y `--headless` escriben en stdout solo si se redirige, y PowerShell no los
//! espera con `&` (usar `Start-Process -Wait` o un .bat).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod autopilot;
mod banco;
mod basemap;
mod bridge;
mod capture;
mod chat;
mod cli;
mod clipboard;
mod controller;
mod devices;
mod enaire;
mod field;
mod forest_cli;
mod format;
mod guide_replay;
mod i18n;
mod keys;
mod lab;
mod layout;
mod menu;
mod minimap;
mod pad_wizard;
mod stream;

mod atlas_ui;
mod map_studio;
mod mission;
mod missions_ui;
mod models;
mod offline;
mod player;
mod record;
mod recovery;
mod report;
mod shell;
mod single_instance;
mod theme;
mod traffic;
mod voice;
mod weather;
mod web_panel;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use cometa_core::cred;
use cometa_core::detect::gpu;
use cometa_core::logbuf::install_crash_hook;
use cometa_core::session::LogSink;
use cometa_core::settings::Settings;

use app::AppOptions;
use controller::{ConnectEvent, ConnectKind, Controller};

fn main() {
    let code = run();
    std::process::exit(code);
}

/// Cometa de la barra de tareas y de la ventana.
fn window_icon() -> tao::window::Icon {
    const PNG: &[u8] = include_bytes!("../assets/icon.png");
    let img = image::load_from_memory(PNG)
        .expect("icon.png embebido")
        .to_rgba8();
    let (w, h) = img.dimensions();
    tao::window::Icon::from_rgba(img.into_raw(), w, h).expect("icon.png embebido")
}

/// Read the packaging fixture only. Never resolve a default user profile,
/// start the GUI, or log the supplied path or any of its settings.
fn check_upgrade_profile(profile: &std::path::Path) -> bool {
    if !profile.is_absolute() {
        return false;
    }
    let settings = Settings::load(profile.join("settings.json"));
    settings.fast_render && !settings.check_updates && i18n::saved_language(profile) == Some("ca")
}

fn run() -> i32 {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    if raw.first().map(String::as_str) == Some("--check-upgrade-profile") {
        if raw.len() == 2 && check_upgrade_profile(std::path::Path::new(&raw[1])) {
            println!("OK UPGRADE PROFILE");
            return 0;
        }
        eprintln!("Upgrade profile check failed.");
        return 1;
    }
    if raw.first().map(String::as_str) == Some(gpu::FLAG) {
        let dll = raw.get(1).map_or("", String::as_str);
        let in_use = raw.get(2..).unwrap_or_default();
        let tried = gpu::check(std::path::Path::new(dll), in_use);
        let (Ok(line) | Err(line)) = &tried;
        println!("{line}");
        return i32::from(tried.is_err());
    }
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
    log.info(&format!(
        "[app] start version={} os={} arch={} dry={} udp={}:{}",
        cometa_core::VERSION,
        std::env::consts::OS,
        std::env::consts::ARCH,
        args.dry,
        args.ip,
        args.port
    ));

    if args.selftest {
        #[cfg(windows)]
        let _hid = cometa_core::legion_hid::spawn_reader();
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

    // También --demo permite volver al inicio con F9, por eso necesita
    // el mismo bloqueo de instancia antes de poder abrir conexiones.
    // Tras actualizar, la versión anterior tarda en cerrarse: su apagado espera
    // hasta 15 s al hilo de Wi-Fi y a los remux pendientes.
    let after_update = std::env::var_os("COMETA_AFTER_UPDATE").is_some();
    let mut guard = single_instance::acquire(&config);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(45);
    while after_update && matches!(guard, Ok(None)) && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(250));
        guard = single_instance::acquire(&config);
    }
    let _guard = match guard {
        Ok(Some(g)) => g,
        Ok(None) => {
            let msg = "Cometa ya está abierta. Usa la ventana actual o cierra la aplicación antes de volver a abrirla.";
            log.warn("[app] single_instance_conflict");
            eprintln!("Cometa: {msg}");
            if !args.headless && !after_update {
                i18n::init();
                let _ = rfd::MessageDialog::new()
                    .set_title(i18n::t("Cometa ya está abierta"))
                    .set_description(i18n::t(msg))
                    .set_level(rfd::MessageLevel::Warning)
                    .show();
            }
            return 3;
        }
        Err(err) => {
            let msg = "No se pudo obtener acceso exclusivo. Cierra otras copias de Cometa y comprueba que puedes escribir en la carpeta de configuración.";
            log.error(&format!("[app] instance_lock_failed kind={:?}", err.kind()));
            i18n::init();
            let message = i18n::t(msg);
            eprintln!("Cometa: {message} ({err})");
            if !args.headless {
                // La ruta ayuda a reparar permisos. Solo se muestra en el aviso local.
                let _ = rfd::MessageDialog::new()
                    .set_title(i18n::t("No se pudo iniciar Cometa"))
                    .set_description(format!("{message}\n\n{}\n{err}", config.display()))
                    .set_level(rfd::MessageLevel::Error)
                    .show();
            }
            return 1;
        }
    };

    // Lector del HID de la Legion (solo Windows): alimenta el aviso de MANDO MUDO.
    #[cfg(windows)]
    {
        let _hid = cometa_core::legion_hid::spawn_reader();
    }
    let settings_path = config.join("settings.json");
    match cometa_core::emit::scrub_settings_file(&settings_path) {
        Ok(true) => log.info("[settings] legacy_stream_secrets_scrubbed"),
        Ok(false) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => log.warn(&format!("[settings] scrub_failed err=\"{e}\"")),
    }
    let stored = Settings::try_load(&settings_path);
    let settings_lost = stored.is_none();
    if settings_lost {
        let kept = config.join("settings.json.bak").exists();
        log.warn(&format!(
            "[settings] unreadable using=defaults backup_exists={kept}"
        ));
    }
    let settings = stored.unwrap_or_default();
    if args.sw_decode {
        cometa_core::decode::force_sw(true);
        log.info("[video] hevc_decode=software forced_by=sw_decode_flag");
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
        "[storage] flights_dir=\"{}\" source={}",
        flights.display(),
        if settings.flights_dir_override.is_some() {
            "manual_override"
        } else if cfg!(any(windows, unix)) && cometa_core::cred::flights_dir_on_removable() {
            "removable"
        } else {
            "local_fallback"
        }
    ));
    log.info(&format!("[settings] {}", settings.summary()));
    let mut controller = Controller::new(log.clone());
    controller.ble_address = args.ble_address.clone();
    controller.wake_ap = args.wake_ap;
    controller.record_path = args.record.clone();

    // Updates preserve the command line. A demo launched after a swap
    // must release the previous executable too, before F9 can resume.
    #[cfg(windows)]
    if let Ok(exe) = std::env::current_exe() {
        if let Err(err) = cometa_core::update::cleanup_old(&exe) {
            log.warn(&format!("[update] cleanup_old_failed err=\"{err}\""));
        }
    }
    gpu::start();
    if args.demo {
        return run_gui(args, controller, settings, settings_path, settings_lost);
    }
    cleanup_orphan_parts(&config.join("maps"), PartialFile::Map);
    cleanup_orphan_parts(
        &cometa_core::detect::manifest::models_dir(),
        PartialFile::Weight,
    );
    #[cfg(windows)]
    {
        let restored =
            cometa_core::wifi::restore_orphaned_profiles(&config.join("paused_profiles.json"));
        if !restored.is_empty() {
            // Solo el número: los nombres de las redes de casa no van al registro.
            log.info(&format!(
                "[wifi] restored_profiles count={}",
                restored.len()
            ));
        }
    }
    if args.headless {
        return run_headless(args, controller, settings, log);
    }
    run_gui(args, controller, settings, settings_path, settings_lost)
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
    match &video {
        Ok(line) => println!("[selftest] VÍDEO: {line}"),
        Err(e) => println!("[selftest] VÍDEO: FALLO: {e}"),
    }
    println!("[selftest] WLAN: {wlan}");
    let runtime = cometa_core::detect::runtime_check();
    println!(
        "[selftest] ONNX Runtime: {}",
        if runtime.is_ok() {
            "OK"
        } else {
            "no disponible"
        }
    );
    let catalog = cometa_core::detect::Catalog::load();
    for model in &catalog.models {
        println!(
            "[selftest] ONNX {} · {}",
            model.spec.id,
            models::status(model)
        );
    }
    println!("[selftest] DET: {}", cometa_core::detect::selftest_line());
    println!(
        "[selftest] HID Legion: {}",
        cometa_core::legion_hid::status_line()
    );
    println!(
        "[selftest] SIN PROBAR: Bluetooth, enlace Wi-Fi con el dron, telemetría y vídeo en directo"
    );
    if udp.is_ok() && video.is_ok() {
        println!("[selftest] OK LOCAL (UDP loopback + conversión de vídeo)");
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
    settings_lost: bool,
) -> i32 {
    // Resolve the process-wide language once, before building any windows.
    // Constructing a view must not reset other views to the host's locale.
    i18n::init();
    let demo_close_s = std::env::var("COMETA_DEMO_CLOSE")
        .ok()
        .and_then(|v| v.trim().parse::<f64>().ok());
    shell::run(
        AppOptions {
            args,
            settings,
            controller,
            demo_close_s,
            settings_path,
            settings_lost,
        },
        window_icon(),
    )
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
        controller.poll();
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
                    .battery_percent()
                    .map(|soc| format!("{soc}%"))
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

#[derive(Clone, Copy)]
enum PartialFile {
    Map,
    Weight,
}

/// Model directories can be shared or set by the user. Restrict recovery to
/// Cometa scratch names and leave recent transfers from other profiles alone.
fn cleanup_orphan_parts(dir: &std::path::Path, kind: PartialFile) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(stem) = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_suffix(".part"))
        else {
            continue;
        };
        let ours = match kind {
            PartialFile::Map => stem.len() == 64 && stem.bytes().all(|b| b.is_ascii_hexdigit()),
            PartialFile::Weight => stem
                .strip_prefix(".download-")
                .is_some_and(|id| id.len() == 6 && id.bytes().all(|b| b.is_ascii_alphanumeric())),
        };
        if ours
            && path.symlink_metadata().is_ok_and(|m| {
                m.is_file()
                    && m.modified()
                        .ok()
                        .and_then(|t| t.elapsed().ok())
                        .is_some_and(|age| age.as_secs() > 86400)
            })
        {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[test]
fn upgrade_profile_requires_both_nondefault_settings_and_a_saved_language() {
    let tmp = tempfile::tempdir().unwrap();
    let profile = tmp.path();
    let settings = profile.join("settings.json");
    let language = profile.join("language");
    let original = br#"{"check_updates":false,"fast_render":true}"#;
    std::fs::write(&settings, original).unwrap();
    assert!(!check_upgrade_profile(profile));
    for tag in ["system", "en", "unknown"] {
        std::fs::write(&language, tag).unwrap();
        assert!(!check_upgrade_profile(profile));
    }
    std::fs::write(&language, "ca").unwrap();
    assert!(check_upgrade_profile(profile));
    assert_eq!(std::fs::read(&settings).unwrap(), original);
    assert_eq!(std::fs::read(&language).unwrap(), b"ca");
    for data in [
        "malformed",
        r#"{"check_updates":false}"#,
        r#"{"fast_render":true}"#,
    ] {
        std::fs::write(&settings, data).unwrap();
        assert!(!check_upgrade_profile(profile));
    }
    std::fs::remove_file(settings).unwrap();
    assert!(!check_upgrade_profile(profile));
}

#[test]
fn startup_keeps_other_and_in_progress_downloads() {
    use std::time::{Duration, SystemTime};
    let d = tempfile::tempdir().unwrap();
    let dir = d.path();
    let map = format!("{}.part", "a".repeat(64));
    let old = ".download-Abc12x.part";
    let recent = ".download-xyZ789.part";
    for name in [&map[..], old, recent, "family.onnx.part"] {
        let file = std::fs::File::create(dir.join(name)).unwrap();
        if name != recent {
            file.set_modified(SystemTime::now() - Duration::from_secs(2 * 86400))
                .unwrap();
        }
    }
    cleanup_orphan_parts(dir, PartialFile::Weight);
    assert!(!dir.join(old).exists());
    assert!(dir.join(&map).exists());
    cleanup_orphan_parts(dir, PartialFile::Map);
    assert!(!dir.join(map).exists());
    assert!(dir.join("family.onnx.part").exists());
    assert!(dir.join(recent).exists());
}
