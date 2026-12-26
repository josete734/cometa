//! Real ground under the demo drone: IGN's PNOA orthophoto (CC BY 4.0 scne.es)
//! around the demo home, one mosaic per zoom level, built by
//! `scripts/build-demo-ortho.py`. The simulator's camera paints it on the ground.

use std::f64::consts::PI;
use std::sync::{Arc, Mutex, Weak};

use crate::demo_sim::{mix, M_PER_DEG};

/// Web Mercator tiles (256 px) of each mosaic, finest first: zoom, first column,
/// first row and the JPEG. `scripts/build-demo-ortho.py` prints the numbers.
static LEVELS: [(u8, u32, u32, &[u8]); 3] = [
    (
        19,
        256_840,
        197_289,
        include_bytes!("../assets/demo-ortho-z19.jpg"),
    ),
    (
        17,
        64_208,
        49_320,
        include_bytes!("../assets/demo-ortho-z17.jpg"),
    ),
    (
        15,
        16_049,
        12_327,
        include_bytes!("../assets/demo-ortho-z15.jpg"),
    ),
];
/// z19 orthophoto with crowns and cast shadows under 3D trees cleaned out, built by
/// `scripts/build-demo-world.py` for the GPU L0 terrain ring (no painted crowns or
/// double shadows under the 3D trees).
static GPU_Z19_CLEAN: &[u8] = include_bytes!("../assets/demo-ortho-z19-clean.jpg");
/// Photo pixels over which a mosaic fades into the next one at its edge.
const FADE_PX: f64 = 48.0;

struct Mip {
    w: usize,
    h: usize,
    px: Vec<[u8; 3]>,
}

impl Mip {
    fn bilinear(&self, x: f64, y: f64) -> [f64; 3] {
        let x = (x - 0.5).clamp(0.0, (self.w - 1) as f64);
        let y = (y - 0.5).clamp(0.0, (self.h - 1) as f64);
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let (fx, fy) = (x - x0 as f64, y - y0 as f64);
        let at = |i: usize, j: usize| self.px[j * self.w + i].map(f64::from);
        let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
        std::array::from_fn(|k| {
            let top = a[k] + (b[k] - a[k]) * fx;
            let bottom = c[k] + (d[k] - c[k]) * fx;
            top + (bottom - top) * fy
        })
    }

    /// Half the size, each pixel the mean of four.
    fn half(&self) -> Self {
        let (w, h) = (self.w / 2, self.h / 2);
        let mut px = Vec::with_capacity(w * h);
        for rows in self.px.chunks_exact(2 * self.w) {
            let (top, bottom) = rows.split_at(self.w);
            for (a, b) in top.as_chunks::<2>().0.iter().zip(bottom.as_chunks::<2>().0) {
                px.push(std::array::from_fn(|k| {
                    let sum = u16::from(a[0][k])
                        + u16::from(a[1][k])
                        + u16::from(b[0][k])
                        + u16::from(b[1][k]);
                    ((sum + 2) / 4) as u8
                }));
            }
        }
        Self { w, h, px }
    }
}

struct Level {
    zoom: u8,
    col: u32,
    row: u32,
    /// Full size first, then halves while the size stays even.
    mips: Vec<Mip>,
}

impl Level {
    /// Trilinear: `lod` is log2 of photo pixels per screen pixel.
    fn sample(&self, x: f64, y: f64, lod: f64) -> [f64; 3] {
        let lod = lod.clamp(0.0, (self.mips.len() - 1) as f64);
        let l = lod as usize;
        let at = |l: usize| {
            let s = 1.0 / f64::from(1u32 << l);
            self.mips[l].bilinear(x * s, y * s)
        };
        let t = lod - l as f64;
        if t < 0.01 {
            at(l)
        } else {
            mix(at(l), at(l + 1), t)
        }
    }
}

/// Dónde queda una foto embebida, para quien la decodifica.
pub struct GpuMosaic {
    pub width: u32,
    pub height: u32,
    /// Posición de `home` en píxeles de foto desde la esquina NO.
    pub home_px: [f64; 2],
    /// Píxeles de foto por metro alrededor de `home`.
    pub px_per_m: f64,
}

/// Mean colour of the widest photo, in 0..1: the ground beyond it. A test keeps it true.
pub const GPU_MEAN: [f32; 3] = [0.517, 0.503, 0.446];

