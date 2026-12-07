//! Sistema forestal: de una ortofoto a un registro por árbol.
//! Port de `ally_neo/forest/` (analysis + crowns). DeepForest no se porta (dependencia
//! Python): la entrada son las predicciones en JSON, igual que `--detector predicciones`.

pub mod georef;
pub mod health;
pub mod report;

use std::path::{Path, PathBuf};

use georef::{crs_is_wgs84, find_world_file, WorldFile};
use health::{crop_stats, excess_green, ndvi_proxy, percentile_rank, vigor_label};
use serde::{Deserialize, Serialize};

/// Una copa detectada, con su salud y su geometría geográfica opcional.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Crown {
    pub id: u64,
    pub bbox_px: (f64, f64, f64, f64),
    pub score: f64,
    pub ndvi_mean: Option<f64>,
    pub ndvi_p25: Option<f64>,
    pub exg_mean: Option<f64>,
    pub health_score: Option<f64>,
    pub vigor: Option<String>,
    pub polygon: Option<Vec<[f64; 2]>>,
    pub center_lon: Option<f64>,
    pub center_lat: Option<f64>,
    pub area_m2: Option<f64>,
}

impl Crown {
    fn new(id: u64, bbox_px: (f64, f64, f64, f64), score: f64) -> Self {
        Self {
            id,
            bbox_px,
            score,
            ndvi_mean: None,
            ndvi_p25: None,
            exg_mean: None,
            health_score: None,
            vigor: None,
            polygon: None,
            center_lon: None,
            center_lat: None,
            area_m2: None,
        }
    }
}

/// Lee un JSON de detecciones (DeepForest o formato propio).
pub fn load_predictions(path: &Path, min_score: f64) -> Result<Vec<Crown>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let data: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let detections = match &data {
        serde_json::Value::Object(map) => map
            .get("detections")
            .or_else(|| map.get("predictions"))
            .or_else(|| map.get("boxes"))
            .cloned()
            .unwrap_or_else(|| serde_json::json!([])),
        serde_json::Value::Array(items) => serde_json::Value::Array(items.clone()),
        _ => {
            return Err(format!(
                "Formato de predicciones no reconocido: {}",
                path.display()
            ))
        }
    };
    let serde_json::Value::Array(items) = detections else {
        return Err(format!(
            "El campo de detecciones no es una lista: {}",
            path.display()
        ));
    };
    let mut crowns = Vec::new();
    for item in items {
        let Some(map) = item.as_object() else {
            continue;
        };
        let score = map
            .get("score")
            .or_else(|| map.get("confidence"))
            .and_then(|v| v.as_f64())
            .unwrap_or(1.0);
        if score < min_score {
            continue;
        }
        let Some((xmin, ymin, xmax, ymax)) = (|| {
            Some((
                map.get("xmin")?.as_f64()?,
                map.get("ymin")?.as_f64()?,
                map.get("xmax")?.as_f64()?,
                map.get("ymax")?.as_f64()?,
            ))
        })() else {
            continue;
        };
        if xmax <= xmin || ymax <= ymin {
            continue;
        }
        crowns.push(Crown::new(
            (crowns.len() + 1) as u64,
            (xmin, ymin, xmax, ymax),
            score,
        ));
    }
    Ok(crowns)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexStats {
    pub min: Option<f64>,
    pub median: Option<f64>,
    pub max: Option<f64>,
}

fn nan_stats(values: &[Option<f64>]) -> IndexStats {
    let mut clean: Vec<f64> = values
        .iter()
        .flatten()
        .copied()
        .filter(|v| !v.is_nan())
        .collect();
    if clean.is_empty() {
        return IndexStats {
            min: None,
            median: None,
            max: None,
        };
    }
    clean.sort_by(|a, b| a.total_cmp(b));
    let n = clean.len();
    let median = if n % 2 == 1 {
        clean[n / 2]
    } else {
        (clean[n / 2 - 1] + clean[n / 2]) / 2.0
    };
    IndexStats {
        min: Some(clean[0]),
        median: Some(median),
        max: Some(clean[n - 1]),
    }
}

/// Resultado completo de un vuelo/ortofoto analizado.
#[derive(Debug, Clone)]
pub struct FlightAnalysis {
    pub name: String,
    pub rgb_path: PathBuf,
    pub ir_path: Option<PathBuf>,
    pub world_path: Option<PathBuf>,
    pub predictions_path: Option<PathBuf>,
    pub crowns: Vec<Crown>,
    pub crowns_count: usize,
    pub min_score: f64,
    pub with_ir: bool,
    pub with_geo: bool,
    /// "ndvi" | "exg".
    pub health_index: String,
    pub index_stats: IndexStats,
    /// (bajo, medio, alto).
    pub vigor_counts: (usize, usize, usize),
    pub area_m2_total: Option<f64>,
    pub mean_detection_score: f64,
    pub warnings: Vec<String>,
    pub world: Option<WorldFile>,
}

