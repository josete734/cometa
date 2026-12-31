//! What the page needs to draw El Encinar, built once from the same terrain and
//! trees the simulator collides with, and lent to it as one binary file.

use std::sync::OnceLock;

use cometa_core::demo::HOME;
use cometa_core::demo_ortho;
use cometa_core::demo_world::{Kind, Landscape, Tree, World};
use serde_json::{json, Value};

use crate::bridge::Loan;

/// Genera una rejilla plana en `[-half_m, half_m]^2` con `cells × cells` celdas,
/// omitiendo las celdas cuyo centro cae dentro de `[-hole_m, hole_m]^2`.
fn build_ring_mesh(cells: u32, half_m: f32, hole_m: f32) -> (Vec<[f32; 2]>, Vec<u32>) {
    let n = cells + 1;
    let step = (2.0 * half_m) / cells as f32;
    let mut verts = Vec::with_capacity((n * n) as usize);
    for j in 0..n {
        let y = -half_m + j as f32 * step;
        for i in 0..n {
            let x = -half_m + i as f32 * step;
            verts.push([x, y]);
        }
    }
    let mut indices = Vec::with_capacity((cells * cells * 6) as usize);
    for j in 0..cells {
        let cy = -half_m + (j as f32 + 0.5) * step;
        for i in 0..cells {
            let cx = -half_m + (i as f32 + 0.5) * step;
            if hole_m > 0.0 && cx.abs() < hole_m && cy.abs() < hole_m {
                continue;
            }
            let a = j * n + i;
            let b = a + 1;
            let c = a + n;
            let d = c + 1;
            // CCW viendo desde +Z (arriba).
            indices.extend_from_slice(&[a, b, d, a, d, c]);
        }
    }
    (verts, indices)
}

/// Instancia por árbol (32 bytes, divisor=1).
#[derive(Clone, Copy, Debug, PartialEq)]
struct TreeInstance {
    /// `[e, n, base_z, height]`
    pos_h: [f32; 4],
    /// `[crown_r, trunk_r, yaw_rad, seed_unit]`
    shape: [f32; 4],
}

impl TreeInstance {
    fn from_tree(t: &Tree) -> Self {
        let seed_unit = (t.seed as f64 / f64::from(u32::MAX)) as f32;
        let yaw_rad = seed_unit * std::f32::consts::TAU;
        Self {
            pos_h: [t.e as f32, t.n as f32, t.base as f32, t.height as f32],
            shape: [t.crown_r as f32, t.trunk_r() as f32, yaw_rad, seed_unit],
        }
    }
}

// ---------------------------------------------------------------------------
// The file: a JSON header, then the arrays it points into.
// ---------------------------------------------------------------------------

/// Side of the blur at the edge of each photo mosaic, in photo pixels.
const FADE_PX: f32 = 48.0;

#[derive(Default)]
struct Arrays(Vec<u8>);

impl Arrays {
    fn add(&mut self, len: usize, bytes: impl Iterator<Item = [u8; 4]>) -> Value {
        let at = self.0.len();
        self.0.extend(bytes.flatten());
        json!({"at": at, "len": len})
    }
    fn floats(&mut self, values: impl ExactSizeIterator<Item = f32>) -> Value {
        self.add(values.len(), values.map(f32::to_le_bytes))
    }
    fn ints(&mut self, values: &[u32]) -> Value {
        self.add(values.len(), values.iter().map(|v| v.to_le_bytes()))
    }
}

