//! Detección de fauna en vivo (solo informativa: nunca toca el vuelo ni el hilo de la UI).
//!
//! Port de `ally_neo/detect.py` (Cometa 1.7.2). El modelo (YOLO26m afinado en BAMBI,
//! ONNX fp16, 1 clase) corre con ONNX Runtime vía `ort` (DirectML en Windows, CPU si no).
//! Un hilo propio lee el último frame completo a 12 Hz y publica (cajas, instante, fps).
//! Cualquier fallo (sin DLL, sin modelo, error de DirectML) deja la detección «no disponible».

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::encounters::{Box, EncounterEvent, EncounterTracker};

/// Manifest declarativo de detectores (fuente de verdad desde 9-dic-2026).
pub mod manifest;
pub mod modes;
pub use manifest::{Discovered, Manifest, ModelSpec, Preprocess, Task};
pub use modes::DetectMode;

pub const SIZE: u32 = 640;
pub const RATE_HZ: f64 = 12.0;
pub const MODEL_NAME: &str = "poc-m640-fp16.onnx";
pub const WARMUP_RUNS: usize = 5;
pub const MAX_ERRORS: u32 = 5; // fallos seguidos antes de dar la detección por no disponible

/// Una inferencia completa, atómica: cajas, confirmadas y el frame que las produjo.
#[derive(Debug, Clone)]
pub struct DetectionResult {
    pub seq: u64,
    pub boxes: Vec<Box>,
    pub confirmed: BTreeSet<usize>,
    pub ts: f64,
    pub ips: f64,
    pub rgb: Arc<Vec<u8>>,
    pub w: u32,
    pub h: u32,
}

/// Modelo FAUNA activo. `Own` = YOLO26m afinado (poc-m640-fp16.onnx).
/// Los alternativos (MegaDetector V6 MIT, RF-DETR Medium de DroneMegaDetector)
/// comparten post-proceso y clases (animal/person/vehicle), solo cambia el ONNX.
///
/// Clase `animal` en esos modelos multi-clase (COCO/MegaDetector).
pub const ANIMAL_CLASS: usize = 0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum FaunaModel {
    #[default]
    Own,
    MegaDetectorMit,
    DroneMegaDetector,
}

impl FaunaModel {
    /// Nombre del archivo ONNX en `models/` junto al exe (o COMETA_MODEL_<variante>).
    /// La exportación ONNX es manual: ver docs/MODELO-REGISTRO.md.
    pub fn file_name(self) -> &'static str {
        match self {
            FaunaModel::Own => MODEL_NAME,
            FaunaModel::MegaDetectorMit => "megadetector-mit.onnx",
            FaunaModel::DroneMegaDetector => "rfdetr-medium.onnx",
        }
    }

    /// Etiqueta corta para el badge del HUD y el encabezado de avistamientos.
    pub fn label(self) -> &'static str {
        match self {
            FaunaModel::Own => "YOLO",
            FaunaModel::MegaDetectorMit => "MDV6-mit",
            FaunaModel::DroneMegaDetector => "RF-DETR",
        }
    }

    /// Et completa del modelo para el JSON de avistamiento (`model=`).
    pub fn full_label(self) -> &'static str {
        match self {
            FaunaModel::Own => "yolo26m-bambi",
            FaunaModel::MegaDetectorMit => "MDV6-mit-yolov9-c",
            FaunaModel::DroneMegaDetector => "rfdetr-medium",
        }
    }

    pub const ALL: [FaunaModel; 3] = [
        FaunaModel::Own,
        FaunaModel::MegaDetectorMit,
        FaunaModel::DroneMegaDetector,
    ];
}

/// Fábrica: crea el detector ONNX del modelo pedido. La carga real es perezosa
/// (OnnxDetector::load); aquí solo se elige la ruta.
pub fn load_detector(kind: FaunaModel) -> OnnxDetector {
    OnnxDetector::new(Some(model_path_for(kind)))
}

/// Clases del modelo activo, en el orden de salida (el índice es el class id).
/// Se lee por frame desde la UI, así que vive en memoria y se reemplaza al
/// cambiar de motor (un OnceLock no permitiría reescribir).
pub struct DetectorClasses;

static CLASSES: Mutex<Option<Arc<Vec<String>>>> = Mutex::new(None);

impl DetectorClasses {
    /// Reemplaza las clases del modelo activo.
    pub fn set(classes: Vec<String>) {
        *CLASSES.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(classes));
    }

    /// Clases vigentes como Arc: `current()` se llama por frame y clonar el Vec
    /// cada vez era basura innecesaria (es O(1) con Arc).
    pub fn shared() -> Arc<Vec<String>> {
        CLASSES
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .unwrap_or_else(|| Arc::new(Vec::new()))
    }

    /// Clases vigentes (vacío = modelo sin clases declaradas).
    pub fn current() -> Vec<String> {
        (*Self::shared()).clone()
    }

    /// Nombre de clase por índice, con respaldo neutro.
    pub fn name_of(idx: usize) -> String {
        let g = CLASSES.lock().unwrap_or_else(|e| e.into_inner());
        match g.as_ref().and_then(|v| v.get(idx)) {
            Some(n) => n.clone(),
            None => format!("clase {idx}"),
        }
    }
}

/// Detector que nunca falla de forma catastrófica: si el ONNX no carga, se
/// queda `unavailable` con motivo y publica cero cajas. La app sigue volando
/// (la detección es informativa), en vez de caerse por un modelo roto.
pub struct SafeDetector {
    inner: OnnxDetector,
}

impl SafeDetector {
    pub fn new(inner: OnnxDetector) -> Self {
        Self { inner }
    }
}

impl Detector for SafeDetector {
    fn load(&self) -> bool {
        self.inner.load()
    }

    fn reason(&self) -> String {
        self.inner.reason()
    }

    fn provider(&self) -> String {
        self.inner.provider()
    }

    fn detect(&self, data: &[u8], w: u32, h: u32, conf: f64) -> Result<Vec<Box>, String> {
        // Un modelo roto (o sin DLL de ONNX) devuelve vacío. Importante: se
        // comprueba ANTES de entrar en ort, porque sin dylib `run` hace panic
        // dentro del crate y tumbaría la app en pleno vuelo.
        if self.inner.unavailable_reason_not_empty() {
            return Ok(Vec::new());
        }
        Ok(self.inner.detect(data, w, h, conf).unwrap_or_default())
    }
}

