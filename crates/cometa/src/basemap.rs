//! What the maps of the page are drawn from.
//!
//! MapLibre draws them and this answers its addresses with what is on this
//! computer: street tiles, aerial and topographic sheets cut into tiles,
//! heights, and the outline of the world. Looking at a map never uses the
//! network, and nothing here runs on the app's thread.

use crate::app::CometaApp;
use crate::bridge::{slice, Loan, Zone};
use crate::map_studio::bundled;
use crate::minimap::maps_revision;
use cometa_core::atlas::dem::{self, DemStore};
use cometa_core::atlas::packs::{self, Area, Pack, WORLD};
use cometa_core::atlas::{self, cartography, surfaces, Layer, Point, Sheet};
use cometa_core::demo::HOME;
use cometa_core::demo_world;
use cometa_core::sync::lock;
use image::{ExtendedColorType, ImageEncoder as _, RgbImage, Rgba, RgbaImage};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Pixels of a photo tile. The page shows it at half the size, so that it
/// stays sharp on a screen with twice the density.
const PHOTO_PX: u32 = 512;
const HEIGHT_PX: u32 = dem::TILE_PX;
const DEEPEST: u8 = 21;
/// Between them the height grids are finer than the screen or too coarse to tell.
const HEIGHT_ZOOM: (u8, u8) = (8, 14);
/// Open pictures: one 8K sheet and what surrounds it.
const OPEN_BYTES: usize = 320 << 20;
/// They are too large to keep once nobody looks at a map.
const OPEN_FOR: Duration = Duration::from_secs(60);
/// Addresses of the photo layers and the sheets that belong to each one.
const PHOTOS: [(&str, &[Layer]); 3] = [
    ("aerial", &[Layer::Aerial, Layer::Satellite]),
    ("topo", &[Layer::Topo]),
    ("forest", &[Layer::Forest]),
];

pub(crate) const ZONE: Zone = Zone {
    open: |app| {
        app.host.lend("world", |name, _| bundled::lend(name));
        let shelf = Arc::clone(&app.basemap);
        app.host
            .lend("tiles", move |address, _| shelf.lend(address));
    },
    slices: &[
        slice("basemap", 250, basemap),
        slice("spots", 200, crate::minimap::spots),
    ],
    command: |_, _, _| Ok(None),
    #[cfg(test)]
    scenes: tests::scenes,
};

/// What there is to draw. Null until the folder has been read for the first time.
fn basemap(app: &mut CometaApp) -> Value {
    let files = app.basemap.files();
    let Some(revision) = files.revision else {
        return Value::Null;
    };
    let photos = |kind: usize| {
        let deepest = files.photos[kind].iter().map(Photo::zoom).max();
        let areas = files.photos[kind].iter().map(Photo::area);
        let credit = PHOTOS[kind].1[0].credit();
        if PHOTOS[kind].0 == "aerial" {
            let saved = files.photos[kind]
                .iter()
                .any(|p| matches!(p.from, Ink::Sheet(_)));
            return ground(
                areas,
                deepest,
                &with_saved(demo_world::PHOTO_CREDIT, saved, credit),
            );
        }
        ground(areas, deepest, credit)
    };
    let streets = files.streets.iter().flat_map(|pack| &pack.selection.areas);
    let heights = files.heights.iter().map(|grid| grid.area);
    let saved = files.heights.iter().any(|grid| grid.archive.is_some());
    let relief = with_saved(demo_world::CREDIT, saved, dem::CREDIT);
    json!({
        "revision": revision,
        "streets": ground(
            streets.copied(),
            files.streets.iter().map(|pack| pack.selection.zoom).max(),
            packs::ATTRIBUTION,
        ),
        "heights": ground(heights, Some(HEIGHT_ZOOM.1), &relief),
        "aerial": photos(0),
        "topo": photos(1),
        "forest": photos(2),
    })
}

/// El Encinar is always present. Its dates belong only to the bundled data.
fn with_saved(included: &str, saved: bool, source: &str) -> String {
    if saved {
        format!("El Encinar ({included}) · {source}")
    } else {
        included.to_owned()
    }
}

/// One layer for the page: its deepest zoom, the box around all of it in
/// degrees and who made it. Null when this computer has none.
fn ground(areas: impl Iterator<Item = Area>, deepest: Option<u8>, credit: &str) -> Value {
    let all = areas.reduce(|Area([w, s, e, n]), Area([w2, s2, e2, n2])| {
        Area([w.min(w2), s.min(s2), e.max(e2), n.max(n2)])
    });
    let (Some(Area([w, s, e, n])), Some(deepest)) = (all, deepest) else {
        return Value::Null;
    };
    let [south, west] = atlas::unproject([w, s]);
    let [north, east] = atlas::unproject([e, n]);
    json!({ "deepest": deepest, "bounds": [west, south, east, north], "credit": credit })
}

/// The ground of the simulator, whose heights travel in the app.
fn scene() -> Area {
    let [x, y] = atlas::project(HOME);
    // ±600 m on the ground, stretched as the projection does at this latitude.
    let side = 1200. / HOME[0].to_radians().cos();
    Area::from_view([x, y], side, side)
}

