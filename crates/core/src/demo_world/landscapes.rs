//! Original, offline flying sites. Each immutable height field is shared by
//! physics, the two cameras, the rehearsal and the overhead map.
use super::{hash2, Kind, World, SUN};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Landscape {
    #[default]
    Encinar,
    Cobre,
    Alba,
    Salina,
}

impl Landscape {
    pub const NEW: [Self; 3] = [Self::Cobre, Self::Alba, Self::Salina];

    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "woods" => Some(Self::Encinar),
            "cobre" => Some(Self::Cobre),
            "alba" => Some(Self::Alba),
            "salina" => Some(Self::Salina),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Encinar => "woods",
            Self::Cobre => "cobre",
            Self::Alba => "alba",
            Self::Salina => "salina",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Encinar => "El Encinar",
            Self::Cobre => "Cobre",
            Self::Alba => "Alba",
            Self::Salina => "Salina",
        }
    }
    pub fn water(self, height: f64) -> bool {
        self == Self::Salina && height < SEA + 0.005
    }

    pub fn sun(self) -> [f64; 3] {
        let v: [f64; 3] = match self {
            Self::Encinar => return SUN,
            Self::Cobre => [-1., -0.52, 0.97],
            Self::Alba => [1., -0.45, 0.91],
            Self::Salina => [-0.68, 1., 0.58],
        };
        let norm = v[0].hypot(v[1]).hypot(v[2]);
        v.map(|a| a / norm)
    }
    pub fn world(self) -> &'static World {
        static FIELDS: [OnceLock<World>; 3] = [const { OnceLock::new() }; 3];
        if self == Self::Encinar {
            return World::bundled();
        }
        FIELDS[self as usize - 1].get_or_init(|| generate(self))
    }

    /// Colour variation at centimetre scale on the planner's second sheet.
    /// Fades into the wider chart where the two rasters meet.
    pub fn path_detail(self, e: f64, n: f64) -> f64 {
        let grain = noise(e * 14., n * 14.);
        let clump = noise(e * 1.1, n * 1.1);
        let macro_tone = noise(e * 0.14, n * 0.14);
        let wash = if self == Self::Cobre {
            let bend =
                e + 16. * (n * 0.036).sin() + 0.18 * n - 3.1 + 3. * (n * 0.21).sin() + macro_tone;
            (1. - smooth(0.5, 2.4, bend.abs() + clump * 0.3)) * (-0.15 + grain * 0.21)
        } else {
            0.
        };
        let edge = 1. - smooth(24., 32., e.abs().max(n.abs()));
        1. + edge * (grain * 0.12 + clump * 0.067 + macro_tone * 0.084 + wash)
    }

    /// Schematic overhead and software-camera colours in display space.
    pub fn pigment(self, z: f64, vertical: f64, pattern: f64) -> [f64; 3] {
        match self {
            Self::Encinar => [121., 129., 72.],
            Self::Cobre => {
                let rock = 0.6 + 0.4 * (z * 2.35 + pattern).sin();
                let a = smooth(0.55, 0.94, vertical);
                [
                    184. + rock * 32. + a * 10.,
                    82. + rock * 36. + a * 38.,
                    52. + rock * 24. + a * 25.,
                ]
            }
            Self::Alba => {
                let snow = smooth(0., 0.23, vertical - 0.81 + (z + pattern * 15.) * 0.003);
                let green = smooth(0.42, 0.91, vertical);
                [99., 97. + green * 26., 99. - green * 41.].map(|v| v * (1. - snow) + 237. * snow)
            }
            Self::Salina if z <= SEA + 0.001 => [31., 137. + pattern * 21., 147. + pattern * 15.],
            Self::Salina => {
                let grass = smooth(0.72, 0.97, vertical) * smooth(SEA + 1., SEA + 4., z);
                [186. - grass * 83., 166. - grass * 45., 126. - grass * 63.]
            }
        }
    }
}

