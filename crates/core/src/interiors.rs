//! Furnished indoor free-flight courses, in metres. Only the decorative
//! finishes are GPU-specific. Each obstruction exists in the same list used
//! by both cameras, the guard contacts, ground effect and the floor plan.
use crate::demo_workshop::BOXES;
use std::sync::OnceLock;

type Solid = [f64; 7];

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Interior {
    #[default]
    Workshop,
    Loft,
    Museum,
    Garage,
}

impl Interior {
    pub const NEW: [Self; 3] = [Self::Loft, Self::Museum, Self::Garage];

    pub fn id(self) -> &'static str {
        match self {
            Self::Workshop => "room",
            Self::Loft => "loft",
            Self::Museum => "museum",
            Self::Garage => "garage",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::NEW
            .into_iter()
            .chain([Self::Workshop])
            .find(|r| r.id() == id)
    }

    pub fn boxes(self) -> &'static [Solid] {
        static LOFT: OnceLock<Vec<Solid>> = OnceLock::new();
        static MUSEUM: OnceLock<Vec<Solid>> = OnceLock::new();
        static GARAGE: OnceLock<Vec<Solid>> = OnceLock::new();
        match self {
            Self::Workshop => BOXES,
            Self::Loft => LOFT.get_or_init(loft),
            Self::Museum => MUSEUM.get_or_init(museum),
            Self::Garage => GARAGE.get_or_init(garage),
        }
    }
}

// Material numbers shared by the software palette and interior shaders.
const LAMP: f64 = 7.;
const GLASS: f64 = 8.;
const PLASTER: f64 = 12.;
pub(crate) const OAK: f64 = 13.;
pub(crate) const IRON: f64 = 14.;
pub(crate) const LINEN: f64 = 15.;
pub(crate) const SIENNA: f64 = 16.;
pub(crate) const BOOKS: f64 = 17.;
pub(crate) const BRASS: f64 = 18.;
const PRINT: f64 = 19.;
const STONE: f64 = 20.;
const CEMENT: f64 = 21.;
const COLUMN: f64 = 22.;
pub(crate) const PIPE: f64 = 23.;
pub(crate) const SHUTTER: f64 = 24.;
const EXIT: f64 = 25.;
pub(crate) const RUG: f64 = 26.;
pub(crate) const SAGE: f64 = 27.;
const MARBLE: f64 = 28.;
pub(crate) const EMBER: f64 = 29.;
pub(crate) const ARCH: f64 = 30.;
const POT: f64 = 31.;
pub(crate) const LEAVES: f64 = 32.;

fn shell(daylight: bool) -> Vec<Solid> {
    let mut room = BOXES[..6].to_vec();
    for b in &mut room[1..] {
        b[6] = if daylight { PLASTER } else { CEMENT };
    }
    if daylight {
        // Borrow just the two west window assemblies and the north transom.
        // Leave the complete outer wall behind each pane to stop the aircraft.
        let first = BOXES.iter().position(|b| b[6] == GLASS).unwrap();
        for b in &BOXES[first..] {
            if b[2] >= 3.7 {
                break;
            }
            let mut item = *b;
            if item[6] != GLASS {
                item[6] = IRON;
            }
            room.push(item);
        }
        for y in [-3., 5.] {
            room.push([-5.98, y, 0.96, -5.75, y + 5.8, 1.015, OAK]);
        }
    }
    room
}

fn table(room: &mut Vec<Solid>, x: f64, y: f64, w: f64, d: f64, h: f64, material: f64) {
    room.push([x, y, h - 0.065, x + w, y + d, h, material]);
    for a in [x + 0.07, x + w - 0.135] {
        for b in [y + 0.07, y + d - 0.135] {
            room.push([a, b, 0., a + 0.065, b + 0.065, h - 0.065, IRON]);
        }
    }
}

