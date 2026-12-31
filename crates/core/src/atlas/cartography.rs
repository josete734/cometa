//! Network-free cartography. Coordinates stay in Web Mercator metres until rasterization.
//! Natural Earth supplies the overview and GeoNames the towns to search. Detailed tiles
//! are local extracts.
use super::{
    packs::{inflate, Area, Pack, WORLD},
    Point,
};
use fast_mvt::{MvtGeometry as Geo, MvtLineString, MvtReaderRef, MvtValueRef};
use pmtiles::{PmTilesReader, TileCoord};
use serde_json::json;
use std::sync::OnceLock;
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform};

type Ring = (bool, Vec<[i32; 2]>);
type Place = (String, String, String, [i32; 2], i32);
struct Base {
    shapes: Vec<(Area, Ring)>,
    places: Vec<(String, Place)>,
}
fn fold(name: &str) -> String {
    name.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'ō' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            '\u{451}' => '\u{435}',
            '-' => ' ',
            '’' => '\'',
            c => c,
        })
        .collect()
}
fn base() -> &'static Base {
    static DATA: OnceLock<Base> = OnceLock::new();
    DATA.get_or_init(|| {
        let raw = inflate(include_bytes!("../../assets/overview.json.gz")).expect("Natural Earth");
        let (rings, places): (Vec<Ring>, Vec<Place>) =
            serde_json::from_slice(&raw).expect("overview");
        let shapes = rings
            .into_iter()
            .map(|r| {
                let bounds =
                    r.1.iter()
                        .fold([WORLD, WORLD, -WORLD, -WORLD], |[a, b, c, d], &pt| {
                            let [x, y] = pt.map(f64::from);
                            [a.min(x), b.min(y), c.max(x), d.max(y)]
                        });
                (Area(bounds), r)
            })
            .collect();
        let places = places
            .into_iter()
            .map(|p| (fold(&format!("{}|{}", p.0, p.1)), p))
            .collect();
        Base { shapes, places }
    })
}
/// The outline of the world and its towns as GeoJSON, for the maps of the page.
/// Towns say how many people live there; countries, a rank below zero.
pub fn outline() -> &'static [u8] {
    static GEOJSON: OnceLock<Vec<u8>> = OnceLock::new();
    GEOJSON.get_or_init(|| {
        let lon_lat = |point: &[i32; 2]| {
            let [lat, lon] = super::unproject(point.map(f64::from));
            // One metre: finer than the drawing itself.
            [lon, lat].map(|n| (n * 1e5).round() / 1e5)
        };
        let land = base().shapes.iter().map(|(_, (_, ring))| {
            let ring: Vec<_> = ring.iter().chain(ring.first()).map(lon_lat).collect();
            json!({"type": "Feature", "properties": {},
                   "geometry": {"type": "Polygon", "coordinates": [ring]}})
        });
        let towns = base()
            .places
            .iter()
            .map(|(_, (name, english, _, at, people))| {
                json!({"type": "Feature",
                   "properties": {"name": name, "name:en": english, "people": people},
                   "geometry": {"type": "Point", "coordinates": lon_lat(at)}})
            });
        let features: Vec<_> = land.chain(towns).collect();
        serde_json::to_vec(&json!({"type": "FeatureCollection", "features": features}))
            .unwrap_or_default()
    })
}
/// Towns to search, the largest first: folded names, name, region, latitude,
/// longitude and kilometres to frame. `scripts/build-towns.py` makes the file.
fn towns() -> &'static str {
    static TEXT: OnceLock<String> = OnceLock::new();
    TEXT.get_or_init(|| {
        let raw = inflate(include_bytes!("../../assets/towns.tsv.gz")).expect("GeoNames");
        String::from_utf8(raw).expect("GeoNames")
    })
}

/// A local landmark for each saved map's projected anchor. Pick the most
/// populous town within 3 km, not an administrative boundary or address.
/// Run once on the directory reader, never in the map's draw loop.
pub fn nearby_towns(anchors: &[Point]) -> Vec<Option<&'static str>> {
    if anchors.is_empty() {
        return Vec::new();
    }
    nearby_in(anchors, towns())
}