/// A one-off index for a local camera tour. Keep the individual sheets: the
/// bounding box of two distant downloads includes all the empty space between.
/// The UI never needs the filenames. No reading tiles on the application loop.
pub(crate) fn flyby_coverage(app: &CometaApp) -> Value {
    let files = app.basemap.files();
    let bounds = |Area([w, s, e, n]): Area| {
        let [south, west] = atlas::unproject([w, s]);
        let [north, east] = atlas::unproject([e, n]);
        [west, south, east, north]
    };
    let streets = |zoom| {
        files
            .streets
            .iter()
            .filter(|pack| pack.selection.zoom >= zoom)
            .flat_map(|pack| pack.selection.areas.iter().copied())
            .map(bounds)
            .collect::<Vec<_>>()
    };
    json!({
        "revision": files.revision,
        "saver": app.settings.performance == cometa_core::settings::Performance::Saver,
        "mode": if app.settings.mode == 1 { 1 } else { 2 },
        "aerial": files.photos[0].iter().map(|p| bounds(p.area())).collect::<Vec<_>>(),
        "canopy": files.photos[0].iter().filter(|p| p.zoom() >= 17)
            .map(|p| bounds(p.area())).collect::<Vec<_>>(),
        "surfaces": files.surfaces.iter().map(|s| bounds(s.area)).collect::<Vec<_>>(),
        "relief": files.heights.iter().filter(|grid| grid.archive.is_some()).map(|grid| bounds(grid.area)).collect::<Vec<_>>(),
        "example": bounds(scene()),
        // A tour can be hundreds of kilometres away from the included scene.
        // Keep its survey dates with the sheets they actually describe.
        "origins": {
            "bundled": files.photos[0].iter().enumerate()
                .filter_map(|(i, p)| matches!(p.from, Ink::Bundled(_)).then_some(i))
                .collect::<Vec<_>>(),
            "examplePhoto": demo_world::PHOTO_CREDIT,
            "exampleTerrain": demo_world::CREDIT,
            "photo": Layer::Aerial.credit(),
            "terrain": dem::CREDIT,
            "surface": "PNOA-LiDAR · IGN / CNIG · CC BY 4.0 scne.es",
        },
        "streets": streets(12),
        // Protomaps merges adjacent footprints below z15.
        "buildings": streets(15),
    })
}

/// A square picture of the ground, north up.
struct Photo {
    name: String,
    corner: Point,
    span: f64,
    width: u32,
    from: Ink,
}

enum Ink {
    Bundled(&'static [u8]),
    Sheet(Box<Sheet>),
}

impl Photo {
    fn area(&self) -> Area {
        let [west, north] = self.corner;
        Area([west, north - self.span, west + self.span, north])
    }

    /// The zoom at which a pixel of the tile is not larger than one of the photo.
    fn zoom(&self) -> u8 {
        let pixels = WORLD / self.span * f64::from(self.width) / f64::from(PHOTO_PX);
        pixels.log2().ceil().clamp(4., f64::from(DEEPEST)) as u8
    }

    fn open(&self, dir: &Path) -> Option<RgbImage> {
        match &self.from {
            Ink::Bundled(jpeg) => image::load_from_memory(jpeg).ok().map(|i| i.into_rgb8()),
            Ink::Sheet(sheet) => sheet.cached(dir).ok(),
        }
    }
}

/// A grid of heights: an archive of the user, or the ground of the simulator.
struct Heights {
    archive: Option<PathBuf>,
    area: Area,
    /// The average, to which the drawing settles where there is no data.
    level: f64,
}

/// Where the heights of a grid are read from.
enum Source {
    Archive(Box<DemStore>),
    Bundled,
}

impl Source {
    fn height(&mut self, at: Point) -> Option<f64> {
        let [lat, lon] = atlas::unproject(at);
        match self {
            Self::Archive(store) => store.sample_elevation(lat, lon),
            Self::Bundled => bundled::elevation([lat, lon]),
        }
    }
}

impl Heights {
    fn new(archive: Option<PathBuf>, area: Area, mut from: Source) -> Self {
        let Area([w, s, e, n]) = area;
        let inside = (1..10).flat_map(|i| (1..10).map(move |j| (f64::from(i), f64::from(j))));
        let known: Vec<_> = inside
            .filter_map(|(i, j)| from.height([w + (e - w) * i / 10., s + (n - s) * j / 10.]))
            .collect();
        Self {
            archive,
            area,
            level: known.iter().sum::<f64>() / known.len().max(1) as f64,
        }
    }

    fn open(&self) -> Option<Source> {
        match &self.archive {
            Some(path) => Some(Source::Archive(Box::new(DemStore::open(path).ok()?))),
            None => Some(Source::Bundled),
        }
    }

    /// How far beyond its edge the ground settles, in projected metres.
    fn rim(&self) -> f64 {
        (self.area.0[2] - self.area.0[0]) / 8.
    }

    /// The closest point with data, and how far it is.
    fn closest(&self, [x, y]: Point) -> (Point, f64) {
        let Area([w, s, e, n]) = self.area;
        // The last pixel has no neighbour to be read between.
        let last = (e - w) / 500.;
        let near = [x.clamp(w + last, e - last), y.clamp(s + last, n - last)];
        (near, (x - near[0]).hypot(y - near[1]))
    }
}

/// The maps folder as it was at one revision. Photos and archives, finest first.
#[derive(Default)]
struct Files {
    revision: Option<u64>,
    streets: Vec<Pack>,
    heights: Vec<Heights>,
    photos: [Vec<Photo>; 3],
    // Normalised heights are deliberately separate from the bare terrain.
    // Only the two rehearsal sources and the rehearsal index can use them.
    surfaces: Vec<surfaces::Entry>,
    surface_cache: Mutex<SurfaceCache>,
}

#[derive(Default)]
struct SurfaceCache {
    grids: VecDeque<(usize, Arc<surfaces::Grid>)>,
    roofs: VecDeque<(Tile, Vec<u8>)>,
}

// Charge a minimum for each open sheet, including tiny or sparse ones.
fn grid_cost(entry: &surfaces::Entry) -> usize {
    entry.cells.max(32 * 1024)
}

// Keep up to 8 MiB of decompressed heights between requests. A mosaic
// of small sheets should fit in the same space as a few large sheets.
fn cached_sheets<'a>(sheets: impl Iterator<Item = &'a surfaces::Entry>) -> usize {
    let mut total = 0;
    sheets
        .take_while(|sheet| {
            total += grid_cost(sheet);
            total <= 4 * 1024 * 1024
        })
        .count()
}

