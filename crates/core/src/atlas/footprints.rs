//! Building outlines from the saved vector tile under the rehearsal camera.
//! Coordinates stay in the tile grid, including its buffer beyond the edges.

use fast_mvt::{proto::GeomType, MvtFeatureRef, MvtReaderRef, MvtValueRef, DEFAULT_EXTENT};
use serde::Serialize;
use serde_json::Number;

#[path = "rooftops.rs"]
mod rooftops;
pub use rooftops::roofs;

/// What the map extrudes: whole outlines, and the pieces drawn over them.
const KINDS: [&str; 2] = ["building", "building_part"];
const MAX_TILE_BYTES: usize = 12 * 1024 * 1024; // Same as packs::inflate.
const MAX_FEATURES: usize = 32_768;
const MAX_TAG_INDICES: usize = 512 * 1024;
const MAX_PARTS: usize = 16_384;
const MAX_TILE_VERTICES: usize = 160_000;
const MAX_REPLY_BYTES: usize = 6 * 1024 * 1024;
// Separate per-feature limit for the roof survey in rooftops.rs.
const MAX_VERTICES: usize = 80_000;

type Point = [i32; 2];
type Ring = Vec<Point>;
// Decimal ID (including all 64 bits), roof, base, exterior followed by holes.
type Part = (Option<String>, Option<Number>, Number, Vec<Ring>);

#[derive(Serialize)]
struct Footprints {
    extent: u32,
    limited: bool,
    parts: Vec<Part>,
}

/// Compact JSON for an uncompressed MVT. A valid tile without buildings is
/// empty. A missing or unreadable tile must not be mistaken for empty ground.
pub fn decode(raw: &[u8]) -> Option<Vec<u8>> {
    if raw.len() > MAX_TILE_BYTES {
        return None;
    }
    // The borrowed reader also budgets the in-memory protobuf index. Decode
    // coordinates only for the same two kinds that the map extrudes.
    let tile = MvtReaderRef::new(raw).ok()?;
    let mut out = Footprints {
        extent: DEFAULT_EXTENT.get(),
        limited: false,
        parts: Vec::new(),
    };
    let mut layers = tile.layers().filter(|l| l.name() == "buildings");
    if let Some(layer) = layers.next() {
        if layer.extent() == 0 || layers.next().is_some() {
            return None;
        }
        let mut vertices = MAX_TILE_VERTICES;
        let mut indices = MAX_TAG_INDICES;
        out.limited = layer.feature_count() > MAX_FEATURES;
        for feature in layer.features().take(MAX_FEATURES) {
            if feature.geom_type() != Some(GeomType::Polygon) {
                continue;
            }
            let Some(left) = indices.checked_sub(feature.tags().len()) else {
                out.limited = true;
                break;
            };
            indices = left;
            if append(feature, layer.extent(), &mut out.parts, &mut vertices).is_none() {
                out.limited = true;
                if vertices < 4 || out.parts.len() == MAX_PARTS {
                    break;
                }
            }
        }
        if out.limited || !out.parts.is_empty() {
            out.extent = layer.extent();
        }
    }
    // At most 26 bytes per signed pair, two more per closed ring (at least
    // four points) and under 96 per numeric record including the decimal ID.
    // Keep an explicit ceiling if the wire format changes.
    serde_json::to_vec(&out)
        .ok()
        .filter(|json| json.len() <= MAX_REPLY_BYTES)
}

fn number(value: MvtValueRef<'_>) -> Option<Number> {
    match value {
        MvtValueRef::Int(n) | MvtValueRef::SInt(n) => Some(n.into()),
        MvtValueRef::UInt(n) => Some(n.into()),
        MvtValueRef::Float(n) => Number::from_f64(n.into()),
        MvtValueRef::Double(n) => Number::from_f64(n),
        // A single dictionary value can be referenced thousands of times.
        MvtValueRef::String(s) if s.len() <= 64 => Number::from_f64(s.trim().parse().ok()?),
        _ => None,
    }
}

struct Block {
    /// Its place in `KINDS`.
    kind: usize,
    height: Option<Number>,
    base: Option<Number>,
}

/// `Some(None)` is a feature that the map does not extrude, and `None` one
/// with broken tags.
fn block(feature: MvtFeatureRef<'_>) -> Option<Option<Block>> {
    let (mut kind, mut height, mut base) = (None, None, None);
    for property in feature.properties() {
        let (key, value) = property.ok()?;
        match key {
            "kind" => kind = KINDS.iter().position(|&k| value == MvtValueRef::String(k)),
            "height" => height = number(value).filter(|n| n.as_f64().is_some_and(|h| h > 0.)),
            "min_height" => base = number(value),
            _ => {}
        }
    }
    Some(kind.map(|kind| Block { kind, height, base }))
}

