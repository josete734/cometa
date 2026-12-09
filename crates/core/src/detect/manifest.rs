//! Manifest declarativo de detectores (`models/manifest.json`).
//!
//! Sustituye al enum compilado como fuente de verdad: añadir un modelo no debe
//! requerir recompilar. El manifest es OPCIONAL — si falta o está corrupto, la
//! app arranca con el comportamiento anterior y avisa.
//!
//! Reglas de diseño:
//! - `deny_unknown_fields`: un campo mal escrito es error, no se ignora.
//! - El preproceso es un enum CERRADO (no se adivina por el nombre del fichero).
//! - `sha256` se verifica en el DESCUBRIMIENTO: un fichero distinto se marca
//!   `available=false` con motivo, en vez de fallar al volar.
//! - `license` por modelo: la decisión legal es un cambio de dato, no de código.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Tarea del modelo. Determina qué se hace con la salida.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Task {
    /// Detección de cajas (YOLO/MegaDetector/RF-DETR).
    Detect,
    /// Detección de puntos (copas de árbol).
    PointDetect,
    /// Clasificación sobre recorte.
    Classify,
}

impl Task {
    pub fn label(self) -> &'static str {
        match self {
            Task::Detect => "detección",
            Task::PointDetect => "puntos",
            Task::Classify => "clasificación",
        }
    }
}

/// Preproceso del frame. Enum CERRADO: nada de heurísticos por nombre de fichero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Preprocess {
    /// Letterbox con relleno 114 (YOLO clásico).
    Letterbox114,
    /// Resize estirado con normalización ImageNet DENTRO del grafo (RF-DETR).
    StretchImagenetInGraph,
}

/// Elige el preproceso que corresponde a cada variante.
impl Preprocess {
    /// ¿Hay que estirar la imagen (sin letterbox)?
    pub fn stretches(self) -> bool {
        matches!(self, Preprocess::StretchImagenetInGraph)
    }
}

/// Un detector declarado en el manifest.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelSpec {
    pub id: String,
    pub display_name: String,
    /// Nombre de fichero dentro de `models/`.
    pub file: String,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub size_bytes: Option<u64>,
    pub task: Task,
    /// Clases EN EL ORDEN DE SALIDA del modelo: importa para el class id.
    #[serde(default)]
    pub classes: Vec<String>,
    pub imgsz: u32,
    #[serde(default = "default_conf")]
    pub conf_threshold: f64,
    pub preprocess: Preprocess,
    /// Formato de salida del ONNX (informativo para el post-proceso).
    #[serde(default = "default_output_format")]
    pub output_format: String,
    /// Orden de precedencia de proveedores (el primero que cargue gana).
    #[serde(default = "default_providers")]
    pub providers: Vec<String>,
    #[serde(default)]
    pub default: bool,
    /// Licencia de LOS PESOS (no del código). YOLO26 es AGPL-3.0; RF-DETR/D-FINE
    /// son Apache-2.0. Se declara para que la decisión sea un dato.
    #[serde(default)]
    pub license: Option<String>,
}

fn default_conf() -> f64 {
    0.25
}

fn default_output_format() -> String {
    "yolo-end2end".into()
}

fn default_providers() -> Vec<String> {
    vec!["directml".into(), "cpu".into()]
}

/// Manifest completo.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    #[serde(default)]
    pub version: u32,
    pub models: Vec<ModelSpec>,
}

/// Estado de un modelo tras el descubrimiento (existencia + integridad).
#[derive(Debug, Clone, PartialEq)]
pub enum Availability {
    Available,
    Missing,
    /// El fichero está pero no coincide con lo declarado.
    BadHash {
        expected: String,
        actual: String,
    },
    BadSize {
        expected: u64,
        actual: u64,
    },
}

impl Availability {
    pub fn is_available(&self) -> bool {
        matches!(self, Availability::Available)
    }

    /// Motivo legible para la UI (vacío si está disponible).
    pub fn reason(&self) -> String {
        match self {
            Availability::Available => String::new(),
            Availability::Missing => "falta el fichero del modelo".into(),
            Availability::BadHash { expected, actual } => format!(
                "sha256 no coincide (esperado {}…, real {}…)",
                &expected[..expected.len().min(12)],
                &actual[..actual.len().min(12)]
            ),
            Availability::BadSize { expected, actual } => {
                format!("tamaño no coincide (esperado {expected} B, real {actual} B)")
            }
        }
    }
}

