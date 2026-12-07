//! Salidas del análisis: CSV, GeoJSON, PNG de vigor y HTML.
//! Port de `ally_neo/forest/report.py`.

use std::path::{Path, PathBuf};

use super::{Crown, FlightAnalysis};

const VIGOR_COLORS: [(&str, [u8; 3]); 3] = [
    ("bajo", [220, 40, 40]),
    ("medio", [240, 180, 0]),
    ("alto", [30, 160, 60]),
];

fn fmt(value: Option<f64>, digits: usize) -> String {
    value.map(|v| format!("{v:.digits$}")).unwrap_or_default()
}

fn fmt_fixed(value: f64, digits: usize) -> String {
    format!("{value:.digits$}")
}

pub fn write_summary(analysis: &FlightAnalysis, path: &Path) -> std::io::Result<PathBuf> {
    let stats = &analysis.index_stats;
    let payload = serde_json::json!({
        "name": analysis.name,
        "rgb": analysis.rgb_path.display().to_string(),
        "ir": analysis.ir_path.as_ref().map(|p| p.display().to_string()),
        "world": analysis.world_path.as_ref().map(|p| p.display().to_string()),
        "predictions": analysis.predictions_path.as_ref().map(|p| p.display().to_string()),
        "stats": {
            "crowns": analysis.crowns_count,
            "min_score": analysis.min_score,
            "with_ir": analysis.with_ir,
            "with_geo": analysis.with_geo,
            "health_index": analysis.health_index,
            "index_stats": {"min": stats.min, "median": stats.median, "max": stats.max},
            "vigor_counts": {
                "bajo": analysis.vigor_counts.0,
                "medio": analysis.vigor_counts.1,
                "alto": analysis.vigor_counts.2,
            },
            "area_m2_total": analysis.area_m2_total,
            "mean_detection_score": analysis.mean_detection_score,
        },
        "warnings": analysis.warnings,
        "generated_at": chrono::Utc::now().to_rfc3339(),
    });
    std::fs::write(path, serde_json::to_string_pretty(&payload)?)?;
    Ok(path.to_path_buf())
}

pub fn write_csv(analysis: &FlightAnalysis, path: &Path) -> std::io::Result<PathBuf> {
    let mut out = String::from(
        "id,score,xmin,ymin,xmax,ymax,ndvi_mean,ndvi_p25,exg_mean,health_score,vigor,center_lon,center_lat,bbox_area_m2\n",
    );
    for crown in &analysis.crowns {
        let (xmin, ymin, xmax, ymax) = crown.bbox_px;
        let cells = [
            crown.id.to_string(),
            fmt_fixed(crown.score, 3),
            fmt_fixed(xmin, 2),
            fmt_fixed(ymin, 2),
            fmt_fixed(xmax, 2),
            fmt_fixed(ymax, 2),
            fmt(crown.ndvi_mean, 3),
            fmt(crown.ndvi_p25, 3),
            fmt(crown.exg_mean, 2),
            fmt(crown.health_score, 1),
            crown.vigor.clone().unwrap_or_default(),
            fmt(crown.center_lon, 8),
            fmt(crown.center_lat, 8),
            fmt(crown.area_m2, 1),
        ];
        out.push_str(&cells.join(","));
        out.push('\n');
    }
    std::fs::write(path, out)?;
    Ok(path.to_path_buf())
}

pub fn write_geojson(analysis: &FlightAnalysis, path: &Path) -> std::io::Result<PathBuf> {
    let features: Vec<serde_json::Value> = analysis
        .crowns
        .iter()
        .filter_map(|crown| {
            let polygon = crown.polygon.as_ref()?;
            Some(serde_json::json!({
                "type": "Feature",
                "geometry": {"type": "Polygon", "coordinates": [polygon]},
                "properties": {
                    "id": crown.id,
                    "score": (crown.score * 1e4).round() / 1e4,
                    "ndvi_mean": crown.ndvi_mean,
                    "ndvi_p25": crown.ndvi_p25,
                    "exg_mean": crown.exg_mean,
                    "health_index": analysis.health_index,
                    "health_score": crown.health_score,
                    "vigor": crown.vigor,
                    "bbox_area_m2": crown.area_m2,
                    "center_lon": crown.center_lon,
                    "center_lat": crown.center_lat,
                },
            }))
        })
        .collect();
    let payload = serde_json::json!({"type": "FeatureCollection", "features": features});
    std::fs::write(path, serde_json::to_string_pretty(&payload)?)?;
    Ok(path.to_path_buf())
}