/// Posición de `home` y escala sobre un mosaico Web Mercator (256 px/tesela).
fn geo_for(zoom: u8, col: u32, row: u32, home: [f64; 2]) -> Geo {
    let [lat, lon] = home;
    let n = 256.0 * f64::from(1u32 << zoom);
    Geo {
        x: (lon + 180.0) / 360.0 * n - 256.0 * f64::from(col),
        y: (1.0 - lat.to_radians().tan().asinh() / PI) / 2.0 * n - 256.0 * f64::from(row),
        // Mercator is conformal: the same scale east and north, near home.
        k: n / (360.0 * M_PER_DEG * lat.to_radians().cos().max(0.01)),
    }
}

/// The photos as they are embedded, finest first. A `static` and not a `const`, and the only
/// `include_bytes!` of each one: every other copy is another 1 MB in the executable.
pub fn jpegs() -> [&'static [u8]; 3] {
    [LEVELS[0].3, LEVELS[1].3, LEVELS[2].3]
}

/// The photos for a renderer that decodes them, finest first. The first one is the clean
/// one (`demo-ortho-z19-clean.jpg`): no crowns painted on the ground, nor double shadows
/// under the 3D trees.
pub fn gpu_jpegs() -> [&'static [u8]; 3] {
    [GPU_Z19_CLEAN, LEVELS[1].3, LEVELS[2].3]
}

/// Tamaño y posición de cada foto de `gpu_jpegs`, sin decodificarlas.
pub fn gpu_mosaics(home: [f64; 2]) -> Option<Vec<GpuMosaic>> {
    let mut out = Vec::with_capacity(LEVELS.len());
    for (&(zoom, col, row, _), jpeg) in LEVELS.iter().zip(gpu_jpegs()) {
        let file = std::io::Cursor::new(jpeg);
        let (width, height) = image::ImageReader::with_format(file, image::ImageFormat::Jpeg)
            .into_dimensions()
            .ok()?;
        let g = geo_for(zoom, col, row, home);
        out.push(GpuMosaic {
            width,
            height,
            home_px: [g.x, g.y],
            px_per_m: g.k,
        });
    }
    let last = out.last()?;
    let inside = (FADE_PX..f64::from(last.width) - FADE_PX).contains(&last.home_px[0])
        && (FADE_PX..f64::from(last.height) - FADE_PX).contains(&last.home_px[1]);
    inside.then_some(out)
}

/// The bundled photo, decoded: about 47 MB, held by the camera feed while it runs.
pub struct Photo {
    levels: Vec<Level>,
    /// Mean colour of the widest mosaic: the ground beyond it.
    mean: [f64; 3],
}

impl Photo {
    pub fn load() -> Option<Self> {
        Self::load_unless(|| false)
    }

    /// Simultaneous CPU views can use the same immutable imagery. Release
    /// the pixels when the last view closes, including on a switch to video.
    pub(crate) fn for_feed(cancelled: impl Fn() -> bool) -> Option<Arc<Self>> {
        static ACTIVE: Mutex<Weak<Photo>> = Mutex::new(Weak::new());
        if cancelled() {
            return None;
        }
        let mut active = crate::sync::lock(&ACTIVE);
        if let Some(photo) = active.upgrade() {
            return Some(photo);
        }
        let photo = Arc::new(Self::load_unless(cancelled)?);
        *active = Arc::downgrade(&photo);
        Some(photo)
    }