const SIDE: usize = 769;
const CELL: f64 = 2.;
const MID: usize = SIDE / 2;
const SEA: f64 = -7.5;
fn smooth(a: f64, b: f64, v: f64) -> f64 {
    let t = ((v - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn random(x: i64, y: i64) -> f64 {
    f64::from(hash2(x, y)) / f64::from(u32::MAX)
}
fn noise(x: f64, y: f64) -> f64 {
    let (a, b) = (x.floor() as i64, y.floor() as i64);
    let u = smooth(0., 1., x - a as f64);
    let v = smooth(0., 1., y - b as f64);
    let row = |j| random(a, j) * (1. - u) + random(a + 1, j) * u;
    2. * (row(b) * (1. - v) + row(b + 1) * v) - 1.
}

// Successive folds turn through a different angle. Their ridges cut across
// each other instead of following the axes of the sampling grid.
fn field(site: Landscape, x: f64, y: f64) -> (f64, f64) {
    let r = x.hypot(y);
    let mut u = x * 0.005 + site as u8 as f64 * 21.2;
    let mut v = y * 0.005 - 13.6;
    let mut folds = [0.; 7];
    for wave in &mut folds {
        *wave = noise(u, v);
        (u, v) = (1.61 * u - 1.29 * v + 23.2, 1.29 * u + 1.61 * v - 7.5);
    }
    let [a, b, c, d, e, f, g] = folds;
    let band = 14. * c + 7. * d + 3.1 * e + 1.5 * f + 0.72 * g;
    let detail = 0.46 * e + 0.24 * f + 0.2 * g + 0.1 * d;
    // Tilted seams cut through several layers. A lip forms where a resistant
    // stratum caps softer rock. Preserve the flat launch pad and guided walk.
    let seam = (0.66 * e + 0.34 * f + 0.24 * d).abs();
    let cleft = 1. - smooth(0., 0.16, seam);
    let broken = detail * 1.24 + 0.22 * g - 0.42 * cleft;
    let ledge = |z: f64, depth: f64, step: f64| {
        let q = (z + 1.5 * c + 0.52 * d + 0.31 * f) / step;
        let t = q - q.floor();
        z + depth * step * (smooth(0.35, 0.63, t) - t)
    };
    let z = match site {
        Landscape::Cobre => {
            // A sinuous dry river with ledges eroded at three different depths.
            let channel = (x + 16. * (y * 0.036).sin() + 0.18 * y + band * 0.33).abs();
            let bank = channel + band * 0.80 + 10. * b + 4.1 * detail;
            let shelf = |edge, w| smooth(edge, edge + w, bank);
            let walls = 4. * shelf(16., 13.)
                + 17. * shelf(28., 7.)
                + 8. * shelf(35., 16.)
                + 24. * shelf(58., 9.)
                + 19. * shelf(95., 13.);
            let butte = |cx: f64, cy: f64, w: f64, h: f64| {
                let dist = ((x - cx) * 0.84).hypot(y - cy) + band * 0.32;
                h * (1. - smooth(w * 0.62, w, dist))
            };
            let towers = butte(-22., 106., 20., 46.)
                + butte(14., 156., 26., 29.)
                + butte(-69., -76., 19., 38.);
            let benches = (walls + towers) * (0.61 + 0.18 * b)
                + shelf(21., 18.) * (band * 0.39 + 2.8 * broken);
            let joints = smooth(2., 23., benches);
            let far = smooth(133., 390., r);
            let mesa = smooth(-0.15, 0.08, a + 0.52 * b + 0.33 * c + 0.12 * broken);
            let rock = benches.max(0.)
                + 0.024 * channel
                + detail * 0.21
                + far * (10. + 44. * mesa + 12. * b + 0.51 * band);
            let flutes = smooth(-0.35, 0.31, c + 0.7 * d + 0.33 * e) * 7. + broken * 3.4;
            let stone = rock + joints * flutes;
            ledge(ledge(stone, joints * 0.83, 11.7), joints * 0.49, 3.3)
        }
        Landscape::Alba => {
            // Hanging valley, two cirques and a broken snow ridge beyond them.
            let cross = (x + 0.12 * y + 21. * (y * 0.014).sin() + band * 0.6).abs();
            let shoulder = (cross - 38.).max(0.) * 0.29 + 0.022 * r;
            let ridge = (1. - (a + b * 0.45).abs()).max(0.).powi(2);
            let spur = (1. - (c + d * 0.4).abs()).powi(2);
            let peaks = (1. - smooth(0., 410., (x + 106.).hypot(y - 464.))) * 221.
                + (1. - smooth(0., 230., (x - 240.).hypot(y - 270.))) * 128.;
            let rock = shoulder * (0.78 + 0.35 * b)
                + smooth(99., 388., r)
                    * (peaks * 0.52 + ridge * 66. + spur * 35. + band * 1.52 + detail * 9.);
            // The faces above the treeline break along diagonal gullies.
            let high = smooth(33., 117., rock);
            let ridgelets = (d + e * 0.38 + g * 0.15).abs();
            let cut = (1. - smooth(0., 0.32, ridgelets)) * (0.64 + 0.36 * b);
            rock + smooth(32., 115., r) * band * 0.41
                + detail * 0.45
                + high * (5.1 * broken - 10.3 * cut + 11. * c)
        }
        Landscape::Salina => {
            // Crescent bay, headlands and sea stacks. Preserve the submerged
            // relief in a separate channel for shallow water and breaking waves.
            let beach = (x * 0.76 - y * 0.62) + 27. + 16. * (y * 0.028).sin() + band * 0.52;
            let cape = |cx: f64, cy: f64, w: f64, l: f64, h: f64| {
                let along = (y - cy) / l;
                let side = (x - cx) / w + along * (0.52 + 0.29 * b);
                let radius = side.abs().max(along.abs()) * 0.52 + side.hypot(along) * 0.48;
                if radius > 1.85 {
                    return 0.;
                }
                let radius = radius + band * 0.013 + 0.13 * broken;
                // Low wave-cut platform, steep sea wall, then a leaning crown.
                let rim = 1. - smooth(0.75, 1.30, radius);
                let wall = 1. - smooth(0.55, 0.84, radius + 0.25 * seam);
                let crown = 1. - smooth(0.27, 0.87, radius + 0.36 * side - 0.24 * along);
                let lift = 0.29 * rim + 0.47 * wall + 0.32 * crown;
                h * lift * (0.87 + 0.18 * along + 0.14 * side + 0.16 * b + 0.14 * broken)
            };
            let coast =
                0.058 * beach + smooth(6., 21., beach) * 7. + smooth(-18., 13., beach) * 7. - 15.;
            let inland = smooth(19., 94., beach) * (16. + 14. * a + 16. * b + band * 0.78);
            let islands = cape(-65., 70., 19., 34., 30.)
                + cape(-79., 43., 7., 13., 19.)
                + cape(-97., 131., 16., 21., 20.)
                + cape(-129., 134., 12., 13., 22.)
                + cape(-186., 161., 21., 44., 29.)
                + cape(-94., 88., 19., 25., 27.)
                + cape(-45., 48., 10., 14., 19.)
                + cape(-39., 97., 8., 40., 24.)
                + cape(-5., 192., 59., 75., 47.)
                + cape(-135., -31., 58., 48., 29.)
                + cape(-318., 259., 125., 87., 59.);
            let h = coast.max(-23.)
                + inland
                + islands
                + smooth(10., 86., r) * (band * 0.23 + detail * 2.7)
                + detail * 0.53;
            let shore = smooth(2., 15., islands) * smooth(-9., -2., h);
            ledge(h + shore * broken * 2.1, shore * 0.72, 4.8)
        }
        Landscape::Encinar => unreachable!(),
    };
    (z * smooth(14., 34., r), detail)
}

const TILE: usize = 8;
const ACROSS: usize = (SIDE - 1) / TILE;

impl World {
    /// March the software camera through the same bilinear patches as the
    /// flight model. A single high spire must not slow every ray down to
    /// centimetre steps, or leave holes in the silhouette of a distant ridge.
    pub(crate) fn landscape_ray(&self, eye: [f64; 3], ray: [f64; 3]) -> Option<f64> {
        debug_assert_eq!(self.peaks.len(), ACROSS * ACROSS);
        let x0 = (eye[0] - self.west) / CELL;
        let y0 = (eye[1] - self.south) / CELL;
        let (dx, dy, dz) = (ray[0] / CELL, ray[1] / CELL, ray[2]);
        let ceiling = self.height_range().1;
        let mut t = 0.;
        let end = (SIDE - 1) as f64;
        // Outside a border the grid extends its edge, including the sea.
        let axis = |p: f64, v: f64| {
            let at = p.clamp(0., end);
            let slope = if (p <= 0. && v < 0.) || (p >= end && v > 0.) {
                0.
            } else {
                v
            };
            let index = (if slope < 0. {
                at.ceil() - 1.
            } else {
                at.floor()
            }) as usize;
            (at, index.min(SIDE - 2), slope)
        };
        let next = |p: f64, v: f64, i: usize, step: usize| {
            let lo = i / step * step;
            if v > 0. {
                ((lo + step) as f64 - p) / v
            } else if v < 0. {
                (lo as f64 - p) / v
            } else {
                f64::INFINITY
            }
        };
        for _ in 0..2 * SIDE + 4 {
            let z = eye[2] + t * dz;
            if dz >= 0. && z > ceiling {
                return None;
            }
            let (x, i, u) = axis(x0 + dx * t, dx);
            let (y, j, v) = axis(y0 + dy * t, dy);
            let span = |step| next(x, u, i, step).min(next(y, v, j, step));
            let block = span(TILE);
            let peak = f64::from(self.peaks[(j / TILE) * ACROSS + i / TILE]);
            if z > peak && (dz >= 0. || z + dz * block > peak) {
                if block.is_infinite() {
                    return None;
                }
                t += block + 1e-8;
                continue;
            }
            let dt = span(1);
            let h = |k| f64::from(self.heights[j * SIDE + i + k]);
            let (h00, h10, h01, h11) = (h(0), h(1), h(SIDE), h(SIDE + 1));
            let (s, r) = (x - i as f64, y - j as f64);
            // Along a ray the gap z-h(s,r) is quadratic. Solve for the
            // first positive root, including contacts between two clear ends.
            let (hx, hy, hxy) = (h10 - h00, h01 - h00, h11 - h01 - h10 + h00);
            let c = z - h00 - s * hx - r * hy - s * r * hxy;
            if c <= 0. {
                return Some(t);
            }
            let b = dz - hx * u - hy * v - hxy * (s * v + r * u);
            let disc = b * b + 4. * c * hxy * u * v;
            if disc >= 0. {
                let div = disc.sqrt() - b;
                if div > 0. && 2. * c <= dt * div {
                    return Some(t + 2. * c / div);
                }
            }
            if dt.is_infinite() {
                return None;
            }
            t += dt + 1e-8;
        }
        None
    }
}

fn generate(site: Landscape) -> World {
    let mut w = World {
        nx: SIDE,
        ny: SIDE,
        cell: CELL,
        west: -(MID as f64) * CELL,
        south: -(MID as f64) * CELL,
        landscape: site,
        heights: Vec::with_capacity(SIDE * SIDE),
        surface: Vec::with_capacity(SIDE * SIDE),
        ..World::empty()
    };
    let coord = |p: usize| (p as f64 - MID as f64) * CELL;
    for j in 0..SIDE {
        for i in 0..SIDE {
            let (z, stone) = field(site, coord(i), coord(j));
            let depth = if site == Landscape::Salina {
                (SEA - z).max(0.)
            } else {
                0.
            };
            w.heights.push((z + depth) as f32);
            w.surface
                .push([255, 255, (128. + stone * 126.) as u8, (depth * 21.) as u8]);
        }
    }
    // Weather isolated needles and fill tiny pits, without rounding off a
    // continuous cliff or shifting a waterline. Use a snapshot per pass.
    for _ in 0..2 {
        let before = w.heights.clone();
        for j in 1..SIDE - 1 {
            for i in 1..SIDE - 1 {
                let k = j * SIDE + i;
                if (i.abs_diff(MID) < 17 && j.abs_diff(MID) < 17) || w.surface[k][3] != 0 {
                    continue;
                }
                let mut rim = [
                    before[k - 1],
                    before[k + 1],
                    before[k - SIDE],
                    before[k + SIDE],
                ];
                rim.sort_unstable_by(f32::total_cmp);
                let centre = before[k];
                let median = 0.5 * (rim[1] + rim[2]);
                let isolated = (centre - median).abs() - 0.45 * (rim[3] - rim[0]);
                if isolated > 0.68 {
                    w.heights[k] = centre + 0.57 * (median - centre);
                }
            }
        }
    }
    // Each peak includes the shared edges of the tile.
    for j in (0..SIDE - 1).step_by(TILE) {
        for i in (0..SIDE - 1).step_by(TILE) {
            let mut peak = f32::NEG_INFINITY;
            for y in j..=j + TILE {
                for &h in &w.heights[y * SIDE + i..=y * SIDE + i + TILE] {
                    peak = peak.max(h)
                }
            }
            w.peaks.push(peak);
        }
    }
    // Sweep from the sun, carrying the highest occluder in the preceding
    // column/row. The diagonal component is interpolated along that frontier.
    let [sx, sy, sz] = site.sun();
    let swap = sy.abs() > sx.abs();
    let (major, minor) = if swap { (sy, sx) } else { (sx, sy) };
    let shift = minor / major.abs();
    let fall = (CELL * sz / major.abs()) as f32;
    let mut horizon = [-1000f32; SIDE];
    let mut next = horizon;
    for a in 0..SIDE {
        let k = if major > 0. { SIDE - 1 - a } else { a };
        for (b, dst) in next.iter_mut().enumerate() {
            let i = if swap { k * SIDE + b } else { b * SIDE + k };
            let t = (b as f64 + shift).clamp(0., (SIDE - 1) as f64);
            let l = (t as usize).min(SIDE - 2);
            let shadow = horizon[l] + (horizon[l + 1] - horizon[l]) * (t - l as f64) as f32 - fall;
            let h = w.heights[i];
            *dst = h.max(shadow);
            w.surface[i][0] = (255. * (1. - smooth(-0.15, 1.6, f64::from(shadow - h)))) as u8;
            let mut basin = 0f32;
            for step in [1, 5, 16] {
                if a < step || b < step || a + step >= SIDE || b + step >= SIDE {
                    continue;
                }
                let edges = [i - step, i + step, i - SIDE * step, i + SIDE * step];
                let mean = edges.iter().map(|&q| w.heights[q]).sum::<f32>() * 0.25;
                basin += (mean - h).max(0.) / step as f32;
            }
            w.surface[i][1] = (255. / (1. + basin * 0.36)) as u8;
            if i >= SIDE {
                w.max_slope = w
                    .max_slope
                    .max(f64::from((h - w.heights[i - SIDE]).abs()) / CELL);
            }
            if i % SIDE > 0 {
                w.max_slope = w
                    .max_slope
                    .max(f64::from((h - w.heights[i - 1]).abs()) / CELL);
            }
        }
        horizon = next;
    }
    let mut trees = Vec::new();
    for j in -78..=78 {
        for i in -78..=78 {
            let roll = |k: i64| random(i + 321 * k, j - 61 * k);
            let x = (i as f64 + 0.91 * roll(1)) * 4.3;
            let y = (j as f64 + 0.91 * roll(2)) * 4.3;
            let r = x.hypot(y);
            if !(19.0..330.).contains(&r) {
                continue;
            }
            // The guided walk starts on open ground in each new site.
            if (-3. ..68.).contains(&y) && x.abs() < 18. {
                continue;
            }
            let h = w.ground_h(x, y);
            let cluster = noise(x * 0.05, y * 0.05);
            let (density, kind, radius, tall) = match site {
                Landscape::Cobre if h < 11. => (
                    0.18 + 0.28 * cluster,
                    Kind::Matorral,
                    0.32 + 0.67 * roll(4),
                    1.04,
                ),
                Landscape::Alba if h < 51. && (x.abs() > 10. || y < 12. || y > 104.) => (
                    0.53 + 0.62 * cluster,
                    Kind::Fir,
                    1.05 + 1.62 * roll(4),
                    4.12,
                ),
                Landscape::Salina if h > -3. && x * 0.76 - y * 0.62 > -45. => (
                    0.24 + 0.38 * cluster,
                    if roll(5) < 0.32 {
                        Kind::Pino
                    } else {
                        Kind::Matorral
                    },
                    0.55 + 1.32 * roll(4),
                    2.6,
                ),
                _ => continue,
            };
            if roll(3) > density || w.normal(x, y)[2] < 0.81 {
                continue;
            }
            let h = radius
                * (if kind == Kind::Matorral { 0.76 } else { tall })
                * (0.84 + 0.56 * roll(6));
            trees.push(w.tree(x, y, h, radius, kind, 0));
        }
    }
    w.index(trees);
    w
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_sites_software_camera_intersects_the_physics_grid() {
        for site in Landscape::NEW {
            let w = site.world();
            let eye = [0., 0., 3.];
            assert_eq!(w.landscape_ray(eye, [0., 0., -1.]), Some(3.));
            assert_eq!(w.landscape_ray(eye, [0., 0., 1.]), None);
            for degree in (0..360).step_by(5) {
                let yaw = (degree as f64).to_radians();
                for pitch in [-0.12, 0., 0.17] {
                    let ray = [yaw.cos(), yaw.sin(), pitch];
                    let hit = w.landscape_ray(eye, ray);
                    let gap = |t: f64| 3. + pitch * t - w.ground_h(ray[0] * t, ray[1] * t);
                    if let Some(t) = hit {
                        assert!(
                            t.is_finite() && gap(t).abs() < 0.0001,
                            "{site:?}/{degree} ray {ray:?} hit {t}"
                        );
                    }
                    // No nearer ridge obscures the intersection.
                    let limit = (hit.unwrap_or(768.).min(768.) * 8.) as usize;
                    for k in 0..limit {
                        assert!(gap(k as f64 / 8.) >= -0.0001, "{site:?} {ray:?} {hit:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn original_sites_are_grounded_and_leave_the_exercise_area_free() {
        for site in Landscape::NEW {
            let t = std::time::Instant::now();
            let w = site.world();
            eprintln!(
                "{site:?}: {:?} / {} trees / {:?} m",
                t.elapsed(),
                w.trees.len(),
                w.height_range()
            );
            assert_eq!(site, Landscape::from_id(site.id()).unwrap());
            assert!(std::ptr::eq(w, site.world()));
            assert_eq!(w.ground_h(0., 0.), 0.);
            assert!(w.height_range().1 > 40.);
            assert_eq!(w.surface.len(), w.heights.len());
            assert!(w.trees.len() > 30);
            for tree in w.trees() {
                assert!(tree.e.hypot(tree.n) - tree.crown_r > 15.);
                assert_eq!(tree.base, w.ground_h(tree.e, tree.n));
                assert!(w
                    .collide([tree.e, tree.n, tree.base + tree.crown().0], 0.1)
                    .is_some());
            }
        }
    }
}
