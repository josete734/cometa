//! Heights for the outlines that the map does not document, measured on a
//! survey of roofs. They only draw the rehearsal: never a height to fly at.

use super::{block, ring, Ring, KINDS};
use super::{MAX_FEATURES, MAX_TAG_INDICES, MAX_TILE_BYTES, MAX_VERTICES};
use crate::atlas::{packs::WORLD, Point};
use fast_mvt::{proto::GeomType, MvtFeatureRef, MvtReaderRef};
use serde_json::Number;

/// Tiles around the world at z15, the only zoom with separate buildings.
const TILES: u32 = 1 << 15;
/// Metres on the ground between samples, or almost: two for each cell of the
/// survey.
const STEP: f64 = 1.25;
/// Protomaps repeats this fraction of a tile beyond each of its edges.
const BUFFER: usize = 64;
/// A stray cell of the survey holds nine samples at most: never enough alone.
const MIN_SAMPLES: usize = 12;
/// Metres. Anything lower is not a roof, and the map stops at 1000.
const ROOF: std::ops::RangeInclusive<f64> = 2.0..=1000.0;
/// Cells and wall crossings in a whole tile, three times those of a dense city.
const MAX_WORK: usize = 3 << 20;

/// Measures the buildings without a recorded height in an uncompressed z15
/// tile. Returns another one, also uncompressed, with nothing but its outlines:
/// same order, identifiers, geometry and recorded heights. `None` when there is
/// nothing to add or the tile cannot be trusted, and then the original stands.
///
/// `sample` receives EPSG:3857 metres, y to the north, and answers how far the
/// roof is above the ground. It has to give the same answer from both sides of
/// an edge, so it must reach 1/64 of a tile beyond this one.
pub fn roofs(
    raw: &[u8],
    x: u32,
    y: u32,
    mut sample: impl FnMut(Point) -> Option<f64>,
) -> Option<Vec<u8>> {
    if raw.len() > MAX_TILE_BYTES || x.max(y) >= TILES {
        return None;
    }
    let tile = MvtReaderRef::new(raw).ok()?;
    let mut layers = tile.layers().filter(|l| l.name() == "buildings");
    let source = layers.next()?;
    let extent = source.extent();
    if extent == 0 || layers.next().is_some() || source.feature_count() > MAX_FEATURES {
        return None;
    }
    let mut indices = MAX_TAG_INDICES;
    let mut blocks = Vec::new();
    for feature in source.features() {
        if feature.geom_type() == Some(GeomType::Polygon) {
            indices = indices.checked_sub(feature.tags().len())?;
            // Broken tags cannot be written again, so the tile stays as it is.
            blocks.extend(block(feature)?.map(|block| (feature, block)));
        }
    }
    if blocks.iter().all(|(_, block)| block.height.is_some()) {
        return None;
    }

    let mut grid = Grid::new(y, extent);
    let side = grid.side;
    // What the survey sees from above is the highest thing in each cell. Where
    // that has a recorded height, it says nothing about the roofs below it.
    let mut recorded = vec![0.; side * side];
    let mut pieces = vec![false; side * side];
    for (feature, block) in &blocks {
        if let Some(height) = &block.height {
            for cell in grid.cover(&rings(*feature))? {
                recorded[cell] = metres(height).max(recorded[cell]);
            }
        } else if block.kind == 1 {
            for cell in grid.cover(&rings(*feature))? {
                pieces[cell] = true;
            }
        }
    }

    let mut owner = vec![0; side * side];
    let mut measured = false;
    for (mark, (feature, block)) in (1u32..).zip(&mut blocks) {
        if block.height.is_some() {
            continue;
        }
        let base = block.base.as_ref().map_or(0., metres).max(0.);
        let rings = rings(*feature);
        let mut cells = grid.cover(&rings)?;
        cells.retain(|&cell| recorded[cell] <= base);
        for &cell in &cells {
            owner[cell] = mark;
        }
        let strip = grid.strip(&rings);
        // In the open, and under the pieces of the same building.
        let mut samples = [(0, Vec::new()), (0, Vec::new())];
        for cell in cells {
            let at = [cell % side, cell / side];
            // A wall can be a metre off, and its cell half street. Use only
            // those with roof all around.
            let inner = [cell - side, cell, cell + side]
                .iter()
                .all(|&c| owner[c - 1..=c + 1] == [mark; 3]);
            if inner && at.iter().zip(&strip).all(|(n, seen)| seen.contains(n)) {
                let (total, heights) = &mut samples[usize::from(block.kind == 0 && pieces[cell])];
                *total += 1;
                heights.extend(sample(grid.world(x, y, at)).filter(|h| ROOF.contains(h)));
            }
        }
        let [open, under] = samples;
        // An outline drawn under its pieces must not hide the lowest one.
        let height = typical(open, 1).or_else(|| typical(under, 5));
        if let Some(height) = height.filter(|&h| h > base) {
            block.height = Number::from_f64(height);
            measured = true;
        }
    }
    if !measured {
        return None;
    }

    let mut values: Vec<_> = KINDS.iter().map(|kind| field(1, kind.as_bytes())).collect();
    let mut features = Vec::with_capacity(blocks.len());
    for (source, block) in &blocks {
        let mut tags = vec![0, block.kind as u32];
        for (key, number) in [(1, &block.height), (2, &block.base)] {
            if let Some(number) = number {
                tags.extend([key, values.len() as u32]);
                values.push(value(number));
            }
        }
        let commands: Vec<_> = source.geometry_commands().collect();
        features.push(feature(source.id(), 3, &tags, &commands));
    }
    Some(layer("buildings", extent, &values, &features)).filter(|out| out.len() <= MAX_TILE_BYTES)
}