/// Catálogo de detectores tal como los ve la app: manifest si existe, si no el
/// embebido. Nunca falla: un manifest roto deja la app con el fallback y un aviso.
pub struct Catalog {
    pub models: Vec<Discovered>,
    /// Aviso para la UI si el manifest no se pudo usar (vacío = todo bien).
    pub warning: String,
}

impl Catalog {
    /// Catálogo cacheado del proceso. `Catalog::load` hace read_to_string +
    /// serde + **sha256 de cada .onnx**: llamarlo desde el dibujado significaba
    /// leer y hashear cientos de MB 60 veces por segundo.
    pub fn cached() -> std::sync::Arc<Catalog> {
        static CACHE: std::sync::OnceLock<std::sync::Arc<Catalog>> = std::sync::OnceLock::new();
        CACHE
            .get_or_init(|| std::sync::Arc::new(Catalog::load()))
            .clone()
    }

    /// Carga perezosa: descubre sin cargar ONNX.
    pub fn load() -> Self {
        let path = manifest::manifest_path();
        match manifest::load_manifest(&path) {
            Ok(m) => {
                let models = manifest::discover(&m, &manifest::models_dir());
                Self {
                    models,
                    warning: String::new(),
                }
            }
            Err(e) => {
                // Sin manifest (o roto): comportamiento anterior, avisando.
                let m = manifest::builtin_manifest();
                let models = manifest::discover(&m, &manifest::models_dir());
                let warning = if path.exists() {
                    format!("manifest ignorado: {e}")
                } else {
                    String::new()
                };
                Self { models, warning }
            }
        }
    }

    pub fn default(&self) -> Option<&Discovered> {
        self.models
            .iter()
            .find(|d| d.spec.default && d.is_available())
            .or_else(|| self.models.iter().find(|d| d.is_available()))
    }

    pub fn by_id(&self, id: &str) -> Option<&Discovered> {
        self.models.iter().find(|d| d.spec.id == id)
    }
}

/// Ruta del modelo: `models/` junto al exe (o COMETA_MODEL_<variante> por compatibilidad).
pub fn model_path_for(kind: FaunaModel) -> PathBuf {
    if kind == FaunaModel::Own {
        if let Some(p) =
            std::env::var_os("COMETA_MODEL").or_else(|| std::env::var_os("ALLY_NEO_MODEL"))
        {
            return PathBuf::from(p);
        }
    } else if let Some(p) = std::env::var_os(format!(
        "COMETA_MODEL_{}",
        kind.full_label().replace('-', "_").to_uppercase()
    )) {
        return PathBuf::from(p);
    }
    let base = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("models").join(kind.file_name())
}

/// Ruta del modelo: COMETA_MODEL (o ALLY_NEO_MODEL, por compatibilidad) o `models/` junto al exe.
pub fn model_path() -> PathBuf {
    model_path_for(FaunaModel::Own)
}

/// Frame RGB uint8 HxWx3 → tensor [1,3,size,size] float32 con letterbox 114.
/// Devuelve (datos CHW, ratio, dw, dh).
pub fn preprocess(rgb: &[u8], w: u32, h: u32) -> (Vec<f32>, f64, i32, i32) {
    preprocess_sized(rgb, w, h, SIZE)
}

/// Igual con el tamaño de entrada que declara el modelo (imgsz del manifest).
pub fn preprocess_sized(rgb: &[u8], w: u32, h: u32, size: u32) -> (Vec<f32>, f64, i32, i32) {
    let size = size.max(16);
    let r = (size as f64 / h as f64).min(size as f64 / w as f64);
    let nw = ((w as f64 * r).round() as u32).max(1);
    let nh = ((h as f64 * r).round() as u32).max(1);
    let dw = ((size - nw) / 2) as i32;
    let dh = ((size - nh) / 2) as i32;
    let resized = if w == 0 || h == 0 {
        image::RgbImage::new(1, 1)
    } else {
        let img = image::RgbImage::from_raw(w, h, rgb.to_vec())
            .unwrap_or_else(|| image::RgbImage::new(w, h));
        image::imageops::resize(&img, nw, nh, image::imageops::FilterType::Triangle)
    };
    // Canvas 114 con el frame centrado; CHW float32 /255.
    let mut out = vec![114.0f32 / 255.0; (size * size * 3) as usize];
    for y in 0..nh {
        for x in 0..nw {
            let px = resized.get_pixel(x, y);
            for (c, &v) in px.0.iter().enumerate() {
                let dst = (c * (size * size) as usize)
                    + ((dh + y as i32) as usize * size as usize)
                    + (dw + x as i32) as usize;
                out[dst] = v as f32 / 255.0;
            }
        }
    }
    (out, r, dw, dh)
}

/// Igual que `preprocess` pero estirando el frame a SIZE×SIZE sin letterbox.
/// RF-DETR (rfdetr-medium.onnx) se entrenó con resize directo (su `predict`):
/// con letterbox pierde ~30% de confianza. Devuelve (datos CHW, sx, sy) con
/// los factores para volver del tensor al frame (x/sx, y/sy).
pub fn preprocess_stretch(rgb: &[u8], w: u32, h: u32) -> (Vec<f32>, f64, f64) {
    preprocess_stretch_sized(rgb, w, h, SIZE)
}

/// Igual con el tamaño de entrada que declara el modelo.
pub fn preprocess_stretch_sized(rgb: &[u8], w: u32, h: u32, size: u32) -> (Vec<f32>, f64, f64) {
    let size = size.max(16);
    let sx = size as f64 / w.max(1) as f64;
    let sy = size as f64 / h.max(1) as f64;
    let mut out = vec![0.0f32; (size * size * 3) as usize];
    if w == 0 || h == 0 {
        return (out, sx, sy);
    }
    let img =
        image::RgbImage::from_raw(w, h, rgb.to_vec()).unwrap_or_else(|| image::RgbImage::new(w, h));
    let resized = image::imageops::resize(&img, size, size, image::imageops::FilterType::Triangle);
    for (i, v) in resized.into_raw().into_iter().enumerate() {
        out[i] = v as f32 / 255.0;
    }
    (out, sx, sy)
}