fn vigor_color(vigor: Option<&str>) -> [u8; 3] {
    VIGOR_COLORS
        .iter()
        .find(|(name, _)| Some(*name) == vigor)
        .map(|(_, c)| *c)
        .unwrap_or([160, 160, 160])
}

fn draw_rect(img: &mut image::RgbImage, b: (f64, f64, f64, f64), color: [u8; 3]) {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return;
    }
    let (xmin, ymin, xmax, ymax) = b;
    let x1 = (xmin.round() as i64).clamp(0, w as i64 - 1) as u32;
    let x2 = (xmax.round() as i64).clamp(0, w as i64 - 1) as u32;
    let y1 = (ymin.round() as i64).clamp(0, h as i64 - 1) as u32;
    let y2 = (ymax.round() as i64).clamp(0, h as i64 - 1) as u32;
    let color = image::Rgb(color);
    for t in 0..2u32 {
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

/// PNG con las copas coloreadas por vigor y la leyenda de colores.
/// shortcut: sin texto (#id/NDVI) — no hay rasterizador de fuentes en el workspace;
/// los ids están en el CSV y en la tabla del HTML. Si hace falta, usar `fontdue` + Geist.
pub fn render_vigor_png(analysis: &FlightAnalysis, path: &Path) -> std::io::Result<PathBuf> {
    let mut image = image::open(&analysis.rgb_path)
        .map_err(std::io::Error::other)?
        .to_rgb8();
    for crown in &analysis.crowns {
        let color = vigor_color(crown.vigor.as_deref());
        draw_rect(&mut image, crown.bbox_px, color);
    }
    let mut legend_y = 8u32;
    for (_, color) in VIGOR_COLORS {
        for y in legend_y..legend_y + 12 {
            for x in 8..20u32 {
                if x < image.width() && y < image.height() {
                    image.put_pixel(x, y, image::Rgb(color));
                }
            }
        }
        legend_y += 18;
    }
    image.save(path).map_err(std::io::Error::other)?;
    Ok(path.to_path_buf())
}

fn image_data_uri(path: &Path) -> std::io::Result<String> {
    let data = std::fs::read(path)?;
    Ok(format!("data:image/png;base64,{}", base64_encode(&data)))
}

/// Base64 estándar (alfabeto +/, padding =), sin dependencia extra.
fn base64_encode(data: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        let mut chars = [
            ALPHABET[(n >> 18) as usize & 63] as char,
            ALPHABET[(n >> 12) as usize & 63] as char,
            '=',
            '=',
        ];
        if chunk.len() > 1 {
            chars[2] = ALPHABET[(n >> 6) as usize & 63] as char;
        }
        if chunk.len() > 2 {
            chars[3] = ALPHABET[n as usize & 63] as char;
        }
        out.extend(chars);
    }
    out
}