/// Resultado del descubrimiento: modelos con su estado.
#[derive(Debug, Clone)]
pub struct Discovered {
    pub spec: ModelSpec,
    pub path: PathBuf,
    pub available: Availability,
}

impl Discovered {
    pub fn is_available(&self) -> bool {
        self.available.is_available()
    }
}

/// Carpeta de modelos (junto al exe, o `COMETA_MODELS_DIR`).
pub fn models_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("COMETA_MODELS_DIR") {
        return PathBuf::from(d);
    }
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("models")
}

/// Ruta del manifest (o `COMETA_MANIFEST`).
pub fn manifest_path() -> PathBuf {
    std::env::var_os("COMETA_MANIFEST")
        .map(PathBuf::from)
        .unwrap_or_else(|| models_dir().join("manifest.json"))
}

/// Carga el manifest. `Err` ya incluye el motivo para enseñarlo en la UI.
pub fn load_manifest(path: &Path) -> Result<Manifest, String> {
    let raw = std::fs::read_to_string(path)
        .map_err(|e| format!("no pude leer {}: {e}", path.display()))?;
    let m: Manifest = serde_json::from_str(&raw)
        .map_err(|e| format!("manifest inválido ({}): {e}", path.display()))?;
    if m.models.is_empty() {
        return Err("el manifest no declara ningún modelo".into());
    }
    let mut ids = BTreeMap::new();
    for spec in &m.models {
        if ids.insert(spec.id.clone(), ()).is_some() {
            return Err(format!("id duplicado en el manifest: {}", spec.id));
        }
        if spec.imgsz == 0 {
            return Err(format!("imgsz 0 en {}", spec.id));
        }
        if spec.classes.is_empty() && spec.task == Task::Detect {
            return Err(format!("{} no declara clases", spec.id));
        }
    }
    Ok(m)
}

/// Manifest por defecto, equivalente al enum actual (fallback si falta el fichero).
pub fn builtin_manifest() -> Manifest {
    Manifest {
        version: 1,
        models: vec![
            ModelSpec {
                id: "yolo26m-bambi".into(),
                display_name: "YOLO26m (propio)".into(),
                file: crate::detect::MODEL_NAME.into(),
                sha256: None,
                size_bytes: None,
                task: Task::Detect,
                classes: vec!["animal".into()],
                imgsz: crate::detect::SIZE,
                conf_threshold: 0.25,
                preprocess: Preprocess::Letterbox114,
                output_format: "yolo-end2end".into(),
                providers: default_providers(),
                default: true,
                license: Some("AGPL-3.0 (Ultralytics YOLO26)".into()),
            },
            ModelSpec {
                id: "megadetector-mit".into(),
                display_name: "MegaDetector V6 MIT".into(),
                file: "megadetector-mit.onnx".into(),
                sha256: None,
                size_bytes: None,
                task: Task::Detect,
                classes: vec!["animal".into(), "person".into(), "vehicle".into()],
                imgsz: crate::detect::SIZE,
                conf_threshold: 0.25,
                preprocess: Preprocess::Letterbox114,
                output_format: "yolo-end2end".into(),
                providers: default_providers(),
                default: false,
                license: Some("MIT".into()),
            },
            ModelSpec {
                id: "rfdetr-medium".into(),
                display_name: "RF-DETR Medium".into(),
                file: "rfdetr-medium.onnx".into(),
                sha256: None,
                size_bytes: None,
                task: Task::Detect,
                classes: vec!["animal".into(), "person".into(), "vehicle".into()],
                imgsz: crate::detect::SIZE,
                conf_threshold: 0.25,
                preprocess: Preprocess::StretchImagenetInGraph,
                output_format: "rfdetr".into(),
                providers: default_providers(),
                default: false,
                license: Some("Apache-2.0".into()),
            },
        ],
    }
}

/// Descubre modelos: resuelve ruta y verifica integridad. NO carga ONNX.
pub fn discover(manifest: &Manifest, dir: &Path) -> Vec<Discovered> {
    manifest
        .models
        .iter()
        .map(|spec| {
            let path = dir.join(&spec.file);
            let available = verify(&path, spec);
            Discovered {
                spec: spec.clone(),
                path,
                available,
            }
        })
        .collect()
}