/// output0 [1,300,6] (x1,y1,x2,y2,conf,clase; sin NMS) → cajas en el frame original, recortadas.
#[allow(clippy::too_many_arguments)]
pub fn postprocess(
    out: &[f32],
    r: f64,
    dw: i32,
    dh: i32,
    w: u32,
    h: u32,
    conf: f64,
    class_filter: Option<usize>,
) -> Vec<Box> {
    let mut boxes = Vec::new();
    for row in out.as_chunks::<6>().0 {
        let c = row[4] as f64;
        if c < conf {
            continue;
        }
        // La clase va en la columna 5 (YAML del modelo: 1 entrada por clase).
        if let Some(only) = class_filter {
            if row[5] as usize != only {
                continue;
            }
        }
        let (x1, y1, x2, y2) = (row[0] as f64, row[1] as f64, row[2] as f64, row[3] as f64);
        let bx1 = ((x1 - dw as f64) / r).clamp(0.0, w as f64);
        let bx2 = ((x2 - dw as f64) / r).clamp(0.0, w as f64);
        let by1 = ((y1 - dh as f64) / r).clamp(0.0, h as f64);
        let by2 = ((y2 - dh as f64) / r).clamp(0.0, h as f64);
        if bx2 > bx1 && by2 > by1 {
            boxes.push([bx1, by1, bx2, by2, c, row[5] as f64]);
        }
    }
    boxes
}

/// output0 [1,300,6] de un modelo entrenado con stretch (rfdetr): el tensor
/// cubre el frame completo (x/SIZE·w). Misma semántica que `postprocess`.
pub fn postprocess_stretch(
    out: &[f32],
    sx: f64,
    sy: f64,
    w: u32,
    h: u32,
    conf: f64,
    class_filter: Option<usize>,
) -> Vec<Box> {
    let mut boxes = Vec::new();
    for row in out.as_chunks::<6>().0 {
        let c = row[4] as f64;
        if c < conf {
            continue;
        }
        if let Some(only) = class_filter {
            if row[5] as usize != only {
                continue;
            }
        }
        let bx1 = (row[0] as f64 / sx).clamp(0.0, w as f64);
        let bx2 = (row[2] as f64 / sx).clamp(0.0, w as f64);
        let by1 = (row[1] as f64 / sy).clamp(0.0, h as f64);
        let by2 = (row[3] as f64 / sy).clamp(0.0, h as f64);
        if bx2 > bx1 && by2 > by1 {
            boxes.push([bx1, by1, bx2, by2, c, row[5] as f64]);
        }
    }
    boxes
}

/// RF-DETR se exporta normalizando ImageNet dentro del ONNX y espera el frame
/// estirado a 640 (`preprocess_stretch`); el resto usa letterbox 114.
fn is_stretch_model(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.to_lowercase().starts_with("rfdetr"))
}

/// Interfaz común del detector real y del sintético de la demo.
pub trait Detector: Send + Sync {
    fn load(&self) -> bool;
    fn reason(&self) -> String;
    fn provider(&self) -> String;
    fn detect(&self, data: &[u8], w: u32, h: u32, conf: f64) -> Result<Vec<Box>, String>;
}

/// Detector ONNX: carga perezosa, DirectML con degradación a CPU (como el original).
pub struct OnnxDetector {
    pub path: PathBuf,
    /// Preproceso declarado en el manifest. `None` = comportamiento antiguo
    /// (heurístico por prefijo del nombre, solo para compatibilidad).
    preprocess: Option<Preprocess>,
    /// Modelo multi-clase (MegaDetector/RF-DETR: animal/person/vehicle). Solo la
    /// clase animal cuenta como fauna.
    multiclass: bool,
    /// Tamaño de entrada del modelo (imgsz del manifest). Antes todo iba a
    /// SIZE y los modelos de 224/1024 se ejecutaban deformados a 640.
    imgsz: u32,
    available: AtomicBool,
    reason: Mutex<String>,
    provider: Mutex<String>,
    loaded: AtomicBool,
    sess: Mutex<Option<ort::session::Session>>,
    load_lock: Mutex<()>,
}

impl OnnxDetector {
    pub fn new(path: Option<PathBuf>) -> Self {
        Self::with_imgsz(path, SIZE)
    }

    /// Igual que `new` con el tamaño de entrada declarado por el modelo.
    pub fn with_imgsz(path: Option<PathBuf>, imgsz: u32) -> Self {
        let path = path.unwrap_or_else(model_path);
        Self {
            preprocess: None,
            multiclass: is_stretch_model(&path)
                || path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_lowercase().contains("rfdetr"))
                    .unwrap_or(false),
            imgsz: imgsz.max(16),
            path,
            available: AtomicBool::new(false),
            reason: Mutex::new("sin cargar".into()),
            provider: Mutex::new(String::new()),
            loaded: AtomicBool::new(false),
            sess: Mutex::new(None),
            load_lock: Mutex::new(()),
        }
    }

    /// Detector descrito por el manifest: el preproceso (y por tanto el
    /// estirado) viene declarado, no se adivina por el nombre del fichero.
    pub fn from_spec(spec: &ModelSpec, path: PathBuf) -> Self {
        let multiclass = spec.task == Task::Detect && spec.classes.len() > 1;
        Self {
            preprocess: Some(spec.preprocess),
            multiclass,
            imgsz: spec.imgsz.max(16),
            path,
            available: AtomicBool::new(false),
            reason: Mutex::new("sin cargar".into()),
            provider: Mutex::new(String::new()),
            loaded: AtomicBool::new(false),
            sess: Mutex::new(None),
            load_lock: Mutex::new(()),
        }
    }

    /// ¿Hay motivo de no disponibilidad? (sin sesión cargada o sin DLL de ort)
    pub(crate) fn unavailable_reason_not_empty(&self) -> bool {
        !self.available.load(Ordering::Relaxed)
    }

    /// ¿Se estira la imagen (RF-DETR) o se hace letterbox?
    fn stretches(&self) -> bool {
        match self.preprocess {
            Some(p) => p.stretches(),
            None => is_stretch_model(&self.path),
        }
    }

    fn open_session(
        &self,
        env: &ort::environment::Environment,
        directml: bool,
    ) -> Result<ort::session::Session, String> {
        let builder = ort::session::Session::builder(env).map_err(|e| e.to_string())?;
        let mut builder = if directml {
            builder
                .with_execution_providers([ort::ep::DirectML::default().build()])
                .map_err(|e| e.to_string())?
        } else {
            builder
        };
        builder
            .commit_from_file(&self.path)
            .map_err(|e| e.to_string())
    }

    fn do_load(&self) -> Result<(), String> {
        if !self.path.is_file() {
            return Err(format!("modelo no encontrado: {}", self.path.display()));
        }
        // ONNX Runtime por carga dinámica: la DLL va junto al .exe (o ORT_DYLIB_PATH).
        let env = ort_env()?;
        let (sess, provider) = match self.open_session(&env, cfg!(windows)) {
            Ok(s) => (
                s,
                if cfg!(windows) {
                    "DmlExecutionProvider"
                } else {
                    "CPUExecutionProvider"
                },
            ),
            Err(e) => {
                if !cfg!(windows) {
                    return Err(e);
                }
                let s = self.open_session(&env, false)?;
                (s, "CPUExecutionProvider")
            }
        };
        // Calentar: con DirectML también puede fallar el primer run (un op sin soporte).
        let blank = ort::value::Tensor::from_array((
            [1usize, 3, SIZE as usize, SIZE as usize],
            vec![0.0f32; (3 * SIZE * SIZE) as usize],
        ))
        .map_err(|e| e.to_string())?;
        let mut sess = sess;
        for _ in 0..WARMUP_RUNS {
            let _g = infer_lock().lock().unwrap_or_else(|e| e.into_inner());
            sess.run(ort::inputs!["images" => blank.view()])
                .map_err(|e| e.to_string())?;
        }
        *self.provider.lock().unwrap() = provider.into();
        *self.sess.lock().unwrap() = Some(sess);
        self.available.store(true, Ordering::Relaxed);
        Ok(())
    }
}