impl Files {
    fn read(dir: &Path, revision: u64) -> Self {
        let mut heights: Vec<_> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                let name = path.file_name().and_then(|name| name.to_str());
                name.is_some_and(|name| name.starts_with("dem-") && name.ends_with(".pmtiles"))
            })
            .filter_map(|path| Some((DemStore::open(&path).ok()?, path)))
            .collect();
        heights.sort_by_key(|(store, _)| std::cmp::Reverse(store.zoom()));
        let heights = heights.into_iter().map(|(store, path)| {
            let area = store.area();
            Heights::new(Some(path), area, Source::Archive(Box::new(store)))
        });
        let sheets = atlas::list(dir);
        Self {
            revision: Some(revision),
            streets: packs::list(dir),
            surfaces: surfaces::list(dir),
            surface_cache: Mutex::default(),
            heights: heights
                .chain([Heights::new(None, scene(), Source::Bundled)])
                .collect(),
            photos: PHOTOS.map(|(kind, layers)| {
                let bundled = bundled::photos().into_iter().filter(|_| kind == "aerial");
                let bundled = bundled.map(|(name, corner, span, jpeg)| Photo {
                    name: name.into(),
                    corner,
                    span,
                    width: 256 * if span < 1000. { 9 } else { 7 },
                    from: Ink::Bundled(jpeg),
                });
                let mine = sheets.iter().filter(|sheet| layers.contains(&sheet.layer));
                let mine = mine.map(|sheet| Photo {
                    name: sheet.export_stem(),
                    corner: [
                        sheet.center[0] - sheet.span / 2.,
                        sheet.center[1] + sheet.span / 2.,
                    ],
                    span: sheet.span,
                    width: sheet.width,
                    from: Ink::Sheet(Box::new(sheet.clone())),
                });
                let mut all: Vec<_> = mine.chain(bundled).collect();
                let metres = |photo: &Photo| photo.span / f64::from(photo.width);
                all.sort_by(|a, b| metres(a).total_cmp(&metres(b)));
                all
            }),
        }
    }
}

/// A photo in memory, reduced by halves as far as some tile needed it.
struct Open {
    name: String,
    halvings: u32,
    image: Arc<RgbImage>,
    used: Instant,
}

/// One square of the map.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Tile {
    z: u8,
    x: u32,
    y: u32,
}

impl Tile {
    /// `z/x/y`, as MapLibre asks for it.
    fn read(address: &str) -> Option<Self> {
        let mut parts = address.split('/').map(str::parse::<u32>);
        let mut next = || parts.next()?.ok();
        let (z, x, y) = (next()?, next()?, next()?);
        let inside = z <= u32::from(DEEPEST) && x < 1 << z && y < 1 << z;
        (inside && parts.next().is_none()).then_some(Self { z: z as u8, x, y })
    }

    fn side(self) -> f64 {
        WORLD / f64::from(1u32 << self.z)
    }

    /// North-west corner in projected metres.
    fn corner(self) -> Point {
        [
            f64::from(self.x) * self.side() - WORLD / 2.,
            WORLD / 2. - f64::from(self.y) * self.side(),
        ]
    }

    fn area(self) -> Area {
        let [west, north] = self.corner();
        Area([west, north - self.side(), west + self.side(), north])
    }

    fn survey_area(self) -> Area {
        let area = self.area();
        if self.z != 15 {
            return area;
        }
        // The z15 vector tiles repeat 1/64 of the adjacent tile. Both
        // copies of an outline need the same survey on either side.
        let pad = self.side() / 64.;
        let [w, s, e, n] = area.0;
        Area([w - pad, s - pad, e + pad, n + pad])
    }
}

impl Files {
    // The projected square of a z15 tile can touch several saved areas.
    // Prefer recent downloads in overlaps, and bound work even when someone
    // has repeatedly saved almost the same area. Each revision has its own cache.
    fn surveys(&self, tile: Tile) -> impl Iterator<Item = (usize, &surfaces::Entry)> {
        let area = tile.survey_area();
        // A mosaic of 250 m squares can cross more than 16 sheets. Budget
        // the expanded samples (16 MiB) and charge even a tiny file for
        // the cost of opening it. The compressed file size is not a bound.
        let mut remaining = 8 * 1024 * 1024usize;
        self.surfaces
            .iter()
            .enumerate()
            .filter(move |(_, s)| s.area.overlaps(area))
            .take_while(move |(_, s)| {
                let Some(left) = remaining.checked_sub(grid_cost(s)) else {
                    return false;
                };
                remaining = left;
                true
            })
    }

    fn near(&self, tile: Tile) -> Vec<Arc<surfaces::Grid>> {
        let mut nearby = Vec::new();
        for (index, entry) in self.surveys(tile) {
            let mut cache = lock(&self.surface_cache);
            let found = cache
                .grids
                .iter()
                .position(|(id, _)| *id == index)
                .and_then(|i| cache.grids.remove(i))
                .map(|(_, grid)| grid);
            let Some(grid) = found.or_else(|| entry.open().map(Arc::new)) else {
                continue;
            };
            nearby.push(Arc::clone(&grid));
            cache.grids.push_front((index, grid));
            let keep = cached_sheets(cache.grids.iter().map(|(i, _)| &self.surfaces[*i]));
            cache.grids.truncate(keep);
        }
        nearby
    }

