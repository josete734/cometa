//! Decodificación HEVC en vivo con FFmpeg (ffmpeg-next) y remux del REC a MP4.
//!
//! Port de `HevcDecoder`/`to_rgb`/`remux_to_mp4` de `ally_neo/video.py` (Cometa 1.7.2):
//!   - Codec hevc con `flags2=+showall` y `err_detect=ignore_err` (pinta aunque falte
//!     una referencia; emborronado hasta el IDR).
//!   - Los chunks del reensamblador son unidades de acceso completas (con AUD): se
//!     envían como un packet y se drena receive_frame (FFmpeg trocea los NAL internamente;
//!     ffmpeg-next 9 no expone av_parser, y el chunk ya viene alineado a frame).
//!   - Se decodifica TODO (la cadena de referencias lo exige) y solo se convierte el
//!     frame más reciente a RGB24; el nativo se guarda para la foto bajo demanda.
//!   - YUV→RGB24 + escalado en una pasada de swscale. Sin matriz VUI (unspecified) y
//!     HD (>=1280 o >576): BT.709; si el stream la declara, se respeta.
//!   - Escalado normal: BICUBIC | FULL_CHR_H_INT | ACCURATE_RND; rápido: FAST_BILINEAR.
//!   - remux_to_mp4: copia el .hevc crudo a .mp4 sin recodificar, pts sintéticos a
//!     ritmo fijo (90000/fps), escritura atómica (.part + rename).

use std::path::{Path, PathBuf};
#[cfg(feature = "ffmpeg")]
use std::sync::{atomic::Ordering, Arc};

#[cfg(feature = "ffmpeg")]
use crate::video::strip_hevc_sei;
#[cfg(feature = "ffmpeg")]
use crate::video::Decoder;
#[cfg(feature = "ffmpeg")]
use crate::video::RgbFrame;
#[cfg(feature = "ffmpeg")]
use crate::video::VideoStats;

#[cfg(feature = "ffmpeg")]
use ffmpeg_next as ffmpeg;

#[cfg(feature = "ffmpeg")]
static FFMPEG_INIT: std::sync::Once = std::sync::Once::new();

/// Inicializa ffmpeg una sola vez. Público para la fuente de captura.
#[cfg(feature = "ffmpeg")]
pub fn init_ffmpeg_public() {
    init_ffmpeg();
}

#[cfg(feature = "ffmpeg")]
fn init_ffmpeg() {
    FFMPEG_INIT.call_once(|| {
        let _ = ffmpeg::init();
    });
}

/// Override estático de software (--sw-decode): lo consulta la apertura del decoder.
#[cfg(feature = "ffmpeg")]
static SW_DECODE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Fuerza software en los decoders que se abran a partir de ahora (`--sw-decode`).
#[cfg(feature = "ffmpeg")]
pub fn force_sw(on: bool) {
    SW_DECODE.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// true si se permite decodificar por GPU (D3D11VA en Windows); COMETA_FORCE_SW=1
/// obliga a software y `--sw-decode` llama a `off_hw`.
#[cfg(feature = "ffmpeg")]
pub fn is_hw_enabled() -> bool {
    cfg!(all(windows, feature = "ffmpeg"))
        && !SW_DECODE.load(std::sync::atomic::Ordering::Relaxed)
        && std::env::var("COMETA_FORCE_SW").is_err()
}

/// Estado de la ruta hardware del decoder.
#[cfg(feature = "ffmpeg")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HwDecode {
    /// Software: sin hwdevice o tras el fallback.
    Off,
    /// D3D11VA activo: el decoder lleva hw_device_ctx y los frames salen en GPU.
    D3d11,
}

#[cfg(feature = "ffmpeg")]
impl HwDecode {
    pub fn as_str(self) -> &'static str {
        match self {
            HwDecode::Off => "sw",
            HwDecode::D3d11 => "d3d11va",
        }
    }
}

/// Clave del cache de scaler: dimensiones/formato de origen, destino, rápido, matriz y rango.
#[cfg(feature = "ffmpeg")]
type ScalerKey = (u32, u32, i32, u32, u32, bool, i32, i32);

/// El scaler de swscale contiene un puntero crudo (no Send por defecto). Solo lo usa
/// el hilo de decode, que lo crea y lo consume: enviarlo entre hilos es seguro.
#[cfg(feature = "ffmpeg")]
struct SendScaler(ffmpeg::software::scaling::Context);
#[cfg(feature = "ffmpeg")]
unsafe impl Send for SendScaler {}