/// Entorno ort global (la DLL se carga una sola vez por proceso).
/// Serializa TODAS las inferencias del proceso.
///
/// En iGPU AMD (Radeon 780M de la Legion) dos sesiones DirectML ejecutando
/// `Run()` a la vez tumban el driver: `DXGI_ERROR_DEVICE_REMOVED` con
/// `amdxc64.dll`. Además, con 2+ sesiones en una sola GPU no hay 2× FPS.
/// El mutex es global a propósito: el candado por sesión no basta cuando hay
/// varios modelos residentes (carga bajo demanda / manifest).
fn infer_lock() -> &'static Mutex<()> {
    static LOCK: Mutex<()> = Mutex::new(());
    &LOCK
}

fn ort_env() -> Result<Arc<ort::environment::Environment>, String> {
    static ENV: std::sync::OnceLock<Result<Arc<ort::environment::Environment>, String>> =
        std::sync::OnceLock::new();
    ENV.get_or_init(|| {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_default();
        let dylib = if cfg!(windows) {
            exe_dir.join("onnxruntime.dll")
        } else {
            exe_dir.join("libonnxruntime.dylib")
        };
        let init = if let Some(p) = std::env::var_os("ORT_DYLIB_PATH") {
            ort::init_from(p)
        } else {
            ort::init_from(dylib)
        };
        let env = init
            .map_err(|e| format!("onnxruntime no carga: {e}"))?
            .with_name("cometa")
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Arc::new(env))
    })
    .clone()
}

impl Detector for OnnxDetector {
    fn load(&self) -> bool {
        let _guard = self.load_lock.lock().unwrap();
        if self.loaded.swap(true, Ordering::Relaxed) && self.available.load(Ordering::Relaxed) {
            return true; // reactivar la detección no vuelve a cargar ni a calentar
        }
        match self.do_load() {
            Ok(()) => {
                *self.reason.lock().unwrap() = String::new();
                true
            }
            Err(e) => {
                self.available.store(false, Ordering::Relaxed);
                *self.reason.lock().unwrap() = e;
                false
            }
        }
    }

    fn reason(&self) -> String {
        self.reason.lock().unwrap().clone()
    }

    fn provider(&self) -> String {
        self.provider.lock().unwrap().clone()
    }

    fn detect(&self, data: &[u8], w: u32, h: u32, conf: f64) -> Result<Vec<Box>, String> {
        // El tamaño de entrada es el que declare el modelo (imgsz), no 640 fijo.
        let sz = self.imgsz.max(16) as usize;
        if self.stretches() {
            let (x, sx, sy) = preprocess_stretch_sized(data, w, h, self.imgsz);
            let tensor = ort::value::Tensor::from_array(([1usize, 3, sz, sz], x))
                .map_err(|e| e.to_string())?;
            let mut guard = self.sess.lock().unwrap();
            let Some(sess) = guard.as_mut() else {
                return Err("detector sin cargar".into());
            };
            let outputs = {
                // DirectML en iGPU AMD: dos Run() concurrentes tumban el driver.
                let _g = infer_lock().lock().unwrap_or_else(|e| e.into_inner());
                sess.run(ort::inputs!["images" => tensor.view()])
                    .map_err(|e| e.to_string())?
            };
            let arr = outputs[0]
                .try_extract_array::<f32>()
                .map_err(|e| e.to_string())?;
            let flat: Vec<f32> = arr.iter().copied().collect();
            // RF-DETR/MegaDetector son multi-clase (animal/person/vehicle):
            // solo la clase animal (0) cuenta como avistamiento de fauna.
            return Ok(postprocess_stretch(
                &flat,
                sx,
                sy,
                w,
                h,
                conf,
                Some(ANIMAL_CLASS),
            ));
        }
        let (x, r, dw, dh) = preprocess_sized(data, w, h, self.imgsz);
        let tensor =
            ort::value::Tensor::from_array(([1usize, 3, sz, sz], x)).map_err(|e| e.to_string())?;
        let mut guard = self.sess.lock().unwrap();
        let Some(sess) = guard.as_mut() else {
            return Err("detector sin cargar".into());
        };
        let outputs = {
            let _g = infer_lock().lock().unwrap_or_else(|e| e.into_inner());
            sess.run(ort::inputs!["images" => tensor.view()])
                .map_err(|e| e.to_string())?
        };
        let arr = outputs[0]
            .try_extract_array::<f32>()
            .map_err(|e| e.to_string())?;
        let flat: Vec<f32> = arr.iter().copied().collect();
        // Ídem para el camino estándar cuando el modelo es multi-clase.
        let only = if self.multiclass {
            Some(ANIMAL_CLASS)
        } else {
            None
        };
        Ok(postprocess(&flat, r, dw, dh, w, h, conf, only))
    }
}

/// Una o dos cajas sintéticas que se mueven despacio, para revisar el HUD en --demo.
pub struct FakeDetector {
    base: Instant,
}

impl Default for FakeDetector {
    fn default() -> Self {
        Self {
            base: Instant::now(),
        }
    }
}