    fn roofs(&self, tile: Tile, raw: Vec<u8>) -> Vec<u8> {
        if self.surfaces.is_empty() {
            return raw;
        }
        if let Some((_, roof)) = lock(&self.surface_cache)
            .roofs
            .iter()
            .find(|(t, _)| *t == tile)
        {
            return roof.clone();
        }
        let grids = self.near(tile);
        if grids.is_empty() {
            return raw;
        }
        let Some(roof) = atlas::footprints::roofs(&raw, tile.x, tile.y, |xy| {
            grids.iter().find_map(|s| s.building(xy))
        }) else {
            return raw;
        };
        // The second consumer usually arrives immediately after the first.
        // Keep only small results so a large city cannot pin whole archives.
        if roof.len() <= 1 << 20 {
            let mut cache = lock(&self.surface_cache);
            if !cache.roofs.iter().any(|(t, _)| *t == tile) {
                cache.roofs.push_front((tile, roof.clone()));
                cache.roofs.truncate(8);
            }
        }
        roof
    }

    /// One byte per sample, north to south. A zero leaves the decorative
    /// crown alone. There is deliberately no flight-height API for these.
    fn crowns(&self, tile: Tile) -> Vec<u8> {
        const SIDE: usize = 128;
        let mut pixels = vec![0; SIDE * SIDE];
        let grids = self.near(tile);
        if !grids.is_empty() {
            let step = tile.side() / SIDE as f64;
            let [west, north] = tile.corner();
            for (i, dst) in pixels.iter_mut().enumerate() {
                let x = west + (i % SIDE) as f64 * step + step * 0.5;
                let y = north - (i / SIDE) as f64 * step - step * 0.5;
                if let Some(height) = grids.iter().find_map(|grid| grid.vegetation([x, y])) {
                    *dst = (height * 10.).round().clamp(0., 250.) as u8;
                }
            }
        }
        pixels
    }
}

/// The maps folder, shared by the app and the threads that serve the page.
pub(crate) struct Shelf {
    dir: PathBuf,
    files: Mutex<Arc<Files>>,
    reading: AtomicBool,
    open: Mutex<Vec<Open>>,
}

impl Shelf {
    pub(crate) fn new(dir: PathBuf) -> Arc<Self> {
        Arc::new(Self {
            dir,
            files: Mutex::default(),
            reading: AtomicBool::new(false),
            open: Mutex::default(),
        })
    }

    /// The last known state of the folder. A change is read on another thread.
    fn files(self: &Arc<Self>) -> Arc<Files> {
        let files = Arc::clone(&lock(&self.files));
        let now = maps_revision();
        if files.revision != Some(now) && !self.reading.swap(true, Ordering::AcqRel) {
            let shelf = Arc::clone(self);
            std::thread::spawn(move || {
                let fresh = Files::read(&shelf.dir, now);
                *lock(&shelf.files) = Arc::new(fresh);
                shelf.reading.store(false, Ordering::Release);
            });
        }
        files
    }

    /// Answers `tiles/world` and `tiles/<layer>/<revision>/<z>/<x>/<y>`. The
    /// revision only makes the page ask again after a change.
    pub(crate) fn lend(self: &Arc<Self>, address: &str) -> Option<Loan> {
        if address == "world" {
            let outline = cartography::outline();
            return Some(Loan::Bytes("application/geo+json", outline.into()));
        }
        let (layer, rest) = address.split_once('/')?;
        let (revision, address) = rest.split_once('/')?;
        let tile = Tile::read(address)?;
        let files = Arc::clone(&lock(&self.files));
        let (mime, body) = match layer {
            "streets" | "roofs" | "footprints" | "structures" => {
                // Only the detailed layer has individual outlines. A new
                // download must not mix two revisions in the camera index.
                let footprints = matches!(layer, "footprints" | "structures");
                if layer != "streets"
                    && (tile.z != 15 || files.revision != Some(revision.parse().ok()?))
                {
                    return None;
                }
                let mut deep = files.streets.iter().filter(|p| tile.z <= p.selection.zoom);
                let raw = deep.find_map(|pack| pack.tile(tile.z, tile.x, tile.y))?;
                let raw = if matches!(layer, "roofs" | "structures") {
                    files.roofs(tile, raw)
                } else {
                    raw
                };
                if footprints {
                    ("application/json", atlas::footprints::decode(&raw)?)
                } else {
                    ("application/x-protobuf", raw)
                }
            }
            "crowns" if tile.z == 17 && files.revision == Some(revision.parse().ok()?) => {
                ("application/octet-stream", files.crowns(tile))
            }
            "heights" => ("image/png", heights(&files, tile)?),
            photo => {
                let kind = PHOTOS.iter().position(|(name, _)| *name == photo)?;
                self.photo(&files.photos[kind], tile)?
            }
        };
        Some(Loan::Bytes(mime, body.into()))
    }