/// MapLibre does not draw what is only in the buffer. The next tile sees more
/// of that building, so it can have another height there.
fn beyond(ring: &[Point], extent: u32) -> bool {
    (0..2).any(|axis| {
        ring.iter().all(|p| p[axis] < 0) || ring.iter().all(|p| i64::from(p[axis]) > extent.into())
    })
}

fn append(
    feature: MvtFeatureRef<'_>,
    extent: u32,
    parts: &mut Vec<Part>,
    left: &mut usize,
) -> Option<()> {
    let Some(Block { height, base, .. }) = block(feature)? else {
        return Some(());
    };
    let id = feature.id().map(|n| n.to_string());
    let base = base.unwrap_or_else(|| 0.into());
    let mut emit = |rings: Vec<Ring>| {
        if rings.is_empty() || parts.len() == MAX_PARTS {
            return None;
        }
        if !beyond(&rings[0], extent) {
            parts.push((id.clone(), height.clone(), base.clone(), rings));
        }
        Some(())
    };
    let mut commands = feature.geometry_commands();
    let mut cursor = [0; 2];
    let mut exterior = None;
    let mut rings = Vec::new();
    while commands.len() > 0 {
        let (ring, winding) = ring(&mut commands, &mut cursor, left)?;
        // Like MapLibre, take the first ring's winding as exterior. Wait for
        // the next exterior before emitting: never fill a missing courtyard.
        if winding == *exterior.get_or_insert(winding) && !rings.is_empty() {
            emit(std::mem::take(&mut rings))?;
        }
        rings.push(ring);
    }
    emit(rings)
}

fn point(stream: &mut impl Iterator<Item = u32>, cursor: &mut Point) -> Option<Point> {
    for axis in cursor.iter_mut() {
        let value = stream.next()?;
        let delta = ((value >> 1) as i32) ^ -((value & 1) as i32);
        *axis = axis.checked_add(delta)?;
    }
    Some(*cursor)
}

/// Read one MVT MoveTo(1), LineTo(n), ClosePath(1). Check lengths before
/// allocation and use a wide area accumulator even for corrupt coordinates.
fn ring(
    stream: &mut impl ExactSizeIterator<Item = u32>,
    cursor: &mut Point,
    left: &mut usize,
) -> Option<(Ring, bool)> {
    if stream.next()? != 9 {
        return None;
    }
    let first = point(stream, cursor)?;
    let line = stream.next()?;
    let n = (line >> 3) as usize;
    if line & 7 != 2 || n < 2 || stream.len() < 2 * n + 1 {
        return None;
    }
    // Charge even discarded rings so malformed geometry cannot undo the budget.
    *left = left.checked_sub(n + 2)?;
    let mut points = Vec::with_capacity(n + 2);
    points.push(first);
    for _ in 0..n {
        points.push(point(stream, cursor)?);
    }
    if stream.next()? != 15 {
        return None;
    }
    // ClosePath does not move the cursor used by the next ring's deltas.
    points.push(first);
    let area: i128 = points
        .windows(2)
        .map(|p| {
            let [[x, y], [u, v]] = [p[0], p[1]];
            i128::from(x) * i128::from(v) - i128::from(u) * i128::from(y)
        })
        .sum();
    (area != 0).then_some((points, area > 0))
}

#[cfg(test)]
mod tests {
    use super::rooftops::{double, feature, field, integer, layer};
    use super::*;
    use serde_json::{json, Value};

    pub(super) fn commands(rings: &[&[Point]]) -> Vec<u32> {
        let mut cursor = [0; 2];
        let mut out = Vec::new();
        for ring in rings {
            out.push(9);
            for (i, &point) in ring.iter().enumerate() {
                if i == 1 {
                    out.push(((ring.len() as u32 - 1) << 3) | 2);
                }
                for (n, old) in point.into_iter().zip(cursor) {
                    let delta = n - old;
                    out.push(((delta as u32) << 1) ^ ((delta >> 31) as u32));
                }
                cursor = point;
            }
            out.push(15);
        }
        out
    }

    const OUTER: [Point; 4] = [[-4, 0], [20, 0], [20, 18], [-4, 18]];
    const HOLE: [Point; 4] = [[2, 2], [2, 6], [6, 6], [6, 2]];
    const OTHER: [Point; 3] = [[8192, 4], [8196, 4], [8192, 8]];

    pub(super) fn decoded(raw: &[u8]) -> Value {
        serde_json::from_slice(&decode(raw).unwrap()).unwrap()
    }

    fn buildings(features: &[Vec<u8>]) -> Vec<u8> {
        layer("buildings", 4096, &[field(1, b"building")], features)
    }