/// Analiza una ortofoto y devuelve copas con salud y georreferenciación.
pub fn analyze_flight(
    rgb_path: &Path,
    ir_path: Option<&Path>,
    world_path: Option<&Path>,
    predictions_path: &Path,
    min_score: f64,
    name: Option<&str>,
) -> Result<FlightAnalysis, String> {
    let mut warnings: Vec<String> = Vec::new();
    let rgb = image::open(rgb_path).map_err(|e| e.to_string())?.to_rgb8();
    let (w, h) = (rgb.width() as usize, rgb.height() as usize);
    let ir = match ir_path {
        Some(p) => {
            let img = image::open(p).map_err(|e| e.to_string())?.to_rgb8();
            if img.dimensions() != rgb.dimensions() {
                return Err(format!(
                    "RGB e IR deben tener el mismo tamaño: {}x{} vs {}x{}",
                    rgb.width(),
                    rgb.height(),
                    img.width(),
                    img.height()
                ));
            }
            Some(img)
        }
        None => None,
    };

    let mut crowns = load_predictions(predictions_path, min_score)?;
    if crowns.is_empty() {
        return Err(format!(
            "No hay copas por encima de {min_score}: {}",
            rgb_path.display()
        ));
    }

    let world_file = world_path
        .map(Path::to_path_buf)
        .or_else(|| find_world_file(rgb_path));
    let world = match &world_file {
        Some(p) => Some(WorldFile::from_path(p)?),
        None => None,
    };
    if let Some(world) = world {
        if crs_is_wgs84(rgb_path) == Some(false) {
            warnings.push("El .prj no parece WGS84; revisa el GeoJSON antes de usarlo.".into());
        }
        for crown in crowns.iter_mut() {
            let (xmin, ymin, xmax, ymax) = crown.bbox_px;
            crown.polygon = Some(world.bbox_to_polygon(xmin, ymin, xmax, ymax));
            let (lon, lat) = world.bbox_center(xmin, ymin, xmax, ymax);
            crown.center_lon = Some(lon);
            crown.center_lat = Some(lat);
            crown.area_m2 = Some(world.bbox_area_m2(xmin, ymin, xmax, ymax));
        }
    } else {
        warnings.push("Sin world file: no se genera georreferenciación.".into());
    }

    if let Some(ir) = &ir {
        let ndvi = ndvi_proxy(ir.as_raw(), w, h);
        for crown in crowns.iter_mut() {
            let stats = crop_stats(&ndvi, w, h, crown.bbox_px);
            crown.ndvi_mean = stats.mean;
            crown.ndvi_p25 = stats.p25;
        }
    } else {
        warnings.push("Sin infrarrojo: no se calcula NDVI; se usa ExG relativo.".into());
    }

    let exg = excess_green(rgb.as_raw(), w, h);
    for crown in crowns.iter_mut() {
        crown.exg_mean = crop_stats(&exg, w, h, crown.bbox_px).mean;
    }

    let index_values: Vec<Option<f64>> = crowns
        .iter()
        .map(|c| {
            if ir.is_some() {
                c.ndvi_mean
            } else {
                c.exg_mean
            }
        })
        .collect();
    let scored: Vec<f64> = index_values.iter().flatten().copied().collect();
    if !scored.is_empty() {
        let ranks = percentile_rank(&scored);
        let mut k = 0;
        for (crown, value) in crowns.iter_mut().zip(index_values.iter()) {
            if value.is_none() {
                continue;
            }
            let rank = ranks[k];
            k += 1;
            crown.health_score = Some(rank);
            crown.vigor = Some(vigor_label(rank, 25.0, 75.0).into());
        }
    }

    let mut vigor_counts = (0usize, 0usize, 0usize);
    for crown in &crowns {
        match crown.vigor.as_deref() {
            Some("bajo") => vigor_counts.0 += 1,
            Some("medio") => vigor_counts.1 += 1,
            Some("alto") => vigor_counts.2 += 1,
            _ => {}
        }
    }
    let areas: Vec<f64> = crowns.iter().filter_map(|c| c.area_m2).collect();
    let area_m2_total = (!areas.is_empty()).then(|| areas.iter().sum());
    let mean_detection_score = crowns.iter().map(|c| c.score).sum::<f64>() / crowns.len() as f64;

    Ok(FlightAnalysis {
        name: name.map(str::to_string).unwrap_or_else(|| {
            rgb_path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default()
        }),
        rgb_path: rgb_path.to_path_buf(),
        ir_path: ir_path.map(Path::to_path_buf),
        world_path: world_file,
        predictions_path: Some(predictions_path.to_path_buf()),
        crowns_count: crowns.len(),
        min_score,
        with_ir: ir.is_some(),
        with_geo: world.is_some(),
        health_index: if ir.is_some() { "ndvi" } else { "exg" }.into(),
        index_stats: nan_stats(&index_values),
        vigor_counts,
        area_m2_total,
        mean_detection_score,
        warnings,
        world,
        crowns,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_predictions_filters_and_skips_bad_rows() {
        let dir = std::env::temp_dir().join(format!("cometa-pred-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("pred.json");
        std::fs::write(
            &path,
            r#"{"detections":[
                {"xmin":0,"ymin":0,"xmax":10,"ymax":10,"score":0.9},
                {"xmin":0,"ymin":0,"xmax":10,"ymax":10,"score":0.1},
                {"xmin":10,"ymin":10,"xmax":10,"ymax":20,"score":0.9},
                {"xmin":"mal","ymin":0,"xmax":10,"ymax":10,"score":0.9},
                {"xmin":20,"ymin":20,"xmax":30,"ymax":30}
            ]}"#,
        )
        .unwrap();
        let crowns = load_predictions(&path, 0.30).unwrap();
        assert_eq!(crowns.len(), 2);
        assert_eq!(crowns[0].id, 1);
        assert_eq!(crowns[0].score, 0.9);
        assert_eq!(crowns[1].score, 1.0); // sin score: 1.0
        assert_eq!(crowns[1].bbox_px, (20.0, 20.0, 30.0, 30.0));
        std::fs::remove_dir_all(&dir).ok();
    }
}
