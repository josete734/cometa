//! Fuente de vídeo de una **capturadora HDMI-USB** (UVC) para recibir la imagen
//! de un VRX externo, como el BETAFPV P1 HD VRX por mini-HDMI.
//!
//! El resto de la app no sabe de dónde viene la imagen: esta fuente escribe en
//! el mismo `frame_slot` del `VideoWorker` que el vídeo HEVC del Neo, y por eso
//! el HUD, las detecciones y la grabación funcionan igual encima.
//!
//! Se apoya en ffmpeg con `avdevice` (ya presente en la build por defecto), así
//! que **no añade dependencias**. Sin la feature `ffmpeg` la API sigue
//! existiendo y `start()` devuelve un error claro, para que la UI compile y
//! pueda explicarlo en vez de romperse.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use crate::video::VideoWorker;

/// ¿Esta build puede abrir una capturadora? La UI lo consulta en vez de mirar
/// features de otro crate (un `cfg!` ajeno mentía y decía «no hay ffmpeg»
/// cuando sí lo había).
pub const AVAILABLE: bool = cfg!(feature = "ffmpeg");

/// Resoluciones que interesa intentar, de mejor a peor. Muchos adaptadores
/// baratos no dan 1080p60 y sí 1080p30.
pub const WANTED_SIZES: [(u32, u32, u32); 3] =
    [(1920, 1080, 60), (1920, 1080, 30), (1280, 720, 60)];

/// Formato de entrada de ffmpeg para este sistema.
pub fn input_format() -> &'static str {
    if cfg!(windows) {
        "dshow"
    } else if cfg!(target_os = "macos") {
        "avfoundation"
    } else {
        "v4l2"
    }
}

