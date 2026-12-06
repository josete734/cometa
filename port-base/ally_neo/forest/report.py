"""Salidas del análisis: CSV, GeoJSON, PNG de vigor y HTML."""

from __future__ import annotations

import base64
import csv
import html
import json
from datetime import UTC, datetime
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

from .analysis import FlightAnalysis

VIGOR_COLORS = {
    "bajo": (220, 40, 40),
    "medio": (240, 180, 0),
    "alto": (30, 160, 60),
}


def _fmt(value: float | None, digits: int = 3) -> str:
    if value is None:
        return ""
    return f"{value:.{digits}f}"


def write_summary(analysis: FlightAnalysis, path: str | Path) -> Path:
    out = Path(path)
    payload = analysis.summary()
    payload["generated_at"] = datetime.now(UTC).isoformat()
    out.write_text(json.dumps(payload, indent=2, ensure_ascii=False), encoding="utf-8")
    return out


def write_csv(analysis: FlightAnalysis, path: str | Path) -> Path:
    out = Path(path)
    fields = [
        "id",
        "score",
        "xmin",
        "ymin",
        "xmax",
        "ymax",
        "ndvi_mean",
        "ndvi_p25",
        "exg_mean",
        "health_score",
        "vigor",
        "center_lon",
        "center_lat",
        "bbox_area_m2",
    ]
    with out.open("w", newline="", encoding="utf-8") as handle:
        writer = csv.DictWriter(handle, fieldnames=fields)
        writer.writeheader()
        for crown in analysis.crowns:
            xmin, ymin, xmax, ymax = crown.bbox_px
            writer.writerow(
                {
                    "id": crown.id,
                    "score": _fmt(crown.score),
                    "xmin": _fmt(xmin, 2),
                    "ymin": _fmt(ymin, 2),
                    "xmax": _fmt(xmax, 2),
                    "ymax": _fmt(ymax, 2),
                    "ndvi_mean": _fmt(crown.ndvi_mean),
                    "ndvi_p25": _fmt(crown.ndvi_p25),
                    "exg_mean": _fmt(crown.exg_mean, 2),
                    "health_score": _fmt(crown.health_score, 1),
                    "vigor": crown.vigor or "",
                    "center_lon": _fmt(crown.center_lon, 8),
                    "center_lat": _fmt(crown.center_lat, 8),
                    "bbox_area_m2": _fmt(crown.area_m2, 1),
                }
            )
    return out


def write_geojson(analysis: FlightAnalysis, path: str | Path) -> Path:
    out = Path(path)
    features = []
    for crown in analysis.crowns:
        if crown.polygon is None:
            continue
        features.append(
            {
                "type": "Feature",
                "geometry": {"type": "Polygon", "coordinates": [crown.polygon]},
                "properties": {
                    "id": crown.id,
                    "score": round(crown.score, 4),
                    "ndvi_mean": crown.ndvi_mean,
                    "ndvi_p25": crown.ndvi_p25,
                    "exg_mean": crown.exg_mean,
                    "health_index": analysis.stats["health_index"],
                    "health_score": crown.health_score,
                    "vigor": crown.vigor,
                    "bbox_area_m2": crown.area_m2,
                    "center_lon": crown.center_lon,
                    "center_lat": crown.center_lat,
                },
            }
        )
    payload = {"type": "FeatureCollection", "features": features}
    out.write_text(json.dumps(payload, indent=2, ensure_ascii=False), encoding="utf-8")
    return out


def _font(size: int = 11) -> ImageFont.ImageFont:
    for path in (
        "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
        "/System/Library/Fonts/Helvetica.ttc",
    ):
        try:
            return ImageFont.truetype(path, size)
        except OSError:
            continue
    return ImageFont.load_default()


def render_vigor_png(analysis: FlightAnalysis, path: str | Path) -> Path:
    out = Path(path)
    with Image.open(analysis.rgb_path) as source:
        image = source.convert("RGB")
    draw = ImageDraw.Draw(image)
    font = _font()
    for crown in analysis.crowns:
        color = VIGOR_COLORS.get(crown.vigor or "", (160, 160, 160))
        xmin, ymin, xmax, ymax = crown.bbox_px
        draw.rectangle((xmin, ymin, xmax, ymax), outline=color, width=2)
        label = f"#{crown.id}"
        if crown.ndvi_mean is not None:
            label += f" {crown.ndvi_mean:.2f}"
        draw.text(
            (xmin + 2, ymin + 2),
            label,
            fill=(255, 255, 255),
            font=font,
            stroke_width=2,
            stroke_fill=(0, 0, 0),
        )

    legend_y = 8
    for vigor, color in VIGOR_COLORS.items():
        draw.rectangle((8, legend_y, 20, legend_y + 12), fill=color, outline=(0, 0, 0))
        draw.text(
            (26, legend_y - 1), vigor, fill=(255, 255, 255), font=font, stroke_width=2, stroke_fill=(0, 0, 0)
        )
        legend_y += 18
    image.save(out)
    return out


def _image_data_uri(path: Path) -> str:
    data = base64.b64encode(path.read_bytes()).decode("ascii")
    return f"data:image/png;base64,{data}"