/// Decoder HEVC en vivo (FFmpeg). Sin la feature `ffmpeg` este tipo no existe.
#[cfg(feature = "ffmpeg")]
pub struct HevcDecoder {
    pub stats: Arc<VideoStats>,
    decoder: Option<ffmpeg::decoder::Video>,
    scaler: Option<(ScalerKey, SendScaler)>,
    /// Último frame nativo (foto PNG); se convierte solo al pedirlo.
    last_native: Option<ffmpeg::frame::Video>,
    /// Ruta hardware activa (solo Windows + ffmpeg): D3D11VA o fallback software.
    hw: HwDecode,
    /// Instante del arranque d3d11va: sin frame GPU en 3 s -> fallback a software.
    hw_started: Option<std::time::Instant>,
}

/// Trocea un buffer Annex-B en unidades de acceso: cada AU empieza en el primer
/// NAL VCL (slice) con first_slice_segment_in_pic_flag=1; los VPS/SPS/PPS/AUD/SEI
/// previos pertenecen a la AU siguiente (regla 7.4.2.4.4 de H.265, como av_parser).
/// ffmpeg-next 9 no expone av_parser; los chunks del reensamblador ya son AU únicas,
/// pero el caso concatenado (out+early) y los ficheros completos necesitan el troceo.
#[cfg(feature = "ffmpeg")]
fn split_aus(data: &[u8]) -> Vec<&[u8]> {
    let mut boundaries: Vec<usize> = Vec::new();
    let mut first_nal: Option<usize> = None;
    let mut i = 0usize;
    while i + 3 <= data.len() {
        if data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1 {
            let start = if i > 0 && data[i - 1] == 0 { i - 1 } else { i };
            let hdr = i + 3;
            if hdr >= data.len() {
                break;
            }
            if first_nal.is_none() {
                first_nal = Some(start);
            }
            let nal_type = (data[hdr] >> 1) & 0x3F;
            if nal_type < 32 && hdr + 2 < data.len() && data[hdr + 2] & 0x80 != 0 {
                boundaries.push(start);
            }
            i = hdr;
        } else {
            i += 1;
        }
    }
    let Some(fs) = first_nal else {
        return vec![data];
    };
    if boundaries.is_empty() {
        return vec![&data[fs..]];
    }
    if boundaries[0] > fs {
        boundaries[0] = fs;
    }
    let mut aus = Vec::with_capacity(boundaries.len());
    for w in boundaries.windows(2) {
        aus.push(&data[w[0]..w[1]]);
    }
    aus.push(&data[*boundaries.last().unwrap()..]);
    aus
}

#[cfg(feature = "ffmpeg")]
impl HevcDecoder {
    pub fn new(stats: Arc<VideoStats>) -> Self {
        Self {
            stats,
            decoder: None,
            scaler: None,
            last_native: None,
            hw: HwDecode::Off,
            hw_started: None,
        }
    }

    /// Modo hardware actual, para el heartbeat (`hw=d3d11va|sw`) y el HUD.
    pub fn hw(&self) -> HwDecode {
        self.hw
    }

    /// Fuerza software y suelta el hw_device_ctx si aún no hay frames (A/B, --sw-decode).
    /// Es la única vía de volver a software sin reiniciar la sesión: antes del primer
    /// frame GPU el decoder aún acepta decodificar en memoria.
    pub fn off_hw(&mut self) {
        self.detach_hw("pedido por --sw-decode");
    }

    /// Evento de la ruta hw al log de sesión: pasa por last_error, que la sesión ya
    /// imprime cuando cambia (y el heartbeat lo arrastra), sin acoplar otro canal.
    fn hw_log(&self, msg: &str) {
        eprintln!("{msg}");
        *self.stats.last_error.lock().unwrap() = msg.chars().take(120).collect();
    }

    /// Baja a software sin perder la sesión. Solo soltar el hw_device_ctx es seguro
    /// antes del primer frame decodificado: después los buffers ya dependen del hwctx.
    fn detach_hw(&mut self, motivo: &str) {
        if self.hw == HwDecode::Off {
            return;
        }
        self.hw = HwDecode::Off;
        self.hw_started = None;
        self.stats.hw_mode.store(0, Ordering::Relaxed);
        if self.stats.frames_decoded.load(Ordering::Relaxed) == 0 {
            if let Some(dec) = &mut self.decoder {
                unsafe {
                    let ptr = (*dec.as_mut_ptr()).hw_device_ctx;
                    (*dec.as_mut_ptr()).hw_device_ctx = std::ptr::null_mut();
                    if !ptr.is_null() {
                        ffmpeg::ffi::av_buffer_unref(&mut (*dec.as_mut_ptr()).hw_device_ctx);
                    }
                }
            }
            self.hw_log(&format!("[video] fallback software: {motivo}"));
        } else {
            self.hw_log(&format!(
                "[video] aviso d3d11 tras el arranque, el decoder sigue ({motivo})"
            ));
        }
    }