/// URL de entrada para un dispositivo concreto.
///
/// En Windows `dshow` pide `video=<nombre>` (tal cual lo lista el sistema). En
/// Linux es `/dev/videoN` y en macOS el índice de avfoundation.
pub fn device_url(device: &str) -> String {
    if cfg!(windows) {
        format!("video={device}")
    } else {
        device.to_string()
    }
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
    /// Abre el dispositivo y empieza a publicar en `worker`.
    pub fn start(device: String, worker: Arc<VideoWorker>) -> Result<Self, String> {
        if !AVAILABLE {
            return Err("esta build no incluye ffmpeg".into());
        }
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
        #[cfg(feature = "ffmpeg")]
        let handle = Some(
            std::thread::Builder::new()
                .name("cometa-capture".into())
                .spawn(move || engine::capture_loop(device, worker, s, f, e, le))
                .map_err(|err| format!("no se pudo arrancar la captura: {err}"))?,
        );
        #[cfg(not(feature = "ffmpeg"))]
        {
            let _ = (device, worker, s, f, e, le);
            Err("esta build no incluye ffmpeg".into())
        }
        #[cfg(feature = "ffmpeg")]
        Ok(Self {
            stop,
            frames,
            errors,
            last_error,
            handle,
        })
    }

    pub fn frames(&self) -> u64 {
        self.frames.load(Ordering::Relaxed)
    }

    /// Veces que ha fallado la apertura o la lectura (diagnóstico).
    pub fn errors(&self) -> u64 {
        self.errors.load(Ordering::Relaxed)
    }

    pub fn last_error(&self) -> String {
        self.last_error.lock().unwrap().clone()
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

/// Lista los dispositivos de vídeo que el sistema ofrece. Con la feature
/// `ffmpeg` se pregunta a ffmpeg; sin ella, se enumeran las rutas del sistema.
pub fn candidates() -> Vec<(String, String)> {
    #[cfg(feature = "ffmpeg")]
    {
        engine::candidates()
    }
    #[cfg(not(feature = "ffmpeg"))]
    {
        Vec::new()
    }
}

#[cfg(feature = "ffmpeg")]
mod engine {
    use super::*;
    use ffmpeg_next as ffmpeg;
    use std::time::Duration;

    /// Lazo de captura: abre con la mejor resolución que negocie y publica.
    pub(super) fn capture_loop(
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
            match open_device(fmt, &url, &stop) {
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
                                    // Mismo punto de entrada que el vídeo HEVC.
                                    *worker.frame_slot.lock().unwrap() = Some(rgb);
                                    frames.fetch_add(1, Ordering::Relaxed);
                                }
                            }
                        }
                        if !got {
                            std::thread::sleep(Duration::from_millis(5));
                        }
                    }
                    return;
                }
                Err(e) => {
                    *last_error.lock().unwrap() = e;
                    errors.fetch_add(1, Ordering::Relaxed);
                    // Reintento con espera: la capturadora puede tardar en
                    // aparecer o estar ocupada por OBS.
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
            opts.set("probesize", "32");
            opts.set("analyzeduration", "0");
            match ffmpeg::format::open_with(url, &device, opts) {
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

    /// Formato de dispositivo de vídeo por nombre (dshow, v4l2, avfoundation).
    fn video_device_by_name(name: &str) -> Option<ffmpeg::Format> {
        ffmpeg::device::input::video().find(|f| f.name().eq_ignore_ascii_case(name))
    }

    /// Frame → RGB listo para la textura de egui.
    fn to_rgb(
        scaler: &mut Option<ffmpeg::software::scaling::Context>,
        frame: &ffmpeg::frame::Video,
    ) -> Option<crate::video::RgbFrame> {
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
        Some(crate::video::RgbFrame {
            rgb: rgb.data(0).to_vec(),
            width: w,
            height: h,
        })
    }

    /// Dispositivos de vídeo del sistema.
    pub(super) fn candidates() -> Vec<(String, String)> {
        #[cfg(target_os = "macos")]
        {
            return ffmpeg_list(
                "avfoundation",
                &["-f", "avfoundation", "-list_devices", "true", "-i", ""],
                "AVFoundation video devices",
                "AVFoundation audio devices",
            );
        }
        #[cfg(windows)]
        {
            return ffmpeg_list(
                "dshow",
                &["-f", "dshow", "-list_devices", "true", "-i", "dummy"],
                "DirectShow video devices",
                "DirectShow audio devices",
            );
        }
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
        #[allow(unreachable_code)]
        Vec::new()
    }

    /// Ejecuta `ffmpeg <args>` y extrae los nombres entre comillas de la sección
    /// de vídeo de su stderr. El binario se puede forzar con `FFMPEG_BIN`.
    #[cfg(any(windows, target_os = "macos"))]
    fn ffmpeg_list(_fmt: &str, args: &[&str], start: &str, end: &str) -> Vec<(String, String)> {
        let bin = std::env::var("FFMPEG_BIN").unwrap_or_else(|_| "ffmpeg".into());
        let Ok(out) = std::process::Command::new(bin).args(args).output() else {
            return Vec::new();
        };
        let text = String::from_utf8_lossy(&out.stderr);
        let mut devices = Vec::new();
        let mut in_video = false;
        for line in text.lines() {
            if line.contains(start) {
                in_video = true;
                continue;
            }
            if line.contains(end) {
                in_video = false;
            }
            if !in_video {
                continue;
            }
            // Dos formas: [N] Nombre  (mac) o  "Nombre"  (Windows).
            if let Some((idx, name)) = numbered(line) {
                devices.push((idx, name));
            } else if let Some(name) = quoted(line) {
                devices.push((name.clone(), name));
            }
        }
        devices
    }

    /// «[0] FaceTime HD Camera» → ("0", "FaceTime HD Camera").
    #[cfg(any(windows, target_os = "macos"))]
    fn numbered(line: &str) -> Option<(String, String)> {
        let open = line.find('[')?;
        let close = line[open..].find(']')?;
        let idx = line[open + 1..open + close].trim();
        if idx.parse::<u32>().is_err() {
            return None;
        }
        let name = line[open + close + 1..].trim();
        if name.is_empty() {
            return None;
        }
        Some((idx.to_string(), name.to_string()))
    }

    /// «"USB Video"» → Some("USB Video").
    #[cfg(any(windows, target_os = "macos"))]
    fn quoted(line: &str) -> Option<String> {
        let parts: Vec<&str> = line.split('"').collect();
        if parts.len() < 3 {
            return None;
        }
        let name = parts[1].trim();
        if name.is_empty() || name.starts_with('@') {
            return None;
        }
        Some(name.to_string())
    }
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

    /// La disponibilidad tiene que contar la feature real del crate, no una
    /// ajena: un `cfg!` mal puesto decía «no hay ffmpeg» con ffmpeg presente.
    #[test]
    fn availability_reflects_this_crate_feature() {
        assert_eq!(AVAILABLE, cfg!(feature = "ffmpeg"));
    }

    /// Sin ffmpeg, `start` falla con un motivo legible en vez de entrar en pánico.
    #[cfg(not(feature = "ffmpeg"))]
    #[test]
    fn without_ffmpeg_start_explains_itself() {
        let worker = Arc::new(crate::video::VideoWorker::new(
            |stats| Box::new(crate::video::NullDecoder { stats }),
            1,
        ));
        let Err(err) = CaptureSource::start("nada".into(), worker) else {
            panic!("start sin ffmpeg debería fallar");
        };
        assert!(err.contains("ffmpeg"), "{err}");
    }
}
