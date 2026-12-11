//! Almacén de avistamientos en hilo aparte (port de `ally_neo/sightings.py`).
//!
//! Nunca bloquea la UI: `save` devuelve un id al instante, un hilo escribe PNG/miniatura/JSON
//! con ficheros temporales + `rename` y publica el resultado en `results`. Cola acotada a 8.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::encounters::Box;

const MAX_PENDING: usize = 8;
const MINI_SIZE: (u32, u32) = (176, 112);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Sighting {
    pub id: u64,
    pub session: String,
    pub ts: String,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub height_m: Option<f64>,
    pub conf: f64,
    pub threshold: f64,
    pub source: String,
    /// Modelo FAUNA que produjo el avistamiento (encabezado "model=..." del JSON).
    pub model: String,
    #[serde(skip)]
    pub png: PathBuf,
    #[serde(skip)]
    pub mini: PathBuf,
    #[serde(skip)]
    pub json: PathBuf,
}

#[derive(Debug, Clone)]
pub struct SightingError {
    pub id: Option<u64>,
    pub message: String,
}

// Uno por avistamiento por un canal: el tamaño del enum no importa (en Windows
// `Sighting` supera el umbral de clippy por el tamaño de PathBuf).
#[allow(clippy::large_enum_variant)]
#[derive(Debug)]
pub enum SightingResult {
    Saved(Sighting),
    Error(SightingError),
}

/// Lat/lon saneados: finitos, dentro de rango y no (0, 0). 6 decimales.
pub fn clean_pos(pos: Option<(f64, f64)>) -> (Option<f64>, Option<f64>) {
    let Some((lat, lon)) = pos else {
        return (None, None);
    };
    if !lat.is_finite() || !lon.is_finite() {
        return (None, None);
    }
    if lat.abs() < 1e-6 || lon.abs() < 1e-6 || lat.abs() > 90.0 || lon.abs() > 180.0 {
        return (None, None);
    }
    let round6 = |v: f64| (v * 1e6).round() / 1e6;
    (Some(round6(lat)), Some(round6(lon)))
}

#[derive(Debug)]
struct SaveJob {
    sighting: Sighting,
    rgb: Vec<u8>,
    w: u32,
    h: u32,
    boxes: Vec<Box>,
}

#[derive(Debug)]
enum Job {
    Save(std::boxed::Box<SaveJob>),
    Update(u64, Vec<u8>, u32, u32, Vec<Box>, f64),
    Quit,
}