impl Detector for FakeDetector {
    fn load(&self) -> bool {
        true
    }
    fn reason(&self) -> String {
        String::new()
    }
    fn provider(&self) -> String {
        "fake".into()
    }
    fn detect(&self, _data: &[u8], w: u32, h: u32, _conf: f64) -> Result<Vec<Box>, String> {
        let t = self.base.elapsed().as_secs_f64();
        let (bw, bh) = (w as f64 * 0.12, h as f64 * 0.15);
        // La demo enseña fauna: etiqueta «animal» si el modo la tiene (Vigilancia
        // la pone segunda), si no la primera clase del modo.
        let class = DetectorClasses::shared()
            .iter()
            .position(|c| c == "animal")
            .unwrap_or(0) as f64;
        let mut boxes = Vec::new();
        for (i, (ph, sp)) in [(0.0f64, 0.3f64), (2.0, 0.2)].into_iter().enumerate() {
            if i == 1 && ((t / 8.0) as u64) % 2 == 1 {
                continue; // la segunda aparece a ratos
            }
            let cx = w as f64 * (0.5 + 0.3 * (t * sp + ph).sin());
            let cy = h as f64 * (0.5 + 0.2 * (t * sp * 0.7 + ph).cos());
            boxes.push([
                cx - bw / 2.0,
                cy - bh / 2.0,
                cx + bw / 2.0,
                cy + bh / 2.0,
                0.8 - 0.1 * i as f64,
                class,
            ]);
        }
        Ok(boxes)
    }
}

/// Frame vigente: (rgb24, w, h). Se llama en cada ciclo; nunca se cachea.
pub type FrameProvider = Arc<dyn Fn() -> Option<(Arc<Vec<u8>>, u32, u32)> + Send + Sync>;
/// Posición GPS (lat, lon) si hay fix; None si no.
pub type PositionProvider = Arc<dyn Fn() -> Option<(f64, f64)> + Send + Sync>;

#[derive(Clone, Debug)]
struct Latest {
    boxes: Vec<Box>,
    ts: f64,
    fps: f64,
}

/// Hilo de detección: sin cola (siempre el frame vigente) y degradación tras 5 fallos.
pub struct DetectionWorker {
    /// Uno o varios modelos. Con varios, las cajas se suman en el mismo lienzo.
    detectors: Mutex<Vec<Arc<dyn Detector>>>,
    frame_provider: FrameProvider,
    position_provider: Option<PositionProvider>,
    pub conf: Mutex<f64>,
    period: f64,
    tracker: Arc<Mutex<EncounterTracker>>,
    events: std::sync::mpsc::Sender<EncounterEvent>,
    seq: AtomicU64,
    latest: Mutex<Option<Latest>>,
    latest_result: Mutex<Option<DetectionResult>>,
    frame_wh: Mutex<(u32, u32)>,
    available: AtomicBool,
    reason: Mutex<String>,
    stop_flag: Arc<AtomicBool>,
    thread: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl DetectionWorker {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        detectors: Vec<Arc<dyn Detector>>,
        frame_provider: FrameProvider,
        hz: f64,
        conf: f64,
        tracker: Arc<Mutex<EncounterTracker>>,
        events: std::sync::mpsc::Sender<EncounterEvent>,
        position_provider: Option<PositionProvider>,
        stop_flag: Arc<AtomicBool>,
    ) -> Arc<Self> {
        Arc::new(Self {
            detectors: Mutex::new(detectors),
            frame_provider,
            position_provider,
            conf: Mutex::new(conf),
            period: 1.0 / hz,
            tracker,
            events,
            seq: AtomicU64::new(0),
            latest: Mutex::new(None),
            latest_result: Mutex::new(None),
            frame_wh: Mutex::new((0, 0)),
            available: AtomicBool::new(true),
            reason: Mutex::new(String::new()),
            stop_flag,
            thread: Mutex::new(None),
        })
    }

    pub fn start(self: &Arc<Self>, base: Instant) {
        let w = self.clone();
        let mut guard = self.thread.lock().unwrap();
        if guard.is_some() {
            return;
        }
        *guard = Some(
            std::thread::Builder::new()
                .name("cometa-detect".into())
                .spawn(move || w.run(base))
                .expect("hilo de detección"),
        );
    }

    /// Espera a que el hilo de inferencia termine (evita acumular hilos).
    pub fn join(&self) {
        let t = self.thread.lock().unwrap().take();
        if let Some(t) = t {
            let _ = t.join();
        }
    }

    pub fn latest(&self) -> (Vec<Box>, f64, f64) {
        match &*self.latest.lock().unwrap() {
            Some(l) => (l.boxes.clone(), l.ts, l.fps),
            None => (Vec::new(), 0.0, 0.0),
        }
    }

    pub fn latest_result(&self) -> Option<DetectionResult> {
        self.latest_result.lock().unwrap().clone()
    }

    pub fn frame_wh(&self) -> (u32, u32) {
        *self.frame_wh.lock().unwrap()
    }

    pub fn unavailable_reason(&self) -> String {
        if self.available.load(Ordering::Relaxed) {
            String::new()
        } else {
            self.reason.lock().unwrap().clone()
        }
    }

    fn fail(&self, reason: String) {
        self.available.store(false, Ordering::Relaxed);
        *self.reason.lock().unwrap() = reason;
        *self.latest.lock().unwrap() = None;
        *self.latest_result.lock().unwrap() = None;
    }

    fn run(self: Arc<Self>, base: Instant) {
        let modelos = self.detectors.lock().unwrap().clone();
        let cargados = modelos.iter().filter(|d| d.load()).count();
        if cargados == 0 {
            let why = modelos
                .first()
                .map(|d| d.reason())
                .unwrap_or_else(|| "sin modelos".into());
            self.fail(why);
            return;
        }
        let mut fps = 0.0f64;
        let mut last_done: Option<Instant> = None;
        let mut errors = 0u32;
        while !self.stop_flag.load(Ordering::Relaxed) {
            let t0 = Instant::now();
            match self.cycle(base) {
                Ok(did) => {
                    if did {
                        errors = 0; // solo un frame detectado corta la racha
                        if let Some(prev) = last_done {
                            let inst = 1.0 / t0.duration_since(prev).as_secs_f64().max(1e-6);
                            fps = if fps == 0.0 {
                                inst
                            } else {
                                0.8 * fps + 0.2 * inst
                            };
                        }
                        last_done = Some(t0);
                        if let Some(l) = self.latest.lock().unwrap().as_mut() {
                            l.fps = fps;
                        }
                    }
                }
                Err(e) => {
                    errors += 1;
                    if errors >= MAX_ERRORS {
                        self.fail(e);
                        return;
                    }
                }
            }
            let elapsed = t0.elapsed().as_secs_f64();
            let wait = (self.period - elapsed).max(0.0);
            if wait > 0.0 {
                std::thread::sleep(Duration::from_secs_f64(wait));
            }
        }
    }