fn pack(world: &World, ortho: &[Value], mean: [f32; 3]) -> Vec<u8> {
    let mut data = Arrays::default();
    let (nx, ny, cell, west, south, heights) = world.grid();
    let heights = data.floats(heights.iter().copied());
    // El Encinar has three rings. Cliff faces use a single reusable 64×64
    // patch at native grid spacing, instanced only inside the camera frustum.
    let patches: &[(u32, f32, f32)] = if world.landscape() == Landscape::Encinar {
        &[(160, 240.0, 0.0), (128, 850.0, 215.0), (96, 3400.0, 780.0)]
    } else {
        &[(64, 32. * cell as f32, 0.)]
    };
    let rings: Vec<_> = patches
        .iter()
        .copied()
        .map(|(cells, half, hole): (u32, f32, f32)| {
            let (verts, indices) = build_ring_mesh(cells, half, hole);
            let verts: Vec<f32> = verts.into_iter().flatten().collect();
            json!({
                "step": 2.0 * half / cells as f32,
                "verts": data.floats(verts.into_iter()),
                "indices": data.ints(&indices),
            })
        })
        .collect();
    let trees: Vec<_> = [
        Kind::Encina,
        if world.landscape() == Landscape::Alba {
            Kind::Fir
        } else {
            Kind::Pino
        },
        Kind::Matorral,
    ]
    .into_iter()
    .map(|kind| {
        let stand: Vec<f32> = world
            .trees()
            .iter()
            .filter(|t| t.kind == kind)
            .flat_map(|t| {
                let tree = TreeInstance::from_tree(t);
                tree.pos_h.into_iter().chain(tree.shape)
            })
            .collect();
        let unit = Tree {
            e: 0.0,
            n: 0.0,
            base: 0.0,
            height: 1.0,
            crown_r: 1.0,
            kind,
            hero: 0,
            seed: 0,
        };
        let (at, half) = unit.crown();
        json!({"crown": [at, half], "stand": data.floats(stand.into_iter())})
    })
    .collect();
    let surface = data.add(world.surface().len(), world.surface().iter().copied());
    let mut head = json!({
        "site":world.landscape().id(),"surface":surface,
        "grid": {"nx": nx, "ny": ny, "cell": cell, "west": west, "south": south, "heights": heights},
        "rings": rings,
        "trees": trees,
        "workshop": cometa_core::demo_workshop::BOXES,
        "interiors": cometa_core::interiors::Interior::NEW.into_iter().map(|r| (r.id(),r.boxes())).collect::<std::collections::BTreeMap<_,_>>(),
        "ortho": ortho,
        "mean": mean,
        "sun": world.landscape().sun(),
    })
    .to_string()
    .into_bytes();
    // The arrays must start on a multiple of four for the page to view them.
    head.resize(head.len().next_multiple_of(4), b' ');
    let mut out = (head.len() as u32).to_le_bytes().to_vec();
    out.extend(head);
    out.extend(data.0);
    out
}

/// Where each photo sits, in its own texture coordinates, and the colour of the
/// ground beyond them.
fn photos() -> (Vec<Value>, [f32; 3]) {
    let Some(mosaics) = demo_ortho::gpu_mosaics(HOME) else {
        return (Vec::new(), [0.54, 0.52, 0.41]);
    };
    let ortho = mosaics
        .iter()
        .map(|m| {
            let (w, h, k) = (m.width as f32, m.height as f32, m.px_per_m);
            json!({
                "xform": [m.home_px[0] as f32 / w, m.home_px[1] as f32 / h, k as f32 / w, k as f32 / h],
                "fade": [FADE_PX / w, FADE_PX / h],
            })
        })
        .collect();
    (ortho, demo_ortho::GPU_MEAN)
}

/// Shaded relief, looking straight down. No map tiles or geographic data.
fn overview(w: &World, close: bool) -> Vec<u8> {
    let dim = if close { 1536u32 } else { 1024 };
    let pixel = if close { 64. } else { 768. } / f64::from(dim);
    let half = 0.5 * f64::from(dim);
    let [sx, sy, sz] = w.landscape().sun();
    let mut image = image::RgbImage::from_fn(dim, dim, |x, y| {
        let e = (x as f64 + 0.5 - half) * pixel;
        let n = (half - 0.5 - y as f64) * pixel;
        let [a, b, c] = w.normal(e, n);
        let z = w.ground_h(e, n);
        let mut pigment = w.landscape().pigment(z, c, 0.);
        let mut shade = 0.56 + 0.53 * (a * sx + b * sy + c * sz).max(0.);
        let r = e.hypot(n);
        if r < 2.27 {
            // Same two uprights, crossbar and circle as the FPV mat.
            let mark = (r - 1.95).abs() < 0.1
                || ((e.abs() - 0.675).abs() < 0.125 && n.abs() < 1.)
                || (e.abs() < 0.8 && n.abs() < 0.12);
            pigment = if mark {
                [224., 219., 205.]
            } else {
                [45., 53., 61.]
            };
        } else if close && !w.landscape().water(z) {
            shade *= w.landscape().path_detail(e, n);
        }
        image::Rgb(pigment.map(|v| (v * shade) as u8))
    });
    for tree in w.trees() {
        let x = (half + tree.e / pixel) as i32;
        let y = (half - tree.n / pixel) as i32;
        let r = (tree.crown_r / pixel).ceil() as i32;
        if x < -r || y < -r || x - r >= dim as i32 || y - r >= dim as i32 {
            continue;
        }
        for i in -r..=r {
            for j in -r..=r {
                if i * i + j * j <= r * r {
                    if let Some(px) = image.get_pixel_mut_checked((x + i) as u32, (y + j) as u32) {
                        *px = image::Rgb([43, 65, 41]);
                    }
                }
            }
        }
    }
    let mut bytes = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 92)
        .encode_image(&image)
        .expect("fixed RGB raster");
    bytes
}