    /// The photos under a tile, the finest on top. Where there is none the tile
    /// is transparent and what lies below shows through.
    fn photo(self: &Arc<Self>, photos: &[Photo], tile: Tile) -> Option<(&'static str, Vec<u8>)> {
        let pixel = tile.side() / f64::from(PHOTO_PX);
        let [west, north] = tile.corner();
        let mut out = RgbaImage::new(PHOTO_PX, PHOTO_PX);
        let mut left = PHOTO_PX * PHOTO_PX;
        for photo in photos.iter().filter(|p| p.area().overlaps(tile.area())) {
            // Less than a dot on the screen.
            if photo.span < 4. * pixel {
                continue;
            }
            let Some(image) = self.open(photo, photo.span / pixel) else {
                continue;
            };
            let scale = f64::from(image.width()) / photo.span;
            let last = f64::from(image.width() - 1);
            // Where the photo starts and ends on one side of the tile.
            let range = |start: f64| {
                let edge = |at: f64| (at / pixel).round().clamp(0., f64::from(PHOTO_PX)) as u32;
                edge(start)..edge(start + photo.span)
            };
            let (from_west, from_north) = (photo.corner[0] - west, north - photo.corner[1]);
            let source = |i: u32, start: f64| {
                let metres = (f64::from(i) + 0.5) * pixel - start;
                (metres * scale - 0.5).clamp(0., last) as f32
            };
            for row in range(from_north) {
                for col in range(from_west) {
                    let place = out.get_pixel_mut(col, row);
                    if place[3] != 0 {
                        continue;
                    }
                    let (x, y) = (source(col, from_west), source(row, from_north));
                    if let Some(color) = image::imageops::interpolate_bilinear(&*image, x, y) {
                        *place = Rgba([color[0], color[1], color[2], 255]);
                        left -= 1;
                    }
                }
            }
            if left == 0 {
                break;
            }
        }
        if left == PHOTO_PX * PHOTO_PX {
            return None;
        }
        let mut body = Vec::new();
        if left > 0 {
            png(&mut body, &out, PHOTO_PX, ExtendedColorType::Rgba8)?;
            return Some(("image/png", body));
        }
        let rgb = image::DynamicImage::from(out).into_rgb8();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut body, 88)
            .encode_image(&rgb)
            .ok()?;
        Some(("image/jpeg", body))
    }

    /// A photo at least `wide` pixels across, or whole if it has fewer.
    fn open(self: &Arc<Self>, photo: &Photo, wide: f64) -> Option<Arc<RgbImage>> {
        let halvings = (f64::from(photo.width) / wide).log2().max(0.) as u32;
        // shortcut: one picture is decoded at a time. A lock per photo, if large
        // mosaics ever feel slow to appear.
        let mut open = lock(&self.open);
        let now = Instant::now();
        let mine = |entry: &&mut Open| entry.name == photo.name && entry.halvings <= halvings;
        let best = open
            .iter_mut()
            .filter(mine)
            .max_by_key(|entry| entry.halvings);
        let larger = match best {
            Some(entry) => {
                entry.used = now;
                if entry.halvings == halvings {
                    return Some(Arc::clone(&entry.image));
                }
                Arc::clone(&entry.image)
            }
            None => Arc::new(photo.open(&self.dir)?),
        };
        let side = (photo.width >> halvings).max(1);
        let image = if larger.width() > side {
            Arc::new(image::imageops::thumbnail(&*larger, side, side))
        } else {
            larger
        };
        if open.is_empty() {
            self.forget_later();
        }
        open.push(Open {
            name: photo.name.clone(),
            halvings,
            image: Arc::clone(&image),
            used: now,
        });
        while open.len() > 1 && open.iter().map(|e| e.image.len()).sum::<usize>() > OPEN_BYTES {
            let oldest = (0..open.len()).min_by_key(|&i| open[i].used)?;
            open.swap_remove(oldest);
        }
        Some(image)
    }

    fn forget_later(self: &Arc<Self>) {
        let shelf = Arc::clone(self);
        std::thread::spawn(move || loop {
            std::thread::sleep(OPEN_FOR / 3);
            let mut open = lock(&shelf.open);
            open.retain(|entry| entry.used.elapsed() < OPEN_FOR);
            if open.is_empty() {
                break;
            }
        });
    }
}

/// Heights as the page reads them (Terrarium): the user's archives first, then
/// the ground of the simulator. Only to draw: no margin is computed from here.
fn heights(files: &Files, tile: Tile) -> Option<Vec<u8>> {
    if !(HEIGHT_ZOOM.0..=HEIGHT_ZOOM.1).contains(&tile.z) {
        return None;
    }
    let near = |grid: &&Heights| {
        let Area([w, s, e, n]) = grid.area;
        let rim = grid.rim();
        Area([w - rim, s - rim, e + rim, n + rim]).overlaps(tile.area())
    };
    let mut grids: Vec<_> = files
        .heights
        .iter()
        .filter(near)
        .filter_map(|grid| Some((grid, grid.open()?)))
        .collect();
    let [west, north] = tile.corner();
    let pixel = tile.side() / f64::from(HEIGHT_PX);
    let middle = [west + tile.side() / 2., north - tile.side() / 2.];
    let far = |grid: &&Heights| grid.closest(middle).1;
    let level = files
        .heights
        .iter()
        .min_by(|a, b| far(a).total_cmp(&far(b)))?
        .level;
    let mut out = vec![Some(level); (HEIGHT_PX * HEIGHT_PX) as usize];
    if !grids.is_empty() {
        for (i, height) in (0u32..).zip(&mut out) {
            let (col, row) = (f64::from(i % HEIGHT_PX), f64::from(i / HEIGHT_PX));
            let at = [west + (col + 0.5) * pixel, north - (row + 0.5) * pixel];
            let known = grids.iter_mut().find_map(|(_, source)| source.height(at));
            *height = known.or_else(|| beyond(&mut grids, at));
        }
        // What is left are holes inside an archive.
        if level_out(&mut out, HEIGHT_PX as usize).is_none() {
            out.fill(Some(level));
        }
    }
    let rgb: Vec<u8> = out
        .iter()
        .flat_map(|height| {
            let steps = ((height.unwrap_or(level) + 32_768.) * 256.) as u32;
            [(steps >> 16) as u8, (steps >> 8) as u8, steps as u8]
        })
        .collect();
    let mut body = Vec::new();
    png(&mut body, &rgb, HEIGHT_PX, ExtendedColorType::Rgb8)?;
    Some(body)
}

/// The ground past the edge of the data: it goes smoothly from the last known
/// height to the average. A sudden end would be drawn as a cliff.
fn beyond(grids: &mut [(&Heights, Source)], at: Point) -> Option<f64> {
    let (grid, source) = grids
        .iter_mut()
        .min_by(|(a, _), (b, _)| a.closest(at).1.total_cmp(&b.closest(at).1))?;
    let (edge, away) = grid.closest(at);
    if away == 0. {
        return None;
    }
    let edge = source.height(edge)?;
    let gone = (away / grid.rim()).min(1.);
    Some(edge + (grid.level - edge) * gone * gone * (3. - 2. * gone))
}