fn verify(path: &Path, spec: &ModelSpec) -> Availability {
    let Ok(md) = std::fs::metadata(path) else {
        return Availability::Missing;
    };
    if let Some(expected) = spec.size_bytes {
        if md.len() != expected {
            return Availability::BadSize {
                expected,
                actual: md.len(),
            };
        }
    }
    if let Some(expected) = &spec.sha256 {
        match sha256_file(path) {
            Some(actual) => {
                if !actual.eq_ignore_ascii_case(expected.trim()) {
                    return Availability::BadHash {
                        expected: expected.trim().to_string(),
                        actual,
                    };
                }
            }
            None => return Availability::Missing,
        }
    }
    Availability::Available
}

/// sha256 de un fichero, en minúsculas hex. Sin dependencia extra: implementación
/// propia (un SHA-256 correcto son ~60 líneas y evita añadir un crate por esto).
pub fn sha256_file(path: &Path) -> Option<String> {
    let data = std::fs::read(path).ok()?;
    Some(sha256_hex(&data))
}

/// SHA-256 (FIPS 180-4) en hex minúsculas.
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64) * 8;
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for (i, word) in chunk.chunks(4).enumerate().take(16) {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    h.iter().map(|v| format!("{v:08x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(id: &str, file: &str) -> ModelSpec {
        ModelSpec {
            id: id.into(),
            display_name: id.into(),
            file: file.into(),
            sha256: None,
            size_bytes: None,
            task: Task::Detect,
            classes: vec!["animal".into()],
            imgsz: 640,
            conf_threshold: 0.25,
            preprocess: Preprocess::Letterbox114,
            output_format: "yolo-end2end".into(),
            providers: default_providers(),
            default: false,
            license: None,
        }
    }

    /// SHA-256 contra los vectores oficiales de FIPS 180-4. Sin esto, un hash
    /// mal implementado dejaría pasar ficheros corruptos (o rechazaría los buenos).
    #[test]
    fn sha256_matches_fips_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    /// El manifest del repo debe parsear y ser coherente. Es el que se copia a
    /// `models/` en cada despliegue: si está roto, la app cae al fallback sin
    /// que nadie se entere hasta volar.
    #[test]
    fn shipped_manifest_is_valid() {
        let raw = include_str!("../../../../models/manifest.json");
        let m: Manifest = serde_json::from_str(raw).expect("models/manifest.json debe parsear");
        assert!(!m.models.is_empty());
        // Exactamente un default, y que exista.
        let defaults: Vec<&ModelSpec> = m.models.iter().filter(|s| s.default).collect();
        assert_eq!(defaults.len(), 1, "debe haber un único modelo por defecto");
        assert_eq!(defaults[0].id, "m1-vigilancia");
        // M1 con sus 5 clases en el orden del modelo (el id de clase importa).
        let m1 = m.models.iter().find(|s| s.id == "m1-vigilancia").unwrap();
        assert_eq!(
            m1.classes,
            vec!["persona", "animal", "vehiculo", "fuego", "humo"]
        );
        // Todo modelo declara licencia: la decisión legal es un dato.
        for s in &m.models {
            assert!(
                s.license.as_deref().map(|l| !l.is_empty()).unwrap_or(false),
                "{} no declara licencia",
                s.id
            );
            assert!(!s.classes.is_empty(), "{} sin clases", s.id);
        }
    }

    #[test]
    fn valid_manifest_round_trips() {
        let json = r#"{
            "version": 1,
            "models": [{
                "id": "m1", "display_name": "M1", "file": "m1.onnx",
                "task": "detect",
                "classes": ["persona","animal","vehiculo","fuego","humo"],
                "imgsz": 640, "preprocess": "letterbox114"
            }]
        }"#;
        let m: Manifest = serde_json::from_str(json).expect("debe parsear");
        assert_eq!(m.models[0].classes.len(), 5);
        assert_eq!(m.models[0].conf_threshold, 0.25, "default de conf");
        assert_eq!(m.models[0].providers, vec!["directml", "cpu"]);
        // El orden de clases ES el class id: no puede reordenarse.
        assert_eq!(m.models[0].classes[3], "fuego");
    }

    /// Un campo desconocido o mal escrito debe ser ERROR, no ignorarse: un
    /// `preproces` mal tecleado cargaría el modelo con el preproceso equivocado.
    #[test]
    fn unknown_field_is_an_error() {
        let json = r#"{"models":[{"id":"m","display_name":"m","file":"m.onnx",
            "task":"detect","classes":["a"],"imgsz":640,
            "preprocess":"letterbox114","preproces":"stretch_imagenet_in_graph"}]}"#;
        assert!(serde_json::from_str::<Manifest>(json).is_err());
    }

    #[test]
    fn invalid_manifests_are_rejected_with_reason() {
        let dir = std::env::temp_dir().join(format!("cometa-manifest-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("manifest.json");

        std::fs::write(&p, "{ no es json }").unwrap();
        assert!(load_manifest(&p).is_err());

        std::fs::write(&p, r#"{"models":[]}"#).unwrap();
        assert!(load_manifest(&p).unwrap_err().contains("ningún modelo"));

        let mut m = Manifest {
            version: 1,
            models: vec![spec("dup", "a.onnx"), spec("dup", "b.onnx")],
        };
        std::fs::write(&p, serde_json::to_string(&m).unwrap()).unwrap();
        assert!(load_manifest(&p).unwrap_err().contains("duplicado"));

        m.models = vec![spec("sin-clases", "a.onnx")];
        m.models[0].classes.clear();
        std::fs::write(&p, serde_json::to_string(&m).unwrap()).unwrap();
        assert!(load_manifest(&p).unwrap_err().contains("no declara clases"));

        std::fs::remove_dir_all(&dir).ok();
    }

    /// Descubrimiento: fichero ausente, tamaño erróneo y hash erróneo se marcan
    /// como NO disponibles sin tumbar nada, con motivo legible.
    #[test]
    fn discovery_flags_missing_size_and_hash() {
        let dir = std::env::temp_dir().join(format!("cometa-disc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();

        // 1) ausente
        let mut a = spec("a", "a.onnx");
        a.size_bytes = Some(3);
        let d = discover(
            &Manifest {
                version: 1,
                models: vec![a.clone()],
            },
            &dir,
        );
        assert_eq!(d[0].available, Availability::Missing);
        assert!(d[0].available.reason().contains("falta"));

        // 2) tamaño incorrecto
        std::fs::write(dir.join("a.onnx"), b"abcd").unwrap();
        let d = discover(
            &Manifest {
                version: 1,
                models: vec![a.clone()],
            },
            &dir,
        );
        assert!(matches!(d[0].available, Availability::BadSize { .. }));
        assert!(d[0].available.reason().contains("tamaño"));

        // 3) hash incorrecto
        let mut b = spec("a", "a.onnx");
        b.sha256 = Some("00".repeat(32));
        let d = discover(
            &Manifest {
                version: 1,
                models: vec![b.clone()],
            },
            &dir,
        );
        assert!(matches!(d[0].available, Availability::BadHash { .. }));
        assert!(!d[0].is_available());

        // 4) hash correcto
        b.sha256 = Some(sha256_hex(b"abcd"));
        let d = discover(
            &Manifest {
                version: 1,
                models: vec![b],
            },
            &dir,
        );
        assert_eq!(d[0].available, Availability::Available);
        assert!(d[0].available.reason().is_empty());

        std::fs::remove_dir_all(&dir).ok();
    }

    /// El manifest embebido debe cubrir lo que el enum hacía: si falta el
    /// fichero, la app sigue funcionando igual que antes.
    #[test]
    fn builtin_manifest_matches_the_old_enum() {
        let m = builtin_manifest();
        let ids: Vec<&str> = m.models.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(
            ids,
            vec!["yolo26m-bambi", "megadetector-mit", "rfdetr-medium"]
        );
        let dflt: Vec<&str> = m
            .models
            .iter()
            .filter(|s| s.default)
            .map(|s| s.id.as_str())
            .collect();
        assert_eq!(dflt.len(), 1, "un único modelo por defecto");
        // El preproceso del RF-DETR ya no depende del nombre del fichero.
        let rf = m.models.iter().find(|s| s.id == "rfdetr-medium").unwrap();
        assert!(rf.preprocess.stretches());
        let yolo = m.models.iter().find(|s| s.id == "yolo26m-bambi").unwrap();
        assert!(!yolo.preprocess.stretches());
        // Licencias declaradas por peso: la decisión legal es un dato.
        assert!(rf.license.as_deref().unwrap_or("").contains("Apache"));
        assert!(yolo.license.as_deref().unwrap_or("").contains("AGPL"));
    }
}