fn loft() -> Vec<Solid> {
    let mut r = shell(true);
    // Lounge, a full-height bookcase and a second route through the side aisle.
    r.extend([
        [-5.99, 4.0, 0., -4.77, 4.18, 4., PLASTER],
        [-3.38, 4., 0., -1.11, 4.18, 4., PLASTER],
        [1.11, 4., 0., 6., 4.18, 4., PLASTER],
        [-6., 4., 2.83, 6., 4.18, 4., PLASTER],
        [-1.12, 3.94, 0., -1.04, 4.24, 2.83, OAK],
        [1.04, 3.94, 0., 1.12, 4.24, 2.83, OAK],
        [-1.12, 3.94, 2.78, 1.12, 4.24, 2.88, OAK],
        [-3.23, 3.93, 0.9, -1.34, 3.995, 2.86, IRON],
        [-3.17, 3.89, 0.96, -1.4, 3.93, 2.8, PRINT],
        [-5.12, -1.77, 0., -1.16, 2.13, 0.014, RUG],
        [-4.94, -1.52, 0.11, -3.96, 1.81, 0.31, OAK],
        [-5.02, -1.61, 0.18, -4.76, 1.91, 0.96, LINEN],
        [-4.96, -1.68, 0.08, -3.89, -1.5, 0.72, LINEN],
        [-4.96, 1.8, 0.08, -3.89, 1.98, 0.72, LINEN],
        [-4.54, 0.85, 0.14, -3.26, 1.78, 0.48, LINEN],
        [-2.94, -0.23, 0.43, -2.16, 0.24, 0.48, BOOKS],
        [-2.8, -0.19, 0.48, -2.21, 0.13, 0.53, SIENNA],
        [2., 3.45, 0., 5.72, 3.98, 0.49, OAK],
        [2., 3.78, 0.49, 5.72, 3.98, 3.52, SAGE],
        [5.51, -3.75, 0., 5.99, 2.97, 0.88, OAK],
        [5.41, -3.85, 0.88, 6., 3.04, 0.96, MARBLE],
        [5.56, -3.72, 1.75, 6., 2.98, 3.32, SAGE],
        [5.51, -3.54, 1.72, 5.63, 2.86, 1.75, LAMP],
        [2.28, -1.81, 0., 3.21, 1.67, 0.94, SAGE],
        [2.12, -2.04, 0.94, 3.32, 1.93, 1.02, MARBLE],
        [-5.83, -3.94, 0., 5.83, -3.74, 0.15, OAK],
    ]);
    for i in 0..3 {
        let y = -1.49 + i as f64 * 1.10;
        r.push([-4.78, y, 0.29, -3.91, y + 1.075, 0.51, LINEN]);
        r.push([
            -4.77,
            y,
            0.50,
            -4.51,
            y + 1.075,
            0.94,
            if i == 1 { SIENNA } else { LINEN },
        ]);
        let b = y + 0.37;
        r.push([2.67, b, 2.52, 2.69, b + 0.02, 4., IRON]);
        r.push([2.43, b - 0.22, 2.43, 2.93, b + 0.24, 2.56, BRASS]);
        r.push([2.45, b - 0.2, 2.41, 2.91, b + 0.22, 2.43, LAMP]);
    }
    for i in 0..6 {
        let x = 2. + 0.73 * i as f64;
        r.push([x, 3.47, 0.49, x + 0.066, 3.81, 3.54, OAK]);
        let z = 0.49 + 0.6 * i as f64;
        r.push([2., 3.46, z, 5.72, 3.79, z + 0.05, OAK]);
        if i < 5 {
            for j in 0..5 {
                if (i + 3 * j) % 4 == 0 {
                    continue;
                }
                let h = 0.21 + 0.04 * ((i * 3 + j) % 5) as f64;
                let b = 2.1 + j as f64 * 0.73;
                r.push([b, 3.501, z + 0.05, b + 0.52, 3.77, z + 0.05 + h, BOOKS]);
            }
        }
    }
    table(&mut r, -3.04, -0.81, 1.05, 1.9, 0.43, OAK);
    table(&mut r, -1.53, 6.51, 3.06, 1.38, 0.87, OAK);
    for x in [-1.14, -0.29, 0.56] {
        for y in [5.85, 8.03] {
            table(&mut r, x, y, 0.58, 0.55, 0.47, SAGE);
            let b = if y < 6. { y } else { y + 0.5 };
            r.push([x, b, 0.47, x + 0.58, b + 0.055, 0.96, SAGE]);
        }
    }
    for x in [-0.86, 0.86] {
        r.push([x, 7.2, 2.26, x + 0.015, 7.215, 4., IRON]);
    }
    r.push([-1.3, 7.12, 2.21, 1.3, 7.29, 2.28, BRASS]);
    r.push([-1.28, 7.14, 2.19, 1.28, 7.27, 2.21, LAMP]);
    for i in 0..22 {
        let x = 2.2 + i as f64 * 0.11;
        r.push([x, 9.43, 0., x + 0.063, 9.6, 4., OAK]);
    }
    for y in [-2.55, 2.92, 5., 9.85] {
        r.push([-6., y, 3.74, 6., y + 0.16, 4., OAK]);
    }
    r.push([1.98, 11.91, 0.79, 5.25, 11.99, 3.1, IRON]);
    r.push([2.03, 11.87, 0.84, 5.2, 11.91, 3.05, PRINT]);
    // Each plant has a physical pot, rim and a conservative canopy envelope.
    for (x, y, z, s) in [
        (-2.87, 3.32, 0., 1.16),
        (-5.35, -2.61, 0., 1.29),
        (4.72, 7.23, 0., 1.),
        (-3.54, 10.58, 0., 1.32),
        (2.68, 1.22, 1.02, 0.44),
        (-0.55, 7.23, 0.87, 0.32),
    ] {
        for (w, lo, hi, mat) in [
            (0.157, 0., 0.35, POT),
            (0.18, 0.35, 0.407, POT),
            (0.385, 0.407, 1.42, LEAVES),
        ] {
            r.push([
                x - s * w,
                y - s * w,
                z + s * lo,
                x + s * w,
                y + s * w,
                z + s * hi,
                mat,
            ]);
        }
    }
    r
}

