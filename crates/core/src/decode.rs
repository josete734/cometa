//! Decodificación HEVC en vivo con FFmpeg (ffmpeg-next) y remux del REC a MP4.
//!
//! Port de `HevcDecoder`/`to_rgb`/`remux_to_mp4` de `ally_neo/video.py`.
//! Requisitos del port completo (feature `ffmpeg`):
//!   - Codec hevc con `flags2=+showall` y `err_detect=ignore_err` (pinta aunque falte
//!     una referencia; emborronado hasta el IDR).
//!   - Parser de Annex-B (av_parser) para trocear los chunks; decodificar TODO (la
//!     cadena de referencias lo exige) y convertir solo el frame más reciente.
//!   - YUV→RGB24 + escalado en una pasada de swscale. Sin matriz VUI (2 = sin
//!     especificar) y HD (>=1280 o >576): BT.709; si el stream la declara, respetarla.
//!   - Escalado normal: BICUBIC | FULL_CHR_H_INT | ACCURATE_RND; rápido: FAST_BILINEAR.
//!   - Filtro de SEI (strip_hevc_sei de video.rs) antes de decodificar.
//!   - last_full_frame: último frame NATIVO para la foto PNG (conversión bajo demanda).
//!   - remux_to_mp4: copia el .hevc crudo a .mp4 sin recodificar, pts sintéticos a
//!     ritmo fijo (90000/fps), escritura atómica (.part + rename).
//!   - Estadísticas en Arc<VideoStats>: frames_decoded, decode_errors, corrupt_frames,
//!     last_error (<=120 chars).

use std::path::{Path, PathBuf};

/// Decoder HEVC en vivo (FFmpeg). Sin la feature `ffmpeg` este tipo no existe.
#[cfg(feature = "ffmpeg")]
pub struct HevcDecoder {
    pub stats: std::sync::Arc<crate::video::VideoStats>,
}

#[cfg(feature = "ffmpeg")]
impl HevcDecoder {
    pub fn new(stats: std::sync::Arc<crate::video::VideoStats>) -> Self {
        Self { stats }
    }
}

#[cfg(feature = "ffmpeg")]
impl crate::video::Decoder for HevcDecoder {
    fn decode_latest(
        &mut self,
        _es: &[u8],
        _size_for: Option<(u32, u32, bool)>,
    ) -> Option<crate::video::RgbFrame> {
        // Implementación pendiente (agente de vídeo): ver requisitos del módulo.
        None
    }
    fn last_full_frame(&mut self) -> Option<crate::video::RgbFrame> {
        None
    }
}

/// Copia el HEVC crudo del REC a un .mp4 al lado, sin recodificar; el .hevc se conserva.
pub fn remux_to_mp4(_src: &Path, _fps: u32) -> Result<PathBuf, String> {
    Err("remux pendiente de la feature ffmpeg".into())
}

/// Selftest: coste de pasar un 1080p a RGB a tamaño de canvas (normal y rápido).
pub fn video_convert_check() -> String {
    "vídeo n/a (ffmpeg pendiente)".into()
}
