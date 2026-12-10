//! Fuente de vídeo de una **capturadora HDMI-USB** (UVC) para recibir el vídeo
//! de un VRX externo, como el BETAFPV P1 HD VRX por mini-HDMI.
//!
//! El resto de la app no sabe de dónde viene la imagen: esta fuente escribe en
//! el mismo `frame_slot` del `VideoWorker` que el vídeo HEVC del Neo, y por eso
//! el HUD, las detecciones y la grabación funcionan igual encima.
//!
//! Se apoya en ffmpeg con `avdevice` (ya presente en la build estándar), así que
//! **no añade dependencias**. En Windows abre por `dshow` y en Linux/macOS por
//! `v4l2`/`avfoundation`; el nombre del dispositivo lo da el sistema.
#![cfg(feature = "ffmpeg")]

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use ffmpeg_next as ffmpeg;

use crate::video::{RgbFrame, VideoWorker};

/// Resoluciones que interesa intentar, de mejor a peor. La capturadora negocia
/// la que pueda: muchos adaptadores baratos no dan 1080p60 y sí 1080p30.
pub const WANTED_SIZES: [(u32, u32, u32); 3] =
    [(1920, 1080, 60), (1920, 1080, 30), (1280, 720, 60)];

/// Nombre del formato de entrada de ffmpeg para este sistema.
pub fn input_format() -> &'static str {
    if cfg!(windows) {
        "dshow"
    } else if cfg!(target_os = "macos") {
        "avfoundation"
    } else {
        "v4l2"
    }
}

/// URL de entrada de ffmpeg para un dispositivo concreto.
///
/// En Windows `dshow` pide `video=<nombre>` (el nombre tal cual aparece en el
/// sistema, p. ej. «USB Video»). En Linux es `/dev/videoN` y en macOS el índice
/// del dispositivo de vídeo.
pub fn device_url(device: &str) -> String {
    if cfg!(windows) {
        format!("video={device}")
    } else {
        device.to_string()
    }
}

/// Lista los dispositivos de vídeo que ffmpeg ve. Devuelve (nombre, etiqueta).
///
/// Se usa al pulsar BUSCAR en la UI. Si ffmpeg no puede enumerar, devuelve una
/// lista vacía: la UI deja escribirlo a mano.
pub fn candidates() -> Vec<(String, String)> {
    // ffmpeg no expone enumeración por API en ffmpeg-next: se consultan las
    // fuentes del sistema. En Windows, `dshow` enumera al abrir; en Linux se
    // leen los /dev/videoN y en macOS se pregunta a avfoundation por su ayuda.
    #[cfg(target_os = "linux")]
    {
        let mut out = Vec::new();
        for i in 0..16 {
            let path = format!("/dev/video{i}");
            if std::path::Path::new(&path).exists() {
                out.push((path.clone(), format!("cámara {i}")));
            }
        }
        return out;
    }
    #[cfg(target_os = "macos")]
    {
        return avfoundation_devices();
    }
    #[cfg(windows)]
    {
        return dshow_devices();
    }
    #[allow(unreachable_code)]
    Vec::new()
}

/// En macOS, `-f avfoundation -list_devices 1` imprime los índices por stderr.
#[cfg(target_os = "macos")]
fn avfoundation_devices() -> Vec<(String, String)> {
    let ffmpeg = std::env::var("FFMPEG_BIN").unwrap_or_else(|_| "ffmpeg".into());
    let out = std::process::Command::new(ffmpeg)
        .args([
            "-hide_banner",
            "-f",
            "avfoundation",
            "-list_devices",
            "true",
            "-i",
            "",
        ])
        .output();
    let Ok(out) = out else { return Vec::new() };
    let text = String::from_utf8_lossy(&out.stderr);
    let mut devices = Vec::new();
    let mut in_video = false;
    for line in text.lines() {
        if line.contains("AVFoundation video devices") {
            in_video = true;
            continue;
        }
        if line.contains("AVFoundation audio devices") {
            in_video = false;
        }
        if !in_video {
            continue;
        }
        // "  [0] FaceTime HD Camera"
        let Some(bracket) = line.find('[') else {
            continue;
        };
        let Some(close) = line[bracket..].find(']') else {
            continue;
        };
        let idx = line[bracket + 1..bracket + close].trim().to_string();
        let name = line[bracket + close + 1..].trim().to_string();
        if idx.parse::<u32>().is_ok() && !name.is_empty() {
            devices.push((idx, name));
        }
    }
    devices
}