    /// Crea el hwdevice D3D11VA y lo asigna al decoder (solo Windows + ffmpeg).
    /// Fallo = sigue en software: nunca tumba la sesión.
    fn try_open_hw(&mut self) {
        if !is_hw_enabled() || self.hw != HwDecode::Off {
            return;
        }
        unsafe {
            let mut dev: *mut ffmpeg::ffi::AVBufferRef = std::ptr::null_mut();
            let rc = ffmpeg::ffi::av_hwdevice_ctx_create(
                &mut dev,
                ffmpeg::ffi::AVHWDeviceType::AV_HWDEVICE_TYPE_D3D11VA,
                std::ptr::null(),
                std::ptr::null_mut(),
                0,
            );
            if rc != 0 || dev.is_null() {
                if !dev.is_null() {
                    ffmpeg::ffi::av_buffer_unref(&mut dev);
                }
                self.hw_log(&format!(
                    "[video] fallback software: no se pudo crear el hwdevice d3d11va (rc={rc})"
                ));
                return;
            }
            let Some(dec) = &mut self.decoder else {
                ffmpeg::ffi::av_buffer_unref(&mut dev);
                return;
            };
            // El decoder toma su propia referencia; la del creador se suelta aquí:
            // la vida del hwctx queda ligada al AVCodecContext.
            let dev_ref = ffmpeg::ffi::av_buffer_ref(dev);
            ffmpeg::ffi::av_buffer_unref(&mut dev);
            if dev_ref.is_null() {
                self.hw_log("[video] fallback software: av_buffer_ref falló");
                return;
            }
            (*dec.as_mut_ptr()).hw_device_ctx = dev_ref;
            self.hw = HwDecode::D3d11;
            self.hw_started = Some(std::time::Instant::now());
            self.stats.hw_mode.store(1, Ordering::Relaxed);
            self.hw_log("[video] D3D11VA OK");
        }
    }

    fn record_error(&self, msg: &str) {
        self.stats
            .decode_errors
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mut last = self.stats.last_error.lock().unwrap();
        *last = msg.chars().take(120).collect();
    }

    fn ensure_decoder(&mut self) -> Result<(), String> {
        if self.decoder.is_some() {
            return Ok(());
        }
        init_ffmpeg();
        let mut opts = ffmpeg::Dictionary::new();
        opts.set("flags", "+low_delay");
        opts.set("flags2", "+showall");
        opts.set("err_detect", "ignore_err");
        opts.set("thread_type", "slice");
        let ctx = ffmpeg::codec::context::Context::new();
        let opened = ctx
            .decoder()
            .open_as_with(ffmpeg::codec::Id::HEVC, opts)
            .map_err(|e| format!("abrir decoder hevc: {e:?}"))?;
        self.decoder = Some(
            opened
                .video()
                .map_err(|e| format!("decoder vídeo: {e:?}"))?,
        );
        // Ruta GPU (solo Windows): si no hay hwdevice, sigue software desde aquí.
        self.try_open_hw();
        Ok(())
    }

    fn hw_active(&self) -> bool {
        self.hw == HwDecode::D3d11
    }

    /// Watchdog de arranque hw: sin frame GPU en 3 s, fallback (llamar tras drenar,
    /// cuando el borrow del decoder ya terminó).
    fn hw_watchdog(&mut self, frames_gpu_vistos: bool, hw_fail: bool) {
        if !self.hw_active() {
            self.hw_started = None;
            return;
        }
        if hw_fail {
            self.detach_hw("frames D3D11 no descargables");
        } else if !frames_gpu_vistos {
            if let Some(t0) = self.hw_started {
                if t0.elapsed() > std::time::Duration::from_secs(3) {
                    self.detach_hw("sin frame GPU en 3 s");
                }
            }
        } else {
            self.hw_started = None; // pipeline hw vivo: watchdog fuera
        }
    }

    /// Baja un frame GPU (D3D11) a NV12 en memoria. Ok(true) si era GPU y bajó,
    /// Ok(false) si ya venía de memoria; transfer fallida -> Err: el watchdog decide.
    /// Libre sobre el AVFrame: no toca self para no chocar con el borrow del decoder.
    fn hw_transfer(stats: &Arc<VideoStats>, frame: &mut ffmpeg::frame::Video) -> Result<bool, i32> {
        let fmt: ffmpeg::ffi::AVPixelFormat = frame.format().into();
        if fmt != ffmpeg::ffi::AVPixelFormat::AV_PIX_FMT_D3D11 {
            return Ok(false);
        }
        let mut out = ffmpeg::frame::Video::empty();
        unsafe {
            // dst "clean" con formato fijado: av_hwframe_transfer_data asigna los
            // buffers y usa el sw_format del pool (NV12 en d3d11va).
            (*out.as_mut_ptr()).format = ffmpeg::ffi::AVPixelFormat::AV_PIX_FMT_NV12 as i32;
            let rc = ffmpeg::ffi::av_hwframe_transfer_data(out.as_mut_ptr(), frame.as_ptr(), 0);
            if rc != 0 {
                stats.decode_errors.fetch_add(1, Ordering::Relaxed);
                *stats.last_error.lock().unwrap() =
                    format!("d3d11va: av_hwframe_transfer_data rc={rc}")
                        .chars()
                        .take(120)
                        .collect();
                return Err(rc);
            }
            let pts = frame.pts();
            out.set_pts(pts);
        }
        *frame = out;
        Ok(true)
    }