fn nearby_in<'a>(anchors: &[Point], catalogue: &'a str) -> Vec<Option<&'a str>> {
    let mut result = vec![None; anchors.len()];
    let mut points: Vec<_> = anchors
        .iter()
        .copied()
        .map(super::unproject)
        .enumerate()
        .filter(|(_, [lat, lon])| lat.is_finite() && lon.is_finite())
        .collect();
    points.sort_unstable_by(|(_, a), (_, b)| a[0].total_cmp(&b[0]));
    let mut left = points.len();
    // One pass over the population-ordered catalogue, even for many maps.
    // Three kilometres fit inside 0.03 degrees of latitude at every scale.
    for row in catalogue.lines() {
        if left == 0 {
            break;
        }
        let mut fields = row.split('\t');
        let Some(name) = fields.nth(1) else { continue };
        let Some(lat) = fields.nth(1).and_then(|n| n.parse::<f64>().ok()) else {
            continue;
        };
        let first = points.partition_point(|(_, p)| p[0] < lat - 0.03);
        if points.get(first).is_none_or(|(_, p)| p[0] > lat + 0.03) {
            continue;
        }
        let Some(lon) = fields.next().and_then(|n| n.parse().ok()) else {
            continue;
        };
        for &(i, point) in &points[first..] {
            if point[0] > lat + 0.03 {
                break;
            }
            if result[i].is_some() {
                continue;
            }
            if super::distance(point, [lat, lon]) <= 3_000. {
                result[i] = Some(name);
                left -= 1;
            }
        }
    }
    result
}