    fn load_unless(cancelled: impl Fn() -> bool) -> Option<Self> {
        let levels = LEVELS
            .iter()
            .map(|&(zoom, col, row, jpeg)| {
                if cancelled() {
                    return None;
                }
                let img = image::load_from_memory_with_format(jpeg, image::ImageFormat::Jpeg)
                    .ok()?
                    .into_rgb8();
                let (w, h) = (img.width() as usize, img.height() as usize);
                let px = img.into_raw().as_chunks::<3>().0.to_vec();
                let mut mips = vec![Mip { w, h, px }];
                while let Some(m) = mips
                    .last()
                    .filter(|m| m.w > 8 && m.w % 2 == 0 && m.h % 2 == 0)
                {
                    if cancelled() {
                        return None;
                    }
                    let half = m.half();
                    mips.push(half);
                }
                Some(Level {
                    zoom,
                    col,
                    row,
                    mips,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        let last = levels.last()?.mips.last()?;
        let n = last.px.len() as f64;
        let mean =
            std::array::from_fn(|k| last.px.iter().map(|p| f64::from(p[k])).sum::<f64>() / n);
        Some(Self { levels, mean })
    }

    /// The photo laid around `home` (lat, lon); None when home is off it, and the
    /// simulator keeps its drawn landscape.
    pub(crate) fn around(&self, home: [f64; 2]) -> Option<Placed<'_>> {
        let geo: Vec<Geo> = self
            .levels
            .iter()
            .map(|l| geo_for(l.zoom, l.col, l.row, home))
            .collect();
        let (m, g) = (&self.levels.last()?.mips[0], geo.last()?);
        let inside = (FADE_PX..m.w as f64 - FADE_PX).contains(&g.x)
            && (FADE_PX..m.h as f64 - FADE_PX).contains(&g.y);
        inside.then_some(Placed { photo: self, geo })
    }
}

/// Where home falls on a mosaic (photo pixels) and photo pixels per metre.
struct Geo {
    x: f64,
    y: f64,
    k: f64,
}

pub(crate) struct Placed<'a> {
    photo: &'a Photo,
    geo: Vec<Geo>,
}

impl Placed<'_> {
    /// Ground colour `e`, `n` metres east and north of home, filtered over a screen
    /// pixel that covers `foot` metres of ground.
    pub(crate) fn ground(&self, e: f64, n: f64, foot: f64) -> [f64; 3] {
        self.from(0, e, n, foot)
    }

    /// Metres per pixel of the finest mosaic.
    pub(crate) fn finest_m(&self) -> f64 {
        1.0 / self.geo[0].k
    }

    fn from(&self, first: usize, e: f64, n: f64, foot: f64) -> [f64; 3] {
        let levels = self.photo.levels.iter().zip(&self.geo).enumerate();
        for (i, (level, g)) in levels.skip(first) {
            let (x, y) = (g.x + g.k * e, g.y - g.k * n);
            let m = &level.mips[0];
            let edge = x.min(y).min(m.w as f64 - x).min(m.h as f64 - y);
            if edge <= 0.0 {
                continue;
            }
            let width = foot * g.k;
            // On close passes most footprints fit inside one texel. The
            // trilinear sampler clamps all those negative levels to zero.
            let c = if width <= 1. {
                m.bilinear(x, y)
            } else {
                level.sample(x, y, width.log2())
            };
            return if edge < FADE_PX {
                mix(self.from(i + 1, e, n, foot), c, edge / FADE_PX)
            } else {
                c
            };
        }
        self.photo.mean
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo::HOME;
    use std::sync::OnceLock;

    fn photo() -> &'static Photo {
        static P: OnceLock<Photo> = OnceLock::new();
        P.get_or_init(|| Photo::load().expect("bundled photo"))
    }

    #[test]
    fn exiting_during_photo_startup_skips_the_remaining_levels() {
        let calls = std::cell::Cell::new(0);
        let photo = Photo::load_unless(|| {
            calls.set(calls.get() + 1);
            calls.get() > 1
        });
        assert!(photo.is_none());
        assert_eq!(calls.get(), 2);
        assert!(Photo::for_feed(|| true).is_none());
    }

    #[test]
    fn mipmaps_average_all_four_pixels_with_rounding_and_without_overflow() {
        let original = Mip {
            w: 4,
            h: 2,
            px: vec![
                [255, 0, 0],
                [255, 1, 0],
                [1, 2, 4],
                [3, 5, 6],
                [255, 1, 0],
                [255, 0, 0],
                [5, 8, 8],
                [7, 9, 10],
            ],
        };
        let reduced = original.half();
        assert_eq!((reduced.w, reduced.h), (2, 1));
        assert_eq!(reduced.px, [[255, 1, 0], [4, 6, 7]]);
    }

    #[test]
    fn the_bundled_photo_decodes_with_home_in_the_middle_of_every_mosaic() {
        let p = photo();
        let sizes: Vec<_> = p
            .levels
            .iter()
            .map(|l| (l.mips[0].w, l.mips[0].h))
            .collect();
        assert_eq!(sizes, [(2304, 2304), (1792, 1792), (1792, 1792)]);
        let placed = p.around(HOME).expect("home is on the photo");
        for (l, g) in p.levels.iter().zip(&placed.geo) {
            let w = l.mips[0].w as f64;
            assert!(
                (w * 0.4..w * 0.6).contains(&g.x) && (w * 0.4..w * 0.6).contains(&g.y),
                "zoom {}: home at {:.0}, {:.0}",
                l.zoom,
                g.x,
                g.y
            );
        }
        assert!(
            (0.2..0.3).contains(&placed.finest_m()),
            "{}",
            placed.finest_m()
        );
    }

    #[test]
    fn the_mosaics_line_up_where_they_overlap() {
        // The same patches, blurred to about 35 pixels of the finer mosaic, from each
        // pair of neighbouring mosaics: a wrong tile origin or scale would compare
        // different ground.
        let placed = photo().around(HOME).unwrap();
        let pairs = [
            (
                0,
                8.0,
                [(0.0, 0.0), (-150.0, 90.0), (120.0, -170.0), (200.0, 200.0)],
            ),
            (
                1,
                30.0,
                [(0.0, 0.0), (-500.0, 300.0), (400.0, -600.0), (600.0, 600.0)],
            ),
        ];
        for (i, blur, points) in pairs {
            let (fine, coarse) = (&photo().levels[i], &photo().levels[i + 1]);
            let (gf, gc) = (&placed.geo[i], &placed.geo[i + 1]);
            let mut worst: f64 = 0.0;
            for (e, n) in points {
                let a = fine.sample(gf.x + gf.k * e, gf.y - gf.k * n, (blur * gf.k).log2());
                let b = coarse.sample(gc.x + gc.k * e, gc.y - gc.k * n, (blur * gc.k).log2());
                let diff = (0..3).map(|k| (a[k] - b[k]).abs()).fold(0.0, f64::max);
                worst = worst.max(diff);
            }
            assert!(
                worst < 6.0,
                "zoom {} and {} disagree by {worst:.1} levels",
                fine.zoom,
                coarse.zoom
            );
        }
    }

    #[test]
    fn off_the_photo_the_ground_is_its_mean_and_a_far_home_keeps_the_drawing() {
        let placed = photo().around(HOME).unwrap();
        assert_eq!(placed.ground(50_000.0, -20_000.0, 1.0), photo().mean);
        assert!(photo().around([0.0, 0.0]).is_none());
        assert!(
            photo().around([40.4172, -3.7040]).is_none(),
            "central Madrid is 24 km away"
        );
    }

    fn pixels(jpeg: &[u8]) -> image::RgbImage {
        image::load_from_memory_with_format(jpeg, image::ImageFormat::Jpeg)
            .expect("embedded photo")
            .into_rgb8()
    }

    #[test]
    fn gpu_mosaics_match_photo_levels_and_bounds() {
        let mosaics = gpu_mosaics(HOME).expect("home on gpu mosaics");
        assert_eq!(
            mosaics
                .iter()
                .map(|m| (m.width, m.height))
                .collect::<Vec<_>>(),
            [(2304, 2304), (1792, 1792), (1792, 1792)]
        );
        assert!(mosaics.iter().all(|m| m.px_per_m > 0.0));
        assert!(gpu_mosaics([40.4172, -3.7040]).is_none());

        let widest = pixels(gpu_jpegs()[2]);
        let sum = widest.pixels().fold([0u64; 3], |sum, p| {
            std::array::from_fn(|c| sum[c] + u64::from(p[c]))
        });
        let mean = sum.map(|s| s as f32 / (widest.width() * widest.height()) as f32 / 255.0);
        for (now, known) in mean.iter().zip(GPU_MEAN) {
            assert!((now - known).abs() < 0.002, "GPU_MEAN should be {mean:?}");
        }
    }

    #[test]
    fn gpu_clean_z19_removes_dark_crown_under_hero_oak_and_keeps_clearing() {
        let z19_clean = &gpu_mosaics(HOME).expect("gpu mosaics")[0];
        let clean_img = pixels(gpu_jpegs()[0]);
        let raw_img = pixels(LEVELS[0].3);
        let lum = |rgb: &[u8], w: u32, x: usize, y: usize| -> f64 {
            let i = (y * w as usize + x) * 3;
            0.299 * f64::from(rgb[i])
                + 0.587 * f64::from(rgb[i + 1])
                + 0.114 * f64::from(rgb[i + 2])
        };
        let to_px = |e: f64, n: f64| -> (usize, usize) {
            (
                (z19_clean.home_px[0] + z19_clean.px_per_m * e).round() as usize,
                (z19_clean.home_px[1] - z19_clean.px_per_m * n).round() as usize,
            )
        };
        // Under hero oak 1 (-10, 11): raw has a dark green crown; clean is bright soil.
        let (hx, hy) = to_px(-10.0, 11.0);
        let raw_lum = lum(raw_img.as_raw(), z19_clean.width, hx, hy);
        let clean_lum = lum(clean_img.as_raw(), z19_clean.width, hx, hy);
        assert!(
            clean_lum > raw_lum + 35.0,
            "hero 1 should be brightened from crown ({raw_lum:.1}) to soil ({clean_lum:.1})"
        );
        // At HOME clearing (0, 0): unchanged except JPEG re-encoding tolerance.
        let (cx, cy) = to_px(0.0, 0.0);
        let raw_c = lum(raw_img.as_raw(), z19_clean.width, cx, cy);
        let clean_c = lum(clean_img.as_raw(), z19_clean.width, cx, cy);
        assert!(
            (raw_c - clean_c).abs() < 6.0,
            "clearing should stay intact ({raw_c:.1} vs {clean_c:.1})"
        );
    }
}