fn museum() -> Vec<Solid> {
    let mut r = shell(true);
    // An axial enfilade, low flanking passages, and a pair of nested open
    // bronze portals. Fly down the sight line or weave through the sculpture.
    for y in [3.65, 8.7] {
        for x in [-5.99, -3.5, 1.4, 4.95] {
            let end = if x < -5. {
                -4.95
            } else if x < 0. {
                -1.4
            } else if x < 4. {
                3.5
            } else {
                6.
            };
            r.push([x, y, 0., end, y + 0.42, 4., STONE]);
        }
        r.push([-1.4, y, 3.51, 1.4, y + 0.42, 4., STONE]);
        for x in [-4.95, 3.5] {
            r.push([x, y, 2.23, x + 1.45, y + 0.42, 4., STONE]);
        }
        // Angle sampling bounds the difference between the vaulted soffit
        // and the collision hull even at the nearly vertical spring line.
        let step = std::f64::consts::FRAC_PI_2 / 44.;
        for i in 0..44 {
            let theta = i as f64 * step;
            let x = 1.4 * theta.sin();
            let end = 1.4 * (theta + step).sin();
            let h = 2.09 + 1.4 * (theta + 0.5 * step).cos();
            for (a, b) in [(x, end), (-end, -x)] {
                r.push([a, y, h, b, y + 0.42, 3.51, ARCH]);
            }
        }
        for x in [-2.45, 2.45] {
            r.push([x - 0.69, y - 0.085, 0.91, x + 0.69, y - 0.01, 2.88, IRON]);
            r.push([x - 0.65, y - 0.1, 0.95, x + 0.65, y - 0.085, 2.84, PRINT]);
        }
    }
    for (y, width, base) in [(5.43, 1.13, 0.39), (6.16, 0.96, 0.53), (6.89, 0.79, 0.67)] {
        for x in [-width, width - 0.1] {
            r.push([x, y, base, x + 0.1, y + 0.15, 3.28 - base, BRASS]);
        }
        for z in [base, 3.18 - base] {
            r.push([-width + 0.1, y, z, width - 0.1, y + 0.15, z + 0.1, BRASS]);
        }
        r.push([-0.25, y, 0., 0.25, y + 0.15, base, IRON]);
    }
    for y in [-2.6, 1.2, 5.9, 9.98] {
        r.push([-5.26, y, 3.84, 5.26, y + 0.061, 4., IRON]);
        for x in [-3.4, -1.7, 1.55, 3.25] {
            r.push([x, y - 0.07, 3.74, x + 0.19, y + 0.131, 3.84, LAMP]);
        }
        r.push([5.91, y - 1.01, 0.85, 5.99, y + 1.01, 3.13, BRASS]);
        r.push([5.88, y - 0.94, 0.92, 5.91, y + 0.94, 3.06, PRINT]);
    }
    for x in [-3.1, 3.1] {
        table(&mut r, x - 0.45, -1.53, 0.9, 2.83, 0.49, OAK);
        r.push([x - 0.49, 5.63, 0., x + 0.49, 6.61, 0.78, MARBLE]);
        for i in 0..15 {
            let dx = 0.027 * i as f64;
            let y = 6.12 + 0.29 * (i as f64 * 0.39).sin();
            r.push([
                x - 0.42 + dx,
                y - 0.28,
                0.78 + 0.115 * i as f64,
                x + 0.42 - dx,
                y + 0.28,
                0.895 + 0.115 * i as f64,
                SIENNA,
            ]);
        }
    }
    for x in [-5.31, 5.18] {
        r.push([x, -4., 3.93, x + 0.13, 12., 4., LAMP]);
    }
    r.push([-3.5, -3.95, 0.62, 3.5, -3.8, 3.28, IRON]);
    r.push([-3.44, -3.8, 0.68, 3.44, -3.76, 3.22, PRINT]);
    r
}