/// En Windows, `-f dshow -list_devices 1` imprime los nombres por stderr.
#[cfg(windows)]
fn dshow_devices() -> Vec<(String, String)> {
    let ffmpeg = std::env::var("FFMPEG_BIN").unwrap_or_else(|_| "ffmpeg".into());
    let out = std::process::Command::new(ffmpeg)
        .args([
            "-hide_banner",
            "-f",
            "dshow",
            "-list_devices",
            "true",
            "-i",
            "dummy",
        ])
        .output();
    let Ok(out) = out else { return Vec::new() };
    let text = String::from_utf8_lossy(&out.stderr);
    let mut devices = Vec::new();
    let mut in_video = false;
    for line in text.lines() {
        if line.contains("DirectShow video devices") {
            in_video = true;
            continue;
        }
        if line.contains("DirectShow audio devices") {
            in_video = false;
        }
        if !in_video || !line.contains('"') {
            continue;
        }
        // [dshow @ ...]  "USB Video"
        let parts: Vec<&str> = line.split('"').collect();
        if parts.len() >= 3 {
            let name = parts[1].to_string();
            if !name.is_empty() && !name.starts_with('@') {
                devices.push((name.clone(), name));
            }
        }
    }
    devices
}

/// Hilo que lee la capturadora y publica cada frame en el worker.
pub struct CaptureSource {
    stop: Arc<AtomicBool>,
    frames: Arc<AtomicU64>,
    errors: Arc<AtomicU64>,
    last_error: Arc<std::sync::Mutex<String>>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl CaptureSource {
    pub fn frames(&self) -> u64 {
        self.frames.load(Ordering::Relaxed)
    }

    pub fn last_error(&self) -> String {
        self.last_error.lock().unwrap().clone()
    }

    /// Veces que ha fallado la apertura o la lectura (para el diagnóstico).
    pub fn errors(&self) -> u64 {
        self.errors.load(Ordering::Relaxed)
    }

    /// Abre el dispositivo y empieza a publicar en `worker`.
    ///
    /// Devuelve error inmediato solo si el hilo no arranca; el fallo de apertura
    /// del dispositivo se refleja en `last_error` mientras el hilo reintenta.
    pub fn start(device: String, worker: Arc<VideoWorker>) -> Result<Self, String> {
        let stop = Arc::new(AtomicBool::new(false));
        let frames = Arc::new(AtomicU64::new(0));
        let errors = Arc::new(AtomicU64::new(0));
        let last_error = Arc::new(std::sync::Mutex::new(String::new()));
        let (s, f, e, le) = (
            stop.clone(),
            frames.clone(),
            errors.clone(),
            last_error.clone(),
        );
        let handle = std::thread::Builder::new()
            .name("cometa-capture".into())
            .spawn(move || capture_loop(device, worker, s, f, e, le))
            .map_err(|err| format!("no se pudo arrancar la captura: {err}"))?;
        Ok(Self {
            stop,
            frames,
            errors,
            last_error,
            handle: Some(handle),
        })
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for CaptureSource {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Lazo de captura: abre con la primera resolución que negocie y publica frames.
fn capture_loop(
    device: String,
    worker: Arc<VideoWorker>,
    stop: Arc<AtomicBool>,
    frames: Arc<AtomicU64>,
    errors: Arc<AtomicU64>,
    last_error: Arc<std::sync::Mutex<String>>,
) {
    let url = device_url(&device);
    let fmt = input_format();
    while !stop.load(Ordering::SeqCst) {
        let opened = open_device(fmt, &url, &stop);
        match opened {
            Ok((mut ictx, stream_index, mut decoder)) => {
                last_error.lock().unwrap().clear();
                let mut scaler: Option<ffmpeg::software::scaling::Context> = None;
                'read: while !stop.load(Ordering::SeqCst) {
                    let mut got = false;
                    for (stream, packet) in ictx.packets() {
                        if stop.load(Ordering::SeqCst) {
                            break 'read;
                        }
                        if stream.index() != stream_index {
                            continue;
                        }
                        got = true;
                        if decoder.send_packet(&packet).is_err() {
                            continue;
                        }
                        let mut frame = ffmpeg::frame::Video::empty();
                        while decoder.receive_frame(&mut frame).is_ok() {
                            if let Some(rgb) = to_rgb(&mut scaler, &frame) {
                                // Mismo punto de entrada que el vídeo HEVC: el
                                // HUD, FAUNA y la grabación no distinguen.
                                *worker.frame_slot.lock().unwrap() = Some(rgb);
                                frames.fetch_add(1, Ordering::Relaxed);
                            }
                        }
                    }
                    if !got {
                        // Sin paquetes (fuente muda): no quemar CPU.
                        std::thread::sleep(Duration::from_millis(5));
                    }
                }
                return;
            }
            Err(e) => {
                *last_error.lock().unwrap() = e.clone();
                errors.fetch_add(1, Ordering::Relaxed);
                // Reintento con espera: la capturadora puede tardar en aparecer
                // o estar ocupada por OBS al arrancar.
                for _ in 0..40 {
                    if stop.load(Ordering::SeqCst) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
        }
    }
}

type Opened = (
    ffmpeg::format::context::Input,
    usize,
    ffmpeg::decoder::Video,
);

/// Abre el dispositivo probando las resoluciones que interesan.
fn open_device(fmt: &str, url: &str, stop: &AtomicBool) -> Result<Opened, String> {
    crate::decode::init_ffmpeg_public();
    // Sin registrar los dispositivos, avformat no conoce «dshow» ni «v4l2».
    ffmpeg::device::register_all();
    let Some(device) = video_device_by_name(fmt) else {
        return Err(format!(
            "ffmpeg no conoce el formato de entrada «{fmt}» (¿build sin avdevice?)"
        ));
    };
    let mut last = String::new();
    for (w, h, fps) in WANTED_SIZES {
        if stop.load(Ordering::SeqCst) {
            return Err("captura detenida".into());
        }
        let mut opts = ffmpeg::Dictionary::new();
        opts.set("framerate", &fps.to_string());
        opts.set("video_size", &format!("{w}x{h}"));
        // Baja latencia: sin análisis largo del flujo.
        opts.set("probesize", "32");
        opts.set("analyzeduration", "0");
        match ffmpeg::format::open_with(&url, &device, opts) {
            Ok(ffmpeg::format::Context::Input(ictx)) => {
                let Some(stream) = ictx.streams().best(ffmpeg::media::Type::Video) else {
                    last = format!("{w}x{h}@{fps}: sin pista de vídeo");
                    continue;
                };
                let index = stream.index();
                let params = stream.parameters();
                match ffmpeg::codec::context::Context::from_parameters(params)
                    .and_then(|c| c.decoder().open())
                    .and_then(|d| d.video())
                {
                    Ok(dec) => return Ok((ictx, index, dec)),
                    Err(e) => last = format!("{w}x{h}@{fps}: decoder {e:?}"),
                }
            }
            Ok(_) => last = "no es una entrada".into(),
            Err(e) => last = format!("{w}x{h}@{fps}: {e:?}"),
        }
    }
    Err(format!("no se pudo abrir «{url}» ({fmt}): {last}"))
}

/// Busca el formato de dispositivo de vídeo por nombre (dshow, v4l2, avfoundation).
fn video_device_by_name(name: &str) -> Option<ffmpeg::Format> {
    ffmpeg::device::input::video().find(|f| f.name().eq_ignore_ascii_case(name))
}

/// Frame de la capturadora → RGB listo para la textura de egui.
fn to_rgb(
    scaler: &mut Option<ffmpeg::software::scaling::Context>,
    frame: &ffmpeg::frame::Video,
) -> Option<RgbFrame> {
    let (w, h) = (frame.width(), frame.height());
    if w == 0 || h == 0 {
        return None;
    }
    if scaler.is_none() {
        *scaler = Some(
            ffmpeg::software::scaling::Context::get(
                frame.format(),
                w,
                h,
                ffmpeg::format::Pixel::RGB24,
                w,
                h,
                ffmpeg::software::scaling::Flags::FAST_BILINEAR,
            )
            .ok()?,
        );
    }
    let mut rgb = ffmpeg::frame::Video::empty();
    scaler.as_mut()?.run(frame, &mut rgb).ok()?;
    Some(RgbFrame {
        rgb: rgb.data(0).to_vec(),
        width: w,
        height: h,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_format_matches_the_platform() {
        let f = input_format();
        assert!(
            ["dshow", "avfoundation", "v4l2"].contains(&f),
            "formato: {f}"
        );
        if cfg!(windows) {
            assert_eq!(f, "dshow");
        }
    }

    #[test]
    fn windows_devices_use_the_dshow_syntax() {
        let url = device_url("USB Video");
        if cfg!(windows) {
            assert_eq!(url, "video=USB Video");
        } else {
            assert_eq!(url, "USB Video");
        }
    }

    #[test]
    fn wanted_sizes_start_at_1080p60_and_degrade() {
        assert_eq!(WANTED_SIZES[0], (1920, 1080, 60));
        assert!(WANTED_SIZES.iter().any(|(w, h, _)| *w == 1280 && *h == 720));
    }
}