/// Sesión = carpeta `<root>/avistamientos/<AAAA-MM-DD_HHMMSS>/`; ids desde 001.
pub struct SightingStore {
    pub folder: PathBuf,
    session: String,
    jobs: mpsc::SyncSender<Job>,
    results_tx: mpsc::Sender<SightingResult>,
    pub results: Mutex<mpsc::Receiver<SightingResult>>,
    next_id: AtomicU64,
    closed: AtomicBool,
    thread: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl SightingStore {
    pub fn new(root: Option<&Path>, session: Option<String>) -> std::io::Result<Arc<Self>> {
        let session =
            session.unwrap_or_else(|| chrono::Local::now().format("%Y-%m-%d_%H%M%S").to_string());
        let base = root
            .map(Path::to_path_buf)
            .unwrap_or_else(crate::cred::user_dir);
        let folder = unique_folder(&base.join("avistamientos"), &session);
        std::fs::create_dir_all(&folder)?;
        let (jobs_tx, jobs_rx) = mpsc::sync_channel::<Job>(MAX_PENDING);
        let (results_tx, results_rx) = mpsc::channel::<SightingResult>();
        let results_tx2 = results_tx.clone();
        let known: Arc<Mutex<std::collections::HashMap<u64, Sighting>>> = Arc::default();
        let known2 = known.clone();
        let folder2 = folder.clone();
        let thread = std::thread::Builder::new()
            .name("cometa-sightings".into())
            .spawn(move || run_store(jobs_rx, results_tx, known2, folder2))?;
        Ok(Arc::new(Self {
            folder,
            session,
            jobs: jobs_tx,
            results_tx: results_tx2,
            results: Mutex::new(results_rx),
            next_id: AtomicU64::new(1),
            closed: AtomicBool::new(false),
            thread: Mutex::new(Some(thread)),
        }))
    }

    /// Encola un avistamiento: devuelve el id al instante. Los ficheros los escribe el hilo.
    #[allow(clippy::too_many_arguments)]
    pub fn save(
        &self,
        rgb: Vec<u8>,
        w: u32,
        h: u32,
        boxes: Vec<Box>,
        conf: f64,
        threshold: f64,
        pos: Option<(f64, f64)>,
        height_m: Option<f64>,
        source: &str,
    ) -> u64 {
        self.save_with_model(
            rgb, w, h, boxes, conf, threshold, pos, height_m, source, "YOLO",
        )
    }

    /// Igual que `save`, con el nombre completo del modelo para el JSON.
    #[allow(clippy::too_many_arguments)]
    pub fn save_with_model(
        &self,
        rgb: Vec<u8>,
        w: u32,
        h: u32,
        boxes: Vec<Box>,
        conf: f64,
        threshold: f64,
        pos: Option<(f64, f64)>,
        height_m: Option<f64>,
        source: &str,
        model: &str,
    ) -> u64 {
        let sid = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (lat, lon) = clean_pos(pos);
        let round4 = |v: f64| (v * 1e4).round() / 1e4;
        let sighting = Sighting {
            id: sid,
            session: self.session.clone(),
            ts: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            lat,
            lon,
            height_m: height_m.map(|v| (v * 100.0).round() / 100.0),
            conf: round4(conf),
            threshold: round4(threshold),
            source: source.into(),
            model: model.into(),
            png: self.folder.join(format!("{sid:03}.png")),
            mini: self.folder.join(format!("{sid:03}-mini.png")),
            json: self.folder.join(format!("{sid:03}.json")),
        };
        let job = SaveJob {
            sighting,
            rgb,
            w,
            h,
            boxes,
        };
        if self
            .jobs
            .try_send(Job::Save(std::boxed::Box::new(job)))
            .is_err()
        {
            let _ = self.results_tx.send(SightingResult::Error(SightingError {
                id: Some(sid),
                message: "cola de guardado llena".into(),
            }));
        }
        sid
    }

    /// Mejor foto de un encuentro fusionado: solo si `conf` supera la guardada.
    pub fn update_best(&self, sid: u64, rgb: Vec<u8>, w: u32, h: u32, boxes: Vec<Box>, conf: f64) {
        let conf = (conf * 1e4).round() / 1e4;
        let _ = self.jobs.try_send(Job::Update(sid, rgb, w, h, boxes, conf));
    }

    pub fn drain_results(&self) -> Vec<SightingResult> {
        let mut out = Vec::new();
        if let Ok(rx) = self.results.lock() {
            while let Ok(r) = rx.try_recv() {
                out.push(r);
            }
        }
        out
    }

    /// Avistamientos guardados en la sesión (lee los JSON de la carpeta).
    pub fn list(&self) -> Vec<Sighting> {
        let mut items = Vec::new();
        let Ok(entries) = std::fs::read_dir(&self.folder) else {
            return items;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|e| e != "json") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            #[derive(Deserialize)]
            struct Disk {
                id: u64,
                session: String,
                ts: String,
                lat: Option<f64>,
                lon: Option<f64>,
                height_m: Option<f64>,
                conf: f64,
                threshold: f64,
                source: String,
                #[serde(default)]
                model: String,
            }
            let Ok(d) = serde_json::from_str::<Disk>(&text) else {
                continue;
            };
            let sid = d.id;
            items.push(Sighting {
                id: sid,
                session: d.session,
                ts: d.ts,
                lat: d.lat,
                lon: d.lon,
                height_m: d.height_m,
                conf: d.conf,
                threshold: d.threshold,
                source: d.source,
                model: d.model,
                png: self.folder.join(format!("{sid:03}.png")),
                mini: self.folder.join(format!("{sid:03}-mini.png")),
                json: path,
            });
        }
        items.sort_by_key(|s| s.id);
        items
    }

    pub fn close(&self) {
        if self.closed.swap(true, Ordering::Relaxed) {
            return;
        }
        let _ = self.jobs.try_send(Job::Quit);
        if let Some(t) = self.thread.lock().unwrap().take() {
            let _ = t.join();
        }
        // Sesión sin avistamientos: no dejar una carpeta vacía por arranque.
        let _ = std::fs::remove_dir(&self.folder);
    }
}