/// `scene/<version>/…` of the page. Built on the server's thread when first asked.
pub(super) fn lend(rest: &str, _query: &str) -> Option<Loan> {
    static SCENE: OnceLock<Vec<u8>> = OnceLock::new();
    let file = rest
        .strip_prefix(env!("CARGO_PKG_VERSION"))?
        .strip_prefix('/')?;
    if let Some((id, part)) = file.split_once('/') {
        static FIELDS: [OnceLock<Vec<u8>>; 3] = [const { OnceLock::new() }; 3];
        static INSETS: [OnceLock<Vec<u8>>; 3] = [const { OnceLock::new() }; 3];
        static CHARTS: [OnceLock<Vec<u8>>; 3] = [const { OnceLock::new() }; 3];
        let site = Landscape::from_id(id)?;
        let slot = Landscape::NEW.iter().position(|&s| s == site)?;
        let (mime, bytes) = match part {
            "scene.bin" => (
                "application/octet-stream",
                FIELDS[slot].get_or_init(|| pack(site.world(), &[], [0.48, 0.52, 0.37])),
            ),
            "map.jpg" => (
                "image/jpeg",
                CHARTS[slot].get_or_init(|| overview(site.world(), false)),
            ),
            "pad.jpg" => (
                "image/jpeg",
                INSETS[slot].get_or_init(|| overview(site.world(), true)),
            ),
            _ => return None,
        };
        return Some(Loan::Bytes(mime, bytes.as_slice().into()));
    }
    if file == "scene.bin" {
        let scene = SCENE.get_or_init(|| {
            let (ortho, mean) = photos();
            pack(World::bundled(), &ortho, mean)
        });
        return Some(Loan::Bytes(
            "application/octet-stream",
            scene.as_slice().into(),
        ));
    }
    let level: usize = file
        .strip_prefix("ortho")?
        .strip_suffix(".jpg")?
        .parse()
        .ok()?;
    let photo = demo_ortho::gpu_jpegs().get(level).copied()?;
    Some(Loan::Bytes("image/jpeg", photo.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "exports the original maps for the offline WebGL image tests"]
    fn export_simulator_fields() {
        let root = std::path::PathBuf::from(std::env::var_os("COMETA_SCENE_EXPORT").unwrap());
        // Deterministic stick runs with the production physics and lens.
        use cometa_core::demo_sim::{Sim, SimConfig, SimInput, View};
        for room in cometa_core::interiors::Interior::NEW {
            let folder = root.join(room.id());
            std::fs::create_dir_all(&folder).unwrap();
            let mut sim = Sim::new(&cometa_core::demo::demo_snapshot());
            sim.reset_indoor(false, room);
            let cfg = SimConfig {
                gain: 0.6,
                batt_land_soc: 15,
                geofence_alt_m: 60.,
                geofence_dist_m: 60.,
                geofence_land: false,
            };
            let mut poses = vec![];
            for frame in 0..180 {
                let mut stick = SimInput::neutral();
                stick.pitch = 0.6;
                if frame < 42 {
                    // Raise the gimbal a little during the low garage pass.
                    stick.gimbal = if room.id() == "garage" { 0.072 } else { 0.029 };
                }
                let p = sim.pose();
                let target = match room.id() {
                    "garage" => 0.65,
                    "museum" => 1.65,
                    _ => 1.59,
                };
                stick.throttle = ((target - p.up) * 0.85).clamp(-0.4, 0.4);
                stick.roll = 0.115 * (std::f64::consts::TAU * frame as f64 / 84.).sin();
                sim.step(1. / 30., &stick, &cfg);
                let p = sim.pose();
                let v = View::new(&p);
                let [load, air, impact, material] = sim.sound_state();
                let [distance, closing, pan] = sim.listener();
                assert_eq!(sim.contact_count(), 0);
                poses.push(json!({
                    "at":v.pos,"r":v.r,"u":v.u,"f":v.f,"time":p.time,"tan":p.hfov_tan(),"drone":[p.e,p.n,p.up],
                    "rotors":{"load":load,"air":air,"impact":impact,"material":material,"contacts":0,
                    "epoch":1,"distance":distance,"closing":closing,"pan":pan,"shafts":sim.shaft_hz(),
                    "whoop":false,"inside":true,"interior":room.id(),"volume":0.76}
                }));
            }
            let p = sim.pose();
            println!("{} end {:.2} {:.2} {:.2}", room.id(), p.e, p.n, p.up);
            assert!(p.n > 8.6);
            std::fs::write(
                folder.join("flight.json"),
                serde_json::to_vec(&poses).unwrap(),
            )
            .unwrap();
        }
        for site in Landscape::NEW {
            let folder = root.join(site.id());
            std::fs::create_dir_all(&folder).unwrap();
            for name in ["scene.bin", "map.jpg", "pad.jpg"] {
                let Some(Loan::Bytes(_, data)) = lend(
                    &format!("{}/{}/{name}", env!("CARGO_PKG_VERSION"), site.id()),
                    "",
                ) else {
                    panic!()
                };
                std::fs::write(folder.join(name), &data).unwrap();
            }
        }
    }

    #[test]
    fn original_sites_lend_only_the_requested_field_and_its_local_chart() {
        let request = |name: &str| lend(&format!("{}/{name}", env!("CARGO_PKG_VERSION")), "");
        for bad in [
            "salina/ortho0.jpg",
            "woods/scene.bin",
            "cobre/../scene.bin",
            "alba/",
            "other/map.jpg",
        ] {
            assert!(request(bad).is_none());
        }
        for site in Landscape::NEW {
            let Some(Loan::Bytes("application/octet-stream", data)) =
                request(&format!("{}/scene.bin", site.id()))
            else {
                panic!()
            };
            let length = u32::from_le_bytes(data[..4].try_into().unwrap()) as usize;
            let info: Value = serde_json::from_slice(&data[4..4 + length]).unwrap();
            assert_eq!(info["site"], site.id());
            assert_eq!(info["ortho"], serde_json::json!([]));
            assert_eq!(info["surface"]["len"], 769 * 769);
            assert_eq!(info["rings"].as_array().unwrap().len(), 1);
            let tile = &info["rings"][0];
            assert_eq!(tile["step"], info["grid"]["cell"]);
            assert_eq!(tile["verts"]["len"], 65 * 65 * 2);
            assert_eq!(tile["indices"]["len"], 64 * 64 * 6);
            let Some(Loan::Bytes("image/jpeg", chart)) = request(&format!("{}/map.jpg", site.id()))
            else {
                panic!()
            };
            assert!(chart.starts_with(&[255, 216, 255]));
        }
    }

    #[test]
    fn terrain_rings_omit_inner_hole() {
        let (v0, i0) = build_ring_mesh(16, 160.0, 0.0);
        assert_eq!(v0.len(), 17 * 17);
        assert_eq!(i0.len(), 16 * 16 * 6);
        let (_, i1) = build_ring_mesh(16, 160.0, 80.0);
        assert!(i1.len() < i0.len() && !i1.is_empty());
    }

    #[test]
    fn the_lent_scene_holds_together_and_only_answers_its_own_names() {
        let url = |file: &str| format!("{}/{file}", env!("CARGO_PKG_VERSION"));
        let Some(Loan::Bytes(_, file)) = lend(&url("scene.bin"), "") else {
            panic!("no scene");
        };
        let length = u32::from_le_bytes(file[..4].try_into().unwrap()) as usize;
        let head: Value = serde_json::from_slice(&file[4..4 + length]).unwrap();
        for site in cometa_core::interiors::Interior::NEW {
            assert_eq!(
                head["interiors"][site.id()].as_array().unwrap().len(),
                site.boxes().len()
            );
        }
        let data = file.len() - 4 - length;
        fn arrays(value: &Value, out: &mut Vec<(usize, usize)>) {
            if let (Some(at), Some(len)) = (value["at"].as_u64(), value["len"].as_u64()) {
                out.push((at as usize, len as usize));
            }
            match value {
                Value::Array(items) => items.iter().for_each(|v| arrays(v, out)),
                Value::Object(fields) => fields.values().for_each(|v| arrays(v, out)),
                _ => {}
            }
        }
        let mut found = Vec::new();
        arrays(&head, &mut found);
        assert_eq!(found.len(), 2 + 3 * 2 + 3);
        assert!(found
            .iter()
            .all(|(at, len)| at % 4 == 0 && at + len * 4 <= data));
        assert_eq!(head["ortho"].as_array().unwrap().len(), 3);
        assert_eq!(head["workshop"], json!(cometa_core::demo_workshop::BOXES));
        let stands: usize = (0..3)
            .map(|i| head["trees"][i]["stand"]["len"].as_u64().unwrap() as usize / 8)
            .sum();
        assert_eq!(stands, World::bundled().trees().len());
        for level in 0..3 {
            assert!(lend(&url(&format!("ortho{level}.jpg")), "").is_some());
        }
        for bad in ["ortho3.jpg", "../scene.bin", "scene.bin/x", ""] {
            assert!(lend(&url(bad), "").is_none(), "{bad}");
        }
        assert!(lend("0/scene.bin", "").is_none());
    }
}
