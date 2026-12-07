//! Georreferenciación mínima para ortofotos con world file (.pgw/.jgw/.tfw).
//! Port de `ally_neo/forest/georef.py`.

use std::path::{Path, PathBuf};

pub const WORLD_SUFFIXES: [&str; 4] = [".pgw", ".jgw", ".tfw", ".wld"];

/// Afín de un world file. Se asume WGS84 (EPSG:4326) en la salida.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldFile {
    pub pixel_size_x: f64,
    pub rot_x: f64,
    pub rot_y: f64,
    pub pixel_size_y: f64,
    pub origin_x: f64,
    pub origin_y: f64,
}

impl WorldFile {
    pub fn from_path(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        let values: Vec<&str> = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        if values.len() < 6 {
            return Err(format!("World file incompleto: {}", path.display()));
        }
        let mut numbers = [0.0f64; 6];
        for (i, slot) in numbers.iter_mut().enumerate() {
            *slot = values[i]
                .parse::<f64>()
                .map_err(|_| format!("World file no numérico: {}", path.display()))?;
        }
        Ok(Self {
            pixel_size_x: numbers[0],
            rot_x: numbers[1],
            rot_y: numbers[2],
            pixel_size_y: numbers[3],
            origin_x: numbers[4],
            origin_y: numbers[5],
        })
    }

    /// Convierte píxel (col, fila) a (x, y) del world file (lon, lat).
    pub fn pixel_to_world(&self, col: f64, row: f64) -> (f64, f64) {
        let x = self.origin_x + col * self.pixel_size_x + row * self.rot_x;
        let y = self.origin_y + col * self.rot_y + row * self.pixel_size_y;
        (x, y)
    }

    pub fn bbox_to_polygon(&self, xmin: f64, ymin: f64, xmax: f64, ymax: f64) -> Vec<[f64; 2]> {
        let corners = [
            (xmin, ymin),
            (xmax, ymin),
            (xmax, ymax),
            (xmin, ymax),
            (xmin, ymin),
        ];
        corners
            .iter()
            .map(|&(col, row)| {
                let (x, y) = self.pixel_to_world(col, row);
                [x, y]
            })
            .collect()
    }

    pub fn bbox_center(&self, xmin: f64, ymin: f64, xmax: f64, ymax: f64) -> (f64, f64) {
        self.pixel_to_world((xmin + xmax) / 2.0, (ymin + ymax) / 2.0)
    }

    /// Área aproximada en m²; suficiente para priorizar, no para catastro.
    pub fn bbox_area_m2(&self, xmin: f64, ymin: f64, xmax: f64, ymax: f64) -> f64 {
        let (lon0, lat0) = self.pixel_to_world(xmin, ymin);
        let (lon1, lat1) = self.pixel_to_world(xmax, ymax);
        let lat_c = ((lat0 + lat1) / 2.0).to_radians();
        let width_m = (lon1 - lon0).abs() * 111_320.0 * lat_c.cos();
        let height_m = (lat1 - lat0).abs() * 110_574.0;
        (width_m * height_m).abs()
    }
}

/// Busca el world file hermano de una imagen (misma raíz, sufijo conocido).
pub fn find_world_file(image_path: &Path) -> Option<PathBuf> {
    for suffix in WORLD_SUFFIXES {
        let candidate = image_path.with_extension(suffix.trim_start_matches('.'));
        if candidate.exists() {
            return Some(candidate);
        }
    }
    let parent = image_path.parent()?;
    let stem = image_path.file_stem()?.to_string_lossy();
    for entry in std::fs::read_dir(parent).ok()?.flatten() {
        let path = entry.path();
        let name = path.file_name()?.to_string_lossy();
        if !name.starts_with(stem.as_ref()) {
            continue;
        }
        if let Some(ext) = path.extension() {
            let ext = format!(".{}", ext.to_string_lossy().to_lowercase());
            if WORLD_SUFFIXES.contains(&ext.as_str()) {
                return Some(path);
            }
        }
    }
    None
}

/// `true`/`false` si hay .prj; `None` si no se puede comprobar.
pub fn crs_is_wgs84(image_path: &Path) -> Option<bool> {
    let prj = image_path.with_extension("prj");
    if !prj.exists() {
        return None;
    }
    let text = std::fs::read_to_string(prj)
        .unwrap_or_default()
        .to_uppercase();
    Some(text.contains("WGS 84") || text.contains("4326"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn world_file_affine_and_area() {
        let dir = std::env::temp_dir().join(format!("cometa-geo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let pgw = dir.join("zona-a-color.pgw");
        std::fs::write(
            &pgw,
            "0.00001\n0.0\n0.0\n-0.00001\n1.08752785353543\n41.20453403225538\n",
        )
        .unwrap();
        let world = WorldFile::from_path(&pgw).unwrap();
        let (lon, lat) = world.pixel_to_world(0.0, 0.0);
        assert!((lon - 1.08752785353543).abs() < 1e-12);
        assert!((lat - 41.20453403225538).abs() < 1e-12);
        let polygon = world.bbox_to_polygon(0.0, 0.0, 10.0, 10.0);
        assert_eq!(polygon.len(), 5);
        assert_eq!(polygon[0], polygon[4]);
        assert!(world.bbox_area_m2(0.0, 0.0, 10.0, 10.0) > 0.0);

        let image = dir.join("zona-a-color.png");
        std::fs::write(&image, b"png").unwrap();
        assert_eq!(find_world_file(&image), Some(pgw));
        std::fs::write(dir.join("zona-a-color.prj"), b"GEOGCS[\"WGS 84\"]").unwrap();
        assert_eq!(crs_is_wgs84(&image), Some(true));
        std::fs::remove_dir_all(&dir).ok();
    }
}