    /// Un ciclo: detecta el frame vigente y publica. Devuelve si hubo inferencia.
    fn cycle(&self, base: Instant) -> Result<bool, String> {
        let Some((data, w, h)) = (self.frame_provider)() else {
            return Ok(false);
        };
        let conf = *self.conf.lock().unwrap();
        // Varios modelos a la vez: sus cajas se SUMAN en el mismo lienzo. Cada
        // clase conserva su índice global (DetectorClasses), así que el filtro
        // por modo y los colores siguen funcionando igual.
        let modelos = self.detectors.lock().unwrap().clone();
        let mut boxes = Vec::new();
        for det in modelos.iter() {
            match det.detect(&data, w, h, conf) {
                Ok(mut b) => boxes.append(&mut b),
                // Un modelo roto no puede tumbar a los demás.
                Err(_) => continue,
            }
        }
        if self.stop_flag.load(Ordering::Relaxed) {
            return Ok(false); // FAUNA apagada durante la inferencia: no publicar ni avisar
        }
        let seq = self.seq.fetch_add(1, Ordering::Relaxed) + 1;
        let pos = self.position_provider.as_ref().and_then(|p| p());
        let now = base.elapsed().as_secs_f64();
        let mut events = Vec::new();
        let mut confirmed = BTreeSet::new();
        if let Ok(mut tracker) = self.tracker.lock() {
            let (ev, cf) = tracker.update(seq, &boxes, pos, data.clone(), w, h, now);
            events = ev;
            confirmed = cf;
        }
        *self.latest.lock().unwrap() = Some(Latest {
            boxes: boxes.clone(),
            ts: now,
            fps: 0.0,
        });
        *self.latest_result.lock().unwrap() = Some(DetectionResult {
            seq,
            boxes,
            confirmed,
            ts: now,
            ips: 0.0,
            rgb: data,
            w,
            h,
        });
        *self.frame_wh.lock().unwrap() = (w, h);
        for event in events {
            let _ = self.events.send(event);
        }
        Ok(true)
    }
}

/// Une el ajuste «detect» con el hilo: crea/para el DetectionWorker y lo lee la UI.
pub struct DetectionService {
    provider: FrameProvider,
    /// Modelos activos. El worker recibe una copia y los suma por frame.
    detectors: Mutex<Vec<Arc<dyn Detector>>>,
    hz: f64,
    worker: Mutex<Option<Arc<DetectionWorker>>>,
    /// Flag del worker actual (uno nuevo por arranque).
    stop_flag: Mutex<Option<Arc<AtomicBool>>>,
    pub tracker: Arc<Mutex<EncounterTracker>>,
    events_tx: std::sync::mpsc::Sender<EncounterEvent>,
    pub events_rx: Mutex<std::sync::mpsc::Receiver<EncounterEvent>>,
    pub position_provider: Mutex<Option<PositionProvider>>,
    base: Instant,
}

impl DetectionService {
    pub fn new(provider: FrameProvider, detectors: Vec<Arc<dyn Detector>>) -> Self {
        let (events_tx, events_rx) = std::sync::mpsc::channel();
        Self {
            provider,
            detectors: Mutex::new(if detectors.is_empty() {
                vec![Arc::new(load_detector(FaunaModel::default()))]
            } else {
                detectors
            }),
            hz: RATE_HZ,
            worker: Mutex::new(None),
            stop_flag: Mutex::new(None),
            tracker: Arc::new(Mutex::new(EncounterTracker::new())),
            events_tx,
            events_rx: Mutex::new(events_rx),
            position_provider: Mutex::new(None),
            base: Instant::now(),
        }
    }

    /// FAUNA multi-modelo: sustituye el detector. Se llama con el worker parado
    /// (apply(false) antes); la carga real del modelo nuevo es perezosa.
    pub fn set_detector(&self, detector: Arc<dyn Detector>) {
        self.set_detectors(vec![detector]);
    }

    /// Instala la lista de modelos. El llamante debe haber parado el worker
    /// antes (`apply(false)`), porque DirectML no admite dos sesiones vivas.
    pub fn set_detectors(&self, detectors: Vec<Arc<dyn Detector>>) {
        let mut slot = self.detectors.lock().unwrap();
        *slot = detectors;
    }

    /// Nombres de los modelos activos, para el badge del HUD.
    pub fn detector_names(&self) -> Vec<String> {
        self.detectors
            .lock()
            .unwrap()
            .iter()
            .map(|d| d.provider())
            .collect()
    }

    /// Modelo activo (el primero), para el badge del HUD y el selector.
    pub fn detector_provider(&self) -> String {
        self.detectors
            .lock()
            .unwrap()
            .first()
            .map(|d| d.provider())
            .unwrap_or_default()
    }

    /// Carga el modelo en segundo plano al abrir la app (como el original).
    pub fn preload(self: &Arc<Self>) {
        let all = self.detectors.lock().unwrap().clone();
        let _ = std::thread::Builder::new()
            .name("cometa-detect-preload".into())
            .spawn(move || {
                for d in all {
                    d.load();
                }
            });
    }

    pub fn apply(&self, on: bool, conf: f64) {
        let mut guard = self.worker.lock().unwrap();
        match (on, guard.is_some()) {
            (true, false) => {
                // Flag NUEVO por worker: con uno compartido, un stop seguido de
                // start dejaba al hilo viejo girando para siempre (apply(false)
                // + apply(true) al cambiar de modelo acumulaba inferencias).
                let flag = Arc::new(AtomicBool::new(false));
                *self.stop_flag.lock().unwrap() = Some(flag.clone());
                let position = self.position_provider.lock().unwrap().clone();
                let w = DetectionWorker::new(
                    self.detectors.lock().unwrap().clone(),
                    self.provider.clone(),
                    self.hz,
                    conf,
                    self.tracker.clone(),
                    self.events_tx.clone(),
                    position,
                    flag,
                );
                w.start(self.base);
                *guard = Some(w);
            }
            (false, true) => {
                // Parar: primero el flag del worker actual, luego esperar a que
                // el hilo suelte el detector antes de crear otro.
                if let Some(f) = self.stop_flag.lock().unwrap().as_ref() {
                    f.store(true, Ordering::Relaxed);
                }
                if let Some(w) = guard.take() {
                    w.join();
                }
            }
            _ => {}
        }
        if let Some(w) = guard.as_ref() {
            *w.conf.lock().unwrap() = conf;
        }
    }