fn html_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn write_html(
    analysis: &FlightAnalysis,
    path: &Path,
    vigor_png: &Path,
) -> std::io::Result<PathBuf> {
    let mut crowns: Vec<&Crown> = analysis.crowns.iter().collect();
    crowns.sort_by(|a, b| {
        a.health_score
            .unwrap_or(999.0)
            .total_cmp(&b.health_score.unwrap_or(999.0))
            .then(a.id.cmp(&b.id))
    });
    let rows: String = crowns
        .iter()
        .map(|crown| {
            format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                crown.id,
                fmt_fixed(crown.score, 3),
                fmt(crown.ndvi_mean, 3),
                fmt(crown.exg_mean, 1),
                fmt(crown.health_score, 1),
                html_escape(crown.vigor.as_deref().unwrap_or("")),
                fmt(crown.area_m2, 1),
            )
        })
        .collect();
    let warnings: String = analysis
        .warnings
        .iter()
        .map(|w| format!("<li>{}</li>", html_escape(w)))
        .collect();
    let stats = &analysis.index_stats;
    let vig = analysis.vigor_counts;
    let mut doc = format!(
        "<!doctype html><html lang='es'><head><meta charset='utf-8'>\
<meta name='viewport' content='width=device-width, initial-scale=1'>\
<title>Análisis forestal · {name}</title><style>\
body{{font-family:system-ui,-apple-system,sans-serif;margin:24px;color:#1f2937;background:#f8fafc}}\
h1{{margin:0 0 4px}} .sub{{color:#64748b;margin-bottom:20px}}\
.cards{{display:flex;flex-wrap:wrap;gap:12px;margin:16px 0 24px}}\
.card{{background:#fff;border:1px solid #e2e8f0;border-radius:10px;padding:12px 16px;min-width:150px}}\
.card b{{display:block;font-size:24px}} .card span{{color:#64748b;font-size:13px}}\
table{{border-collapse:collapse;width:100%;background:#fff;font-size:14px}}\
th,td{{border-bottom:1px solid #e2e8f0;padding:8px;text-align:left}}\
th{{background:#f1f5f9}} img{{max-width:100%;border-radius:10px;border:1px solid #e2e8f0;margin-top:12px}}\
.warn{{background:#fff7ed;border:1px solid #fed7aa;border-radius:10px;padding:12px;margin:16px 0}}\
.note{{color:#64748b;font-size:13px;margin-top:16px}}\
</style></head><body>\
<h1>Análisis forestal · {name}</h1>\
<div class='sub'>RGB: {rgb} · IR: {ir} · índice: {index}</div>\
<div class='cards'>\
<div class='card'><b>{crowns}</b><span>copas</span></div>\
<div class='card'><b>{median}</b><span>mediana del índice</span></div>\
<div class='card'><b>{bajo}</b><span>vigor bajo</span></div>\
<div class='card'><b>{medio}</b><span>vigor medio</span></div>\
<div class='card'><b>{alto}</b><span>vigor alto</span></div>\
<div class='card'><b>{area}</b><span>m² de copa</span></div>\
</div>",
        name = html_escape(&analysis.name),
        rgb = html_escape(&analysis.rgb_path.display().to_string()),
        ir = analysis
            .ir_path
            .as_ref()
            .map(|p| html_escape(&p.display().to_string()))
            .unwrap_or_else(|| "no".into()),
        index = analysis.health_index.to_uppercase(),
        crowns = analysis.crowns_count,
        median = fmt(stats.median, 3),
        bajo = vig.0,
        medio = vig.1,
        alto = vig.2,
        area = fmt(analysis.area_m2_total, 0),
    );
    if !analysis.warnings.is_empty() {
        doc.push_str(&format!(
            "<div class='warn'><b>Avisos</b><ul>{warnings}</ul></div>"
        ));
    }
    doc.push_str(&format!(
        "<img src='{}' alt='Mapa de vigor por copa'>",
        image_data_uri(vigor_png)?
    ));
    doc.push_str(
        "<h2>Copas ordenadas por salud</h2><table><thead><tr><th>ID</th><th>score</th>\
<th>NDVI</th><th>ExG</th><th>salud</th><th>vigor</th><th>m² caja</th></tr></thead><tbody>",
    );
    doc.push_str(&rows);
    doc.push_str("</tbody></table><p class='note'>La salud es un <b>rango percentil relativo</b> \
dentro de este vuelo. El NDVI es un proxy de falso color sin calibración radiométrica; no es un diagnóstico. \
El área es la de la caja de detección, no la de la copa segmentada. \
Valida en campo antes de tomar decisiones de tala o tratamiento.</p></body></html>");
    std::fs::write(path, doc)?;
    Ok(path.to_path_buf())
}

/// Escribe todas las salidas en `out_dir` y devuelve las rutas por tipo.
pub fn write_all(
    analysis: &FlightAnalysis,
    out_dir: &Path,
) -> std::io::Result<std::collections::BTreeMap<String, PathBuf>> {
    std::fs::create_dir_all(out_dir)?;
    let mut paths = std::collections::BTreeMap::new();
    paths.insert(
        "csv".into(),
        write_csv(analysis, &out_dir.join("crowns.csv"))?,
    );
    paths.insert(
        "summary".into(),
        write_summary(analysis, &out_dir.join("summary.json"))?,
    );
    let vigor_png = render_vigor_png(analysis, &out_dir.join("vigor.png"))?;
    paths.insert("vigor_png".into(), vigor_png.clone());
    if analysis.with_geo {
        paths.insert(
            "geojson".into(),
            write_geojson(analysis, &out_dir.join("crowns.geojson"))?,
        );
    }
    paths.insert(
        "html".into(),
        write_html(analysis, &out_dir.join("analysis.html"), &vigor_png)?,
    );
    Ok(paths)
}