fn unique_folder(base: &Path, name: &str) -> PathBuf {
    let mut candidate = base.join(name);
    let mut suffix = 2;
    while candidate.exists() {
        candidate = base.join(format!("{name}-{suffix}"));
        suffix += 1;
    }
    candidate
}

fn run_store(
    jobs: mpsc::Receiver<Job>,
    results: mpsc::Sender<SightingResult>,
    known: Arc<Mutex<std::collections::HashMap<u64, Sighting>>>,
    _folder: PathBuf,
) {
    while let Ok(job) = jobs.recv() {
        match job {
            Job::Quit => return,
            Job::Save(job) => {
                let job = *job;
                match write_sighting(&job.sighting, &job.rgb, job.w, job.h, &job.boxes) {
                    Ok(()) => {
                        known
                            .lock()
                            .unwrap()
                            .insert(job.sighting.id, job.sighting.clone());
                        let _ = results.send(SightingResult::Saved(job.sighting));
                    }
                    Err(e) => {
                        let _ = results.send(SightingResult::Error(SightingError {
                            id: Some(job.sighting.id),
                            message: e,
                        }));
                    }
                }
            }
            Job::Update(sid, rgb, w, h, boxes, conf) => {
                let known_sighting = known.lock().unwrap().get(&sid).cloned();
                let Some(known_sighting) = known_sighting else {
                    let _ = results.send(SightingResult::Error(SightingError {
                        id: Some(sid),
                        message: "avistamiento desconocido".into(),
                    }));
                    continue;
                };
                if conf <= known_sighting.conf {
                    let _ = results.send(SightingResult::Saved(known_sighting));
                    continue;
                }
                let updated = Sighting {
                    conf,
                    ..known_sighting
                };
                match write_sighting(&updated, &rgb, w, h, &boxes) {
                    Ok(()) => {
                        known.lock().unwrap().insert(sid, updated.clone());
                        let _ = results.send(SightingResult::Saved(updated));
                    }
                    Err(e) => {
                        let _ = results.send(SightingResult::Error(SightingError {
                            id: Some(sid),
                            message: e,
                        }));
                    }
                }
            }
        }
    }
}

fn write_sighting(
    sighting: &Sighting,
    rgb: &[u8],
    w: u32,
    h: u32,
    boxes: &[Box],
) -> Result<(), String> {
    let mut img = image::RgbImage::from_raw(w, h, rgb.to_vec())
        .ok_or_else(|| "frame RGB inconsistente".to_string())?;
    let color = if sighting.source == "auto" {
        image::Rgb([0xFF, 0xB2, 0x00]) // ámbar
    } else {
        image::Rgb([0xED, 0xED, 0xED]) // blanco
    };
    for b in boxes {
        draw_rect(&mut img, *b, color);
    }
    atomic_image(&img, &sighting.png)?;
    // Miniatura letterbox 176×112 sobre fondo oscuro.
    let thumb = image::imageops::resize(
        &img,
        MINI_SIZE.0,
        MINI_SIZE.1,
        image::imageops::FilterType::Triangle,
    );
    let (tw, th) = thumb.dimensions();
    let scale = (MINI_SIZE.0 as f64 / w as f64).min(MINI_SIZE.1 as f64 / h as f64);
    let (nw, nh) = ((w as f64 * scale) as u32, (h as f64 * scale) as u32);
    let thumb = if tw != nw || th != nh {
        image::imageops::resize(
            &img,
            nw.max(1),
            nh.max(1),
            image::imageops::FilterType::Triangle,
        )
    } else {
        thumb
    };
    let mut mini = image::RgbImage::from_pixel(MINI_SIZE.0, MINI_SIZE.1, image::Rgb([10, 10, 10]));
    let (dx, dy) = (
        (MINI_SIZE.0 - thumb.width()) / 2,
        (MINI_SIZE.1 - thumb.height()) / 2,
    );
    image::imageops::overlay(&mut mini, &thumb, dx as i64, dy as i64);
    atomic_image(&mini, &sighting.mini)?;

    let payload = serde_json::json!({
        "id": sighting.id,
        "session": sighting.session,
        "ts": sighting.ts,
        "lat": sighting.lat,
        "lon": sighting.lon,
        "height_m": sighting.height_m,
        "conf": sighting.conf,
        "threshold": sighting.threshold,
        "source": sighting.source,
        "model": sighting.model,
        // Cajas en píxeles del frame original: sirven para reentrenar sin releer el PNG pintado.
        "frame": [w, h],
        "boxes": boxes.iter().map(|b| b.iter().map(|v| (v * 1e4).round() / 1e4).collect::<Vec<_>>()).collect::<Vec<_>>(),
    });
    let tmp = sighting.json.with_extension("json.tmp");
    std::fs::write(
        &tmp,
        serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())? + "\n",
    )
    .map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &sighting.json).map_err(|e| e.to_string())?;
    Ok(())
}