fn metres(n: &Number) -> f64 {
    n.as_f64().unwrap_or_default()
}

/// All of them or, if one is broken, none.
fn rings(feature: MvtFeatureRef<'_>) -> Vec<Ring> {
    let mut commands = feature.geometry_commands();
    let (mut cursor, mut left) = ([0; 2], MAX_VERTICES);
    let mut rings = Vec::new();
    while commands.len() > 0 {
        let Some((ring, _)) = ring(&mut commands, &mut cursor, &mut left) else {
            return Vec::new();
        };
        rings.push(ring);
    }
    rings
}

/// The height in the middle of all the samples, those without a roof first. No
/// other is closer to them on average, so it improves on the 7 m of a block
/// without a height, whatever the chimneys, stray points or courtyards. None if
/// most of it is not a roof. A larger `share` takes one nearer to the lowest.
/// To half a metre: the survey is no better.
fn typical((total, mut heights): (usize, Vec<f64>), share: usize) -> Option<f64> {
    if heights.len() < MIN_SAMPLES {
        return None;
    }
    let middle = ((total - 1) / 2).checked_sub(total - heights.len())?;
    let (_, height, _) = heights.select_nth_unstable_by(middle / share, f64::total_cmp);
    Some((*height * 2.).round() / 2.)
}

/// The tile in square cells, with its buffer and one more cell all around: any
/// that is used has eight neighbours. The next tile has the same cells.
struct Grid {
    /// Cells across the tile, its buffer, and all of it.
    tile: usize,
    rim: usize,
    side: usize,
    extent: f64,
    left: usize,
}

impl Grid {
    fn new(y: u32, extent: u32) -> Self {
        let turn = 1. - (2. * f64::from(y) + 1.) / f64::from(TILES);
        // The projection stretches the metres away from the equator.
        let stretch = (std::f64::consts::PI * turn).cosh();
        // The tiles to the north and south need the same cells. In steps of 128
        // the number changes at 32 and 44 degrees: nowhere with a survey.
        let tile = (WORLD / f64::from(TILES) / stretch / STEP / 128.).round() as usize * 128;
        let rim = tile / BUFFER;
        Self {
            tile,
            rim,
            side: tile + 2 * rim + 2,
            extent: extent.into(),
            left: MAX_WORK,
        }
    }

    /// The cells with their centre inside, by the even-odd rule: courtyards
    /// stay out. `None` when the whole tile asks for too much work.
    fn cover(&mut self, rings: &[Ring]) -> Option<Vec<usize>> {
        let scale = self.tile as f64 / self.extent;
        let margin = (self.rim + 1) as f64;
        let last = (self.side - 1) as f64;
        // The first centre from here on, without leaving the buffer.
        let next = |v: f64| (v - 0.5).ceil().clamp(1., last) as usize;
        let mut cuts = Vec::new();
        for edge in rings.iter().flat_map(|ring| ring.windows(2)) {
            let [[a, b], [c, d]] =
                [edge[0], edge[1]].map(|p| p.map(|v| f64::from(v) * scale + margin));
            let rows = next(b.min(d))..next(b.max(d));
            self.left = self.left.checked_sub(rows.len())?;
            cuts.extend(rows.map(|row| (row, a + (c - a) * (row as f64 + 0.5 - b) / (d - b))));
        }
        cuts.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let mut cells = Vec::new();
        for cut in cuts.as_chunks::<2>().0 {
            let columns = next(cut[0].1)..next(cut[1].1);
            self.left = self.left.checked_sub(columns.len())?;
            cells.extend(columns.map(|column| cut[0].0 * self.side + column));
        }
        Some(cells)
    }