fn garage() -> Vec<Solid> {
    let mut r = shell(false);
    for y in [-2.82, 2.04, 6.88, 11.26] {
        r.push([-6., y, 3.28, 6., y + 0.46, 4., CEMENT]);
        for x in [-2.49, 1.89] {
            r.push([x, y - 0.07, 0., x + 0.60, y + 0.53, 3.28, COLUMN]);
            r.push([x - 0.05, y - 0.12, 0., x + 0.65, y + 0.58, 0.17, IRON]);
        }
        for x in [-5.35, -0.94, 3.47] {
            r.push([x, y - 0.04, 3.18, x + 1.88, y + 0.5, 3.28, IRON]);
            r.push([x + 0.055, y + 0.12, 3.13, x + 1.825, y + 0.34, 3.18, LAMP]);
        }
    }
    for x in [-3.3, -3.08, 1.24, 1.53, 5.46] {
        r.push([x, -4., 2.96, x + 0.13, 12., 3.09, PIPE]);
        for y in [-2.75, 2.11, 6.95, 11.33] {
            r.push([x - 0.035, y, 2.93, x + 0.165, y + 0.09, 3.28, IRON]);
        }
    }
    for x in [-5.99, 5.89] {
        for y in [-1.97, 3.03, 7.93] {
            r.push([x, y, 0., x + 0.1, y + 3.46, 2.59, SHUTTER]);
        }
    }
    for y in [-0.31, 4.5, 9.39] {
        for x in [-5.2, 4.18] {
            r.push([x, y, 0., x + 0.99, y + 0.16, 0.132, COLUMN]);
        }
    }
    // A one-sided boom with a pedestrian gap, and a clear aisle on either side.
    r.extend([
        [-2.47, 7.53, 0., -1.95, 8.14, 1.28, PIPE],
        [-2.33, 7.68, 1.05, 1.16, 7.78, 1.2, EMBER],
        [-1.79, 11.79, 0., 1.79, 11.97, 2.83, SHUTTER],
        [-1.81, 11.67, 2.81, 1.81, 11.93, 2.89, EMBER],
        [-0.55, 11.69, 2.96, 0.55, 11.95, 3.24, EXIT],
        [-1.43, -3.92, 0., 1.43, -3.82, 2.53, SHUTTER],
        [-0.52, -3.84, 2.64, 0.52, -3.75, 2.92, EXIT],
        [3.42, 2.91, 0., 5.37, 3.97, 1.14, CEMENT],
        [3.64, 3.08, 1.14, 4.74, 3.88, 1.94, IRON],
    ]);
    r
}