    /// YUV→RGB24 (+escalado) en una pasada de swscale, con la matriz del stream o
    /// BT.709 en HD sin especificar (convención de mpv/navegadores, como el original).
    fn convert(
        &mut self,
        frame: &ffmpeg::frame::Video,
        size_for: Option<(u32, u32, bool)>,
    ) -> Option<RgbFrame> {
        let (sw, sh) = (frame.width(), frame.height());
        let (dw, dh, fast) = size_for.unwrap_or((sw, sh, false));
        if dw == 0 || dh == 0 || sw == 0 || sh == 0 {
            return None;
        }
        let cs = frame.color_space();
        let hd = sw >= 1280 || sh > 576;
        let cs_override: i32 = if cs == ffmpeg::color::Space::Unspecified {
            if hd {
                1 // AVCOL_SPC_BT709
            } else {
                -1 // default de swscale (BT.601), como PyAV sin src_colorspace
            }
        } else {
            let raw: ffmpeg::ffi::AVColorSpace = cs.into();
            raw as i32
        };
        let src_range: i32 = if frame.color_range() == ffmpeg::color::Range::JPEG {
            1
        } else {
            0
        };
        let fmt: ffmpeg::ffi::AVPixelFormat = frame.format().into();
        let key: ScalerKey = (sw, sh, fmt as i32, dw, dh, fast, cs_override, src_range);
        let need_new = match &self.scaler {
            Some((k, _)) => *k != key,
            None => true,
        };
        if need_new {
            use ffmpeg::software::scaling::{flag::Flags, Context};
            let flags = if fast {
                Flags::FAST_BILINEAR
            } else {
                // Sin FULL_CHR_H_INT|ACCURATE_RND, al reducir ~0,5x swscale oscurece
                // ~2 niveles y emborrona la croma (verificado en el original).
                Flags::BICUBIC | Flags::FULL_CHR_H_INT | Flags::ACCURATE_RND
            };
            let scaler = Context::get(
                frame.format(),
                sw,
                sh,
                ffmpeg::format::Pixel::RGB24,
                dw,
                dh,
                flags,
            )
            .map_err(|e| format!("scaler: {e:?}"))
            .ok()?;
            if cs_override >= 0 || src_range != 0 {
                unsafe {
                    let sws = scaler.as_ptr() as *mut ffmpeg::ffi::SwsContext;
                    let cs_coeff = if cs_override >= 0 { cs_override } else { 5 };
                    let inv = ffmpeg::ffi::sws_getCoefficients(cs_coeff);
                    let dst = ffmpeg::ffi::sws_getCoefficients(5); // SWS_CS_DEFAULT (salida RGB full range)
                    ffmpeg::ffi::sws_setColorspaceDetails(
                        sws,
                        inv,
                        src_range,
                        dst,
                        1,
                        0,
                        1 << 16,
                        1 << 16,
                    );
                }
            }
            self.scaler = Some((key, SendScaler(scaler)));
        }
        let (_, SendScaler(scaler)) = self.scaler.as_mut().unwrap();
        let mut out = ffmpeg::frame::Video::empty();
        if let Err(e) = scaler.run(frame, &mut out) {
            self.record_error(&format!("swscale: {e:?}"));
            // Un cambio de geometría invalida el cache: reintentar en el próximo frame.
            self.scaler = None;
            return None;
        }
        let stride = out.stride(0);
        let data = out.data(0);
        let row = (dw * 3) as usize;
        let mut rgb = Vec::with_capacity(row * dh as usize);
        for y in 0..dh as usize {
            let start = y * stride;
            if start + row > data.len() {
                self.record_error("swscale: plano RGB corto");
                return None;
            }
            rgb.extend_from_slice(&data[start..start + row]);
        }
        Some(RgbFrame {
            rgb,
            width: dw,
            height: dh,
        })
    }
}