fn draw_rect(img: &mut image::RgbImage, b: Box, color: image::Rgb<u8>) {
    let (w, h) = img.dimensions();
    let x1 = (b[0] as i64).clamp(0, w as i64 - 1) as u32;
    let x2 = (b[2] as i64).clamp(0, w as i64 - 1) as u32;
    let y1 = (b[1] as i64).clamp(0, h as i64 - 1) as u32;
    let y2 = (b[3] as i64).clamp(0, h as i64 - 1) as u32;
    for t in 0..3u32 {
        let yy1 = (y1 + t).min(h - 1);
        let yy2 = y2.saturating_sub(t);
        for x in x1..=x2 {
            img.put_pixel(x, yy1, color);
            img.put_pixel(x, yy2, color);
        }
        let xx1 = (x1 + t).min(w - 1);
        let xx2 = x2.saturating_sub(t);
        for y in y1..=y2 {
            img.put_pixel(xx1, y, color);
            img.put_pixel(xx2, y, color);
        }
    }
}

fn atomic_image(img: &image::RgbImage, target: &Path) -> Result<(), String> {
    let tmp = target.with_extension("png.tmp");
    img.save_with_format(&tmp, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, target).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_pos_rules() {
        assert_eq!(clean_pos(None), (None, None));
        assert_eq!(clean_pos(Some((0.0, 0.0))), (None, None));
        assert_eq!(clean_pos(Some((91.0, 0.5))), (None, None));
        assert_eq!(clean_pos(Some((f64::NAN, 1.0))), (None, None));
        assert_eq!(
            clean_pos(Some((40.123456789, -3.0))),
            (Some(40.123457), Some(-3.0))
        );
    }

    #[test]
    fn save_writes_png_mini_and_json_and_list_reads_them_back() {
        let root =
            std::env::temp_dir().join(format!("cometa-sightings-test-{}", std::process::id()));
        let store = SightingStore::new(Some(&root), Some("test".into())).unwrap();
        let boxes = vec![[10.0, 10.0, 50.0, 40.0, 0.9, 0.0]];
        let sid = store.save(
            vec![128u8; 64 * 48 * 3],
            64,
            48,
            boxes.clone(),
            0.9,
            0.25,
            Some((40.0, -3.0)),
            Some(12.5),
            "auto",
        );
        assert_eq!(sid, 1);
        // Esperar al hilo.
        let mut saved = None;
        for _ in 0..50 {
            for r in store.drain_results() {
                if let SightingResult::Saved(s) = r {
                    saved = Some(s);
                }
            }
            if saved.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let saved = saved.expect("guardado");
        assert!(saved.png.exists());
        assert!(saved.mini.exists());
        assert!(saved.json.exists());
        let list = store.list();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, 1);
        assert_eq!(list[0].lat, Some(40.0));
        assert_eq!(list[0].source, "auto");
        // El JSON lleva las cajas para reentrenar.
        let text = std::fs::read_to_string(&list[0].json).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["boxes"][0][4].as_f64().unwrap(), 0.9);
        assert_eq!(value["frame"], serde_json::json!([64, 48]));
        // Mejor confianza: reescribe; peor: no.
        store.update_best(1, vec![128u8; 64 * 48 * 3], 64, 48, boxes.clone(), 0.5);
        store.update_best(1, vec![128u8; 64 * 48 * 3], 64, 48, boxes, 0.95);
        std::thread::sleep(std::time::Duration::from_millis(300));
        let list = store.list();
        assert!((list[0].conf - 0.95).abs() < 1e-9, "conf={}", list[0].conf);
        store.close();
        std::fs::remove_dir_all(&root).ok();
    }
}
