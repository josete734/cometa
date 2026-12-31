//! Downloading an area to fly without a network: what each part takes, worked
//! out from this computer alone, and fetching them one after another.
use cometa_core::{
    atlas::{
        self,
        dem::{self, DemStore},
        mosaic::{self, MosaicPlan},
        packs::{self, Area, Plan, Selection, WORLD},
        surfaces, Layer, Point, SheetFormat,
    },
    cred,
    sync::lock,
    transfer::{Transfer, CANCELLED},
};
use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};

/// Metres kept on each side of the route.
const CORRIDOR_M: f64 = 300.;
/// The street reader refuses larger selections.
const STREET_TILES: u64 = 75_000;
/// Measured on the public data of Spain: a vector tile and a height tile.
const STREET_BYTES: [u64; 3] = [55_000, 30_000, 14_000];
const HEIGHT_BYTES: u64 = 110 * 1024;

pub const PIXELS: [u32; 4] = [atlas::PX, atlas::PX_2K, atlas::PX_4K, atlas::PX_8K];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Reach {
    /// What is inside the frame on the map.
    #[default]
    View,
    /// A corridor along the route of the plan.
    Route,
    /// The whole country: only streets.
    Spain,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Part {
    Streets,
    Aerial,
    Topo,
    Relief,
    /// Optional above-ground heights for the offline viewer, never a DEM.
    Surface,
}

pub const PARTS: [Part; 4] = [Part::Streets, Part::Aerial, Part::Topo, Part::Relief];

/// What the pilot ticked. The `Option`s are the rare settings: none means
/// whatever the level of detail says.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Choice {
    pub reach: Reach,
    /// Optional lon/lat under the camera. Pin the download independently of
    /// subsequent map pans and use one full sheet around that point.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub center: Option<Point>,
    pub streets: bool,
    pub aerial: bool,
    pub topo: bool,
    pub relief: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub surface: bool,
    /// 0 to 2.
    pub detail: u8,
    #[serde(default)]
    pub px: Option<u32>,
    #[serde(default)]
    pub png: bool,
    #[serde(default)]
    pub cell_m: Option<u32>,
    #[serde(default)]
    pub relief_zoom: Option<u8>,
    #[serde(default)]
    pub street_zoom: Option<u8>,
}

impl Default for Choice {
    fn default() -> Self {
        Self {
            reach: Reach::View,
            center: None,
            streets: true,
            aerial: true,
            topo: false,
            relief: true,
            surface: false,
            detail: 1,
            px: None,
            png: false,
            cell_m: None,
            relief_zoom: None,
            street_zoom: None,
        }
    }
}

impl Choice {
    pub fn centered_view(&self) -> Option<Area> {
        let [lon, lat] = self.center?;
        if self.reach != Reach::View || !(lon.abs() <= 180. && lat.abs() <= 85.) {
            return None;
        }
        let (width, _) = self.sheet(Layer::Aerial);
        // Leave a micrometre of slack. Subtracting projected coordinates at
        // the edge of the world must not round up into four sheets.
        let side = width - 1e-6;
        let [x, y] = atlas::project([lat, lon]);
        let edge = WORLD / 2. - width / 2.;
        let middle = [x.clamp(-edge, edge), y.clamp(-edge, edge)];
        Some(Area::from_view(middle, side, side))
    }

    /// Only a small, explicitly pinned square can be sent to the IGN.
    /// A route, the position of a vehicle and the moving map frame cannot
    /// select this layer. In particular, never silently clip a larger area.
    pub fn surface_area(&self) -> Option<Area> {
        self.centered_view()
            .filter(|&area| surfaces::supported(area))
    }

    pub fn parts(&self) -> impl Iterator<Item = Part> {
        PARTS
            .into_iter()
            .chain(self.surface_area().map(|_| Part::Surface))
    }

    fn level(&self) -> usize {
        usize::from(self.detail.min(2))
    }

    pub fn wants(&self, part: Part) -> bool {
        let ticked = match part {
            Part::Streets => self.streets,
            Part::Aerial => self.aerial,
            Part::Topo => self.topo,
            Part::Relief => self.relief,
            Part::Surface => self.surface && self.surface_area().is_some(),
        };
        ticked && (self.reach != Reach::Spain || part == Part::Streets)
    }

    pub fn street_zoom(&self) -> u8 {
        let by_level = if self.reach == Reach::Spain {
            [8, 10, 12]
        } else {
            [12, 14, 15]
        };
        let top = if self.reach == Reach::Spain { 12 } else { 15 };
        self.street_zoom
            .unwrap_or(by_level[self.level()])
            .clamp(6, top)
    }