    /// Columns and rows to measure. The map draws whatever crosses an edge from
    /// both tiles, each with its own cut, and with no wall there. Use only what
    /// both of them see: two different heights would leave the building open.
    fn strip(&self, rings: &[Ring]) -> [std::ops::Range<usize>; 2] {
        let mut strip = [0..self.side, 0..self.side];
        for point in rings.iter().flatten() {
            for (&v, seen) in point.iter().zip(&mut strip) {
                if v <= 0 {
                    seen.end = 2 * self.rim;
                }
                if f64::from(v) >= self.extent {
                    seen.start = self.side - 2 * self.rim;
                }
            }
        }
        strip
    }

    /// The centre of a cell. Whole numbers until the end, so that both tiles of
    /// an edge ask for exactly the same point.
    fn world(&self, x: u32, y: u32, at: [usize; 2]) -> Point {
        let cells = self.tile as f64;
        let step = WORLD / f64::from(TILES) / cells;
        let along = |tile: u32, cell: usize| {
            (f64::from(tile) * cells + cell as f64 - self.rim as f64 - 0.5) * step - WORLD / 2.
        };
        [along(x, at[0]), -along(y, at[1])]
    }
}

// The project enables only the MVT reader. This writes the little that the
// buildings need, and the fixtures of the tests.
fn varint(n: u64) -> impl Iterator<Item = u8> {
    std::iter::successors(Some(n), |n| Some(n >> 7).filter(|&rest| rest > 0))
        .map(|n| n as u8 & 127 | if n > 127 { 128 } else { 0 })
}

pub(super) fn integer(key: u8, value: u64) -> Vec<u8> {
    let mut bytes = vec![key << 3];
    bytes.extend(varint(value));
    bytes
}

pub(super) fn field(key: u8, data: &[u8]) -> Vec<u8> {
    let mut bytes = vec![key << 3 | 2];
    bytes.extend(varint(data.len() as u64));
    bytes.extend_from_slice(data);
    bytes
}

pub(super) fn double(n: f64) -> Vec<u8> {
    let mut value = vec![3 << 3 | 1];
    value.extend(n.to_le_bytes());
    value
}

/// Integers stay integers: `decode` has to repeat what the original said.
fn value(n: &Number) -> Vec<u8> {
    match (n.as_u64(), n.as_i64()) {
        (Some(n), _) => integer(5, n),
        (_, Some(n)) => integer(6, (n << 1 ^ n >> 63) as u64),
        _ => double(metres(n)),
    }
}

pub(super) fn layer(name: &str, extent: u32, values: &[Vec<u8>], features: &[Vec<u8>]) -> Vec<u8> {
    let mut data = field(1, name.as_bytes());
    for feature in features {
        data.extend(field(2, feature));
    }
    for key in ["kind", "height", "min_height"] {
        data.extend(field(3, key.as_bytes()));
    }
    for value in values {
        data.extend(field(4, value));
    }
    data.extend(integer(5, extent.into()));
    data.extend(integer(15, 2));
    field(3, &data)
}

pub(super) fn feature(id: Option<u64>, kind: u64, tags: &[u32], commands: &[u32]) -> Vec<u8> {
    let pack = |values: &[u32]| {
        values
            .iter()
            .flat_map(|&v| varint(v.into()))
            .collect::<Vec<_>>()
    };
    let mut data = id.map(|id| integer(1, id)).unwrap_or_default();
    data.extend(field(2, &pack(tags)));
    data.extend(integer(3, kind));
    data.extend(field(4, &pack(commands)));
    data
}

#[cfg(test)]
mod tests {
    use super::super::tests::{commands, decoded};
    use super::*;
    use serde_json::{json, Value};