/// The format has no «unknown». Repeats the nearest height known in each row,
/// and then the nearest row.
fn level_out(grid: &mut [Option<f64>], width: usize) -> Option<()> {
    let spread = |line: &mut dyn Iterator<Item = &mut Option<f64>>| {
        line.fold(None, |last, height| {
            *height = height.or(last);
            *height
        })
    };
    for row in grid.chunks_exact_mut(width) {
        spread(&mut row.iter_mut());
        spread(&mut row.iter_mut().rev());
    }
    for col in 0..width {
        spread(&mut grid.iter_mut().skip(col).step_by(width));
        spread(&mut grid.iter_mut().skip(col).step_by(width).rev());
    }
    grid.first()?.map(drop)
}

fn png(out: &mut Vec<u8>, pixels: &[u8], side: u32, color: ExtendedColorType) -> Option<()> {
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    PngEncoder::new_with_quality(out, CompressionType::Fast, FilterType::Sub)
        .write_image(pixels, side, side, color)
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use cometa_core::atlas::packs::Selection;
    use cometa_core::atlas::SheetFormat;

    fn shelf(files: Files) -> Arc<Shelf> {
        let shelf = Shelf::new(PathBuf::from("/nowhere"));
        *lock(&shelf.files) = Arc::new(files);
        shelf
    }

    /// A computer with every kind of map, and one with none.
    pub(super) fn scenes() -> Vec<CometaApp> {
        let now = maps_revision();
        let bare = || Files::read(Path::new("/nowhere"), now);
        let around = |layer| Sheet::new(layer, HOME);
        let photo = |sheet: Sheet| Photo {
            name: sheet.export_stem(),
            corner: sheet.center,
            span: sheet.span,
            width: sheet.width,
            from: Ink::Sheet(Box::new(sheet)),
        };
        let mut full = bare();
        full.streets.push(Pack {
            path: PathBuf::new(),
            selection: Selection::view(scene(), 14),
            date: "20261201".into(),
            size: 1,
        });
        full.photos[1].push(photo(around(Layer::Topo)));
        full.photos[2].push(photo(around(Layer::Forest)));
        [bare(), full, Files::default()]
            .map(|files| {
                let mut app = crate::app::interaction::isolated_app();
                app.basemap = shelf(files);
                app
            })
            .into()
    }

    fn picture(loan: Option<Loan>) -> image::DynamicImage {
        let Some(Loan::Bytes(_, body)) = loan else {
            panic!("no tile")
        };
        image::load_from_memory(&body).unwrap()
    }

    fn over(z: u8, [lat, lon]: Point) -> String {
        let (x, y) = dem::tile_of(lat, lon, z);
        format!("{z}/{x}/{y}")
    }

    /// Opt in with an empty scratch folder ending in flyby-test and the
    /// coordinates of a public landmark, never a personal position.
    #[test]
    #[ignore = "explicit small network extract for an offline flyby"]
    fn real_flyby_extract() {
        use crate::offline::{self, Choice, Monitor, Part, Target};
        let dir = PathBuf::from(std::env::var_os("COMETA_FLYBY_TEST").unwrap());
        assert!(dir.ends_with("flyby-test") && dir.read_dir().unwrap().next().is_none());
        let point: Point =
            serde_json::from_str(&std::env::var("COMETA_LANDMARK").unwrap()).unwrap();
        assert!(point[0].abs() < 85. && point[1].abs() < 180.);
        // The extra service needs its own opt-in, also in the network test.
        let surface = std::env::var("COMETA_FLYBY_LIDAR").as_deref() == Ok("1");
        let choice = Choice {
            detail: 2,
            center: Some([point[1], point[0]]),
            surface,
            ..Choice::default()
        };
        let target = Target {
            view: choice.centered_view(),
            route: Vec::new(),
        };
        let mut parts = vec![Part::Streets, Part::Aerial, Part::Relief];
        if surface {
            assert!(choice.wants(Part::Surface));
            parts.push(Part::Surface);
        }
        let results = offline::run(&parts, &choice, &target, &dir, &Monitor::default());
        assert!(
            results.iter().all(|(_, result)| result.is_ok()),
            "{results:?}"
        );
        let revision = maps_revision();
        let files = Files::read(&dir, revision);
        let mut app = crate::app::interaction::isolated_app();
        app.basemap = Shelf::new(dir.clone());
        *lock(&app.basemap.files) = Arc::new(files);
        let coverage = flyby_coverage(&app);
        for layer in ["aerial", "streets", "buildings", "relief", "canopy"] {
            let areas = coverage[layer].as_array().unwrap();
            assert!(
                areas.iter().any(|area| {
                    let [w, s, e, n]: [f64; 4] = serde_json::from_value(area.clone()).unwrap();
                    (w..=e).contains(&point[1]) && (s..=n).contains(&point[0])
                }),
                "{layer}"
            );
        }
        let local = |layer: &str, zoom| {
            app.basemap
                .lend(&format!("{layer}/{revision}/{}", over(zoom, point)))
        };
        assert!(matches!(local("streets", 15), Some(Loan::Bytes(_, bytes)) if !bytes.is_empty()));
        let Some(Loan::Bytes("application/json", body)) = local("footprints", 15) else {
            panic!("missing local footprints");
        };
        let tile = serde_json::from_slice::<Value>(&body).unwrap();
        assert!(tile["parts"].is_array() && tile["extent"].as_u64().unwrap() > 0);
        assert_eq!(
            coverage["surfaces"].as_array().unwrap().len(),
            usize::from(surface)
        );
        let Some(Loan::Bytes("application/x-protobuf", roofs)) = local("roofs", 15) else {
            panic!("missing local roof tile");
        };
        let Some(Loan::Bytes("application/json", model)) = local("structures", 15) else {
            panic!("missing local roof index");
        };
        assert_eq!(
            atlas::footprints::decode(&roofs).as_deref(),
            Some(model.as_ref())
        );
        let enhanced = serde_json::from_slice::<Value>(&model).unwrap();
        let original = tile["parts"].as_array().unwrap();
        let updated = enhanced["parts"].as_array().unwrap();
        assert_eq!(updated.len(), original.len());
        for (old, new) in original.iter().zip(updated) {
            for same in [0, 2, 3] {
                assert!(old[same] == new[same]);
            }
            if old[1].is_number() || !surface {
                assert_eq!(old[1], new[1]);
            }
        }
        let Some(Loan::Bytes("application/octet-stream", crowns)) = local("crowns", 17) else {
            panic!("missing vegetation samples");
        };
        assert_eq!(crowns.len(), 128 * 128);
        assert!(crowns.iter().all(|&b| b <= if surface { 250 } else { 0 }));
        assert!(local("footprints", 14).is_none());
        let old = format!(
            "footprints/{}/{}",
            revision.wrapping_sub(1),
            over(15, point)
        );
        assert!(app.basemap.lend(&old).is_none());
        assert_eq!(picture(local("aerial", 18)).width(), PHOTO_PX);
        assert_eq!(picture(local("heights", 12)).width(), HEIGHT_PX);
    }

    #[test]
    fn bundled_layers_only_credit_download_providers_when_present() {
        let mut app = scenes().remove(0);
        let bare = basemap(&mut app);
        assert_eq!(bare["aerial"]["credit"], demo_world::PHOTO_CREDIT);
        assert_eq!(bare["heights"]["credit"], demo_world::CREDIT);
        let mut files = Files::read(Path::new("/nowhere"), maps_revision());
        files.heights.push(Heights {
            archive: Some(PathBuf::from("dem-test.pmtiles")),
            area: scene(),
            level: 0.,
        });
        files.photos[0].push(Photo {
            name: "test".into(),
            corner: [0., 0.],
            span: 1000.,
            width: 256,
            from: Ink::Sheet(Box::new(Sheet::new(Layer::Aerial, HOME))),
        });
        app.basemap = shelf(files);
        let mixed = basemap(&mut app);
        let camera = flyby_coverage(&app);
        assert_eq!(camera["origins"]["photo"], Layer::Aerial.credit());
        assert_eq!(camera["origins"]["terrain"], dem::CREDIT);
        let count = camera["aerial"].as_array().unwrap().len();
        let bundled = camera["origins"]["bundled"].as_array().unwrap();
        assert_eq!(bundled.len() + 1, count);
        assert!(!bundled.contains(&json!(count - 1)));
        for (layer, bundled, provider) in [
            ("aerial", demo_world::PHOTO_CREDIT, Layer::Aerial.credit()),
            ("heights", demo_world::CREDIT, dem::CREDIT),
        ] {
            let credit = mixed[layer]["credit"].as_str().unwrap();
            assert!(credit.contains(bundled) && credit.contains(provider));
        }
    }

    #[test]
    fn only_whole_addresses_inside_the_world_are_tiles() {
        assert!(Tile::read("3/7/7").is_some());
        for wrong in ["3/8/0", "3/0", "22/0/0", "3/0/0/0", "3/-1/0", "a/b/c", ""] {
            assert!(Tile::read(wrong).is_none(), "{wrong}");
        }
        let shelf = shelf(Files::read(Path::new("/nowhere"), 0));
        for wrong in [
            "",
            "aerial",
            "aerial/1",
            "nothing/1/0/0/0",
            "streets/1/0/0/0",
        ] {
            assert!(shelf.lend(wrong).is_none(), "{wrong}");
        }
        assert!(shelf.lend("world").is_some());
    }

    #[test]
    fn small_survey_sheets_share_the_budget_of_a_large_one() {
        let mut files = Files::read(Path::new("/nowhere"), 4);
        let tile = Tile::read("15/1/1").unwrap();
        let [w, s, _, _] = tile.area().0;
        for i in 0..25 {
            let x = w + f64::from(i % 5) * 250.;
            let y = s + f64::from(i / 5) * 250.;
            files.surfaces.push(surfaces::Entry {
                path: PathBuf::new(),
                area: Area([x, y, x + 250., y + 250.]),
                cells: 2 * 73 * 76,
                bytes: 100,
                date: None,
            });
        }
        assert_eq!(files.surveys(tile).count(), 25);
        assert_eq!(cached_sheets(files.surfaces.iter()), 25);
        assert_eq!(files.surveys(Tile::read("15/4/1").unwrap()).count(), 0);
        for s in &mut files.surfaces {
            s.cells = 2 * 512 * 512;
        }
        assert_eq!(files.surveys(tile).last().unwrap().0, 15);
        assert_eq!(cached_sheets(files.surfaces.iter()), 8);
        let mut tiny = files.surfaces[0].clone();
        tiny.cells = 2;
        files.surfaces = vec![tiny; 1000];
        assert_eq!(files.surveys(tile).count(), 256);
        assert_eq!(cached_sheets(files.surfaces.iter()), 128);
    }

    #[test]
    fn a_survey_just_across_a_seam_is_available_to_both_roof_tiles() {
        let left = Tile::read("15/1/1").unwrap();
        let right = Tile::read("15/2/1").unwrap();
        let [w, s, _, _] = right.area().0;
        let square = Area([w + 1., s + 1., w + 251., s + 251.]);
        assert!(!left.area().overlaps(square));
        assert!(left.survey_area().overlaps(square));
        assert!(right.survey_area().overlaps(square));
        let crown = Tile::read("17/1/1").unwrap();
        assert_eq!(crown.area(), crown.survey_area());
    }

    #[test]
    fn normalised_heights_are_bound_to_the_viewer_revision_and_never_terrain() {
        let files = Files::read(Path::new("/nowhere"), 4);
        let unchanged = vec![9, 10, 11];
        let tile = Tile::read("15/0/0").unwrap();
        assert_eq!(files.roofs(tile, unchanged.clone()), unchanged);
        let shelf = shelf(files);
        let Some(Loan::Bytes("application/octet-stream", empty)) = shelf.lend("crowns/4/17/0/0")
        else {
            panic!("no local canopy tile")
        };
        assert_eq!(empty.len(), 128 * 128);
        assert!(empty.iter().all(|&sample| sample == 0));
        for invalid in [
            "crowns/3/17/0/0",
            "crowns/4/16/0/0",
            "crowns/x/17/0/0",
            "structures/3/15/0/0",
            "roofs/4/14/0/0",
            "heights/4/17/0/0",
        ] {
            assert!(shelf.lend(invalid).is_none());
        }
    }

    #[test]
    fn heights_are_the_ones_of_the_ground() {
        let shelf = shelf(Files::read(Path::new("/nowhere"), 0));
        let tile = over(14, HOME);
        let drawn = picture(shelf.lend(&format!("heights/1/{tile}"))).into_rgb8();
        let Tile { z, x, y } = Tile::read(&tile).unwrap();
        let mut compared = 0;
        for (col, row) in (0..256)
            .step_by(17)
            .flat_map(|c| [(c, 40), (c, 128), (c, 220)])
        {
            let (px, py) = (f64::from(col) + 0.5, f64::from(row) + 0.5);
            let (lat, lon) = dem::pixel_latlon(z, x, y, px, py);
            let Some(real) = bundled::elevation([lat, lon]) else {
                continue;
            };
            let [r, g, b] = drawn.get_pixel(col, row).0.map(f64::from);
            let shown = r * 256. + g + b / 256. - 32_768.;
            assert!((shown - real).abs() < 0.01, "{shown} {real}");
            compared += 1;
        }
        assert!(compared > 10);
        // Without data the ground is flat, at the height of the closest one.
        let level = lock(&shelf.files).heights[0].level;
        let far = picture(shelf.lend(&format!("heights/1/{}", over(14, [40.4, -3.7]))));
        let far = far.into_rgb8();
        assert!(far.pixels().all(|pixel| pixel == far.get_pixel(0, 0)));
        let [r, g, b] = far.get_pixel(0, 0).0.map(f64::from);
        assert!((r * 256. + g + b / 256. - 32_768. - level).abs() < 0.01);
        assert!(shelf.lend("heights/1/7/62/48").is_none());
    }

    #[test]
    fn the_ground_has_no_cliff_where_its_data_ends() {
        let grid = Heights::new(None, scene(), Source::Bundled);
        let Area([_, _, east, _]) = grid.area;
        let y = atlas::project(HOME)[1];
        let mut grids = [(&grid, Source::Bundled)];
        let mut last = Source::Bundled.height([east - 10., y]).unwrap();
        for step in 0..60 {
            let at = [east - 5. + f64::from(step) * 5., y];
            let here = Source::Bundled
                .height(at)
                .or_else(|| beyond(&mut grids, at))
                .unwrap();
            assert!((here - last).abs() < 5., "{last} {here} at {step}");
            last = here;
        }
        assert!((last - grid.level).abs() < 0.01, "{last} {}", grid.level);
    }

    #[test]
    fn the_unknown_repeats_its_neighbour() {
        let mut grid = [None, Some(2.), None, None, None, None];
        level_out(&mut grid, 3).unwrap();
        assert_eq!(grid, [Some(2.); 6]);
        assert!(level_out(&mut [None; 4], 2).is_none());
    }

    #[test]
    fn the_finest_photo_goes_on_top_and_the_rest_stays_transparent() {
        let dir = tempfile::tempdir().unwrap();
        let save = |span: f64, color: [u8; 3]| {
            let sheet = Sheet::with_spec(Layer::Aerial, [40.4, -3.7], span, 256, SheetFormat::Png);
            let base = sheet.base(dir.path());
            RgbImage::from_pixel(256, 256, image::Rgb(color))
                .save_with_format(base.with_extension("map"), image::ImageFormat::Png)
                .unwrap();
            let meta = serde_json::to_vec(&sheet).unwrap();
            std::fs::write(base.with_extension("json"), meta).unwrap();
        };
        save(4000., [200, 0, 0]);
        save(1000., [0, 0, 200]);
        let files = Files::read(dir.path(), 0);
        assert_eq!(
            files.photos[0].len(),
            4,
            "two sheets and the two of the app"
        );
        let shelf = Shelf::new(dir.path().into());
        *lock(&shelf.files) = Arc::new(files);
        let at = atlas::project([40.4, -3.7]);
        let look = |z: u8, [x, y]: Point| {
            let [lat, lon] = atlas::unproject([x, y]);
            let address = over(z, [lat, lon]);
            let tile = Tile::read(&address).unwrap();
            let [west, north] = tile.corner();
            let pixel = tile.side() / f64::from(PHOTO_PX);
            let seen = picture(shelf.lend(&format!("aerial/1/{address}"))).into_rgba8();
            let [r, _, b, a] = seen
                .get_pixel(((x - west) / pixel) as u32, ((north - y) / pixel) as u32)
                .0;
            (r > 100, b > 100, a)
        };
        assert_eq!(look(15, at), (false, true, 255));
        assert_eq!(look(15, [at[0] + 450., at[1] - 450.]), (false, true, 255));
        assert_eq!(look(15, [at[0] + 550., at[1]]), (true, false, 255));
        assert_eq!(look(12, [at[0], at[1] + 1900.]), (true, false, 255));
        assert_eq!(look(12, [at[0], at[1] + 2100.]).2, 0);
        // Every size of the same photo comes from the largest one in memory.
        assert!(lock(&shelf.open).iter().any(|open| open.halvings > 0));
    }
}