    pub fn relief_zoom(&self) -> u8 {
        self.relief_zoom
            .unwrap_or([10, 11, 12][self.level()])
            .clamp(dem::MIN_ZOOM, dem::MAX_ZOOM)
    }

    /// Side of a photo sheet on the map, in projected metres, and its pixels.
    pub fn sheet(&self, layer: Layer) -> (f64, u32) {
        let by_level = if layer == Layer::Topo {
            [(12_000, 2048), (6_000, 4096), (3_000, 4096)]
        } else {
            [(4_000, 2048), (2_000, 4096), (1_000, 4096)]
        };
        let (cell, px) = by_level[self.level()];
        let px = self.px.filter(|px| PIXELS.contains(px)).unwrap_or(px);
        (
            f64::from(self.cell_m.unwrap_or(cell).clamp(250, 10_000)),
            px,
        )
    }

    pub fn format(&self) -> SheetFormat {
        if self.png {
            SheetFormat::Png
        } else {
            SheetFormat::Jpeg
        }
    }
}

/// Where: the frame of the map and the route of the plan, as `[lat, lon]`.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Target {
    pub view: Option<Area>,
    pub route: Vec<Point>,
}

impl Target {
    fn areas(&self, reach: Reach) -> Result<Vec<Area>, String> {
        match reach {
            Reach::Spain => Ok(packs::spain()),
            Reach::View => self
                .view
                .map(|area| vec![area])
                .ok_or_else(|| "Mueve el mapa para elegir la zona".into()),
            Reach::Route => {
                let mut points = self.route.iter().map(|&p| atlas::project(p));
                let first = points.next().ok_or("La ruta no tiene puntos")?;
                let [mut w, mut s] = first;
                let [mut e, mut n] = first;
                for [x, y] in points {
                    (w, s, e, n) = (w.min(x), s.min(y), e.max(x), n.max(y));
                }
                // Ground metres grow on the projection with the latitude.
                let side = CORRIDOR_M / self.route[0][0].to_radians().cos().max(0.1);
                Ok(vec![Area([w - side, s - side, e + side, n + side])])
            }
        }
    }
}

/// How much a part takes. `bytes` counts only what is not here yet.
#[derive(Clone, PartialEq, Debug)]
pub struct Size {
    pub bytes: u64,
    /// Everything of it is already on this computer.
    pub have: bool,
}

pub type Estimate = Vec<(Part, Result<Size, String>)>;

fn street_tiles(areas: &[Area], zoom: u8) -> Result<u64, String> {
    let mut bytes = 0;
    let mut count = 0;
    for z in 0..=zoom {
        let side = WORLD / f64::from(1u32 << z);
        let last = f64::from((1u32 << z) - 1);
        let at = |v: f64| (v / side).floor().clamp(0., last) as u64;
        for &Area([w, s, e, n]) in areas {
            let across = at(e + WORLD / 2.) - at(w + WORLD / 2.) + 1;
            let down = at(WORLD / 2. - s) - at(WORLD / 2. - n) + 1;
            count += across * down;
            bytes += across * down * STREET_BYTES[usize::from(z > 8) + usize::from(z > 12)];
        }
    }
    if count > STREET_TILES {
        return Err("Zona demasiado grande: acércate o baja el detalle".into());
    }
    Ok(bytes)
}

fn photo_plan(
    choice: &Choice,
    target: &Target,
    layer: Layer,
    dir: &Path,
) -> Result<MosaicPlan, String> {
    let (cell, px) = choice.sheet(layer);
    let format = choice.format();
    if choice.reach == Reach::Route {
        mosaic::plan_corridor(&target.route, CORRIDOR_M, layer, cell, px, format, dir)
    } else {
        let areas = target.areas(choice.reach)?;
        mosaic::plan_area(areas[0], layer, cell, px, format, dir)
    }
}

