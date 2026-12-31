//! The demo's 3D world around the demo home: IGN's terrain (MDT, CC BY 4.0 scne.es) and
//! the trees, shared by the simulator's physics, its CPU camera and the GPU renderer.
//! `scripts/build-demo-world.py` builds the two bundled files; the two hero holm oaks
//! beside the dirt track are placed here by hand.
//!
//! Coordinates are metres east and north of home; heights are metres above home.

mod landscapes;
pub use landscapes::Landscape;
use std::collections::HashMap;
use std::sync::OnceLock;

/// The SCNE catalogue range for the first coverage. The orthophoto mosaics
/// retain no acquisition dates, so label their service access year explicitly.
pub const CREDIT: &str = "Obra derivada de MDT05-cob1 2008-2015 CC-BY 4.0 scne.es";
pub const PHOTO_CREDIT: &str = "Obra derivada de PNOA (consulta 2026) CC-BY 4.0 scne.es";
pub const SCENE_CREDIT: &str =
    "Obra derivada de PNOA (consulta 2026) y MDT05-cob1 2008-2015 CC-BY 4.0 scne.es";

/// Direction towards the sun: south-south-east, 50° up, as the shadows on the photo fall.
pub const SUN: [f64; 3] = [0.220, -0.604, 0.766];

const TERRAIN: &[u8] = include_bytes!("../assets/demo-terrain.bin");
const TREES: &str = include_str!("../assets/demo-trees.csv");
const MAGIC: &[u8; 4] = b"CMTR";
const HEADER: usize = 32;
/// Larger grids are not a demo scene: refuse them instead of allocating.
const MAX_SIDE: usize = 4096;
/// A bundled tree this close to a hero oak is the same tree seen on the photo.
const HERO_CLEAR_M: f64 = 4.0;
/// Side of the cells of the tree index.
const BUCKET_M: f64 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Encina,
    Pino,
    Fir,
    Matorral,
}

/// One tree. Its trunk and crown (see `trunk_r` and `crown`) are what the drone hits
/// and what both cameras draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tree {
    pub e: f64,
    pub n: f64,
    /// Ground under the trunk (m above home).
    pub base: f64,
    pub height: f64,
    pub crown_r: f64,
    pub kind: Kind,
    /// 0 for the bundled trees, 1 and 2 for the hero oaks.
    pub hero: u8,
    /// Per-tree variation (shape, turn, tint), stable across runs.
    pub seed: u32,
}

impl Tree {
    /// Trunk radius; a bush has none.
    pub fn trunk_r(&self) -> f64 {
        match self.kind {
            Kind::Encina => 0.065 * self.crown_r,
            Kind::Pino | Kind::Fir => 0.07 * self.crown_r,
            Kind::Matorral => 0.0,
        }
    }

    /// Crown ellipsoid: height of its centre above the base and vertical semi-axis.
    /// The horizontal semi-axis is `crown_r`.
    pub fn crown(&self) -> (f64, f64) {
        let h = self.height;
        match self.kind {
            Kind::Encina => (0.62 * h, 0.38 * h),
            Kind::Pino => (0.82 * h, 0.18 * h),
            Kind::Fir => (0.565 * h, 0.435 * h),
            Kind::Matorral => (0.5 * h, 0.5 * h),
        }
    }
}

/// The two holm oaks of the reference shot, beside the dirt track west of home: the
/// first on its east edge, the second, wider and more open, across it.
pub const HEROES: [(f64, f64, f64, f64); 2] = [(-10.0, 11.0, 8.2, 4.8), (-35.5, 4.5, 7.4, 5.8)];

/// What the drone touched: how far to move it out and the surface normal there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub push: [f64; 3],
    pub normal: [f64; 3],
}

/// Different responses to grazing a canopy and hitting its supporting trunk.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum TreePart {
    Foliage,
    Trunk,
}

