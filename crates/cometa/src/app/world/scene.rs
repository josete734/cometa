//! What the page needs to draw El Encinar, built once from the same terrain and
//! trees the simulator collides with, and lent to it as one binary file.

use std::sync::OnceLock;

use cometa_core::demo::HOME;
use cometa_core::demo_ortho;
use cometa_core::demo_world::{Kind, Tree, World, SUN};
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
    // Three rings of ground, finer near the drone: ±240 m, ±850 m and ±3.4 km.
    let rings: Vec<_> = [(160, 240.0, 0.0), (128, 850.0, 215.0), (96, 3400.0, 780.0)]
        .into_iter()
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
    let trees: Vec<_> = [Kind::Encina, Kind::Pino, Kind::Matorral]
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
    let mut head = json!({
        "grid": {"nx": nx, "ny": ny, "cell": cell, "west": west, "south": south, "heights": heights},
        "rings": rings,
        "trees": trees,
        "workshop": cometa_core::demo_workshop::BOXES,
        "ortho": ortho,
        "mean": mean,
        "sun": SUN,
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

/// `scene/<version>/…` of the page. Built on the server's thread when first asked.
pub(super) fn lend(rest: &str, _query: &str) -> Option<Loan> {
    static SCENE: OnceLock<Vec<u8>> = OnceLock::new();
    let file = rest
        .strip_prefix(env!("CARGO_PKG_VERSION"))?
        .strip_prefix('/')?;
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
        assert_eq!(found.len(), 1 + 3 * 2 + 3);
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