    pub fn latest(&self) -> (Vec<Box>, f64, f64) {
        match self.worker.lock().unwrap().as_ref() {
            Some(w) => w.latest(),
            None => (Vec::new(), 0.0, 0.0),
        }
    }

    pub fn latest_result(&self) -> Option<DetectionResult> {
        self.worker
            .lock()
            .unwrap()
            .as_ref()
            .and_then(|w| w.latest_result())
    }

    pub fn frame_wh(&self) -> (u32, u32) {
        self.worker
            .lock()
            .unwrap()
            .as_ref()
            .map(|w| w.frame_wh())
            .unwrap_or((0, 0))
    }

    pub fn unavailable_reason(&self) -> String {
        self.worker
            .lock()
            .unwrap()
            .as_ref()
            .map(|w| w.unavailable_reason())
            .unwrap_or_default()
    }

    pub fn stop(&self) {
        if let Some(f) = self.stop_flag.lock().unwrap().as_ref() {
            f.store(true, Ordering::Relaxed);
        }
        let w = self.worker.lock().unwrap().take();
        if let Some(w) = w {
            w.join(); // el hilo termina antes de que otro toque el detector
        }
    }

    pub fn drain_events(&self) -> Vec<EncounterEvent> {
        let mut out = Vec::new();
        if let Ok(rx) = self.events_rx.lock() {
            while let Ok(e) = rx.try_recv() {
                out.push(e);
            }
        }
        out
    }
}