pub struct World {
    landscape: Landscape,
    /// Sun visibility, basin occlusion, mineral variation and water depth.
    surface: Vec<[u8; 4]>,
    peaks: Vec<f32>,
    elevation: OnceLock<(f64, f64)>,
    nx: usize,
    ny: usize,
    cell: f64,
    west: f64,
    south: f64,
    /// Absolute height of home (m).
    pub home_h: f64,
    /// Heights above home, row-major from the south row, west to east.
    heights: Vec<f32>,
    /// Steepest rise between two neighbouring samples (m per m).
    max_slope: f64,
    trees: Vec<Tree>,
    buckets: HashMap<(i64, i64), Vec<u32>>,
    max_reach: f64,
}

impl World {
    /// The bundled scene; a flat empty world if its files are broken (a test guards it).
    pub fn bundled() -> &'static World {
        static W: OnceLock<World> = OnceLock::new();
        W.get_or_init(|| Self::parse(TERRAIN, TREES).unwrap_or_else(|_| Self::empty()))
    }

    /// Flat ground at home height and no trees: the simulator as it was before.
    pub fn flat() -> &'static World {
        static W: OnceLock<World> = OnceLock::new();
        W.get_or_init(Self::empty)
    }

    fn empty() -> Self {
        Self {
            landscape: Landscape::Encinar,
            surface: Vec::new(),
            peaks: Vec::new(),
            elevation: OnceLock::new(),
            nx: 0,
            ny: 0,
            cell: 1.0,
            west: 0.0,
            south: 0.0,
            home_h: 0.0,
            heights: Vec::new(),
            max_slope: 0.0,
            trees: Vec::new(),
            buckets: HashMap::new(),
            max_reach: 0.0,
        }
    }

    /// Reads `demo-terrain.bin` and `demo-trees.csv` (formats in `scripts/build-demo-world.py`)
    /// and adds the hero oaks.
    pub fn parse(terrain: &[u8], trees_csv: &str) -> Result<Self, String> {
        if terrain.len() < HEADER || &terrain[..4] != MAGIC {
            return Err("terreno: cabecera CMTR ausente".into());
        }
        let u32_at = |i: usize| u32::from_le_bytes(terrain[i..i + 4].try_into().unwrap_or([0; 4]));
        let f32_at = |i: usize| f32::from_le_bytes(terrain[i..i + 4].try_into().unwrap_or([0; 4]));
        let version = u32_at(4);
        if version != 1 {
            return Err(format!("terreno: versión {version} no soportada"));
        }
        let (nx, ny) = (u32_at(8) as usize, u32_at(12) as usize);
        let (cell, west, south, home_h) = (f32_at(16), f32_at(20), f32_at(24), f32_at(28));
        if !(2..=MAX_SIDE).contains(&nx) || !(2..=MAX_SIDE).contains(&ny) {
            return Err(format!("terreno: rejilla {nx}×{ny} fuera de rango"));
        }
        if !(cell.is_finite() && cell > 0.0) || ![west, south, home_h].iter().all(|v| v.is_finite())
        {
            return Err("terreno: cabecera con valores no válidos".into());
        }
        let body = &terrain[HEADER..];
        if body.len() != nx * ny * 2 {
            return Err(format!(
                "terreno: {} bytes de alturas, se esperaban {}",
                body.len(),
                nx * ny * 2
            ));
        }
        let heights: Vec<f32> = body
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| f32::from(i16::from_le_bytes(*b)) / 10.0)
            .collect();
        let mut max_slope: f64 = 0.0;
        for j in 0..ny {
            for i in 0..nx {
                let h = heights[j * nx + i];
                if i + 1 < nx {
                    max_slope = max_slope.max(f64::from((heights[j * nx + i + 1] - h).abs()));
                }
                if j + 1 < ny {
                    max_slope = max_slope.max(f64::from((heights[(j + 1) * nx + i] - h).abs()));
                }
            }
        }
        let mut world = Self {
            landscape: Landscape::Encinar,
            surface: Vec::new(),
            peaks: Vec::new(),
            elevation: OnceLock::new(),
            nx,
            ny,
            cell: f64::from(cell),
            west: f64::from(west),
            south: f64::from(south),
            home_h: f64::from(home_h),
            heights,
            max_slope: max_slope / f64::from(cell),
            trees: Vec::new(),
            buckets: HashMap::new(),
            max_reach: 0.0,
        };
        let mut trees = Vec::new();
        for (k, &(e, n, height, crown_r)) in HEROES.iter().enumerate() {
            trees.push(world.tree(e, n, height, crown_r, Kind::Encina, k as u8 + 1));
        }
        let mut lines = trees_csv.lines().filter(|l| !l.trim().is_empty());
        if lines.next().map(str::trim) != Some("e_m,n_m,height_m,crown_r_m,kind") {
            return Err("árboles: cabecera e_m,n_m,height_m,crown_r_m,kind ausente".into());
        }
        for (row, line) in lines.enumerate() {
            let f: Vec<&str> = line.split(',').map(str::trim).collect();
            let bad = || format!("árboles: fila {} no válida: {line}", row + 2);
            let [e, n, height, crown_r, kind] = f[..] else {
                return Err(bad());
            };
            let num = |s: &str| s.parse::<f64>().ok().filter(|v| v.is_finite());
            let (Some(e), Some(n), Some(height), Some(crown_r)) =
                (num(e), num(n), num(height), num(crown_r))
            else {
                return Err(bad());
            };
            let kind = match kind {
                "encina" => Kind::Encina,
                "pino" => Kind::Pino,
                "matorral" => Kind::Matorral,
                _ => return Err(bad()),
            };
            if !(0.3..=40.0).contains(&height) || !(0.2..=15.0).contains(&crown_r) {
                return Err(bad());
            }
            let near_hero = HEROES
                .iter()
                .any(|h| (h.0 - e).hypot(h.1 - n) < HERO_CLEAR_M);
            if !near_hero {
                trees.push(world.tree(e, n, height, crown_r, kind, 0));
            }
        }
        world.index(trees);
        Ok(world)
    }

    fn tree(&self, e: f64, n: f64, height: f64, crown_r: f64, kind: Kind, hero: u8) -> Tree {
        // Seed from the position alone: the same tree looks the same on every run.
        let seed = (hash2((e * 10.0) as i64, (n * 10.0) as i64) ^ u32::from(hero)).max(1);
        Tree {
            e,
            n,
            base: self.ground_h(e, n),
            height,
            crown_r,
            kind,
            hero,
            seed,
        }
    }

    fn index(&mut self, trees: Vec<Tree>) {
        self.max_reach = trees
            .iter()
            .map(|t| t.crown_r.max(t.trunk_r()))
            .fold(0.0, f64::max);
        for (i, t) in trees.iter().enumerate() {
            self.buckets
                .entry(bucket(t.e, t.n))
                .or_default()
                .push(i as u32);
        }
        self.trees = trees;
    }

    /// The terrain grid for the GPU: (nx, ny, cell, west, south, heights).
    pub fn grid(&self) -> (usize, usize, f64, f64, f64, &[f32]) {
        (
            self.nx,
            self.ny,
            self.cell,
            self.west,
            self.south,
            &self.heights,
        )
    }

    pub fn landscape(&self) -> Landscape {
        self.landscape
    }
    pub fn surface(&self) -> &[[u8; 4]] {
        &self.surface
    }

    pub fn trees(&self) -> &[Tree] {
        &self.trees
    }

    /// Steepest rise of the ground (m per m): bounds how fast a ray can meet it.
    pub fn max_slope(&self) -> f64 {
        self.max_slope
    }

    /// Lowest and highest ground (m above home).
    pub fn height_range(&self) -> (f64, f64) {
        *self.elevation.get_or_init(|| {
            self.heights.iter().fold((0.0, 0.0), |(lo, hi), &h| {
                (lo.min(f64::from(h)), hi.max(f64::from(h)))
            })
        })
    }

    /// Ground height under (e, n), bilinear; past the edge of the grid, the edge.
    pub fn ground_h(&self, e: f64, n: f64) -> f64 {
        if self.heights.is_empty() {
            return 0.0;
        }
        let x = ((e - self.west) / self.cell).clamp(0.0, (self.nx - 1) as f64);
        let y = ((n - self.south) / self.cell).clamp(0.0, (self.ny - 1) as f64);
        let (i, j) = ((x as usize).min(self.nx - 2), (y as usize).min(self.ny - 2));
        let (fx, fy) = (x - i as f64, y - j as f64);
        let at = |i: usize, j: usize| f64::from(self.heights[j * self.nx + i]);
        let south = at(i, j) + (at(i + 1, j) - at(i, j)) * fx;
        let north = at(i, j + 1) + (at(i + 1, j + 1) - at(i, j + 1)) * fx;
        south + (north - south) * fy
    }

    /// Unit normal of the ground at (e, n).
    pub fn normal(&self, e: f64, n: f64) -> [f64; 3] {
        let d = self.cell.max(0.5);
        let dx = (self.ground_h(e + d, n) - self.ground_h(e - d, n)) / (2.0 * d);
        let dy = (self.ground_h(e, n + d) - self.ground_h(e, n - d)) / (2.0 * d);
        let len = (dx * dx + dy * dy + 1.0).sqrt();
        [-dx / len, -dy / len, 1.0 / len]
    }

    /// Trees whose trunk or crown may come within `r` of (e, n), in list order.
    pub fn trees_near(&self, e: f64, n: f64, r: f64) -> impl Iterator<Item = &Tree> {
        let reach = r + self.max_reach;
        let (i0, j0) = bucket(e - reach, n - reach);
        let (i1, j1) = bucket(e + reach, n + reach);
        let mut ids: Vec<u32> = (i0..=i1)
            .flat_map(|i| (j0..=j1).map(move |j| (i, j)))
            .filter_map(|k| self.buckets.get(&k))
            .flatten()
            .copied()
            .collect();
        ids.sort_unstable();
        ids.into_iter().map(|i| &self.trees[i as usize])
    }

    /// A sphere of `radius` at `pos` against trunks (cylinders) and crowns (ellipsoids):
    /// how to move it out of all of them, in list order, so the result is deterministic.
    pub fn collide(&self, pos: [f64; 3], radius: f64) -> Option<Hit> {
        self.tree_contact(pos, radius).map(|(hit, _)| hit)
    }

    pub(crate) fn tree_contact(&self, pos: [f64; 3], radius: f64) -> Option<(Hit, TreePart)> {
        let mut p = pos;
        let mut surface = None;
        for t in self.trees_near(pos[0], pos[1], radius + 0.5) {
            if let Some((push, normal, part)) = push_out(t, p, radius) {
                p = [p[0] + push[0], p[1] + push[1], p[2] + push[2]];
                surface = Some((normal, part));
            }
        }
        surface.map(|(normal, part)| {
            (
                Hit {
                    push: [p[0] - pos[0], p[1] - pos[1], p[2] - pos[2]],
                    normal,
                },
                part,
            )
        })
    }
}