    #[test]
    fn buffered_multipolygon_keeps_the_hole_and_full_precision_id() {
        let raw = layer(
            "buildings",
            8192,
            &[field(1, b"building_part"), double(14.5), integer(5, 3)],
            &[feature(
                Some(u64::MAX),
                3,
                &[0, 0, 1, 1, 2, 2],
                &commands(&[&OUTER, &HOLE, &OTHER]),
            )],
        );
        let id = u64::MAX.to_string();
        assert_eq!(
            decoded(&raw),
            json!({
                "extent": 8192, "limited": false,
                "parts": [
                    [id, 14.5, 3, [
                        [[-4,0],[20,0],[20,18],[-4,18],[-4,0]],
                        [[2,2],[2,6],[6,6],[6,2],[2,2]]
                    ]],
                    [id, 14.5, 3, [[[8192,4],[8196,4],[8192,8],[8192,4]]]]
                ]
            })
        );
    }

    #[test]
    fn only_the_next_tile_has_what_is_beyond_an_edge_as_on_the_map() {
        let at = |x: i32, y: i32| {
            let square = [[x, y], [x + 9, y], [x + 9, y + 9], [x, y + 9]];
            feature(None, 3, &[0, 0], &commands(&[&square]))
        };
        let raw = buildings(&[
            at(-10, 50),
            at(50, -10),
            at(4097, 50),
            at(50, 4097),
            // These touch the edge, so both tiles draw them.
            at(-9, 50),
            at(50, -9),
            at(4096, 50),
            at(50, 4096),
        ]);
        let tile = decoded(&raw);
        let parts = tile["parts"].as_array().unwrap().iter();
        assert_eq!(
            json!(parts.map(|part| &part[3][0][0]).collect::<Vec<_>>()),
            json!([[-9, 50], [50, -9], [4096, 50], [50, 4096]])
        );
        assert_eq!(tile["limited"], false);
    }

    #[test]
    fn no_buildings_is_distinct_from_an_invalid_tile() {
        let ring = commands(&[&OUTER]);
        let values = [field(1, b"building"), field(1, b"building_block")];
        let mut raw = layer("roads", 256, &values, &[feature(None, 3, &[0, 0], &ring)]);
        raw.extend(layer(
            "buildings",
            8192,
            &values,
            &[
                feature(None, 3, &[0, 1], &ring),
                feature(None, 3, &[], &ring),
                feature(None, 1, &[0, 0], &[9, 0, 0]),
            ],
        ));
        let empty = json!({"extent": 4096, "limited": false, "parts": []});
        assert_eq!(decoded(&raw), empty);
        assert_eq!(
            decode(&[]).unwrap(),
            br#"{"extent":4096,"limited":false,"parts":[]}"#
        );
        assert!(decode(&raw[..raw.len() - 1]).is_none());
        assert!(decode(&[0x1a, 0xff]).is_none());
        assert!(decode(&layer("buildings", 0, &[], &[])).is_none());
        assert!(decode(&[buildings(&[]), buildings(&[])].concat()).is_none());
        assert!(decode(&vec![0; MAX_TILE_BYTES + 1]).is_none());
    }