/// How well some names answer: 0 is all of one, then its start, a word and any piece.
fn rank(names: &str, asked: &str) -> Option<usize> {
    let how = |name: &str| {
        let at = name.find(asked)?;
        Some(match at {
            _ if name == asked => 0,
            0 => 1,
            _ if name[..at].ends_with(' ') => 2,
            _ => 3,
        })
    };
    names
        .contains(asked)
        .then(|| names.split('|').filter_map(how).min())?
}
/// Matches with the width in metres to frame: a town, or a whole country.
pub fn search(text: &str) -> Vec<(String, Point, f64)> {
    let asked = fold(text.trim());
    if asked.is_empty() {
        return vec![];
    }
    let mut found: [Vec<(String, Point, f64)>; 4] = Default::default();
    // Country entries carry no code.
    let countries = base().places.iter().filter(|(_, p)| p.2.is_empty());
    for (names, (name, english, _, xy, _)) in countries {
        if let Some(rank) = rank(names, &asked) {
            let name = format!("{name} · {english}");
            found[rank].push((name, xy.map(f64::from), 1_200_000.));
        }
    }
    for line in towns().lines() {
        let (names, town) = line.split_once('\t').unwrap_or_default();
        let Some(found) = rank(names, &asked).map(|rank| &mut found[rank]) else {
            continue;
        };
        let [name, region, lat, lon, km] = town.split('\t').collect::<Vec<_>>()[..] else {
            continue;
        };
        if found.len() < FOUND {
            let [lat, lon, km] = [lat, lon, km].map(|n| n.parse().unwrap_or(0.));
            let at = super::project([lat, lon]);
            found.push((format!("{name} · {region}"), at, km * 1000.));
        }
    }
    found.into_iter().flatten().take(FOUND).collect()
}
const FOUND: usize = 8;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct View {
    pub center: Point,
    pub span: f64,
    pub width: u32,
    pub height: u32,
}
impl View {
    pub fn area(self) -> Area {
        Area::from_view(
            self.center,
            self.span,
            self.span * self.height as f64 / self.width as f64,
        )
    }
    fn pixel(self, [x, y]: Point) -> [f32; 2] {
        let scale = self.width as f64 / self.span;
        [
            (self.width as f64 * 0.5 + (x - self.center[0]) * scale) as f32,
            (self.height as f64 * 0.5 + (self.center[1] - y) * scale) as f32,
        ]
    }
}
pub struct Chart {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub labels: Vec<(Point, String)>,
    pub detail: Option<u8>,
    pub damaged: bool,
}
fn rgb([r, g, b]: [u8; 3]) -> Color {
    Color::from_rgba8(r, g, b, 255)
}
const SEA: [u8; 3] = [16, 30, 37];
const LAND: [u8; 3] = [44, 51, 48];
fn paint_path(canvas: &mut Pixmap, path: PathBuilder, color: [u8; 3], width: f32) {
    let Some(path) = path.finish() else { return };
    let mut paint = Paint::default();
    paint.set_color(rgb(color));
    if width > 0. {
        canvas.stroke_path(
            &path,
            &paint,
            &Stroke {
                width,
                ..Default::default()
            },
            Transform::identity(),
            None,
        );
    } else {
        canvas.fill_path(
            &path,
            &paint,
            FillRule::EvenOdd,
            Transform::identity(),
            None,
        );
    }
}
fn overview(view: View, canvas: &mut Pixmap, chart: &mut Chart) {
    let area = view.area();
    let min_size = view.span / view.width as f64;
    canvas.fill(rgb(SEA));
    for (bounds, (spain, ring)) in &base().shapes {
        if !bounds.overlaps(area) || bounds.fit(1.) < min_size {
            continue;
        }
        let mut path = PathBuilder::new();
        let mut prev: Option<(f32, f32)> = None;
        for pt in ring {
            let [x, y] = view.pixel(pt.map(f64::from));
            if let Some((a, b)) = prev {
                if (x - a).abs() + (y - b).abs() < 0.45 {
                    continue;
                }
                path.line_to(x, y);
            } else {
                path.move_to(x, y)
            }
            prev = Some((x, y));
        }
        path.close();
        paint_path(
            canvas,
            path.clone(),
            if *spain { [53, 72, 61] } else { LAND },
            0.,
        );
        paint_path(
            canvas,
            path,
            if *spain {
                [120, 161, 136]
            } else {
                [90, 103, 99]
            },
            1.,
        );
    }
    let [w, s, e, n] = area.0;
    for (_, (place, _, _, pt, pop)) in &base().places {
        if *pop < 0 && (view.span < 3_000_000. || *pop < -3) {
            continue;
        }
        if *pop > 0 && (*pop as f64) < (view.span / 3_000.).powi(2) * 0.20 {
            continue;
        }
        let [x, y] = pt.map(f64::from);
        if x > w && x < e && y > s && y < n {
            chart.labels.push(([x, y], place.clone()));
            if chart.labels.len() >= 120 {
                break;
            }
        }
    }
}
fn style(layer: &str, kind: &str, dpi: f32) -> Option<([u8; 3], f32)> {
    // Stroke widths grow with the DPI scale so roads and rivers keep their
    // weight on 4K and Retina screens; fills (width 0) stay fills.
    Some(match layer {
        "earth" => (LAND, 0.),
        "water" if matches!(kind, "river" | "stream" | "canal" | "ditch") => {
            ([40, 74, 89], 1.2 * dpi)
        }
        "water" => (SEA, 0.),
        "landuse" | "landcover" => match kind {
            "wood" | "forest" | "park" | "nature_reserve" | "national_park" | "green" | "grass"
            | "scrub" | "grassland" | "meadow" => ([41, 67, 54], 0.),
            "residential" | "commercial" | "urban" | "industrial" => ([56, 60, 58], 0.),
            "farmland" | "farm" | "orchard" => ([54, 62, 47], 0.),
            _ => return None,
        },
        "buildings" => ([79, 82, 78], 0.),
        "boundaries" => ([130, 156, 136], 0.9 * dpi),
        "roads" => match kind {
            "highway" | "motorway" => ([217, 181, 125], 1.8 * dpi),
            "major_road" | "trunk" | "primary" => ([175, 163, 135], 1.35 * dpi),
            "minor_road" => ([126, 133, 128], 0.95 * dpi),
            _ => ([99, 108, 103], 0.7 * dpi),
        },
        _ => return None,
    })
}
fn line(path: &mut PathBuilder, l: &MvtLineString, scale: f32, offset: [f32; 2], close: bool) {
    for (i, p) in l.0.iter().enumerate() {
        let x = p.x as f32 * scale + offset[0];
        let y = p.y as f32 * scale + offset[1];
        if i == 0 {
            path.move_to(x, y)
        } else {
            path.line_to(x, y)
        }
    }
    if close {
        path.close()
    }
}
/// Protomaps v4 splits place classes: `kind` holds the administrative level
/// (`country`, `region`, `macrohood`, `locality`, `neighbourhood`) while
/// `kind_detail` holds the settlement type (`city`, `town`, `village`,
/// `hamlet`). Either one labels a place.
fn place_label(kind: &str, detail: &str) -> bool {
    matches!(
        kind,
        "country" | "region" | "macrohood" | "locality" | "neighbourhood" | "neighborhood"
    ) || matches!(detail, "city" | "town" | "village" | "hamlet")
}
/// Render buffered vector features into a clipped tile. This also bounds
/// memory when zooming far past the highest level saved on disk.
fn tile(
    canvas: &mut Pixmap,
    view: View,
    origin: Point,
    side: f64,
    raw: &[u8],
    chart: &mut Chart,
    dpi: f32,
) -> Option<()> {
    let tile = MvtReaderRef::new(raw).ok()?;
    let [x, y] = view.pixel(origin);
    let span = (side * view.width as f64 / view.span) as f32;
    let (left, top) = (x.round().max(0.), y.round().max(0.));
    let right = (x + span).round().min(view.width as f32);
    let bottom = (y + span).round().min(view.height as f32);
    if right <= left || bottom <= top {
        return Some(());
    }
    let mut sub = Pixmap::new((right - left) as u32, (bottom - top) as u32)?;
    // Protomaps uses ocean polygons, with optional earth polygons at low zooms.
    sub.fill(rgb(if tile.layers().any(|l| l.name() == "earth") {
        SEA
    } else {
        LAND
    }));
    let mut layers: Vec<_> = tile.layers().collect();
    let order = [
        "earth",
        "landcover",
        "landuse",
        "water",
        "buildings",
        "boundaries",
        "roads",
        "places",
    ];
    layers.sort_by_key(|l| order.iter().position(|k| *k == l.name()).unwrap_or(99));
    for layer in layers {
        let tag = layer.name();
        if !order.contains(&tag) {
            continue;
        }
        let scale = span / layer.extent() as f32;
        let off = [x - left, y - top];
        for f in layer.features() {
            let mut kind = "";
            let mut detail = "";
            let mut name = "";
            for (key, value) in f.properties().flatten() {
                let MvtValueRef::String(s) = value else {
                    continue;
                };
                match key {
                    "kind" => kind = s,
                    "kind_detail" => detail = s,
                    "name:latin" => name = s,
                    "name" if name.is_empty() => name = s,
                    _ => {}
                }
            }
            if tag == "places" {
                if !name.is_empty() && place_label(kind, detail) && chart.labels.len() < 450 {
                    if let Ok(Geo::Point(pt)) = f.geometry() {
                        let m = side / layer.extent() as f64;
                        chart.labels.push((
                            [origin[0] + pt.x() as f64 * m, origin[1] - pt.y() as f64 * m],
                            name.chars().take(60).collect(),
                        ));
                    }
                }
                continue;
            }
            let Some((color, width)) = style(tag, kind, dpi) else {
                continue;
            };
            let mut path = PathBuilder::new();
            let polygon = |path: &mut PathBuilder, p: &fast_mvt::MvtPolygon| {
                line(path, p.exterior(), scale, off, true);
                for l in p.interiors() {
                    line(path, l, scale, off, true);
                }
            };
            let Ok(geometry) = f.geometry() else {
                chart.damaged = true;
                continue;
            };
            match geometry {
                Geo::LineString(l) if width > 0. => line(&mut path, &l, scale, off, false),
                Geo::MultiLineString(ls) if width > 0. => {
                    for l in &ls.0 {
                        line(&mut path, l, scale, off, false)
                    }
                }
                Geo::Polygon(p) => polygon(&mut path, &p),
                Geo::MultiPolygon(ps) => {
                    for p in &ps.0 {
                        polygon(&mut path, p)
                    }
                }
                _ => continue,
            }
            paint_path(&mut sub, path, color, width);
        }
    }
    canvas.draw_pixmap(
        left as i32,
        top as i32,
        sub.as_ref(),
        &Default::default(),
        Transform::identity(),
        None,
    );
    Some(())
}
pub fn render(view: View, packs: &[Pack]) -> Option<Chart> {
    render_scaled(view, packs, 1.0)
}
/// Renders at up to 4096×2560. Oversized views are downscaled proportionally
/// instead of dropped, and `dpi_scale` thickens strokes for HiDPI output.
pub fn render_scaled(view: View, packs: &[Pack], dpi_scale: f32) -> Option<Chart> {
    if !(1.0..=WORLD + 1.).contains(&view.span) || view.width == 0 || view.height == 0 {
        return None;
    }
    let fit = (4096. / view.width as f64)
        .min(2560. / view.height as f64)
        .min(1.);
    let width = (view.width as f64 * fit).round().max(1.) as u32;
    let height = (view.height as f64 * fit).round().max(1.) as u32;
    let view = View {
        center: view.center,
        span: view.span,
        width,
        height,
    };
    // Strokes compensate for the downscale so lines keep their on-screen weight.
    let dpi = dpi_scale.clamp(1.0, 3.0) * fit as f32;
    let mut canvas = Pixmap::new(width, height)?;
    let mut chart = Chart {
        width,
        height,
        labels: vec![],
        rgba: vec![],
        detail: None,
        damaged: false,
    };
    overview(view, &mut canvas, &mut chart);
    let area = view.area();
    let wanted = (WORLD / view.span * view.width as f64 / 320.)
        .log2()
        .ceil()
        .clamp(0., 15.) as u8;
    let mut sources: Vec<_> = packs
        .iter()
        .filter(|p| p.selection.areas.iter().any(|a| a.overlaps(area)))
        .collect();
    sources.sort_by_key(|p| (p.selection.zoom.min(wanted), &p.date));
    for p in sources {
        let Ok(reader) = PmTilesReader::new_with_path(&p.path) else {
            chart.damaged = true;
            continue;
        };
        let z = p.selection.zoom.min(wanted);
        let side = WORLD / (1u32 << z) as f64;
        let [x0, y0, x1, y1] = area.grid(z);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let origin = [x as f64 * side - WORLD / 2., WORLD / 2. - y as f64 * side];
                let coord = TileCoord::new(z, x, y).ok()?;
                match reader.get_tile(coord) {
                    Ok(Some(bytes)) => {
                        if inflate(&bytes)
                            .ok()
                            .and_then(|buf| {
                                tile(&mut canvas, view, origin, side, &buf, &mut chart, dpi)
                            })
                            .is_some()
                        {
                            chart.detail = Some(z);
                        } else {
                            chart.damaged = true
                        }
                    }
                    Ok(None) => {}
                    Err(_) => chart.damaged = true,
                }
            }
        }
    }
    chart.rgba = canvas.take();
    Some(chart)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearby_labels_follow_the_layer_order_and_stop_at_three_kilometres() {
        let sample = "capital\tCapital\tRegion\t0\t0\t40\n\
                      district\tDistrict\tRegion\t0\t0.01\t5\n\
                      north\tNorth\tRegion\t80\t179.99\t5";
        let points = [
            [80., -179.99],
            [0., 0.01],
            [0.026, 0.],
            [0.028, 0.],
            [0., 0.01],
        ]
        .map(super::super::project);
        assert_eq!(
            nearby_in(&points, sample),
            [
                Some("North"),
                Some("Capital"),
                Some("Capital"),
                None,
                Some("Capital")
            ]
        );
        assert!(nearby_towns(&[]).is_empty());
        assert_eq!(nearby_in(&[[f64::NAN, 0.]], sample), [None]);
        let city = search("Madrid")[0].1;
        assert_eq!(nearby_towns(&[city]), [Some("Madrid")]);
    }

    #[test]
    fn the_search_finds_villages_and_foreign_names() {
        for (asked, first) in [
            ("cambrils", "Cambrils · Tarragona, ES"),
            (" EL BOALO ", "El Boalo · Madrid, ES"),
            ("vitoria-gasteiz", "Gasteiz / Vitoria · Araba / Álava, ES"),
            ("rascafri", "Rascafría · Madrid, ES"),
            ("Londres", "London · England, GB"),
            ("Тверь", "Tver · Tver Oblast, RU"),
            ("Орёл", "Orël · Oryol oblast, RU"),
            ("北京", "Beijing · Beijing, CN"),
            ("alemania", "Alemania · Germany"),
            // Names that only the rows left out of the list had.
            ("tabernes blanques", "Tavernes Blanques · València, ES"),
            ("puebla de brollon", "A Pobra do Brollon · Lugo, ES"),
            (
                "la villa de don fadrique",
                "Villa de Don Fadrique · Toledo, ES",
            ),
        ] {
            let found = search(asked);
            assert_eq!(found.first().map(|f| f.0.as_str()), Some(first), "{asked}");
        }
        let (_, at, span) = search("Cambrils").remove(0);
        let [lat, lon] = super::super::unproject(at);
        assert!((lat - 41.07).abs() < 0.01 && (lon - 1.06).abs() < 0.01);
        assert_eq!(span, 10_000.);
        assert!(search("zzzz").is_empty() && search(" ").is_empty());
        // Those that share a name say where each one is.
        for (asked, second) in [
            ("la laguna", "La Laguna · Linares, Jaén, ES"),
            ("shenzhen", "Shenzhen · Maoming Shi, Guangdong, CN"),
        ] {
            assert!(search(asked).iter().any(|f| f.0 == second), "{asked}");
        }
    }
    #[test]
    fn no_town_is_twice_in_the_same_place() {
        let mut seen = std::collections::HashSet::new();
        for line in towns().lines() {
            let town = line.split_once('\t').unwrap().1;
            assert!(seen.insert(town), "{town}");
        }
    }
    #[test]
    fn the_offline_world_has_land_sea_and_names() {
        let v = View {
            center: super::super::project([40., -3.]),
            span: 2_600_000.,
            width: 800,
            height: 300,
        };
        let c = render(v, &[]).unwrap();
        assert!(c.labels.iter().any(|(_, name)| name == "Madrid"));
        assert!(c.rgba.as_chunks::<4>().0.iter().any(|p| p[..3] == SEA));
        assert!(c
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[..3] == [53, 72, 61]));
        assert!(c.detail.is_none());
    }
    #[test]
    fn the_outline_is_geojson_in_degrees_with_closed_rings() {
        let world: serde_json::Value = serde_json::from_slice(outline()).unwrap();
        let features = world["features"].as_array().unwrap();
        assert_eq!(features.len(), base().shapes.len() + base().places.len());
        let ring = features[0]["geometry"]["coordinates"][0]
            .as_array()
            .unwrap();
        assert!(ring.len() > 3 && ring.first() == ring.last());
        let madrid = features
            .iter()
            .find(|town| town["properties"]["name"] == "Madrid")
            .unwrap();
        let at = &madrid["geometry"]["coordinates"];
        assert!((at[0].as_f64().unwrap() + 3.7).abs() < 0.1, "{at}");
        assert!((at[1].as_f64().unwrap() - 40.4).abs() < 0.1, "{at}");
        assert!(madrid["properties"]["people"].as_i64().unwrap() > 1_000_000);
    }
    #[test]
    fn render_scaled_handles_4k_and_beyond() {
        let center = super::super::project([40., -3.]);
        // 4K fits inside the physical ceiling.
        let v = View {
            center,
            span: 2_600_000.,
            width: 3840,
            height: 2160,
        };
        let c = render_scaled(v, &[], 1.0).unwrap();
        assert_eq!((c.width, c.height), (3840, 2160));
        assert_eq!(c.rgba.len(), 3840 * 2160 * 4);
        assert!(c.detail.is_none());
        // Beyond the ceiling: downscaled proportionally, still rendered.
        let v = View {
            center,
            span: 2_600_000.,
            width: 5000,
            height: 3000,
        };
        let c = render_scaled(v, &[], 2.0).unwrap();
        assert!(!c.rgba.is_empty());
        assert!(c.width <= 4096 && c.height <= 2560);
        assert_eq!(c.rgba.len(), c.width as usize * c.height as usize * 4);
        // Invalid views are still rejected.
        let v = View {
            center,
            span: 0.5,
            width: 100,
            height: 100,
        };
        assert!(render_scaled(v, &[], 1.0).is_none());
        let v = View {
            center,
            span: 1000.,
            width: 0,
            height: 10,
        };
        assert!(render_scaled(v, &[], 1.0).is_none());
    }
    #[test]
    fn stroke_widths_scale_with_dpi() {
        let (_, w) = style("roads", "highway", 1.0).unwrap();
        assert!((w - 1.8).abs() < 1e-6);
        let (_, w2) = style("roads", "highway", 2.5).unwrap();
        assert!((w2 - 4.5).abs() < 1e-6);
        let (_, wr) = style("water", "river", 2.0).unwrap();
        assert!((wr - 2.4).abs() < 1e-6);
        let (_, wb) = style("boundaries", "", 1.0).unwrap();
        assert!((wb - 0.9).abs() < 1e-6);
        // Fills stay fills at any dpi.
        let (c, wf) = style("buildings", "", 3.0).unwrap();
        assert_eq!(wf, 0.);
        assert_eq!(c, [79, 82, 78]);
        assert!(style("unknown", "", 1.0).is_none());
    }
    #[test]
    fn place_kinds_read_kind_and_kind_detail() {
        assert!(place_label("locality", ""));
        assert!(place_label("neighbourhood", ""));
        assert!(place_label("neighborhood", ""));
        assert!(place_label("country", ""));
        assert!(place_label("region", ""));
        assert!(place_label("macrohood", ""));
        assert!(place_label("", "city"));
        assert!(place_label("", "town"));
        assert!(place_label("", "village"));
        assert!(place_label("", "hamlet"));
        assert!(place_label("macrohood", "city"));
        assert!(!place_label("bridge", ""));
        assert!(!place_label("", "peak"));
        assert!(!place_label("", ""));
    }
    #[test]
    fn a_broken_geometry_skips_only_that_feature() {
        fn field(number: u8, body: &[u8]) -> Vec<u8> {
            let mut out = vec![number << 3 | 2, body.len() as u8];
            out.extend_from_slice(body);
            out
        }
        let feature = |commands: &[u8]| {
            let mut f = vec![3 << 3, 2]; // type: line string
            f.extend(field(4, commands));
            field(2, &f)
        };
        let mut layer = field(1, b"roads");
        layer.extend(feature(&[9])); // MoveTo with no coordinates
        layer.extend(feature(&[9, 0, 0xa0, 0x1f, 10, 0xc0, 0x3e, 0])); // (0,2000) to (4000,2000)
        layer.extend([5 << 3, 0x80, 0x20, 15 << 3, 2]); // extent 4096, version 2
        let view = View {
            center: [0., 0.],
            span: 1000.,
            width: 256,
            height: 256,
        };
        let mut canvas = Pixmap::new(256, 256).unwrap();
        let mut chart = Chart {
            width: 256,
            height: 256,
            labels: vec![],
            rgba: vec![],
            detail: None,
            damaged: false,
        };
        let raw = field(3, &layer);
        let drawn = tile(
            &mut canvas,
            view,
            [-500., 500.],
            1000.,
            &raw,
            &mut chart,
            1.,
        );
        assert!(drawn.is_some());
        assert!(chart.damaged);
        let road = canvas.pixel(64, 125).unwrap();
        let ground = canvas.pixel(64, 20).unwrap();
        assert_ne!(road, ground);
    }
    #[test]
    #[ignore = "requires local test extracts, no network"]
    fn render_downloads() {
        let packs = super::super::packs::list(std::path::Path::new(
            &std::env::var_os("COMETA_PACK_TEST").unwrap(),
        ));
        for (lat, lon, span, pack_zoom, zoom, count) in [
            (35.69, 139.75, 7200., 14, 14, 8),
            (40.416, -3.70, 65_000., 10, 10, 6),
            (28.46, -16.25, 240_000., 10, 9, 8),
        ] {
            let view = View {
                center: super::super::project([lat, lon]),
                width: 760,
                height: 350,
                span,
            };
            // The renderer tolerates missing tiles at extract edges. These
            // views lie entirely inside their packs, so require every tile.
            let area = view.area();
            let pack = packs
                .iter()
                .find(|p| {
                    p.selection.zoom == pack_zoom
                        && p.selection.areas.iter().any(|a| a.overlaps(area))
                })
                .expect("missing local extract");
            let reader = PmTilesReader::new_with_path(&pack.path).unwrap();
            let [x0, y0, x1, y1] = area.grid(zoom);
            assert_eq!((x1 - x0 + 1) * (y1 - y0 + 1), count);
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let coord = TileCoord::new(zoom, x, y).unwrap();
                    let bytes = reader
                        .get_tile(coord)
                        .unwrap()
                        .unwrap_or_else(|| panic!("missing tile {zoom}/{x}/{y}"));
                    let raw = inflate(&bytes).unwrap();
                    assert!(
                        MvtReaderRef::new(&raw).is_ok_and(|t| t.layers().next().is_some()),
                        "invalid or empty tile {zoom}/{x}/{y}"
                    );
                }
            }
            let chart = render(view, std::slice::from_ref(pack)).unwrap();
            assert_eq!(chart.detail, Some(zoom));
            assert!(!chart.damaged);
            assert!(chart
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[..3] == [217, 181, 125] || p[..3] == [175, 163, 135]));
        }
    }
}