    /// Where the equator meets Greenwich: x grows from zero to the east and y
    /// to the north, and a unit of the tile is 30 cm.
    const X: u32 = TILES / 2;
    const Y: u32 = X - 1;
    const UNIT: f64 = WORLD / TILES as f64 / 4096.;

    type Shape = Vec<[i32; 2]>;
    /// Kind, recorded height, base and rings.
    type Outline<'a> = (usize, Option<f64>, Option<f64>, &'a [Shape]);

    fn rect(x0: i32, y0: i32, x1: i32, y1: i32) -> Shape {
        vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
    }

    /// The other way around, which is what makes it a courtyard.
    fn hole(x0: i32, y0: i32, x1: i32, y1: i32) -> Shape {
        rect(x0, y0, x1, y1).into_iter().rev().collect()
    }

    /// Numbered from one.
    fn tile(blocks: &[Outline]) -> Vec<u8> {
        let mut values: Vec<_> = KINDS.iter().map(|k| field(1, k.as_bytes())).collect();
        let mut features = Vec::new();
        for (id, (kind, height, base, rings)) in (1..).zip(blocks) {
            let mut tags = vec![0, *kind as u32];
            for (key, metres) in [(1, height), (2, base)] {
                if let Some(metres) = metres {
                    tags.extend([key, values.len() as u32]);
                    values.push(double(*metres));
                }
            }
            let rings: Vec<_> = rings.iter().map(Vec::as_slice).collect();
            features.push(feature(Some(id), 3, &tags, &commands(&rings)));
        }
        layer("buildings", 4096, &values, &features)
    }

    /// A made-up survey in cells of 2.5 m. The roof is given in tile units.
    fn survey(roof: impl Fn(f64, f64) -> Option<f64>) -> impl Fn(Point) -> Option<f64> {
        let cell = |v: f64| ((v / 2.5).floor() + 0.5) * 2.5 / UNIT;
        move |[x, y]| roof(cell(x), 4096. - cell(y))
    }

    fn heights(out: Option<Vec<u8>>) -> Vec<Option<f64>> {
        let tile = decoded(&out.expect("nothing was measured"));
        let parts = tile["parts"].as_array().unwrap();
        parts.iter().map(|part| part[1].as_f64()).collect()
    }

    /// Both consumers read the same tile, so `decode` shows all that changed.
    fn only_adds_heights(raw: &[u8], out: &[u8]) -> bool {
        let (before, mut after) = (decoded(raw), decoded(out));
        let new = after["parts"].as_array_mut().unwrap();
        for (old, new) in before["parts"].as_array().unwrap().iter().zip(new) {
            if old[1].is_null() {
                new[1] = Value::Null;
            }
        }
        before == after
    }

    #[test]
    fn keeps_every_outline_as_it_was_and_drops_the_rest_of_the_tile() {
        let values = [
            field(1, b"building"),
            field(1, b"building_part"),
            field(1, b"address"),
            field(1, b" 17.5 "),
            integer(6, 3),
            integer(5, 1200),
            double(14.5),
            integer(5, 3),
            field(1, b"unknown"),
        ];
        let house = commands(&[&rect(100, 100, 300, 300), &hole(150, 150, 250, 250)]);
        let pair = commands(&[&rect(-80, 900, 60, 1000), &rect(200, 900, 400, 1000)]);
        let shed = commands(&[&rect(700, 700, 710, 710)]);
        let source = [
            feature(Some(u64::MAX), 3, &[0, 0], &house),
            feature(Some(5), 1, &[0, 2], &[9, 400, 400]),
            feature(Some(0), 3, &[0, 0, 1, 6], &shed),
            feature(None, 3, &[0, 1, 1, 3, 2, 4], &shed),
            feature(Some(7), 3, &[0, 1, 1, 8, 2, 7], &pair),
            feature(Some(8), 3, &[0, 2], &shed),
            feature(Some(9), 3, &[0, 0, 1, 5, 2, 0], &shed),
            feature(Some(10), 3, &[0, 0], &shed),
        ];
        let mut raw = layer("roads", 256, &values, &source);
        raw.extend(layer("buildings", 8192, &values, &source));
        let out = roofs(&raw, X, Y, |_| Some(9.3)).unwrap();

        let mut expected = decoded(&raw);
        for part in [0, 3, 4] {
            assert!(expected["parts"][part][1].is_null());
            expected["parts"][part][1] = json!(9.5);
        }
        assert_eq!(decoded(&out), expected);
        assert_eq!(expected["parts"].as_array().unwrap().len(), 7);

        let tile = MvtReaderRef::new(&out).unwrap();
        assert_eq!(tile.layer_count(), 1);
        let layer = tile.layers().next().unwrap();
        assert_eq!((layer.name(), layer.version()), ("buildings", 2));
        assert_eq!(layer.extent(), 8192);
        assert_eq!(layer.keys(), ["kind", "height", "min_height"]);
        let shapes: Vec<_> = layer
            .features()
            .map(|f| (f.id(), f.geometry_commands().collect::<Vec<_>>()))
            .collect();
        assert_eq!(
            shapes,
            [
                (Some(u64::MAX), house),
                (Some(0), shed.clone()),
                (None, shed.clone()),
                (Some(7), pair),
                (Some(9), shed.clone()),
                (Some(10), shed),
            ]
        );
    }

    #[test]
    fn one_height_for_a_roof_whatever_its_shape_and_the_noise() {
        type Roof = fn(f64, f64) -> Option<f64>;
        // 30 m on each side, 12 m of courtyard and a wing of 9 m around a corner.
        let block = || vec![rect(1000, 1000, 1100, 1100)];
        let ring = || vec![rect(1000, 1000, 1100, 1100), hole(1030, 1030, 1070, 1070)];
        let corner = || {
            vec![vec![
                [1000, 1000],
                [1200, 1000],
                [1200, 1030],
                [1030, 1030],
                [1030, 1200],
                [1000, 1200],
            ]]
        };
        let cases: [(&str, Vec<Shape>, Roof, Option<f64>); 14] = [
            ("flat", block(), |_, _| Some(12.3), Some(12.5)),
            (
                "gable",
                block(),
                |x, _| Some(9. - (x - 1050.).abs() / 25.),
                Some(8.),
            ),
            (
                "taller neighbours seen through the walls",
                block(),
                |x, y| {
                    Some(if (x - 1050.).abs().max((y - 1050.).abs()) > 46. {
                        40.
                    } else {
                        10.
                    })
                },
                Some(10.),
            ),
            (
                "a crane, a hole and a stray low point",
                block(),
                |x, y| match ((x / 9.) as u32 % 5, (y / 9.) as u32 % 5) {
                    (0, 0) => Some(300.),
                    (2, 2) => None,
                    (3, 1) => Some(2.1),
                    _ => Some(10.),
                },
                Some(10.),
            ),
            (
                "a courtyard on the map, with a tower",
                ring(),
                |x, y| {
                    Some(if (x - 1050.).abs().max((y - 1050.).abs()) < 20. {
                        50.
                    } else {
                        10.
                    })
                },
                Some(10.),
            ),
            (
                "a courtyard missing from the map",
                block(),
                |x, y| ((x - 1050.).abs().max((y - 1050.).abs()) > 25.).then_some(10.),
                Some(10.),
            ),
            (
                "a tower in the corner that it goes around",
                corner(),
                |x, y| Some(if x > 1030. && y > 1030. { 50. } else { 10. }),
                Some(10.),
            ),
            (
                "half yard, with a silo over the shed",
                block(),
                |x, _| match x {
                    x if x < 1045. => None,
                    x if x < 1070. => Some(6.),
                    _ => Some(20.),
                },
                Some(6.),
            ),
            (
                "mostly yard",
                block(),
                |x, _| (x > 1060.).then_some(10.),
                None,
            ),
            (
                "a single cell",
                vec![rect(1000, 1000, 1025, 1025)],
                |x, y| (x > 1008. && x < 1017. && y > 1008. && y < 1017.).then_some(10.),
                None,
            ),
            ("no survey", block(), |_, _| None, None),
            ("a wall, not a roof", block(), |_, _| Some(1.9), None),
            (
                "marks for missing data",
                block(),
                |x, _| {
                    [f64::NAN, f64::INFINITY, -9999., 32767.]
                        .get(x as usize % 4)
                        .copied()
                },
                None,
            ),
            (
                "a shed of 4 m",
                vec![rect(1000, 1000, 1014, 1014)],
                |_, _| Some(3.),
                None,
            ),
        ];
        for (name, rings, roof, expected) in cases {
            let raw = tile(&[(0, None, None, &rings)]);
            let out = roofs(&raw, X, Y, survey(roof));
            assert_eq!(
                out.map(|out| heights(Some(out))),
                expected.map(|h| vec![Some(h)]),
                "{name}"
            );
        }
    }

    #[test]
    fn pieces_recorded_heights_and_bases_are_respected() {
        let whole = [rect(1000, 1000, 1200, 1100)];
        let [west, east] = [
            [rect(1000, 1000, 1100, 1100)],
            [rect(1100, 1000, 1200, 1100)],
        ];
        let split = || survey(|x, _| Some(if x < 1100. { 6. } else { 18. }));
        let measure = |blocks: &[_]| {
            let raw = tile(blocks);
            let out = roofs(&raw, X, Y, split())?;
            assert!(only_adds_heights(&raw, &out));
            Some(heights(Some(out)))
        };
        // The outline of a building stays inside the lowest of its pieces.
        let pieces = measure(&[
            (0, None, None, &whole),
            (1, None, None, &west),
            (1, None, None, &east),
        ]);
        assert_eq!(pieces, Some(vec![Some(6.), Some(6.), Some(18.)]));
        // The recorded tower does not say anything about the rest, in any order.
        let podium = [
            (0, None, None, whole.as_slice()),
            (1, Some(40.), None, &east),
        ];
        assert_eq!(measure(&podium), Some(vec![Some(6.), Some(40.)]));
        let podium = [podium[1], podium[0]];
        assert_eq!(measure(&podium), Some(vec![Some(40.), Some(6.)]));
        // Nothing is left to measure once all of it has a recorded height.
        let covered = [
            (0, None, None, whole.as_slice()),
            (0, Some(3.), None, &whole),
        ];
        assert_eq!(measure(&covered), None);
        assert_eq!(measure(&covered[1..]), None);
        // The same outline twice is the same roof.
        let twice = [(0, None, None, west.as_slice()), (0, None, None, &west)];
        assert_eq!(measure(&twice), Some(vec![Some(6.); 2]));
        // A canopy keeps its base, and must be above it.
        let canopies = [
            (1, None, Some(4.), west.as_slice()),
            (1, None, Some(18.), &east),
        ];
        assert_eq!(measure(&canopies), Some(vec![Some(6.), None]));
        // The survey sees the piece on top, not the recorded one that holds it.
        let stacked = [
            (1, Some(10.1), None, east.as_slice()),
            (1, None, Some(10.1), &east),
        ];
        assert_eq!(measure(&stacked), Some(vec![Some(10.1), Some(18.)]));
    }

    #[test]
    fn both_sides_of_an_edge_give_a_building_the_same_height() {
        // Low by the edge, a tower further into the next tile. Each tile stops
        // 64 units beyond its own edge.
        let roof = |along: f64| {
            Some(if along < 4096. + 100. {
                7. + (along * 3.7).sin()
            } else {
                60.
            })
        };
        let seen = |x: u32, y: u32, shape: Shape| {
            let mut asked = Vec::new();
            let out = roofs(
                &tile(&[(0, None, None, &[shape])]),
                x,
                y,
                |at @ [px, py]| {
                    asked.push(at.map(f64::to_bits));
                    roof(px / UNIT)
                        .filter(|_| y == Y)
                        .or_else(|| roof(4096. - py / UNIT))
                },
            );
            asked.sort_unstable();
            (heights(out), asked)
        };
        let (west, asked) = seen(X, Y, rect(3900, 200, 4160, 300));
        assert_eq!(west.len(), 1);
        assert!(west[0].unwrap() < 9.);
        assert_eq!((west, asked), seen(X + 1, Y, rect(-64, 200, 600, 300)));

        let (north, asked) = seen(X, Y - 1, rect(200, 3900, 300, 4160));
        assert_eq!((north, asked), seen(X, Y, rect(200, -64, 300, 600)));
    }

    #[test]
    fn samples_are_as_far_apart_on_the_ground_at_any_latitude() {
        let raw = tile(&[(0, None, None, &[rect(1000, 1000, 1400, 1400)])]);
        let count = |y| {
            let mut asked = 0;
            roofs(&raw, X, y, |_| {
                asked += 1;
                Some(9.)
            });
            asked
        };
        // 120 m at the equator and 60 m where the projection doubles them,
        // which is at the latitude of 60 degrees.
        let north = (f64::from(X) * (1. - 2f64.acosh() / std::f64::consts::PI)) as u32;
        assert_eq!((count(Y), count(north)), (98 * 98, 48 * 48));
        // Tiles that touch have the same cells wherever there is a survey: from
        // end to end of the peninsula, and of the Canary Islands.
        let cells = |lat: f64| {
            let turn = lat.to_radians().tan().asinh() / std::f64::consts::PI;
            Grid::new((f64::from(X) * (1. - turn)) as u32, 4096).tile
        };
        assert_eq!([35., 43.9].map(cells), [768; 2]);
        assert_eq!([27.5, 29.5].map(cells), [896; 2]);
        // Close to the pole the same outline is a garden shed.
        assert!(roofs(
            &tile(&[(0, None, None, &[rect(0, 0, 90, 90)])]),
            X,
            0,
            |_| Some(9.)
        )
        .is_none());
    }

    #[test]
    fn a_tile_that_cannot_be_trusted_stays_as_it_was() {
        let shape = commands(&[&rect(1000, 1000, 1100, 1100)]);
        let building = [field(1, b"building")];
        let good = feature(None, 3, &[0, 0], &shape);
        let with = |features: &[Vec<u8>]| layer("buildings", 4096, &building, features);
        let raw = with(std::slice::from_ref(&good));
        let nine = |raw: &[u8], x, y| roofs(raw, x, y, |_| Some(9.));
        assert!(nine(&raw, X, Y).is_some());
        assert!(nine(&raw, TILES, Y).is_none());
        assert!(nine(&raw, X, TILES).is_none());
        for bad in [
            Vec::new(),
            raw[..raw.len() - 1].to_vec(),
            vec![0; MAX_TILE_BYTES + 1],
            [raw.clone(), raw.clone()].concat(),
            layer("roads", 4096, &building, std::slice::from_ref(&good)),
            layer("buildings", 0, &building, std::slice::from_ref(&good)),
            with(&[good.clone(), feature(None, 3, &[0, 9], &shape)]),
            with(&[good.clone(), feature(None, 3, &[0], &shape)]),
            with(&vec![good.clone(); MAX_FEATURES + 1]),
            with(&[
                good.clone(),
                feature(None, 3, &vec![0; MAX_TAG_INDICES + 2], &shape),
            ]),
        ] {
            assert!(nine(&bad, X, Y).is_none());
        }
        // One broken outline goes through as it is, and is still reported.
        let raw = with(&[feature(Some(1), 3, &[0, 0], &shape[..9]), good]);
        let out = nine(&raw, X, Y).unwrap();
        assert!(only_adds_heights(&raw, &out));
        assert_eq!(decoded(&out)["limited"], true);
        assert_eq!(heights(Some(out)), [Some(9.)]);
    }

    #[test]
    fn work_is_bounded_however_the_tile_repeats_or_folds_itself() {
        let all = [rect(-4096, -4096, 8192, 8192)];
        // A saw with teeth from top to bottom of the tile.
        let mut saw: Shape = (0..20_000).map(|i| [i / 5, 4096 * (i % 2)]).collect();
        saw.push([0, 9000]);
        for raw in [
            tile(&vec![(0, None, None, all.as_slice()); 500]),
            tile(&[(0, None, None, &[saw])]),
        ] {
            let mut asked = 0;
            let out = roofs(&raw, X, Y, |_| {
                asked += 1;
                None
            });
            assert!(out.is_none() && asked <= MAX_WORK);
        }
    }

    #[test]
    fn damaged_bytes_never_change_anything_but_a_missing_height() {
        // Next to the pole a tile has few cells, so there is time for them all.
        let raw = tile(&[
            (
                0,
                None,
                None,
                &[rect(500, 500, 2500, 2500), hole(900, 900, 1500, 1500)],
            ),
            (1, None, Some(2.), &[rect(1500, 1500, 4160, 4160)]),
            (0, Some(5.), None, &[rect(3000, 100, 3500, 900)]),
        ]);
        let mut measured = 0;
        for at in 0..raw.len() {
            for flip in [1, 0x10, 0x80, 0xff] {
                let mut raw = raw.clone();
                raw[at] ^= flip;
                if let Some(out) = roofs(&raw, X, 0, |_| Some(9.)) {
                    assert!(only_adds_heights(&raw, &out), "{at} {flip}");
                    measured += 1;
                }
            }
        }
        assert!(measured > raw.len());
    }
}
