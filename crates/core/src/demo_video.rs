//! Vídeo de demostración: reproduce un fichero (o un patrón si no hay) en el
//! mismo `frame_slot` que el vídeo real.
//!
//! Para qué sirve: comprobar de verdad que la app funciona —HUD, detección,
//! avistamientos, grabación— sin dron, con imagen que se mueve y no un degradado
//! sintético. El vídeo se lee con ffmpeg y se reproduce en bucle.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use crate::video::VideoWorker;

/// Estado de la demo de vídeo.
pub struct DemoVideo {
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
    pub path: String,
}

impl DemoVideo {
    /// Arranca la reproducción en bucle de `path` hacia `worker`.
    ///
    /// Sin fichero (o si ffmpeg no puede abrirlo) se cae al patrón sintético:
    /// la demo nunca deja la pantalla en negro.
    pub fn start(path: String, worker: Arc<VideoWorker>) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let s = stop.clone();
        let p = path.clone();
        let handle = std::thread::Builder::new()
            .name("cometa-demo-video".into())
            .spawn(move || engine::play(p, worker, s))
            .ok();
        Self { stop, handle, path }
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for DemoVideo {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(feature = "ffmpeg")]
mod engine {
    use super::*;
    use ffmpeg_next as ffmpeg;
    use std::time::Instant;

    pub(super) fn play(path: String, worker: Arc<VideoWorker>, stop: Arc<AtomicBool>) {
        // Bucle: al acabar el vídeo se vuelve a empezar. Es una demo.
        while !stop.load(Ordering::SeqCst) {
            if path.is_empty() || !std::path::Path::new(&path).is_file() {
                synthetic(&worker, &stop);
                continue;
            }
            if !play_once(&path, &worker, &stop) {
                // No se pudo abrir/decodificar: patrón para no dejar negro.
                synthetic(&worker, &stop);
            }
        }
    }

    /// Reproduce el fichero una vez. Devuelve false si no pudo.
    fn play_once(path: &str, worker: &Arc<VideoWorker>, stop: &Arc<AtomicBool>) -> bool {
        crate::decode::init_ffmpeg_public();
        let Ok(mut ictx) = ffmpeg::format::input(&path) else {
            return false;
        };
        let Some(stream) = ictx.streams().best(ffmpeg::media::Type::Video) else {
            return false;
        };
        let index = stream.index();
        let params = stream.parameters();
        // Tiempo real del fichero, para no reproducirlo a toda velocidad.
        let tb = stream.time_base();
        let Ok(mut decoder) = ffmpeg::codec::context::Context::from_parameters(params)
            .and_then(|c| c.decoder().open_as(stream.parameters().id()))
            .and_then(|d| d.video())
        else {
            return false;
        };
        let mut scaler: Option<ffmpeg::software::scaling::Context> = None;
        let mut t0: Option<Instant> = None;
        let mut pts0: Option<f64> = None;

        for (s, packet) in ictx.packets() {
            if stop.load(Ordering::SeqCst) {
                return true;
            }
            if s.index() != index {
                continue;
            }
            let pts = packet.pts().unwrap_or(0) as f64 * f64::from(tb);
            if decoder.send_packet(&packet).is_err() {
                continue;
            }
            let mut frame = ffmpeg::frame::Video::empty();
            while decoder.receive_frame(&mut frame).is_ok() {
                if scaler.is_none() {
                    scaler = ffmpeg::software::scaling::Context::get(
                        frame.format(),
                        frame.width(),
                        frame.height(),
                        ffmpeg::format::Pixel::RGB24,
                        frame.width(),
                        frame.height(),
                        ffmpeg::software::scaling::Flags::FAST_BILINEAR,
                    )
                    .ok();
                }
                let Some(sc) = scaler.as_mut() else { continue };
                let mut rgb = ffmpeg::frame::Video::empty();
                if sc.run(&frame, &mut rgb).is_err() {
                    continue;
                }
                // Ritmo de reproducción: si el frame va por delante del reloj,
                // se espera, para que la demo dure lo que el vídeo.
                let now = Instant::now();
                let base = *t0.get_or_insert(now);
                let p0 = *pts0.get_or_insert(pts);
                let goal = Duration::from_secs_f64((pts - p0).max(0.0));
                let elapsed = now.saturating_duration_since(base);
                if goal > elapsed {
                    std::thread::sleep(goal - elapsed);
                }
                *worker.frame_slot.lock().unwrap() = Some(crate::video::RgbFrame {
                    rgb: rgb.data(0).to_vec(),
                    width: rgb.width(),
                    height: rgb.height(),
                });
            }
        }
        true
    }

    /// Patrón animado cuando no hay vídeo: bandas que se desplazan.
    fn synthetic(worker: &Arc<VideoWorker>, stop: &Arc<AtomicBool>) {
        let mut t = 0.0f64;
        while !stop.load(Ordering::SeqCst) {
            let (w, h) = (640u32, 360u32);
            let mut rgb = vec![0u8; (w * h * 3) as usize];
            for y in 0..h {
                for x in 0..w {
                    let i = ((y * w + x) * 3) as usize;
                    let phase = (x as f64 * 0.02 + t).sin() * 0.5 + 0.5;
                    rgb[i] = (phase * 200.0) as u8 + 40;
                    rgb[i + 1] = ((y as f64 / h as f64) * 160.0) as u8 + 60;
                    rgb[i + 2] = 90;
                }
            }
            *worker.frame_slot.lock().unwrap() = Some(crate::video::RgbFrame {
                rgb,
                width: w,
                height: h,
            });
            t += 0.06;
            std::thread::sleep(Duration::from_millis(40));
        }
    }
}

#[cfg(not(feature = "ffmpeg"))]
mod engine {
    use super::*;

    /// Sin ffmpeg no hay decodificador: patrón simple, para que la demo siga
    /// sirviendo de banco de pruebas de la interfaz.
    pub(super) fn play(_path: String, worker: Arc<VideoWorker>, stop: Arc<AtomicBool>) {
        while !stop.load(Ordering::SeqCst) {
            *worker.frame_slot.lock().unwrap() = Some(crate::demo::gradient_frame(640, 360));
            std::thread::sleep(Duration::from_millis(40));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_demo_without_file_still_paints() {
        // Sin fichero no puede quedarse en negro: el motor sintético escribe.
        let worker = Arc::new(VideoWorker::new(
            |stats| Box::new(crate::video::NullDecoder { stats }),
            4,
        ));
        let mut d = DemoVideo::start(String::new(), worker.clone());
        std::thread::sleep(Duration::from_millis(150));
        let hay = worker.frame_slot.lock().unwrap().is_some();
        d.stop();
        assert!(hay, "la demo sin vídeo debe pintar algo");
    }
}