    #[test]
    fn roof_is_optional_and_the_consumer_owns_height_and_base_clamps() {
        let shape = commands(&[&OUTER]);
        let raw = layer(
            "buildings",
            4096,
            &[
                field(1, b"building"),
                field(1, b" 17.5 "),
                integer(6, 3),
                double(f64::INFINITY),
                double(f64::NAN),
                integer(4, 0),
                integer(5, 1200),
                field(1, b"12 metres"),
            ],
            &[
                feature(Some(0), 3, &[0, 0, 1, 1, 2, 2], &shape),
                feature(None, 3, &[0, 0, 1, 3, 2, 4], &shape),
                feature(None, 3, &[0, 0, 1, 6, 2, 1], &shape),
                feature(None, 3, &[0, 0, 1, 5], &shape),
                feature(None, 3, &[0, 0, 1, 2], &shape),
                feature(None, 3, &[0, 0, 1, 7], &shape),
            ],
        );
        let tile = decoded(&raw);
        let fields: Vec<_> = tile["parts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| &p.as_array().unwrap()[..3])
            .collect();
        assert_eq!(
            json!(fields),
            json!([
                ["0", 17.5, -2],
                [null, null, 0],
                [null, 1200, 17.5],
                [null, null, 0],
                [null, null, 0],
                [null, null, 0]
            ])
        );
        assert_eq!(tile["limited"], false);
    }

    #[test]
    fn damaged_indices_or_rings_do_not_hide_good_neighbours_or_fill_a_hole() {
        let shape = commands(&[&OUTER]);
        let mut broken = commands(&[&OUTER, &HOLE]);
        broken.pop();
        let raw = buildings(&[
            feature(None, 3, &[0, u32::MAX], &shape),
            feature(None, 3, &[0, 0, 1], &shape),
            feature(None, 3, &[0, 0], &broken),
            feature(None, 3, &[0, 0], &[9, 0, 0, u32::MAX - 5, 15]),
            feature(None, 3, &[0, 0], &[9, u32::MAX - 1, 0, 18, 2, 0, 0, 2, 15]),
            feature(None, 3, &[0, 0], &[9, 0, 0, 18, 2, 0, 2, 0, 15]),
            feature(Some(71), 3, &[0, 0], &shape),
        ]);
        let tile = decoded(&raw);
        assert_eq!(tile["limited"], true);
        assert_eq!(tile["parts"].as_array().unwrap().len(), 1);
        assert_eq!(tile["parts"][0][0], "71");
    }

    #[test]
    fn extreme_deltas_cannot_overflow_the_winding_calculation() {
        // Each coordinate and delta fits in i32, but twice the area exceeds i64.
        let m = 1_500_000_000;
        let outer = [
            [-m, -m],
            [0, -m],
            [m, -m],
            [m, 0],
            [m, m],
            [0, m],
            [-m, m],
            [-m, 0],
        ];
        let mut budget = MAX_VERTICES;
        let mut stream = commands(&[&outer]).into_iter();
        let (points, winding) = ring(&mut stream, &mut [0; 2], &mut budget).unwrap();
        assert!(winding);
        assert_eq!(points.len(), outer.len() + 1);
        assert_eq!(budget, MAX_VERTICES - points.len());
    }

    #[test]
    fn dense_tile_keeps_eleven_thousand_buildings_and_their_closing_vertices() {
        let buildings_grid: Vec<_> = (0..11_000)
            .map(|i| {
                let x = i % 110 * 32;
                let y = i / 110 * 32;
                let octagon = [
                    [x + 2, y],
                    [x + 8, y],
                    [x + 10, y + 2],
                    [x + 10, y + 8],
                    [x + 8, y + 10],
                    [x + 2, y + 10],
                    [x, y + 8],
                    [x, y + 2],
                ];
                feature(Some(i as u64), 3, &[0, 0], &commands(&[&octagon]))
            })
            .collect();
        let tile = decoded(&buildings(&buildings_grid));
        assert_eq!(tile["limited"], false);
        let parts = tile["parts"].as_array().unwrap();
        assert_eq!(parts.len(), 11_000);
        assert!(parts.iter().all(|p| p[3][0].as_array().unwrap().len() == 9));
        assert_eq!(parts[10_999][0], "10999");
    }

    #[test]
    fn limits_count_polygons_even_inside_one_feature() {
        let mut rings = vec![OUTER.as_slice(); MAX_PARTS];
        for extra in [false, true] {
            if extra {
                rings.push(&OUTER);
            }
            let raw = buildings(&[feature(None, 3, &[0, 0], &commands(&rings))]);
            let tile = decoded(&raw);
            assert_eq!(tile["parts"].as_array().unwrap().len(), MAX_PARTS);
            assert_eq!(tile["limited"], extra);
        }
    }

    #[test]
    fn limits_include_closing_points_and_never_cut_off_holes() {
        let mut long: Ring = (0..MAX_TILE_VERTICES - 3).map(|x| [x as i32, 0]).collect();
        long.extend([[MAX_TILE_VERTICES as i32, 20], [0, 20]]);
        let full = feature(None, 3, &[0, 0], &commands(&[&long]));
        let tile = decoded(&buildings(&[full]));
        assert_eq!(
            tile["parts"][0][3][0].as_array().unwrap().len(),
            MAX_TILE_VERTICES
        );
        assert_eq!(tile["limited"], false);
        let incomplete = feature(None, 3, &[0, 0], &commands(&[&long, &HOLE]));
        let tile = decoded(&buildings(&[incomplete]));
        assert_eq!(tile["parts"], json!([]));
        assert_eq!(tile["limited"], true);
    }

    #[test]
    fn bounds_the_feature_and_property_scans_even_without_output() {
        let many = vec![Vec::new(); MAX_FEATURES + 1];
        let many_tags = [feature(
            None,
            3,
            &vec![0; MAX_TAG_INDICES + 2],
            &commands(&[&OUTER]),
        )];
        for raw in [buildings(&many), buildings(&many_tags)] {
            assert_eq!(
                decoded(&raw),
                json!({"extent":4096,"limited":true,"parts":[]})
            );
        }
    }
}