#[cfg(feature = "ffmpeg")]
impl Decoder for HevcDecoder {
    fn decode_latest(&mut self, es: &[u8], size_for: Option<(u32, u32, bool)>) -> Option<RgbFrame> {
        if es.is_empty() {
            return None;
        }
        let data = strip_hevc_sei(es);
        if data.is_empty() {
            return None;
        }
        if let Err(e) = self.ensure_decoder() {
            self.record_error(&e);
            return None;
        }
        let stats = self.stats.clone();
        let hw = self.hw_active();
        let dec = self.decoder.as_mut().unwrap();
        let mut last: Option<ffmpeg::frame::Video> = None;
        let mut hw_fail = false;
        let mut frames_gpu = false;
        for au in split_aus(&data) {
            let pkt = ffmpeg::Packet::copy(au);
            if let Err(e) = dec.send_packet(&pkt) {
                stats.decode_errors.fetch_add(1, Ordering::Relaxed);
                *stats.last_error.lock().unwrap() =
                    format!("send_packet: {e:?}").chars().take(120).collect();
            }
            // Drenar todo: la cadena de referencias exige decodificar cada frame; solo
            // el más reciente se convierte (el resto se pintaría y se tiraría).
            loop {
                let mut frame = ffmpeg::frame::Video::empty();
                match dec.receive_frame(&mut frame) {
                    Ok(()) => {
                        stats.frames_decoded.fetch_add(1, Ordering::Relaxed);
                        if frame.is_corrupt() {
                            stats.corrupt_frames.fetch_add(1, Ordering::Relaxed);
                        }
                        if hw {
                            match Self::hw_transfer(&stats, &mut frame) {
                                Ok(true) => frames_gpu = true,
                                Ok(false) => {}
                                Err(_) => {
                                    // Surface GPU no bajable: descartado; el watchdog
                                    // detachea y la sesión sigue en software.
                                    hw_fail = true;
                                    stats.frames_decoded.fetch_sub(1, Ordering::Relaxed);
                                    continue;
                                }
                            }
                        }
                        last = Some(frame);
                    }
                    Err(_) => break, // EAGAIN/EOF: no hay más frames por ahora
                }
            }
        }
        // Watchdog D3D11VA: sin frame utilizable en 3 s, fallback sin perder la sesión.
        self.hw_watchdog(frames_gpu, hw_fail);
        let frame = last?;
        self.last_native = Some(frame.clone());
        self.convert(&frame, size_for)
    }

    fn last_full_frame(&mut self) -> Option<RgbFrame> {
        let frame = self.last_native.clone()?;
        self.convert(&frame, None)
    }
}

/// Copia el HEVC crudo del REC a un .mp4 al lado, sin recodificar; el .hevc se conserva.
/// pts sintéticos a ritmo fijo en orden de decodificación (sin B-frames), como el original.
pub fn remux_to_mp4(src: &Path, fps: u32) -> Result<PathBuf, String> {
    #[cfg(feature = "ffmpeg")]
    {
        init_ffmpeg();
        let dst = src.with_extension("mp4");
        let part = dst.with_file_name(format!(
            "{}.part",
            dst.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        ));
        let result = (|| -> Result<(), String> {
            let mut ictx = ffmpeg::format::input(src)
                .map_err(|e| format!("abrir {}: {e:?}", src.display()))?;
            let (ist_index, params) = {
                let ist = ictx
                    .streams()
                    .best(ffmpeg::media::Type::Video)
                    .ok_or("el .hevc no tiene stream de vídeo")?;
                (ist.index(), ist.parameters())
            };
            let mut octx = ffmpeg::format::output_as(&part, "mp4")
                .map_err(|e| format!("abrir {}: {e:?}", part.display()))?;
            let ost_index = {
                let mut ost = octx
                    .add_stream(ffmpeg::codec::Id::None)
                    .map_err(|e| format!("add_stream: {e:?}"))?;
                ost.set_parameters(params);
                ost.set_time_base(ffmpeg::Rational::new(1, 90000));
                ost.index()
            };
            octx.write_header()
                .map_err(|e| format!("write_header: {e:?}"))?;
            let fps = if fps == 0 { 30 } else { fps };
            let step = 90000i64 / fps as i64;
            let mut n = 0i64;
            for (stream, mut packet) in ictx.packets() {
                if stream.index() != ist_index || packet.size() == 0 {
                    continue;
                }
                packet.set_time_base(ffmpeg::Rational::new(1, 90000));
                packet.set_pts(Some(n * step));
                packet.set_dts(Some(n * step));
                packet.set_duration(step);
                packet.set_position(-1);
                packet.set_stream(ost_index);
                packet
                    .write_interleaved(&mut octx)
                    .map_err(|e| format!("mux: {e:?}"))?;
                n += 1;
            }
            octx.write_trailer()
                .map_err(|e| format!("write_trailer: {e:?}"))?;
            if n == 0 {
                return Err("el .hevc no contiene paquetes".into());
            }
            Ok(())
        })();
        match result {
            Ok(()) => {
                std::fs::rename(&part, &dst).map_err(|e| format!("rename: {e}"))?;
                Ok(dst)
            }
            Err(e) => {
                let _ = std::fs::remove_file(&part);
                Err(e)
            }
        }
    }
    #[cfg(not(feature = "ffmpeg"))]
    {
        let _ = (src, fps);
        Err("remux no disponible: compilado sin la feature ffmpeg".into())
    }
}