/// How far to move a sphere out of one tree, and the normal there.
fn push_out(t: &Tree, p: [f64; 3], radius: f64) -> Option<([f64; 3], [f64; 3], TreePart)> {
    // Resolve trunk and crown in sequence so a sphere overlapping both is
    // pushed clear of both, not left inside the second shape.
    let (cz, rz) = t.crown();
    let top = t.base + cz;
    let mut total = [0.0; 3];
    let mut normal = None;
    let (dx, dy) = (p[0] - t.e, p[1] - t.n);
    let flat = dx.hypot(dy);
    let reach = t.trunk_r() + radius;
    if t.trunk_r() > 0.0 && flat < reach && p[2] >= t.base - radius && p[2] <= top {
        let (ux, uy) = if flat > 1e-9 {
            (dx / flat, dy / flat)
        } else {
            (1.0, 0.0) // dead centre: out to the east, always the same way
        };
        let d = reach - flat;
        total = [ux * d, uy * d, 0.0];
        normal = Some(([ux, uy, 0.0], TreePart::Trunk));
    }
    let cur = [p[0] + total[0], p[1] + total[1], p[2] + total[2]];
    let (cdx, cdy) = (cur[0] - t.e, cur[1] - t.n);
    let (a, b) = (t.crown_r + radius, rz + radius);
    let dz = cur[2] - top;
    let q = ((cdx / a).powi(2) + (cdy / a).powi(2) + (dz / b).powi(2)).sqrt();
    if q < 1.0 {
        let (push, n) = if q < 1e-9 {
            ([0.0, 0.0, b], [0.0, 0.0, 1.0])
        } else {
            let k = 1.0 / q - 1.0;
            let g = [cdx / (a * a), cdy / (a * a), dz / (b * b)];
            let len = (g[0] * g[0] + g[1] * g[1] + g[2] * g[2]).sqrt();
            (
                [cdx * k, cdy * k, dz * k],
                [g[0] / len, g[1] / len, g[2] / len],
            )
        };
        for k in 0..3 {
            total[k] += push[k];
        }
        normal = Some((n, TreePart::Foliage));
    }
    normal.map(|(n, part)| (total, n, part))
}