fn size(part: Part, choice: &Choice, target: &Target, dir: &Path) -> Result<Size, String> {
    let areas = target.areas(choice.reach)?;
    let photo = |layer| {
        if choice.reach == Reach::Spain {
            return Err("Para todo el país solo hay calles y caminos".into());
        }
        let plan = photo_plan(choice, target, layer, dir)?;
        let missing = plan.sheets.len().saturating_sub(plan.cached_count);
        Ok(Size {
            bytes: plan.est_bytes * missing as u64 / plan.sheets.len().max(1) as u64,
            have: missing == 0,
        })
    };
    match part {
        Part::Streets => {
            let zoom = choice.street_zoom();
            let have = packs::list(dir).iter().any(|pack| {
                pack.selection.zoom >= zoom
                    && areas.iter().all(|&area| {
                        pack.selection.areas.iter().any(|&Area([w, s, e, n])| {
                            w <= area.0[0] && s <= area.0[1] && e >= area.0[2] && n >= area.0[3]
                        })
                    })
            });
            // A newer map of the same streets can always be asked for.
            Ok(Size {
                bytes: street_tiles(&areas, zoom)?,
                have,
            })
        }
        Part::Aerial => photo(Layer::Aerial),
        Part::Topo => photo(Layer::Topo),
        Part::Surface => {
            let area = choice.surface_area().ok_or("Zona no disponible")?;
            let have = surfaces::cached(dir, area);
            let share = (choice.sheet(Layer::Aerial).0 / 1000.).powi(2);
            Ok(Size {
                bytes: if have {
                    0
                } else {
                    (surfaces::ESTIMATE as f64 * share).round() as u64
                },
                have,
            })
        }
        Part::Relief => {
            if choice.reach == Reach::Spain {
                return Err("Para todo el país solo hay calles y caminos".into());
            }
            let zoom = choice.relief_zoom();
            let tiles = dem::coverage_tiles(&areas, zoom)?;
            let have = heights_here(&areas, zoom, dir);
            Ok(Size {
                bytes: if have {
                    0
                } else {
                    tiles.len() as u64 * HEIGHT_BYTES
                },
                have,
            })
        }
    }
}

fn heights_here(areas: &[Area], zoom: u8, dir: &Path) -> bool {
    let stores: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            name.starts_with("dem-") && name.ends_with(".pmtiles")
        })
        .filter_map(|entry| DemStore::open(&entry.path()).ok())
        .filter(|store| store.zoom() >= zoom)
        .collect();
    areas.iter().all(|&Area([w, s, e, n])| {
        stores.iter().any(|store| {
            let Area([w2, s2, e2, n2]) = store.area();
            w2 <= w && s2 <= s && e2 >= e && n2 >= n
        })
    })
}

/// What every part would take, ticked or not. Reads the disk, never the network.
pub fn estimate(choice: &Choice, target: &Target, dir: &Path) -> Estimate {
    choice
        .parts()
        .map(|part| (part, size(part, choice, target, dir)))
        .collect()
}

pub fn free_space(dir: &Path) -> Option<u64> {
    cred::available_space(dir)
}

/// How a download is going, and the way to stop it.
#[derive(Default)]
pub struct Monitor {
    now: Mutex<Step>,
    stopped: AtomicBool,
}

#[derive(Default)]
struct Step {
    index: usize,
    transfer: Arc<Transfer>,
    surface: bool,
    withdrawn: bool,
}

impl Monitor {
    /// The step under way and the bytes it has, out of how many when known.
    pub fn state(&self) -> (usize, u64, u64) {
        let step = lock(&self.now);
        let (received, total) = step.transfer.progress();
        (step.index, received, total)
    }

    pub fn cancel(&self) {
        self.stopped.store(true, Ordering::Release);
        lock(&self.now).transfer.cancel();
    }

    /// Also covers a queued request. Moving to a different area or rechecking
    /// the box cannot revive it: the next download gets its own monitor.
    pub fn withdraw_surface(&self) {
        let mut step = lock(&self.now);
        step.withdrawn = true;
        if step.surface {
            step.transfer.cancel();
        }
    }

    #[cfg(test)]
    pub fn surface_withdrawn(&self) -> bool {
        lock(&self.now).withdrawn
    }

    pub fn cancelled(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }

    fn begin(&self, index: usize, part: Part) -> Result<Arc<Transfer>, String> {
        let mut step = lock(&self.now);
        let transfer = Arc::<Transfer>::default();
        step.index = index;
        step.transfer = transfer.clone();
        step.surface = part == Part::Surface;
        if self.cancelled() || (step.surface && step.withdrawn) {
            transfer.cancel();
        }
        transfer.check()?;
        Ok(transfer)
    }
}