/// Selftest: coste de pasar un 1080p a RGB a tamaño de canvas (normal y rápido).
pub fn video_convert_check() -> String {
    #[cfg(feature = "ffmpeg")]
    {
        use ffmpeg::software::scaling::{flag::Flags, Context};
        init_ffmpeg();
        let frame = ffmpeg::frame::Video::new(ffmpeg::format::Pixel::YUV420P, 1920, 1080);
        let mut times = [0.0f64; 2];
        for (i, fast) in [false, true].into_iter().enumerate() {
            let flags = if fast {
                Flags::FAST_BILINEAR
            } else {
                Flags::BICUBIC | Flags::FULL_CHR_H_INT | Flags::ACCURATE_RND
            };
            let Ok(mut scaler) = Context::get(
                frame.format(),
                1920,
                1080,
                ffmpeg::format::Pixel::RGB24,
                1030,
                579,
                flags,
            ) else {
                return "rgb: no se pudo crear el scaler".into();
            };
            let mut out = ffmpeg::frame::Video::empty();
            let _ = scaler.run(&frame, &mut out);
            let t0 = std::time::Instant::now();
            for _ in 0..10 {
                let mut out = ffmpeg::frame::Video::empty();
                let _ = scaler.run(&frame, &mut out);
            }
            times[i] = t0.elapsed().as_secs_f64() * 100.0; // ms por frame
        }
        format!(
            "rgb 1080p->1030x579 {:.1} ms (rapido {:.1} ms)",
            times[0], times[1]
        )
    }
    #[cfg(not(feature = "ffmpeg"))]
    {
        "vídeo n/a (compilado sin ffmpeg)".into()
    }
}