def write_html(analysis: FlightAnalysis, path: str | Path, vigor_png: Path) -> Path:
    out = Path(path)
    stats = analysis.stats
    index_stats = stats["index_stats"]
    rows = [
        (
            "<tr>"
            f"<td>{crown.id}</td>"
            f"<td>{_fmt(crown.score)}</td>"
            f"<td>{_fmt(crown.ndvi_mean)}</td>"
            f"<td>{_fmt(crown.exg_mean, 1)}</td>"
            f"<td>{_fmt(crown.health_score, 1)}</td>"
            f"<td>{html.escape(crown.vigor or '')}</td>"
            f"<td>{_fmt(crown.area_m2, 1)}</td>"
            "</tr>"
        )
        for crown in sorted(analysis.crowns, key=lambda item: (item.health_score or 999, item.id))
    ]
    vig = stats["vigor_counts"]
    warnings = "".join(f"<li>{html.escape(item)}</li>" for item in analysis.warnings)
    doc = [
        "<!doctype html>",
        "<html lang='es'><head><meta charset='utf-8'>",
        "<meta name='viewport' content='width=device-width, initial-scale=1'>",
        f"<title>Análisis forestal · {html.escape(analysis.name)}</title>",
        "<style>",
        "body{font-family:system-ui,-apple-system,sans-serif;margin:24px;color:#1f2937;background:#f8fafc}",
        "h1{margin:0 0 4px} .sub{color:#64748b;margin-bottom:20px}",
        ".cards{display:flex;flex-wrap:wrap;gap:12px;margin:16px 0 24px}",
        ".card{background:#fff;border:1px solid #e2e8f0;border-radius:10px;"
        "padding:12px 16px;min-width:150px}",
        ".card b{display:block;font-size:24px} .card span{color:#64748b;font-size:13px}",
        "table{border-collapse:collapse;width:100%;background:#fff;font-size:14px}",
        "th,td{border-bottom:1px solid #e2e8f0;padding:8px;text-align:left}",
        "th{background:#f1f5f9} img{max-width:100%;border-radius:10px;"
        "border:1px solid #e2e8f0;margin-top:12px}",
        ".warn{background:#fff7ed;border:1px solid #fed7aa;border-radius:10px;padding:12px;margin:16px 0}",
        ".note{color:#64748b;font-size:13px;margin-top:16px}",
        "</style></head><body>",
        f"<h1>Análisis forestal · {html.escape(analysis.name)}</h1>",
        f"<div class='sub'>RGB: {html.escape(str(analysis.rgb_path))} · "
        f"IR: {html.escape(str(analysis.ir_path)) if analysis.ir_path else 'no'} · "
        f"índice: {stats['health_index'].upper()}</div>",
        "<div class='cards'>",
        f"<div class='card'><b>{stats['crowns']}</b><span>copas</span></div>",
        f"<div class='card'><b>{_fmt(index_stats['median'])}</b><span>mediana del índice</span></div>",
        f"<div class='card'><b>{vig['bajo']}</b><span>vigor bajo</span></div>",
        f"<div class='card'><b>{vig['medio']}</b><span>vigor medio</span></div>",
        f"<div class='card'><b>{vig['alto']}</b><span>vigor alto</span></div>",
        f"<div class='card'><b>{_fmt(stats['area_m2_total'], 0)}</b><span>m² de copa</span></div>",
        "</div>",
    ]
    if warnings:
        doc.append(f"<div class='warn'><b>Avisos</b><ul>{warnings}</ul></div>")
    doc.append(f"<img src='{_image_data_uri(vigor_png)}' alt='Mapa de vigor por copa'>")
    doc.append("<h2>Copas ordenadas por salud</h2>")
    doc.append(
        "<table><thead><tr><th>ID</th><th>score</th><th>NDVI</th><th>ExG</th>"
        "<th>salud</th><th>vigor</th><th>m² caja</th></tr></thead><tbody>"
        + "".join(rows)
        + "</tbody></table>"
    )
    doc.append(
        "<p class='note'>La salud es un <b>rango percentil relativo</b> dentro de este vuelo. "
        "El NDVI es un proxy de falso color sin calibración radiométrica; no es un diagnóstico. "
        "El área es la de la caja de detección, no la de la copa segmentada. "
        "Valida en campo antes de tomar decisiones de tala o tratamiento.</p>"
    )
    doc.append("</body></html>")
    out.write_text("\n".join(doc), encoding="utf-8")
    return out


def write_all(analysis: FlightAnalysis, out_dir: str | Path) -> dict[str, Path]:
    out = Path(out_dir)
    out.mkdir(parents=True, exist_ok=True)
    paths = {
        "csv": write_csv(analysis, out / "crowns.csv"),
        "summary": write_summary(analysis, out / "summary.json"),
        "vigor_png": render_vigor_png(analysis, out / "vigor.png"),
    }
    if analysis.stats["with_geo"]:
        paths["geojson"] = write_geojson(analysis, out / "crowns.geojson")
    paths["html"] = write_html(analysis, out / "analysis.html", paths["vigor_png"])
    return paths