/// Fetches the parts in order. One that fails does not stop the rest;
/// cancelling does.
pub fn run(
    parts: &[Part],
    choice: &Choice,
    target: &Target,
    dir: &Path,
    monitor: &Monitor,
) -> Vec<(Part, Result<(), String>)> {
    let fetch = |step: usize, part: Part| -> Result<(), String> {
        let transfer = monitor.begin(step, part)?;
        let areas = target.areas(choice.reach)?;
        let io = cometa_core::runtime::io()?;
        match part {
            Part::Streets => {
                let zoom = choice.street_zoom();
                let selection = if choice.reach == Reach::Spain {
                    Selection::country(zoom)
                } else {
                    Selection::view(areas[0], zoom)
                };
                io.block_on(async {
                    let plan = Plan::prepare(selection, &transfer).await?;
                    plan.download(dir, &transfer).await.map(|_| ())
                })
            }
            Part::Aerial | Part::Topo => {
                let layer = if part == Part::Topo {
                    Layer::Topo
                } else {
                    Layer::Aerial
                };
                let plan = photo_plan(choice, target, layer, dir)?;
                io.block_on(mosaic::fetch_mosaic(&plan, dir, &transfer))
                    .map(|_| ())
            }
            Part::Relief => io
                .block_on(dem::fetch_dem(&areas, choice.relief_zoom(), dir, &transfer))
                .map(|_| ()),
            Part::Surface => {
                let area = choice
                    .surface_area()
                    .filter(|_| choice.surface)
                    .ok_or("Zona no disponible")?;
                io.block_on(surfaces::download(dir, area, &transfer))
            }
        }
    };
    parts
        .iter()
        .enumerate()
        .map(|(step, &part)| {
            let mut result = fetch(step, part);
            // Whatever the step said, the pilot stopped it.
            if monitor.cancelled() && result.is_err() {
                result = Err(CANCELLED.into());
            }
            (part, result)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn here() -> Target {
        let [x, y] = atlas::project([40.62, -3.64]);
        Target {
            view: Some(Area::from_view([x, y], 3_000., 3_000.)),
            route: vec![[40.62, -3.64], [40.63, -3.63]],
        }
    }

    #[test]
    fn a_centered_flyby_prepares_exactly_one_aerial_sheet() {
        let dir = tempfile::tempdir().unwrap();
        let mut choice = Choice {
            detail: 2,
            ..Choice::default()
        };
        assert!(choice.centered_view().is_none());
        for cell in [250, 1_000, 10_000] {
            choice.cell_m = Some(cell);
            let point = here().view.unwrap().center();
            let [lat, lon] = atlas::unproject(point);
            choice.center = Some([lon, lat]);
            let view = choice.centered_view().unwrap();
            let middle = view.center();
            assert!((middle[0] - point[0]).hypot(middle[1] - point[1]) < 1e-6);
            let target = Target {
                view: Some(view),
                ..Target::default()
            };
            let plan = photo_plan(&choice, &target, Layer::Aerial, dir.path()).unwrap();
            assert_eq!(plan.sheets.len(), 1);
            assert_eq!(plan.sheets[0].width, atlas::PX_4K);
            let [x, y] = plan.sheets[0].center;
            assert!((x - middle[0]).hypot(y - middle[1]) < 1e-5);
        }
        for invalid in [[f64::NAN, 1.], [1., 86.], [200., 3.]] {
            choice.center = Some(invalid);
            assert!(choice.centered_view().is_none());
        }
        choice.center = Some([180., 85.]);
        let [w, s, e, n] = choice.centered_view().unwrap().0;
        assert!(w < e && s < n && e <= WORLD / 2. && n <= WORLD / 2.);
        choice.reach = Reach::Route;
        assert!(choice.centered_view().is_none());
    }

    #[test]
    fn withdrawing_heights_cancels_only_that_step_whether_running_or_queued() {
        let queued = Monitor::default();
        let photo = queued.begin(0, Part::Aerial).unwrap();
        queued.withdraw_surface();
        photo.check().unwrap();
        queued.begin(1, Part::Relief).unwrap().check().unwrap();
        assert_eq!(
            queued.begin(2, Part::Surface).err().as_deref(),
            Some(CANCELLED)
        );
        assert!(!queued.cancelled());
        let active = Monitor::default();
        let reading = active.begin(0, Part::Surface).unwrap();
        active.withdraw_surface();
        assert_eq!(reading.check().err().as_deref(), Some(CANCELLED));
        active.begin(1, Part::Streets).unwrap().check().unwrap();
        assert!(!active.cancelled());
        active.cancel();
        assert!(active.begin(2, Part::Relief).is_err());
    }

    #[test]
    fn surface_heights_require_an_explicit_opt_in_on_a_small_pinned_square() {
        let dir = tempfile::tempdir().unwrap();
        let [lat, lon] = cometa_core::demo::HOME;
        let mut choice = Choice {
            center: Some([lon, lat]),
            detail: 2,
            ..Choice::default()
        };
        let target = Target {
            view: choice.centered_view(),
            ..Target::default()
        };
        let estimated = estimate(&choice, &target, dir.path());
        let size = estimated
            .iter()
            .find(|e| e.0 == Part::Surface)
            .unwrap()
            .1
            .as_ref()
            .unwrap();
        assert_eq!(size.bytes, surfaces::ESTIMATE);
        assert!(size.bytes > 0 && !size.have);
        let quarter = Choice {
            cell_m: Some(500),
            ..choice.clone()
        };
        let small = Target {
            view: quarter.centered_view(),
            ..Target::default()
        };
        let sizes = estimate(&quarter, &small, dir.path());
        let adjusted = sizes.iter().find(|e| e.0 == Part::Surface).unwrap();
        assert_eq!(adjusted.1.as_ref().unwrap().bytes, surfaces::ESTIMATE / 4);
        assert!(!choice.wants(Part::Surface));
        assert!(run(
            &[Part::Surface],
            &choice,
            &target,
            dir.path(),
            &Monitor::default()
        )[0]
        .1
        .is_err());
        choice.surface = true;
        assert!(choice.wants(Part::Surface));
        let cancelled = Monitor::default();
        cancelled.cancel();
        assert_eq!(
            run(&[Part::Surface], &choice, &target, dir.path(), &cancelled),
            vec![(Part::Surface, Err(CANCELLED.into()))]
        );
        for reach in [Reach::Route, Reach::Spain] {
            choice.reach = reach;
            assert!(!choice.wants(Part::Surface));
            assert!(!choice.parts().any(|v| v == Part::Surface));
        }
        choice.reach = Reach::View;
        choice.cell_m = Some(2_000);
        assert!(!choice.wants(Part::Surface));
        choice.cell_m = None;
        choice.center = Some([0., 0.]);
        assert!(!choice.wants(Part::Surface));
        choice.center = None;
        assert!(!choice.wants(Part::Surface));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn only_what_is_missing_is_counted_and_nothing_uses_the_network() {
        let dir = tempfile::tempdir().unwrap();
        let choice = Choice {
            topo: true,
            px: Some(1280),
            ..Choice::default()
        };
        let empty = estimate(&choice, &here(), dir.path());
        assert_eq!(empty.len(), 4);
        for (part, size) in &empty {
            let size = size.as_ref().unwrap();
            assert!(size.bytes > 0 && !size.have, "{part:?}");
        }
        // Every sheet of the plan is on disk: nothing left of the photo.
        let plan = photo_plan(&choice, &here(), Layer::Aerial, dir.path()).unwrap();
        for sheet in &plan.sheets {
            let base = sheet.base(dir.path());
            image::RgbImage::new(sheet.width, sheet.width)
                .save_with_format(base.with_extension("map"), image::ImageFormat::Png)
                .unwrap();
            std::fs::write(
                base.with_extension("json"),
                serde_json::to_vec(sheet).unwrap(),
            )
            .unwrap();
        }
        let after = estimate(&choice, &here(), dir.path());
        assert_eq!(
            after[1].1,
            Ok(Size {
                bytes: 0,
                have: true
            })
        );
        assert!(
            after[2].1.as_ref().unwrap().bytes > 0,
            "topo is another map"
        );
    }

    #[test]
    fn the_country_is_only_streets_and_a_huge_frame_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let spain = Choice {
            reach: Reach::Spain,
            ..Choice::default()
        };
        assert!(spain.wants(Part::Streets) && !spain.wants(Part::Aerial));
        let sizes = estimate(&spain, &here(), dir.path());
        assert!(sizes[0].1.as_ref().unwrap().bytes > 1_000_000);
        assert!(sizes[1].1.is_err() && sizes[3].1.is_err());
        let wide = Target {
            view: Some(Area::gps(-9., 36., 3., 43.)),
            route: Vec::new(),
        };
        let choice = Choice::default();
        for (part, size) in estimate(&choice, &wide, dir.path()) {
            assert!(size.is_err(), "{part:?}");
        }
        let nowhere = Target::default();
        assert!(estimate(&choice, &nowhere, dir.path())[0].1.is_err());
    }

    #[test]
    fn rare_settings_stay_inside_what_the_servers_accept() {
        let choice = Choice {
            detail: 9,
            px: Some(123),
            cell_m: Some(1),
            relief_zoom: Some(30),
            street_zoom: Some(1),
            ..Choice::default()
        };
        assert_eq!(choice.sheet(Layer::Aerial), (250., 4096));
        assert_eq!(choice.relief_zoom(), dem::MAX_ZOOM);
        assert_eq!(choice.street_zoom(), 6);
    }

    #[test]
    fn a_cancelled_download_touches_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let monitor = Monitor::default();
        monitor.cancel();
        let done = run(&PARTS, &Choice::default(), &here(), dir.path(), &monitor);
        assert_eq!(done.len(), 4);
        assert!(done.iter().all(|(_, r)| *r == Err(CANCELLED.into())));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}