/// Una inferencia sobre un frame sintético para `--selftest`; nunca falla el dev sin modelo.
pub fn selftest_line() -> String {
    let det = OnnxDetector::new(None);
    if !det.load() {
        return format!("det no disponible ({})", det.reason());
    }
    let frame = vec![0u8; 1920 * 1080 * 3];
    let t0 = Instant::now();
    match det.detect(&frame, 1920, 1080, 0.25) {
        Ok(_) => format!(
            "det {} {:.0} ms",
            det.provider(),
            t0.elapsed().as_secs_f64() * 1000.0
        ),
        Err(e) => format!("det no disponible ({e})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preprocess_letterboxes_and_normalizes() {
        // 2×1 rojo puro: el canvas queda con padding 114 y el rojo en el centro.
        let rgb = [255u8, 0, 0, 255, 0, 0];
        let (x, r, dw, dh) = preprocess(&rgb, 2, 1);
        assert_eq!(x.len(), (3 * SIZE * SIZE) as usize);
        assert_eq!(dw, 0);
        assert_eq!(dh, ((SIZE - 320) / 2) as i32);
        assert!((r - 320.0).abs() < 1e-9);
        // Primer píxel del canal R: padding → 114/255.
        assert!((x[0] - 114.0 / 255.0).abs() < 1e-6);
        // Centro: rojo en el canal R, cero en G y B.
        let center = (dh as usize + 160) * SIZE as usize + 320;
        assert!((x[center] - 1.0).abs() < 1e-6);
        assert!(x[(SIZE * SIZE) as usize + center] < 1e-6);
    }

    #[test]
    fn postprocess_stretch_maps_back_to_frame_coordinates() {
        // Frame 1280x640 → tensor 640x640: sx=sy=0.5. La caja [100,50,200,100]
        // en el tensor vuelve a [200,100,400,200] en el frame.
        let out = [100.0f32, 50.0, 200.0, 100.0, 0.9, 1.0];
        let boxes = postprocess_stretch(&out, 0.5, 0.5, 1280, 640, 0.25, None);
        assert_eq!(boxes.len(), 1);
        assert_eq!(boxes[0][..4], [200.0, 100.0, 400.0, 200.0]);
        // Umbral y filtro de clase igual que postprocess.
        assert!(postprocess_stretch(&out, 0.5, 0.5, 1280, 640, 0.95, None).is_empty());
        assert!(postprocess_stretch(&out, 0.5, 0.5, 1280, 640, 0.25, Some(0)).is_empty());
    }

    #[test]
    fn postprocess_maps_back_to_frame_coordinates() {
        // Una detección [1,6] con conf 0.9 en el tensor (sin letterbox).
        let out = [10.0f32, 10.0, 110.0, 60.0, 0.9, 0.0];
        let boxes = postprocess(&out, 1.0, 0, 0, 200, 100, 0.25, None);
        assert_eq!(boxes.len(), 1);
        assert_eq!(boxes[0][..4], [10.0, 10.0, 110.0, 60.0]);
        assert!((boxes[0][4] - 0.9).abs() < 1e-6);
        // Por debajo del umbral no sale.
        assert!(postprocess(&out, 1.0, 0, 0, 200, 100, 0.95, None).is_empty());
        // Caja degenerada fuera del frame: recortada y descartada si queda vacía.
        let outside = [-50.0f32, -50.0, -10.0, -10.0, 0.9, 0.0];
        assert!(postprocess(&outside, 1.0, 0, 0, 200, 100, 0.25, None).is_empty());
    }

    /// Un modelo multi-clase (MegaDetector/RF-DETR) etiqueta personas y
    /// vehículos: NO son avistamientos de fauna. Solo la clase 0 (animal).
    /// En iGPU AMD dos sesiones DirectML ejecutando a la vez tumban el driver
    /// (DXGI_ERROR_DEVICE_REMOVED). Con varios modelos residentes el candado por
    /// sesión no basta: TODA llamada a `sess.run` debe pasar por `infer_lock`.
    /// Este test falla si alguien añade una inferencia sin el candado.
    /// Un modelo que falla se desactiva, no tumba la app: devuelve cero cajas y
    /// el motivo queda en `reason()`.
    #[test]
    fn broken_model_degrades_instead_of_panicking() {
        let d = SafeDetector::new(OnnxDetector::new(Some(PathBuf::from(
            "/ruta/que/no/existe/modelo.onnx",
        ))));
        // Fingimos que "cargó" para probar el camino de detect sin sesión.
        let boxes = d
            .detect(&[0u8; 12], 2, 2, 0.25)
            .expect("detect nunca propaga el error del modelo");
        assert!(boxes.is_empty(), "sin modelo no hay cajas");
    }

    #[test]
    fn every_inference_is_serialized() {
        let src = include_str!("detect.rs");
        // Solo el cuerpo del código: el test en sí menciona la cadena.
        let cuerpo = src.split("#[cfg(test)]").next().unwrap_or(src);
        let mut runs = 0;
        for (idx, _) in cuerpo.match_indices(".run(ort::inputs!") {
            runs += 1;
            let antes = &cuerpo[..idx];
            let ventana = &antes[antes.len().saturating_sub(400)..];
            assert!(
                ventana.contains("infer_lock()"),
                "hay una inferencia sin infer_lock cerca de: {}",
                &cuerpo[idx.saturating_sub(120)..(idx + 40).min(cuerpo.len())]
            );
        }
        assert!(runs >= 2, "se esperaban al menos 2 inferencias, hay {runs}");
    }

    /// El catálogo nunca debe impedir arrancar: sin manifest usa el embebido.
    /// Se fuerza con COMETA_MANIFEST a una ruta inexistente.
    #[test]
    fn catalog_falls_back_when_manifest_is_missing() {
        // No se toca el entorno global: se prueba la lógica con una ruta directa.
        let inexistente = std::env::temp_dir().join("no-existe-manifest-cometa.json");
        let _ = std::fs::remove_file(&inexistente);
        assert!(manifest::load_manifest(&inexistente).is_err());
        let m = manifest::builtin_manifest();
        assert!(!m.models.is_empty(), "el fallback debe tener modelos");
    }

    /// Un modelo declarado pero sin fichero no se ofrece: la UI lo marca, no
    /// se intenta cargar al vuelo.
    #[test]
    fn catalog_skips_models_whose_files_are_missing() {
        let dir = std::env::temp_dir().join(format!("cometa-cat-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let m = manifest::builtin_manifest();
        let found = manifest::discover(&m, &dir);
        assert!(
            found.iter().all(|d| !d.is_available()),
            "sin ficheros, ninguno"
        );
        assert!(
            found.iter().all(|d| !d.available.reason().is_empty()),
            "cada uno explica por qué no está"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn multiclass_models_only_count_animals() {
        // Dos filas [x1, y1, x2, y2, conf, clase], como en el test de al lado.
        let out = [
            10.0f32, 10.0, 110.0, 60.0, 0.9, 1.0, // clase 1 = persona/vehículo
            200.0, 200.0, 300.0, 260.0, 0.88, 0.0, // clase 0 = animal
        ];
        let all = postprocess(&out, 1.0, 0, 0, 400, 300, 0.25, None);
        assert_eq!(all.len(), 2, "sin filtro salen las dos");
        let fauna = postprocess(&out, 1.0, 0, 0, 400, 300, 0.25, Some(ANIMAL_CLASS));
        assert_eq!(fauna.len(), 1, "solo el animal cuenta como fauna");
        assert!(
            fauna[0][0] > 100.0,
            "la caja que sobrevive es la del animal"
        );
    }

    #[test]
    fn postprocess_class_filter() {
        // Dos detecciones: clase 0 y clase 1.
        let out = [
            10.0f32, 10.0, 110.0, 60.0, 0.9, 0.0, // clase 0
            200.0, 200.0, 300.0, 260.0, 0.88, 1.0, // clase 1
        ];
        // Sin filtro → ambas.
        assert_eq!(postprocess(&out, 1.0, 0, 0, 400, 300, 0.25, None).len(), 2);
        // Con Some(0) → solo la primera.
        assert_eq!(
            postprocess(&out, 1.0, 0, 0, 400, 300, 0.25, Some(0)).len(),
            1
        );
        // Con Some(1) → solo la segunda.
        assert_eq!(
            postprocess(&out, 1.0, 0, 0, 400, 300, 0.25, Some(1)).len(),
            1
        );
        // Con Some(5) (clase inexistente) → ninguna.
        assert!(postprocess(&out, 1.0, 0, 0, 400, 300, 0.25, Some(5)).is_empty());
    }

    #[test]
    fn fake_detector_produces_boxes_in_frame() {
        let d = FakeDetector::default();
        assert!(d.load());
        let boxes = d.detect(&[], 1920, 1080, 0.25).unwrap();
        assert!(!boxes.is_empty());
        for b in boxes {
            assert!(b[0] >= 0.0 && b[2] <= 1920.0 && b[1] >= 0.0 && b[3] <= 1080.0);
        }
    }

    #[test]
    fn worker_publishes_result_and_tracker_confirms() {
        let frames: FrameProvider = Arc::new(|| Some((Arc::new(vec![0u8; 64 * 64 * 3]), 64, 64)));
        let svc = DetectionService::new(
            frames,
            vec![Arc::new(FakeDetector::default()) as Arc<dyn Detector>],
        );
        svc.apply(true, 0.25);
        // El hilo corre a 12 Hz: esperar a que haya 3+ inferencias (máx. 5 s).
        let mut result = None;
        for _ in 0..50 {
            std::thread::sleep(Duration::from_millis(100));
            result = svc.latest_result();
            if result.as_ref().is_some_and(|r| r.seq >= 3) {
                break;
            }
        }
        let frame_wh = svc.frame_wh();
        svc.stop();
        let result = result.expect("resultado publicado");
        assert!(result.seq >= 3, "seq={}", result.seq);
        assert!(!result.boxes.is_empty());
        assert!(!result.confirmed.is_empty(), "3 de 5 debería confirmar");
        let events = svc.drain_events();
        assert!(!events.is_empty(), "debe haber un avistamiento");
        assert_eq!(events[0].kind, "new");
        assert_eq!(frame_wh, (64, 64));
    }

    #[test]
    fn apply_off_stops_publishing() {
        let frames: FrameProvider = Arc::new(|| Some((Arc::new(vec![0u8; 8 * 8 * 3]), 8, 8)));
        let svc = DetectionService::new(
            frames,
            vec![Arc::new(FakeDetector::default()) as Arc<dyn Detector>],
        );
        svc.apply(true, 0.25);
        std::thread::sleep(Duration::from_millis(300));
        svc.apply(false, 0.25);
        let (boxes, _, _) = svc.latest();
        assert!(boxes.is_empty());
        assert!(svc.latest_result().is_none());
        svc.stop();
    }

    #[test]
    fn selftest_line_never_panics_without_model() {
        // En el Mac de desarrollo no hay DLL de onnxruntime: debe degradar, no romper.
        let line = selftest_line();
        assert!(line.starts_with("det"), "line={line}");
    }
}