#[cfg(all(test, feature = "ffmpeg"))]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering;

    /// El switch hw depende del SO, del flag --sw-decode y de COMETA_FORCE_SW.
    /// COMETA_FORCE_SW es env global: cada caso lo fija y lo limpia.
    #[test]
    fn hw_enabled_follows_platform_flag_and_env() {
        std::env::remove_var("COMETA_FORCE_SW");
        // no-Windows (este Mac): nunca hay ruta GPU, empezando por fuera.
        if !cfg!(windows) {
            assert!(!is_hw_enabled());
        }
        // --sw-decode (force_sw) apaga aunque la plataforma lo permita.
        force_sw(true);
        assert!(!is_hw_enabled());
        force_sw(false);
        // COMETA_FORCE_SW=1 igual que --sw-decode y gana igual.
        if cfg!(windows) {
            std::env::set_var("COMETA_FORCE_SW", "1");
            assert!(!is_hw_enabled());
            std::env::remove_var("COMETA_FORCE_SW");
            assert!(is_hw_enabled());
        }
    }

    #[test]
    fn hw_decode_labels_match_heartbeat() {
        assert_eq!(HwDecode::Off.as_str(), "sw");
        assert_eq!(HwDecode::D3d11.as_str(), "d3d11va");
    }

    /// El fallback no toca nada antes de que exista decoder y respeta el estado.
    #[test]
    fn off_hw_keeps_session_decoder_and_flags_stats() {
        let stats = Arc::new(VideoStats::default());
        let mut dec = HevcDecoder::new(stats.clone());
        // Sin decoder ni hw: off_hw es no-op y los stats quedan en sw.
        dec.off_hw();
        assert_eq!(dec.hw(), HwDecode::Off);
        assert_eq!(stats.hw_mode.load(Ordering::Relaxed), 0);
        // Un decoder solo-garbage no decodifica nada pero no se rompe: en Windows
        // este decode_latest activa D3D11VA (hay GPU) — el modo hw lo refleja.
        let out = dec.decode_latest(&[0xAB; 64], None);
        assert!(out.is_none());
        // Volver a software (frames_decoded==0 → detach seguro) y los stats van a 0.
        dec.off_hw();
        assert_eq!(dec.hw(), HwDecode::Off);
        assert_eq!(stats.hw_mode.load(Ordering::Relaxed), 0);
    }

    /// Genera un .hevc real con libx265 (CLI de FFmpeg del sistema). None si no hay CLI.
    fn hevc_fixture(dir: &Path, name: &str) -> Option<PathBuf> {
        let out = dir.join(name);
        let status = std::process::Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=320x240:rate=30:duration=1",
                "-c:v",
                "libx265",
                "-x265-params",
                "keyint=10:log-level=none",
                "-f",
                "hevc",
                "-y",
            ])
            .arg(&out)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .ok()?;
        if status.success() && out.exists() {
            Some(out)
        } else {
            None
        }
    }

    fn tmp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cometa-decode-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn decodes_real_hevc_fixture() {
        let dir = tmp_dir("fixture");
        let Some(path) = hevc_fixture(&dir, "test.hevc") else {
            eprintln!("SKIP: ffmpeg CLI con libx265 no disponible");
            return;
        };
        let es = std::fs::read(&path).unwrap();
        let stats = Arc::new(VideoStats::default());
        let mut dec = HevcDecoder::new(stats.clone());
        let frame = dec.decode_latest(&es, None).expect("frame decodificado");
        assert_eq!((frame.width, frame.height), (320, 240));
        assert_eq!(frame.rgb.len(), 320 * 240 * 3);
        assert!(
            stats.frames_decoded.load(Ordering::Relaxed) >= 20,
            "esperados ~30 frames"
        );
        // El nativo queda guardado para la foto.
        let photo = dec.last_full_frame().expect("foto nativa");
        assert_eq!((photo.width, photo.height), (320, 240));
        // Escalado a tamaño de canvas.
        let small = dec
            .decode_latest(&es, Some((160, 120, false)))
            .expect("frame escalado");
        assert_eq!((small.width, small.height), (160, 120));
        assert_eq!(small.rgb.len(), 160 * 120 * 3);
        let fast = dec
            .decode_latest(&es, Some((160, 120, true)))
            .expect("frame rápido");
        assert_eq!(fast.rgb.len(), 160 * 120 * 3);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn remux_produces_playable_mp4() {
        let dir = tmp_dir("remux");
        let Some(path) = hevc_fixture(&dir, "rec.hevc") else {
            eprintln!("SKIP: ffmpeg CLI con libx265 no disponible");
            return;
        };
        let mp4 = remux_to_mp4(&path, 30).expect("remux");
        assert!(mp4.exists());
        assert!(path.exists(), "el .hevc se conserva");
        // Oráculo independiente: FFmpeg decodifica el .mp4 completo sin errores.
        let check = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(&mp4)
            .args(["-f", "null", "-"])
            .output()
            .expect("ffmpeg CLI");
        assert!(
            check.status.success(),
            "mp4 inválido: {}",
            String::from_utf8_lossy(&check.stderr)
        );
        assert!(mp4.metadata().unwrap().len() > 1000);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn garbage_does_not_panic_and_counts_errors() {
        let stats = Arc::new(VideoStats::default());
        let mut dec = HevcDecoder::new(stats.clone());
        // Bytes sin start codes: el decoder los traga o los rechaza, nunca pánico.
        let out = dec.decode_latest(&[0xAB; 512], None);
        assert!(out.is_none());
        let _ = dec.decode_latest(&[], None);
        assert!(dec.last_full_frame().is_none());
    }

    #[test]
    fn split_aus_groups_parameter_sets_with_first_slice() {
        fn nal(t: u8, first_slice: bool, body: &[u8]) -> Vec<u8> {
            let mut v = vec![0x00, 0x00, 0x00, 0x01, t << 1, 0x01];
            if t < 32 {
                v.push(if first_slice { 0x80 } else { 0x00 });
            }
            v.extend_from_slice(body);
            v
        }
        let mut es = nal(32, false, b"vps");
        es.extend_from_slice(&nal(33, false, b"sps"));
        es.extend_from_slice(&nal(34, false, b"pps"));
        es.extend_from_slice(&nal(19, true, b"idr"));
        es.extend_from_slice(&nal(1, false, b"slice2"));
        es.extend_from_slice(&nal(1, true, b"p1"));
        es.extend_from_slice(&nal(1, true, b"p2"));
        let aus = split_aus(&es);
        assert_eq!(aus.len(), 3, "VPS+SPS+PPS+IDR(2 slices) | P1 | P2");
        assert_eq!(
            split_aus(b"sin start codes"),
            vec![b"sin start codes".as_slice()]
        );
        let solo_ps = nal(32, false, b"vps");
        assert_eq!(split_aus(&solo_ps).len(), 1);
    }

    #[test]
    fn convert_check_reports_timings() {
        let s = video_convert_check();
        assert!(s.starts_with("rgb 1080p->1030x579"), "s={s}");
        assert!(s.contains("rapido"));
    }

    #[test]
    fn hd_video_colors_are_exact_bt709_native_and_scaled() {
        // Port del oráculo matemático de test_video_decode.py:
        // 3 muestras YUV420P limited-range sin VUI en 1280x720 (HD -> BT.709):
        //   (32, 128, 128)  -> RGB (19, 19, 19)
        //   (224, 128, 128) -> RGB (242, 242, 242)
        //   (128, 90, 200)  -> RGB (255, 100, 50)
        // Con BT.601 por error la tercera daría (229, 105, 61) (desvío de 26 niveles en R).
        let dir = tmp_dir("bt709");
        let yuv_cases = [
            ((32u8, 128u8, 128u8), [19i32, 19, 19]),
            ((224u8, 128u8, 128u8), [242i32, 242, 242]),
            ((128u8, 90u8, 200u8), [255i32, 100, 50]),
        ];
        let w = 1280usize;
        let h = 720usize;
        let raw_yuv_path = dir.join("patches.yuv");
        let hevc_path = dir.join("patches.hevc");
        let mut raw = Vec::with_capacity(yuv_cases.len() * w * h * 3 / 2);
        for &((y, u, v), _) in &yuv_cases {
            raw.extend(std::iter::repeat_n(y, w * h));
            raw.extend(std::iter::repeat_n(u, (w / 2) * (h / 2)));
            raw.extend(std::iter::repeat_n(v, (w / 2) * (h / 2)));
        }
        std::fs::write(&raw_yuv_path, &raw).unwrap();
        let status = std::process::Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "yuv420p",
                "-s",
                "1280x720",
                "-r",
                "30",
                "-i",
            ])
            .arg(&raw_yuv_path)
            .args([
                "-c:v",
                "libx265",
                "-x265-params",
                "lossless=1:keyint=1:log-level=none",
                "-f",
                "hevc",
                "-y",
            ])
            .arg(&hevc_path)
            .status();
        let Ok(st) = status else {
            eprintln!("SKIP: ffmpeg CLI no disponible");
            return;
        };
        if !st.success() {
            eprintln!("SKIP: libx265 lossless no disponible");
            return;
        }
        let es = std::fs::read(&hevc_path).unwrap();
        let aus = split_aus(&es);
        assert_eq!(aus.len(), 3, "esperadas 3 AUs lossless");
        for target in [None, Some((640u32, 360u32, false))] {
            let stats = Arc::new(VideoStats::default());
            let mut dec = HevcDecoder::new(stats);
            for (idx, (&(_, expected), au)) in yuv_cases.iter().zip(aus.iter()).enumerate() {
                let frame = dec
                    .decode_latest(au, target)
                    .unwrap_or_else(|| panic!("AU {idx} no decodificada"));
                let cx = (frame.width / 2) as usize;
                let cy = (frame.height / 2) as usize;
                let off = (cy * frame.width as usize + cx) * 3;
                let got = [
                    frame.rgb[off] as i32,
                    frame.rgb[off + 1] as i32,
                    frame.rgb[off + 2] as i32,
                ];
                for c in 0..3 {
                    assert!(
                        (got[c] - expected[c]).abs() <= 1,
                        "target={target:?} caso #{idx} canal {c}: got={got:?} != expected={expected:?}"
                    );
                }
            }
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn remux_broken_hevc_leaves_no_partial_mp4() {
        let dir = tmp_dir("remux-bad");
        let bad = dir.join("broken.hevc");
        std::fs::write(&bad, b"basura que no es HEVC").unwrap();
        assert!(remux_to_mp4(&bad, 30).is_err());
        assert!(!bad.with_extension("mp4").exists());
        assert!(!dir.join("broken.mp4.part").exists());
        assert!(bad.exists(), "el .hevc original nunca se borra");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn remux_concatenated_reconnect_hevc_preserves_both_segments() {
        let dir = tmp_dir("remux-concat");
        let Some(seg) = hevc_fixture(&dir, "seg.hevc") else {
            eprintln!("SKIP: ffmpeg CLI con libx265 no disponible");
            return;
        };
        let bytes = std::fs::read(&seg).unwrap();
        let joined = dir.join("joined.hevc");
        let mut two = bytes.clone();
        two.extend_from_slice(&bytes);
        std::fs::write(&joined, &two).unwrap();
        let mp4 = remux_to_mp4(&joined, 30).expect("remux concatenado");
        let probe = std::process::Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-count_frames",
                "-select_streams",
                "v:0",
                "-show_entries",
                "stream=nb_read_frames",
                "-of",
                "default=nw=1:nk=1",
            ])
            .arg(&mp4)
            .output();
        if let Ok(out) = probe {
            if out.status.success() {
                let frames: u32 = String::from_utf8_lossy(&out.stdout)
                    .trim()
                    .parse()
                    .unwrap_or(0);
                assert!(
                    frames >= 55,
                    "esperados ~60 frames concatenados, leídos {frames}"
                );
            }
        }
        std::fs::remove_dir_all(&dir).ok();
    }
}
