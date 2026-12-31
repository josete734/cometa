//! Explicit, bounded offline sheets. No online requests while browsing a map.
pub mod cartography;
pub mod dem;
pub mod footprints;
pub mod mosaic;
pub mod packs;
pub mod surfaces;
pub mod vegetation;
use futures::StreamExt as _;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
pub type Point = [f64; 2];
const R: f64 = 6378137.;
pub const PX: u32 = 1280;
pub const PX_2K: u32 = 2048;
pub const PX_4K: u32 = 4096;
pub const PX_8K: u32 = 8192;
pub fn project([lat, lon]: Point) -> Point {
    [
        R * lon.to_radians(),
        R * lat
            .clamp(-85.05112878, 85.05112878)
            .to_radians()
            .tan()
            .asinh(),
    ]
}
pub fn unproject([x, y]: Point) -> Point {
    [(y / R).sinh().atan().to_degrees(), (x / R).to_degrees()]
}
pub fn distance([a, b]: Point, [c, d]: Point) -> f64 {
    let h = ((a - c).to_radians() / 2.).sin().powi(2)
        + a.to_radians().cos() * c.to_radians().cos() * ((b - d).to_radians() / 2.).sin().powi(2);
    2. * 6371008.8 * h.clamp(0., 1.).sqrt().asin()
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Layer {
    // Legacy storage name. This is the wide PNOA overview, served by the same WMS as Aerial.
    Satellite,
    #[default]
    Aerial,
    Topo,
    Forest,
}
impl Layer {
    pub const ALL: [Self; 4] = [Self::Satellite, Self::Aerial, Self::Topo, Self::Forest];
    pub fn label(self) -> &'static str {
        match self {
            Self::Satellite => "Regional",
            Self::Aerial => "Ortofoto",
            Self::Topo => "Topográfico",
            Self::Forest => "Cubierta forestal",
        }
    }
    pub fn credit(self) -> &'static str {
        match self {
            Self::Forest => "ICGC · Cobertes del sòl 2024 · Catalunya · CC BY 4.0",
            Self::Satellite | Self::Aerial => "PNOA · IGN / CNIG · CC BY 4.0 scne.es",
            Self::Topo => "MTN · IGN / CNIG · CC BY 4.0 scne.es",
        }
    }
    pub fn span(self) -> f64 {
        match self {
            Self::Satellite => 64000.,
            Self::Topo => 12000.,
            Self::Aerial => 2400.,
            Self::Forest => 5000.,
        }
    }
    /// Raster layers ship JPEG; the ICGC forest coverage ships PNG.
    pub fn default_format(self) -> SheetFormat {
        match self {
            Self::Forest => SheetFormat::Png,
            _ => SheetFormat::Jpeg,
        }
    }
    pub fn default_px(self) -> u32 {
        PX_4K
    }
    /// Widest and narrowest sheet a layer accepts, in metres across.
    pub fn max_span(self) -> f64 {
        (self.span() * 8.0).max(200_000.)
    }
    pub fn min_span(self) -> f64 {
        150.0
    }
    pub fn covers(self, [lat, lon]: Point) -> bool {
        if self == Self::Forest {
            return (40.48..=42.91).contains(&lat) && (0.12..=3.42).contains(&lon);
        }
        ((35.0..=44.0).contains(&lat) && (-9.6..=4.5).contains(&lon))
            || ((27.4..=29.6).contains(&lat) && (-18.4..=-13.2).contains(&lon))
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SheetFormat {
    #[default]
    Jpeg,
    Png,
}
impl SheetFormat {
    pub fn label(self) -> &'static str {
        match self {
            Self::Jpeg => "JPEG",
            Self::Png => "PNG",
        }
    }
    pub fn mime(self) -> &'static str {
        match self {
            Self::Jpeg => "jpeg",
            Self::Png => "png",
        }
    }
    pub fn ext(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::Png => "png",
        }
    }
}
fn default_px() -> u32 {
    PX
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Sheet {
    pub layer: Layer,
    pub center: Point,
    pub span: f64,
    #[serde(default = "default_px")]
    pub width: u32,
    /// `None` keeps the layer default, so sheets cached before this field
    /// existed stay JPEG/PNG exactly as they were downloaded.
    #[serde(default)]
    pub format: Option<SheetFormat>,
    #[serde(default)]
    pub bytes: Option<u64>,
    #[serde(default)]
    pub downloaded_at: Option<i64>,
}
impl Sheet {
    pub fn new(layer: Layer, location: Point) -> Self {
        Self {
            layer,
            center: project(location),
            span: layer.span(),
            width: PX,
            format: Some(layer.default_format()),
            bytes: None,
            downloaded_at: None,
        }
    }
    pub fn with_spec(
        layer: Layer,
        location: Point,
        span: f64,
        width: u32,
        format: SheetFormat,
    ) -> Self {
        Self::from_center(layer, project(location), span, width, format)
    }
    pub fn from_center(
        layer: Layer,
        center: Point,
        span: f64,
        width: u32,
        format: SheetFormat,
    ) -> Self {
        Self {
            layer,
            center,
            span,
            width,
            format: Some(format),
            bytes: None,
            downloaded_at: None,
        }
    }
    pub fn effective_format(&self) -> SheetFormat {
        self.format.unwrap_or_else(|| self.layer.default_format())
    }
    pub fn name(&self) -> String {
        let [lat, lon] = unproject(self.center);
        format!("{:.5}, {:.5}", lat, lon)
    }
    /// Ground resolution in metres per pixel, corrected for latitude.
    pub fn resolution_m_per_px(&self) -> f64 {
        self.span * unproject(self.center)[0].to_radians().cos().max(0.1) / self.width.max(1) as f64
    }
    /// Sheets wider than 4K download as a 2×2 grid of 4K tiles and stitch.
    pub fn tile_grid(&self) -> u32 {
        self.width.clamp(256, PX_8K).div_ceil(PX_4K)
    }
    fn wms(&self, x0: f64, y0: f64, x1: f64, y1: f64, px: u32) -> String {
        let (endpoint, layer) = match self.layer {
            Layer::Aerial | Layer::Satellite => {
                ("www.ign.es/wms-inspire/pnoa-ma", "OI.OrthoimageCoverage")
            }
            Layer::Topo => ("www.ign.es/wms-inspire/mapa-raster", "mtn_rasterizado"),
            Layer::Forest => (
                "geoserveis.icgc.cat/servei/catalunya/cobertes-sol/wms",
                "cobertes_2024",
            ),
        };
        format!(
            "https://{endpoint}?SERVICE=WMS&VERSION=1.1.1&REQUEST=GetMap&LAYERS={layer}&STYLES=&SRS=EPSG:3857&BBOX={x0:.2},{y0:.2},{x1:.2},{y1:.2}&WIDTH={px}&HEIGHT={px}&FORMAT=image/{}",
            self.effective_format().mime()
        )
    }
    /// Single-tile URL, exact for `tile_grid() == 1`.
    pub fn url(&self) -> String {
        let [x, y] = self.center;
        let h = self.span / 2.;
        self.wms(x - h, y - h, x + h, y + h, self.width.clamp(256, PX_4K))
    }
    /// (row, col, tile_px, url) covering the sheet without overlap or gaps.
    /// Row 0 is the north half: Web Mercator y grows north.
    pub fn tile_urls(&self) -> Vec<(u32, u32, u32, String)> {
        let [x, y] = self.center;
        let grid = self.tile_grid();
        if grid == 1 {
            let px = self.width.clamp(256, PX_4K);
            let h = self.span / 2.;
            return vec![(0, 0, px, self.wms(x - h, y - h, x + h, y + h, px))];
        }
        let q = self.span / 2.;
        let px = self.width / grid;
        vec![
            (0, 0, px, self.wms(x - q, y, x, y + q, px)),
            (0, 1, px, self.wms(x, y, x + q, y + q, px)),
            (1, 0, px, self.wms(x - q, y - q, x, y, px)),
            (1, 1, px, self.wms(x, y - q, x + q, y, px)),
        ]
    }
    /// Cache identity: unchanged for single-tile sheets, so existing caches
    /// keep working; stitched sheets add their grid and width.
    pub fn cache_key(&self) -> String {
        if self.tile_grid() == 1 {
            return self.url();
        }
        format!("{};grid={};w={}", self.url(), self.tile_grid(), self.width)
    }
    /// The cache key contains a URL and private coordinates. It must never
    /// be used verbatim as a filesystem path or a suggested export name.
    pub fn export_stem(&self) -> String {
        let hash = crate::update::sha256_hex(self.cache_key().as_bytes());
        format!("map-{}_{}px", &hash[..16], self.width)
    }

    pub fn base(&self, dir: &Path) -> PathBuf {
        dir.join(crate::update::sha256_hex(self.cache_key().as_bytes()))
    }
    pub fn inside(&self, point: Point) -> bool {
        self.center
            .iter()
            .zip(point)
            .all(|(a, b)| (a - b).abs() <= self.span / 2.)
    }
    pub fn cached(&self, dir: &Path) -> Result<image::RgbImage, String> {
        decode_with(&self.saved(dir)?, self.width.clamp(256, PX_8K))
    }
    fn saved(&self, dir: &Path) -> Result<Vec<u8>, String> {
        let path = self.base(dir).with_extension("map");
        if std::fs::metadata(&path).map_err(|e| e.to_string())?.len() > MAX {
            return Err("Mapa demasiado grande".into());
        }
        std::fs::read(path).map_err(|e| e.to_string())
    }
    pub async fn fetch(&self, dir: &Path) -> Result<image::RgbImage, String> {
        self.fetch_with(dir, None).await
    }
    /// Downloads one tile or a stitched grid, reporting progress and honouring
    /// cancellation through the shared `Transfer`.
    pub async fn fetch_with(
        &self,
        dir: &Path,
        transfer: Option<&crate::transfer::Transfer>,
    ) -> Result<image::RgbImage, String> {
        if !(self.layer.min_span()..=self.layer.max_span()).contains(&self.span)
            || !valid_width(self.width)
            || !self.layer.covers(unproject(self.center))
        {
            crate::logbuf::warn("atlas", "fetch_rejected reason=outside_coverage");
            return Err("Fuera de cobertura".into());
        }
        crate::logbuf::info(
            "atlas",
            &format!(
                "fetch_start layer={:?} width_px={} tiles={}",
                self.layer,
                self.width,
                self.tile_urls().len()
            ),
        );
        let work = async {
            let client = crate::transfer::client()?;
            let tiles = self.tile_urls();
            let width = self.width;
            let (canvas, saved) = if tiles.len() == 1 {
                let bytes = download(&client, &tiles[0].3, transfer).await?;
                let rgb = decode_with(&bytes, tiles[0].2)?;
                if blank(&rgb) {
                    return Err("Sin cartografía en esta zona".into());
                }
                (rgb, bytes)
            } else {
                let mut canvas = image::RgbImage::new(width, width);
                let mut results = futures::stream::iter(tiles)
                    .map(|(row, col, px, url)| {
                        let client = client.clone();
                        async move {
                            if let Some(t) = transfer {
                                t.check()?;
                            }
                            let bytes = download(&client, &url, transfer).await?;
                            let rgb = decode_with(&bytes, px)?;
                            if blank(&rgb) {
                                return Err("Sin cartografía en esta zona".into());
                            }
                            Ok::<_, String>((row, col, rgb))
                        }
                    })
                    .buffer_unordered(3);
                while let Some(result) = results.next().await {
                    let (row, col, tile) = result?;
                    stitch_tile(&mut canvas, row, col, &tile);
                }
                if blank(&canvas) {
                    return Err("Sin cartografía en esta zona".into());
                }
                let mut encoded = std::io::Cursor::new(Vec::new());
                match self.effective_format() {
                    SheetFormat::Jpeg => {
                        let mut enc =
                            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut encoded, 90);
                        enc.encode_image(&canvas).map_err(|e| e.to_string())?;
                    }
                    SheetFormat::Png => {
                        canvas
                            .write_to(&mut encoded, image::ImageFormat::Png)
                            .map_err(|e| e.to_string())?;
                    }
                }
                (canvas, encoded.into_inner())
            };
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            let base = self.base(dir);
            let tmp = base.with_extension("part");
            std::fs::write(&tmp, &saved).map_err(|e| e.to_string())?;
            if let Err(e) = crate::update::rename_retry(&tmp, &base.with_extension("map")) {
                let _ = std::fs::remove_file(&tmp);
                return Err(e.to_string());
            }
            let mut meta = self.clone();
            meta.bytes = Some(saved.len() as u64);
            meta.downloaded_at = Some(now_unix_s());
            crate::cred::atomic_write_text(
                &base.with_extension("json"),
                &serde_json::to_string(&meta).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
            Ok(canvas)
        };
        match transfer {
            Some(t) => t.run(work).await,
            None => work.await,
        }
    }
}
const MAX: u64 = 128 * 1024 * 1024;
fn now_unix_s() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or_default()
}
/// Streams one WMS response under `MAX`, tracking progress and cancellation.
async fn download(
    client: &reqwest::Client,
    url: &str,
    transfer: Option<&crate::transfer::Transfer>,
) -> Result<Vec<u8>, String> {
    let mut response = client
        .get(url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| e.without_url().to_string())?;
    if let (Some(t), Some(len)) = (transfer, response.content_length()) {
        t.total.fetch_add(len, Relaxed);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| e.without_url().to_string())?
    {
        if bytes.len() as u64 + chunk.len() as u64 > MAX {
            return Err("Mapa demasiado grande".into());
        }
        bytes.extend_from_slice(&chunk);
        if let Some(t) = transfer {
            t.check()?;
            t.received.fetch_add(chunk.len() as u64, Relaxed);
        }
    }
    Ok(bytes)
}
/// Near-white responses are the coverage placeholder, not imagery. A JPEG
/// placeholder is not perfectly uniform because of compression noise, so allow
/// a tiny margin while still rejecting real over-exposed imagery.
fn blank(rgb: &image::RgbImage) -> bool {
    rgb.width() > 0 && rgb.height() > 0 && rgb.pixels().all(|px| px.0.iter().all(|&c| c >= 248))
}
pub fn decode_with(bytes: &[u8], expected_px: u32) -> Result<image::RgbImage, String> {
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    if reader.into_dimensions().ok() != Some((expected_px, expected_px)) {
        return Err("Respuesta cartográfica no válida".into());
    }
    image::load_from_memory(bytes)
        .map(|p| p.into_rgb8())
        .map_err(|e| e.to_string())
}
#[cfg(test)]
fn decode(bytes: &[u8]) -> Result<image::RgbImage, String> {
    decode_with(bytes, PX)
}
fn valid_width(width: u32) -> bool {
    (256..=PX_8K).contains(&width)
        && (width <= PX_4K || width.is_multiple_of(width.div_ceil(PX_4K)))
}
fn stitch_tile(canvas: &mut image::RgbImage, row: u32, col: u32, tile: &image::RgbImage) {
    let side = tile.width() as usize;
    let canvas_w = canvas.width() as usize;
    let y0 = row as usize * side;
    let x0 = col as usize * side;
    let src = tile.as_raw();
    let dst = canvas.as_mut();
    let row_bytes = side * 3;
    for dy in 0..side {
        let s0 = dy * row_bytes;
        let d0 = ((y0 + dy) * canvas_w + x0) * 3;
        dst[d0..d0 + row_bytes].copy_from_slice(&src[s0..s0 + row_bytes]);
    }
}
fn valid(sheet: &Sheet) -> bool {
    (sheet.layer.min_span()..=sheet.layer.max_span()).contains(&sheet.span)
        && valid_width(sheet.width)
        && sheet.layer.covers(unproject(sheet.center))
}
pub fn list(dir: &Path) -> Vec<Sheet> {
    let mut sheets: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|f| {
            let path = f.path();
            if path.extension()?.to_str()? != "json" || f.metadata().ok()?.len() > 4096 {
                return None;
            }
            let sheet: Sheet = serde_json::from_slice(&std::fs::read(&path).ok()?).ok()?;
            (valid(&sheet)
                && sheet.base(dir).with_extension("json") == path
                && path.with_extension("map").is_file())
            .then_some(sheet)
        })
        .collect();
    sheets.sort_by(|a, b| {
        a.center[0]
            .total_cmp(&b.center[0])
            .then_with(|| a.span.total_cmp(&b.span))
    });
    sheets
}
pub fn delete_sheet(dir: &Path, sheet: &Sheet) -> Result<(), String> {
    let base = sheet.base(dir);
    let mut removed = false;
    for ext in ["json", "map", "part"] {
        match std::fs::remove_file(base.with_extension(ext)) {
            Ok(()) => removed = true,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    if removed {
        Ok(())
    } else {
        Err("Hoja no encontrada".into())
    }
}
/// Official EPSG:3857 WKT (ESRI flavour), written next to every export.
pub const PRJ_3857: &str = "PROJCS[\"WGS 84 / Pseudo-Mercator\",GEOGCS[\"WGS 84\",DATUM[\"WGS_1984\",SPHEROID[\"WGS 84\",6378137,298.257223563,AUTHORITY[\"EPSG\",\"7030\"]],AUTHORITY[\"EPSG\",\"6326\"]],PRIMEM[\"Greenwich\",0,AUTHORITY[\"EPSG\",\"8901\"]],UNIT[\"degree\",0.0174532925199433,AUTHORITY[\"EPSG\",\"9122\"]],AUTHORITY[\"EPSG\",\"4326\"]],PROJECTION[\"Mercator_1SP\"],PARAMETER[\"central_meridian\",0],PARAMETER[\"scale_factor\",1],PARAMETER[\"false_easting\",0],PARAMETER[\"false_northing\",0],UNIT[\"metre\",1,AUTHORITY[\"EPSG\",\"9001\"]],AXIS[\"X\",EAST],AXIS[\"Y\",NORTH],AUTHORITY[\"EPSG\",\"3857\"]]";
/// QGIS-ready sidecars: `.pgw`/`.jgw` world file (EPSG:3857 affine) + `.prj`.
/// Affine: px_m, 0, 0, -px_m, x0 + px_m/2, y1 - px_m/2 with x0/y1 the sheet's
/// west/north edge in Web Mercator metres.
fn write_world_sidecars(out_path: &Path, sheet: &Sheet) -> Result<(), String> {
    let px_m = sheet.span / sheet.width.max(1) as f64;
    let [cx, cy] = sheet.center;
    let half = sheet.span / 2.;
    let world = format!(
        "{px_m:.10}\n0.0\n0.0\n-{px_m:.10}\n{:.10}\n{:.10}\n",
        cx - half + px_m / 2.,
        cy + half - px_m / 2.
    );
    std::fs::write(out_path.with_extension("pgw"), world.as_bytes()).map_err(|e| e.to_string())?;
    std::fs::write(out_path.with_extension("jgw"), world.as_bytes()).map_err(|e| e.to_string())?;
    std::fs::write(out_path.with_extension("prj"), PRJ_3857.as_bytes())
        .map_err(|e| e.to_string())?;
    Ok(())
}
pub fn export_sheet(
    dir: &Path,
    sheet: &Sheet,
    out_path: &Path,
    format: SheetFormat,
) -> Result<u64, String> {
    let mut bytes = sheet.saved(dir)?;
    let img = decode_with(&bytes, sheet.width.clamp(256, PX_8K))?;
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let wanted = match format {
        SheetFormat::Jpeg => image::ImageFormat::Jpeg,
        SheetFormat::Png => image::ImageFormat::Png,
    };
    // Already in that format it goes as it is: compressing it again would lose detail.
    if image::guess_format(&bytes).ok() != Some(wanted) {
        bytes.clear();
        img.write_to(&mut std::io::Cursor::new(&mut bytes), wanted)
            .map_err(|e| e.to_string())?;
    }
    let len = bytes.len() as u64;
    std::fs::write(out_path, bytes).map_err(|e| e.to_string())?;
    write_world_sidecars(out_path, sheet)?;
    Ok(len)
}
pub fn default_exports_dir(maps_dir: &Path) -> PathBuf {
    maps_dir.join("exports")
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::GenericImageView as _;
    fn temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cometa-atlas-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
    fn jpeg_of(px: u32, color: image::Rgb<u8>) -> Vec<u8> {
        let mut buf = std::io::Cursor::new(Vec::new());
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 90)
            .encode_image(&image::DynamicImage::ImageRgb8(
                image::RgbImage::from_pixel(px, px, color),
            ))
            .unwrap();
        buf.into_inner()
    }
    fn png_of(px: u32, color: image::Rgb<u8>) -> Vec<u8> {
        let mut buf = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(px, px, color)
            .write_to(&mut buf, image::ImageFormat::Png)
            .unwrap();
        buf.into_inner()
    }
    fn bbox_of(url: &str) -> [f64; 4] {
        let start = url.find("BBOX=").unwrap() + "BBOX=".len();
        let end = start + url[start..].find('&').unwrap();
        url[start..end]
            .split(',')
            .map(|v| v.parse().unwrap())
            .collect::<Vec<_>>()
            .try_into()
            .unwrap()
    }
    #[test]
    fn projection_and_scope() {
        let gps = [41.5, 2.1];
        let xy = project(gps);
        let [a, b] = unproject(xy);
        assert!((a - gps[0]).abs() < 1e-8 && (b - gps[1]).abs() < 1e-8);
        assert!(Sheet::new(Layer::Topo, gps).inside(xy));
        assert!(!Layer::Forest.covers([39., -3.]));
        assert!(decode(b"<html>").is_err());
        assert!((distance([0., 0.], [0., 1.]) - 111195.).abs() < 1.);
    }
    #[test]
    fn layer_defaults_and_spans() {
        assert_eq!(Layer::Satellite.credit(), Layer::Aerial.credit());
        assert_eq!(Layer::Forest.default_format(), SheetFormat::Png);
        assert_eq!(Layer::Aerial.default_format(), SheetFormat::Jpeg);
        assert_eq!(Layer::Topo.default_format(), SheetFormat::Jpeg);
        assert_eq!(Layer::Satellite.default_format(), SheetFormat::Jpeg);
        assert_eq!(Layer::Aerial.default_px(), PX_4K);
        assert_eq!(Layer::Aerial.max_span(), 200_000.);
        assert_eq!(Layer::Satellite.max_span(), 512_000.);
        assert_eq!(Layer::Topo.min_span(), 150.);
        assert_eq!(SheetFormat::Jpeg.label(), "JPEG");
        assert_eq!(SheetFormat::Png.mime(), "png");
        assert_eq!(SheetFormat::Jpeg.ext(), "jpg");
        assert_eq!(SheetFormat::default(), SheetFormat::Jpeg);
    }
    #[test]
    fn single_tile_urls_and_cache_keys() {
        let gps = [41.5, 2.1];
        let s = Sheet::new(Layer::Aerial, gps);
        assert_eq!(s.width, PX);
        assert_eq!(s.tile_grid(), 1);
        assert_eq!(s.cache_key(), s.url());
        assert!(s
            .url()
            .starts_with("https://www.ign.es/wms-inspire/pnoa-ma?"));
        assert!(s.url().contains("WIDTH=1280&HEIGHT=1280&FORMAT=image/jpeg"));
        // Legacy Forest sheets stay PNG on the ICGC endpoint.
        let f = Sheet::new(Layer::Forest, gps);
        assert_eq!(f.effective_format(), SheetFormat::Png);
        assert!(f.url().contains("geoserveis.icgc.cat"));
        assert!(f.url().contains("FORMAT=image/png"));
        for px in [PX_2K, PX_4K] {
            let s = Sheet::with_spec(Layer::Topo, gps, 12_000., px, SheetFormat::Jpeg);
            assert_eq!(s.tile_grid(), 1);
            assert_eq!(s.cache_key(), s.url());
            assert!(s.url().contains(&format!("WIDTH={px}&HEIGHT={px}")));
            let tiles = s.tile_urls();
            assert_eq!(tiles.len(), 1);
            assert_eq!(tiles[0].2, px);
            assert_eq!(tiles[0].3, s.url());
        }
        // Resolution follows span, latitude and width.
        let res = Sheet::new(Layer::Topo, gps).resolution_m_per_px();
        assert!((res - 12000. * gps[0].to_radians().cos() / PX as f64).abs() < 1e-9);
    }
    #[test]
    fn stitched_8k_quadrants_cover_without_overlap() {
        let gps = [41.5, 2.1];
        let span = 2_400.;
        let s = Sheet::with_spec(Layer::Aerial, gps, span, PX_8K, SheetFormat::Jpeg);
        assert_eq!(s.tile_grid(), 2);
        assert_ne!(s.cache_key(), s.url());
        assert!(s.cache_key().ends_with(";grid=2;w=8192"));
        let tiles = s.tile_urls();
        assert_eq!(tiles.len(), 4);
        assert!(tiles.iter().all(|t| t.2 == PX_4K));
        let [x, y] = s.center;
        let q = span / 2.;
        let mut area = 0.;
        for (row, col, _, url) in &tiles {
            let [x0, y0, x1, y1] = bbox_of(url);
            assert!(x1 > x0 && y1 > y0);
            assert!(url.contains("WIDTH=4096&HEIGHT=4096"));
            area += (x1 - x0) * (y1 - y0);
            // Row 0 is north: its lower edge sits at the sheet centre line.
            if *row == 0 {
                assert!((y0 - y).abs() < 0.01 && (y1 - (y + q)).abs() < 0.01);
            } else {
                assert!((y1 - y).abs() < 0.01 && (y0 - (y - q)).abs() < 0.01);
            }
            if *col == 0 {
                assert!((x0 - (x - q)).abs() < 0.01 && (x1 - x).abs() < 0.01);
            } else {
                assert!((x0 - x).abs() < 0.01 && (x1 - (x + q)).abs() < 0.01);
            }
        }
        assert!((area - span * span).abs() < 1.);
        for i in 0..4 {
            for j in i + 1..4 {
                let a = bbox_of(&tiles[i].3);
                let b = bbox_of(&tiles[j].3);
                let ox = a[2].min(b[2]) - a[0].max(b[0]);
                let oy = a[3].min(b[3]) - a[1].max(b[1]);
                assert!(ox <= 0. || oy <= 0., "quadrants overlap");
            }
        }
    }
    #[test]
    fn stitch_tile_places_quadrants_at_exact_rgb_pixels() {
        let mut canvas = image::RgbImage::new(8, 8);
        let q00 = image::RgbImage::from_pixel(4, 4, image::Rgb([10, 20, 30]));
        let q01 = image::RgbImage::from_pixel(4, 4, image::Rgb([40, 50, 60]));
        let q10 = image::RgbImage::from_pixel(4, 4, image::Rgb([70, 80, 90]));
        let q11 = image::RgbImage::from_pixel(4, 4, image::Rgb([100, 110, 120]));
        stitch_tile(&mut canvas, 0, 0, &q00);
        stitch_tile(&mut canvas, 0, 1, &q01);
        stitch_tile(&mut canvas, 1, 0, &q10);
        stitch_tile(&mut canvas, 1, 1, &q11);
        assert_eq!(*canvas.get_pixel(0, 0), image::Rgb([10, 20, 30]));
        assert_eq!(*canvas.get_pixel(3, 3), image::Rgb([10, 20, 30]));
        assert_eq!(*canvas.get_pixel(4, 0), image::Rgb([40, 50, 60]));
        assert_eq!(*canvas.get_pixel(7, 3), image::Rgb([40, 50, 60]));
        assert_eq!(*canvas.get_pixel(0, 4), image::Rgb([70, 80, 90]));
        assert_eq!(*canvas.get_pixel(3, 7), image::Rgb([70, 80, 90]));
        assert_eq!(*canvas.get_pixel(4, 4), image::Rgb([100, 110, 120]));
        assert_eq!(*canvas.get_pixel(7, 7), image::Rgb([100, 110, 120]));
    }
    #[test]
    fn decode_with_checks_exact_dimensions() {
        let bytes = jpeg_of(512, image::Rgb([10, 20, 30]));
        assert!(decode_with(&bytes, 512).is_ok());
        assert!(decode_with(&bytes, 256).is_err());
        assert!(decode_with(b"<html>", PX).is_err());
        let png = png_of(64, image::Rgb([1, 2, 3]));
        assert!(decode_with(&png, 64).is_ok());
        assert!(blank(&image::RgbImage::from_pixel(
            8,
            8,
            image::Rgb([255, 255, 255])
        )));
        assert!(!blank(&image::RgbImage::from_pixel(
            8,
            8,
            image::Rgb([10, 60, 120])
        )));
        // JPEG placeholder noise is not perfectly uniform but still near-white.
        let mut noisy = image::RgbImage::from_pixel(8, 8, image::Rgb([252, 253, 250]));
        noisy.put_pixel(0, 0, image::Rgb([255, 255, 255]));
        assert!(blank(&noisy));
    }
    #[test]
    fn list_accepts_legacy_and_new_json() {
        let dir = temp("list");
        let gps = [41.5, 2.1];
        let [cx, cy] = project(gps);
        // Legacy JSON: no width, no format, no metadata.
        let legacy = format!(r#"{{"layer":"Topo","center":[{cx},{cy}],"span":12000.0}}"#);
        let sheet: Sheet = serde_json::from_str(&legacy).unwrap();
        assert_eq!(sheet.width, PX);
        assert_eq!(sheet.format, None);
        assert_eq!(sheet.bytes, None);
        assert_eq!(sheet.effective_format(), SheetFormat::Jpeg);
        let base = sheet.base(&dir);
        std::fs::write(base.with_extension("json"), legacy.as_bytes()).unwrap();
        std::fs::write(
            base.with_extension("map"),
            jpeg_of(PX, image::Rgb([9, 9, 9])),
        )
        .unwrap();
        // New sheet: 2K PNG with size and timestamp.
        let new = Sheet::with_spec(Layer::Forest, gps, 5000., PX_2K, SheetFormat::Png);
        let mut meta = new.clone();
        meta.bytes = Some(4321);
        meta.downloaded_at = Some(1_700_000_000);
        std::fs::write(
            new.base(&dir).with_extension("json"),
            serde_json::to_string(&meta).unwrap(),
        )
        .unwrap();
        std::fs::write(
            new.base(&dir).with_extension("map"),
            png_of(PX_2K, image::Rgb([8, 8, 8])),
        )
        .unwrap();
        let listed = list(&dir);
        assert_eq!(listed.len(), 2);
        assert!(listed
            .iter()
            .any(|s| s.layer == Layer::Topo && s.width == PX));
        let n = listed.iter().find(|s| s.layer == Layer::Forest).unwrap();
        assert_eq!(n.width, PX_2K);
        assert_eq!(n.bytes, Some(4321));
        assert_eq!(n.downloaded_at, Some(1_700_000_000));
        assert!(listed
            .iter()
            .find(|s| s.layer == Layer::Topo)
            .unwrap()
            .cached(&dir)
            .is_ok());
        assert!(n.cached(&dir).is_ok());
        // Oversized width is rejected even when the file is intact.
        let bad = Sheet::with_spec(Layer::Topo, gps, 12_000., 9000, SheetFormat::Jpeg);
        std::fs::write(
            bad.base(&dir).with_extension("json"),
            serde_json::to_string(&bad).unwrap(),
        )
        .unwrap();
        std::fs::write(
            bad.base(&dir).with_extension("map"),
            jpeg_of(512, image::Rgb([1, 1, 1])),
        )
        .unwrap();
        assert_eq!(list(&dir).len(), 2);
        std::fs::remove_dir_all(&dir).ok();
    }
    #[test]
    fn delete_and_export_sheets() {
        let dir = temp("delete");
        let gps = [41.5, 2.1];
        let s = Sheet::with_spec(Layer::Topo, gps, 12_000., 512, SheetFormat::Jpeg);
        let base = s.base(&dir);
        std::fs::write(
            base.with_extension("json"),
            serde_json::to_string(&s).unwrap(),
        )
        .unwrap();
        std::fs::write(
            base.with_extension("map"),
            jpeg_of(512, image::Rgb([7, 7, 7])),
        )
        .unwrap();
        std::fs::write(base.with_extension("part"), b"leftover").unwrap();
        delete_sheet(&dir, &s).unwrap();
        assert!(!base.with_extension("json").exists());
        assert!(!base.with_extension("map").exists());
        assert!(!base.with_extension("part").exists());
        assert!(delete_sheet(&dir, &s).is_err());
        // Export copies the cached sheet, and only encodes it to change its format.
        std::fs::write(
            base.with_extension("json"),
            serde_json::to_string(&s).unwrap(),
        )
        .unwrap();
        std::fs::write(
            base.with_extension("map"),
            jpeg_of(512, image::Rgb([7, 7, 7])),
        )
        .unwrap();
        let out_png = dir.join("exports").join("sheet.png");
        let n = export_sheet(&dir, &s, &out_png, SheetFormat::Png).unwrap();
        assert!(n > 0);
        assert_eq!(image::open(&out_png).unwrap().dimensions(), (512, 512));
        let out_jpg = dir.join("exports").join("sheet.jpg");
        export_sheet(&dir, &s, &out_jpg, SheetFormat::Jpeg).unwrap();
        assert_eq!(
            std::fs::read(&out_jpg).unwrap(),
            std::fs::read(base.with_extension("map")).unwrap()
        );
        // EPSG:3857 sidecars: world file + .prj next to each export.
        let px_m = 12_000. / 512.;
        let [cx, cy] = s.center;
        let expected = format!(
            "{px_m:.10}\n0.0\n0.0\n-{px_m:.10}\n{:.10}\n{:.10}\n",
            cx - 6_000. + px_m / 2.,
            cy + 6_000. - px_m / 2.
        );
        for ext in ["pgw", "jgw"] {
            let sidecar = dir.join("exports").join(format!("sheet.{ext}"));
            assert_eq!(std::fs::read_to_string(&sidecar).unwrap(), expected);
        }
        let prj = std::fs::read_to_string(dir.join("exports").join("sheet.prj")).unwrap();
        assert!(prj.contains("Pseudo-Mercator") && prj.contains("3857"));
        assert_eq!(default_exports_dir(&dir), dir.join("exports"));
        std::fs::remove_dir_all(&dir).ok();
    }
    #[test]
    fn fetch_validates_before_any_request() {
        let dir = temp("fetch");
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        // Outside coverage.
        let s = Sheet::new(Layer::Topo, [0., 0.]);
        assert_eq!(
            rt.block_on(s.fetch(&dir)).unwrap_err(),
            "Fuera de cobertura"
        );
        // Span and width bounds.
        let s = Sheet::with_spec(Layer::Topo, [41.5, 2.1], 50., PX, SheetFormat::Jpeg);
        assert!(rt.block_on(s.fetch(&dir)).is_err());
        let s = Sheet::with_spec(Layer::Topo, [41.5, 2.1], 12_000., 9000, SheetFormat::Jpeg);
        assert!(rt.block_on(s.fetch_with(&dir, None)).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }
    #[test]
    #[ignore = "explicit WMS requests with a fixed public test location"]
    fn wms_offline_roundtrip() {
        let path = crate::cred::config_dir().join("maps");
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        for layer in Layer::ALL {
            let s = Sheet::new(layer, [41.470, 2.045]);
            let image = rt.block_on(s.fetch(&path)).unwrap();
            assert_eq!(image, s.cached(&path).unwrap());
            assert!(list(&path).iter().any(|entry| entry.layer == layer));
            println!("Cached {:?}", layer);
        }
    }
}
