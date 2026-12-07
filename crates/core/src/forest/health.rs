//! Índices de salud por copa a partir de RGB e infrarrojo en falso color.
//! Port de `ally_neo/forest/health.py` (numpy → slices de f32).

/// NDVI aproximado de un falso color ICGC: R=NIR, G=rojo.
/// Sirve para ordenar copas dentro del mismo vuelo, no como valor absoluto.
pub fn ndvi_proxy(rgb: &[u8], w: usize, h: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; w * h];
    for (i, px) in rgb.as_chunks::<3>().0.iter().take(w * h).enumerate() {
        let (nir, red) = (px[0] as f32, px[1] as f32);
        let den = nir + red;
        out[i] = if den > 0.0 { (nir - red) / den } else { 0.0 };
    }
    out
}

/// ExG = 2G − R − B; proxy de verdor para RGB visible.
pub fn excess_green(rgb: &[u8], w: usize, h: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; w * h];
    for (i, px) in rgb.as_chunks::<3>().0.iter().take(w * h).enumerate() {
        out[i] = 2.0 * px[1] as f32 - px[0] as f32 - px[2] as f32;
    }
    out
}

/// Rango percentil 0–100, con empates resueltos por rango medio (como scipy/numpy).
pub fn percentile_rank(values: &[f64]) -> Vec<f64> {
    let n = values.len();
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![100.0];
    }
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| values[a].total_cmp(&values[b]));
    let mut ranks = vec![0.0f64; n];
    let mut i = 0;
    while i < n {
        let mut j = i;
        while j + 1 < n && values[order[j + 1]] == values[order[i]] {
            j += 1;
        }
        for k in i..=j {
            ranks[order[k]] = (i + j) as f64 / 2.0;
        }
        i = j + 1;
    }
    ranks.iter().map(|r| r / (n - 1) as f64 * 100.0).collect()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CropStats {
    pub mean: Option<f64>,
    pub p25: Option<f64>,
}

/// Media y p25 del índice dentro de una caja, recortando a la imagen.
pub fn crop_stats(index: &[f32], w: usize, h: usize, bbox: (f64, f64, f64, f64)) -> CropStats {
    let (xmin, ymin, xmax, ymax) = bbox;
    let (xmin, ymin, xmax, ymax) = (
        xmin.round() as i64,
        ymin.round() as i64,
        xmax.round() as i64,
        ymax.round() as i64,
    );
    let x0 = xmin.max(0) as usize;
    let y0 = ymin.max(0) as usize;
    let x1 = (xmax as usize).min(w);
    let y1 = (ymax as usize).min(h);
    if x1 <= x0 || y1 <= y0 {
        return CropStats {
            mean: None,
            p25: None,
        };
    }
    let mut crop: Vec<f32> = Vec::new();
    for y in y0..y1 {
        for x in x0..x1 {
            let v = index[y * w + x];
            if !v.is_nan() {
                crop.push(v);
            }
        }
    }
    if crop.is_empty() {
        return CropStats {
            mean: None,
            p25: None,
        };
    }
    let mean = crop.iter().map(|v| *v as f64).sum::<f64>() / crop.len() as f64;
    crop.sort_by(|a, b| a.total_cmp(b));
    // Percentil 25 con interpolación lineal (numpy.percentile por defecto).
    let pos = 0.25 * (crop.len() - 1) as f64;
    let lo = pos.floor() as usize;
    let hi = pos.ceil() as usize;
    let frac = pos - lo as f64;
    let p25 = crop[lo] as f64 + (crop[hi] - crop[lo]) as f64 * frac;
    CropStats {
        mean: Some(mean),
        p25: Some(p25),
    }
}

/// Clasifica vigor relativo por percentil: bajo / medio / alto.
pub fn vigor_label(score: f64, low: f64, high: f64) -> &'static str {
    if score <= low {
        "bajo"
    } else if score >= high {
        "alto"
    } else {
        "medio"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ndvi_proxy_basic() {
        let mut ir = vec![0u8; 2 * 2 * 3];
        for px in ir.as_chunks_mut::<3>().0.iter_mut() {
            px[0] = 200; // NIR
            px[1] = 50; // rojo
        }
        for v in ndvi_proxy(&ir, 2, 2) {
            assert!((v - 0.6).abs() < 1e-6, "v={v}");
        }
    }

    #[test]
    fn excess_green_basic() {
        let mut rgb = vec![0u8; 2 * 2 * 3];
        for px in rgb.as_chunks_mut::<3>().0.iter_mut() {
            px[0] = 50;
            px[1] = 100;
            px[2] = 50;
        }
        for v in excess_green(&rgb, 2, 2) {
            assert!((v - 100.0).abs() < 1e-6);
        }
    }

    #[test]
    fn percentile_rank_and_ties() {
        let r = percentile_rank(&[1.0, 2.0, 3.0, 4.0]);
        assert!((r[0] - 0.0).abs() < 1e-9);
        assert!((r[1] - 100.0 / 3.0).abs() < 1e-9);
        assert!((r[2] - 200.0 / 3.0).abs() < 1e-9);
        assert!((r[3] - 100.0).abs() < 1e-9);
        assert_eq!(percentile_rank(&[5.0, 5.0, 5.0]), vec![50.0, 50.0, 50.0]);
        assert_eq!(percentile_rank(&[7.0]), vec![100.0]);
        assert!(percentile_rank(&[]).is_empty());
    }

    #[test]
    fn crop_stats_and_vigor() {
        let index: Vec<f32> = (0..16).map(|v| v as f32).collect();
        let stats = crop_stats(&index, 4, 4, (0.0, 0.0, 2.0, 2.0));
        assert_eq!(stats.mean, Some(2.5));
        assert_eq!(vigor_label(0.0, 25.0, 75.0), "bajo");
        assert_eq!(vigor_label(50.0, 25.0, 75.0), "medio");
        assert_eq!(vigor_label(100.0, 25.0, 75.0), "alto");
    }
}