fn bucket(e: f64, n: f64) -> (i64, i64) {
    ((e / BUCKET_M).floor() as i64, (n / BUCKET_M).floor() as i64)
}

fn hash2(i: i64, j: i64) -> u32 {
    let mut h = (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (j as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    h ^= h >> 29;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 32;
    h as u32
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A terrain file: `f(e, n)` in metres, sampled every `cell` metres over ±`half`.
    pub(crate) fn terrain(half: f64, cell: f64, f: impl Fn(f64, f64) -> f64) -> Vec<u8> {
        let n = (2.0 * half / cell) as u32 + 1;
        let mut b = MAGIC.to_vec();
        for v in [1, n, n] {
            b.extend(v.to_le_bytes());
        }
        for v in [cell as f32, -half as f32, -half as f32, 650.0] {
            b.extend(v.to_le_bytes());
        }
        for j in 0..n {
            for i in 0..n {
                let (e, nn) = (-half + f64::from(i) * cell, -half + f64::from(j) * cell);
                b.extend(((f(e, nn) * 10.0).round() as i16).to_le_bytes());
            }
        }
        b
    }

    const HEAD: &str = "e_m,n_m,height_m,crown_r_m,kind\n";

    /// Flat ground and only the hero oaks.
    pub(crate) fn heroes_only() -> World {
        World::parse(&terrain(100.0, 5.0, |_, _| 0.0), HEAD).unwrap()
    }

    #[test]
    fn the_bundled_world_loads_with_home_on_the_ground_and_the_heroes_first() {
        let w = World::parse(TERRAIN, TREES).expect("bundled world");
        assert!(w.ground_h(0.0, 0.0).abs() < 1.0, "{}", w.ground_h(0.0, 0.0));
        assert!(w.home_h > 0.0);
        assert_eq!(w.trees()[0].hero, 1);
        assert_eq!(w.trees()[1].hero, 2);
        assert!(w.trees().len() > 2, "the bundled trees are there");
        let (nx, ny, cell, west, south, h) = w.grid();
        assert_eq!(h.len(), nx * ny);
        assert!(west < 0.0 && south < 0.0 && cell > 0.0);
        assert!(west + (nx - 1) as f64 * cell > 0.0 && south + (ny - 1) as f64 * cell > 0.0);
        // Every bundled tree stands on the ground that is under it.
        for t in w.trees() {
            assert!((t.base - w.ground_h(t.e, t.n)).abs() < 1e-9);
        }
    }

    #[test]
    fn the_terrain_format_is_checked() {
        let good = terrain(50.0, 10.0, |e, _| e / 10.0);
        assert!(World::parse(&good, HEAD).is_ok());
        let mut bad = good.clone();
        bad[0] = b'X';
        assert!(World::parse(&bad, HEAD).err().unwrap().contains("CMTR"));
        let mut bad = good.clone();
        bad[4] = 2;
        assert!(World::parse(&bad, HEAD).err().unwrap().contains("versión"));
        let short = &good[..good.len() - 2];
        assert!(World::parse(short, HEAD).err().unwrap().contains("bytes"));
        let mut bad = good.clone();
        bad[16..20].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(World::parse(&bad, HEAD).is_err());
        let mut bad = good.clone();
        bad[8..12].copy_from_slice(&100_000u32.to_le_bytes());
        assert!(World::parse(&bad, HEAD).err().unwrap().contains("rango"));
        assert!(World::parse(&good, "e,n\n")
            .err()
            .unwrap()
            .contains("cabecera"));
        for row in [
            "1,2,3",
            "1,2,6,3,roble",
            "1,x,6,3,pino",
            "1,2,90,3,pino",
            "1,2,NaN,3,pino",
        ] {
            assert!(
                World::parse(&good, &format!("{HEAD}{row}\n")).is_err(),
                "{row}"
            );
        }
    }

    #[test]
    fn ground_is_bilinear_and_holds_the_edge_beyond_the_grid() {
        // Heights in decimetres: 0.1 m steps survive exactly.
        let w = World::parse(&terrain(50.0, 10.0, |e, n| e / 10.0 + n / 5.0), HEAD).unwrap();
        assert!((w.ground_h(0.0, 0.0)).abs() < 1e-6);
        assert!((w.ground_h(5.0, 0.0) - 0.5).abs() < 1e-6, "between samples");
        assert!((w.ground_h(-23.0, 17.0) - (-2.3 + 3.4)).abs() < 1e-4);
        assert!((w.ground_h(500.0, 0.0) - 5.0).abs() < 1e-6, "east edge");
        assert!((w.ground_h(0.0, -500.0) + 10.0).abs() < 1e-6, "south edge");
        assert!((w.max_slope() - 0.2).abs() < 1e-6, "{}", w.max_slope());
        let n = w.normal(0.0, 0.0);
        assert!(
            n[0] < 0.0 && n[1] < 0.0 && n[2] > 0.9,
            "faces down the slope: {n:?}"
        );
        assert_eq!(World::flat().ground_h(123.0, -4.0), 0.0);
    }

    #[test]
    fn bundled_trees_on_a_hero_oak_give_way_to_it() {
        let flat = terrain(100.0, 5.0, |_, _| 0.0);
        let csv = format!("{HEAD}-11,12,6,3,encina\n-5.5,11,6,3,encina\n20,20,2,1,matorral\n");
        let w = World::parse(&flat, &csv).unwrap();
        let kept: Vec<_> = w
            .trees()
            .iter()
            .filter(|t| t.hero == 0)
            .map(|t| t.e)
            .collect();
        assert_eq!(
            kept,
            [-5.5, 20.0],
            "the one within 4 m of hero 1 is dropped"
        );
    }

    #[test]
    fn a_sphere_is_pushed_out_of_trunks_and_crowns() {
        let w = heroes_only();
        let hero = w.trees()[0];
        let r = 0.15;
        // At trunk height, just inside the trunk on its east side: pushed east.
        let p = [hero.e + hero.trunk_r(), hero.n, 1.5];
        let hit = w.collide(p, r).expect("touches the trunk");
        assert!(hit.push[0] > 0.0 && hit.push[1].abs() < 1e-9 && hit.push[2] == 0.0);
        let out = [p[0] + hit.push[0], p[1], p[2]];
        assert!((out[0] - hero.e - hero.trunk_r() - r).abs() < 1e-9);
        assert!(w.collide(out, r - 1e-9).is_none(), "out means out");
        // Inside the crown, above its centre: pushed up and out of the ellipsoid.
        let (cz, rz) = hero.crown();
        let p = [hero.e + 1.0, hero.n, hero.base + cz + rz * 0.5];
        let hit = w.collide(p, r).expect("in the crown");
        assert!(hit.push[2] > 0.0 && hit.normal[2] > 0.0);
        let q = [p[0] + hit.push[0], p[1] + hit.push[1], p[2] + hit.push[2]];
        assert!(w.collide(q, r - 1e-6).is_none());
        // In the open, and under the crown beside the trunk: nothing.
        assert!(w.collide([0.0, 0.0, 3.0], r).is_none());
        assert!(
            w.collide([hero.e + 1.2, hero.n, 0.8], r).is_none(),
            "room under the crown"
        );
    }

    #[test]
    fn collision_is_deterministic() {
        let w = World::bundled();
        let fresh = World::parse(TERRAIN, TREES).unwrap();
        let mut a = Vec::new();
        let mut b = Vec::new();
        for k in 0..400 {
            let p = [
                f64::from(k % 20) * 2.3 - 30.0,
                f64::from(k / 20) * 1.7 - 5.0,
                0.5 + f64::from(k % 7),
            ];
            a.push(w.collide(p, 0.15));
            b.push(fresh.collide(p, 0.15));
        }
        assert_eq!(a, b);
        assert!(a.iter().any(Option::is_some), "the samples do touch trees");
    }
}
