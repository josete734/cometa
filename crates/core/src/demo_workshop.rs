//! The practice workshop in metres, east/north/up. The GPU, software camera
//! and contact solver all use this exact layout, including the open shelf.
//! Material IDs: concrete, limewash, ceiling, plywood, steel, safety orange,
//! kraft paper, warm light, glass, teal paint, rubber and white paint.

use crate::demo_sim::{Pose, View};
use crate::demo_world::Hit;
use crate::video::RgbFrame;

/// Min corner, max corner, material. The landing circle is paint on the floor.
#[rustfmt::skip]
pub const BOXES: &[[f64; 7]] = &[
    // Envelope. Floor contact is resolved by the flight model.
    [-6.0, -4.0, -0.14, 6.0, 12.0, 0.0, 0.0],
    [-6.0, -4.0, 4.0, 6.0, 12.0, 4.14, 2.0],
    [-6.18, -4.0, 0.0, -6.0, 12.0, 4.0, 1.0],
    [6.0, -4.0, 0.0, 6.18, 12.0, 4.0, 1.0],
    [-6.0, -4.18, 0.0, 6.0, -4.0, 4.0, 1.0],
    [-6.0, 12.0, 0.0, 6.0, 12.18, 4.0, 1.0],
    // Opening 2.4 × 2.7 m. The shelf at its right is a second way through.
    [-6.0, 3.9, 0.0, -1.24, 4.1, 4.0, 1.0],
    [1.24, 3.9, 0.0, 2.4, 4.1, 4.0, 1.0],
    [4.8, 3.9, 0.0, 6.0, 4.1, 4.0, 1.0],
    [-1.24, 3.9, 2.76, 1.24, 4.1, 4.0, 1.0],
    [2.4, 3.9, 2.76, 4.8, 4.1, 4.0, 1.0],
    [-1.31, 3.84, 0.0, -1.2, 4.16, 2.7, 5.0],
    [1.2, 3.84, 0.0, 1.31, 4.16, 2.7, 5.0],
    [-1.31, 3.84, 2.7, 1.31, 4.16, 2.82, 5.0],
    [2.4, 3.69, 0.0, 2.47, 4.31, 2.76, 4.0],
    [4.73, 3.69, 0.0, 4.8, 4.31, 2.76, 4.0],
    [2.38, 3.68, 0.16, 4.82, 4.32, 0.22, 3.0],
    [2.38, 3.68, 0.94, 4.82, 4.32, 1.0, 3.0],
    [2.38, 3.68, 1.96, 4.82, 4.32, 2.02, 3.0],
    [2.38, 3.68, 2.7, 4.82, 4.32, 2.76, 3.0],
    [2.6, 3.75, 0.22, 3.27, 4.2, 0.83, 6.0],
    [3.35, 3.81, 0.22, 3.88, 4.16, 0.65, 9.0],
    [4.07, 3.77, 2.02, 4.55, 4.19, 2.57, 6.0],
    // Worktable, clear below the top. Tool case, vice and rubber mat.
    [-1.58, 6.32, 1.04, 1.58, 7.68, 1.16, 3.0],
    [-1.46, 6.45, 0.0, -1.34, 6.56, 1.04, 4.0],
    [-1.46, 7.45, 0.0, -1.34, 7.56, 1.04, 4.0],
    [1.34, 6.45, 0.0, 1.46, 6.56, 1.04, 4.0],
    [1.34, 7.45, 0.0, 1.46, 7.56, 1.04, 4.0],
    [-1.07, 6.55, 1.16, 0.5, 7.46, 1.18, 10.0],
    [0.82, 6.84, 1.16, 1.4, 7.37, 1.44, 9.0],
    [0.81, 6.82, 1.42, 1.41, 7.38, 1.49, 4.0],
    [-1.51, 6.45, 1.16, -1.23, 6.68, 1.31, 4.0],
    [-1.54, 6.46, 1.31, -1.2, 6.67, 1.4, 5.0],
    // Glazing divided into bays. Frames and transoms project into the room.
    [-5.99, -3.0, 1.05, -5.95, 2.8, 3.25, 8.0],
    [-6.0, -3.035, 1.0, -5.89, -2.965, 3.32, 4.0],
    [-6.0, -1.585, 1.0, -5.89, -1.515, 3.32, 4.0],
    [-6.0, -0.135, 1.0, -5.89, -0.065, 3.32, 4.0],
    [-6.0, 1.315, 1.0, -5.89, 1.385, 3.32, 4.0],
    [-6.0, 2.765, 1.0, -5.89, 2.835, 3.32, 4.0],
    [-6.0, -3.07, 1.0, -5.9, 2.87, 1.07, 4.0],
    [-6.0, -3.07, 2.49, -5.9, 2.87, 2.56, 4.0],
    [-6.0, -3.07, 3.25, -5.9, 2.87, 3.32, 4.0],
    [-5.99, 5.0, 1.05, -5.95, 10.8, 3.25, 8.0],
    [-6.0, 4.965, 1.0, -5.89, 5.035, 3.32, 4.0],
    [-6.0, 6.415, 1.0, -5.89, 6.485, 3.32, 4.0],
    [-6.0, 7.865, 1.0, -5.89, 7.935, 3.32, 4.0],
    [-6.0, 9.315, 1.0, -5.89, 9.385, 3.32, 4.0],
    [-6.0, 10.765, 1.0, -5.89, 10.835, 3.32, 4.0],
    [-6.0, 4.93, 1.0, -5.9, 10.87, 1.07, 4.0],
    [-6.0, 4.93, 2.49, -5.9, 10.87, 2.56, 4.0],
    [-6.0, 4.93, 3.25, -5.9, 10.87, 3.32, 4.0],
    [-5.0, 11.94, 1.48, 1.5, 12.0, 3.26, 8.0],
    [-5.04, 11.87, 1.42, -4.96, 12.0, 3.33, 4.0],
    [-3.74, 11.87, 1.42, -3.66, 12.0, 3.33, 4.0],
    [-2.44, 11.87, 1.42, -2.36, 12.0, 3.33, 4.0],
    [-1.14, 11.87, 1.42, -1.06, 12.0, 3.33, 4.0],
    [0.16, 11.87, 1.42, 0.24, 12.0, 3.33, 4.0],
    [1.46, 11.87, 1.42, 1.54, 12.0, 3.33, 4.0],
    [-5.04, 11.86, 1.42, 1.54, 12.0, 1.495, 4.0],
    [-5.04, 11.86, 3.26, 1.54, 12.0, 3.335, 4.0],
    // Ceiling beams and luminaires. The orange door is the lower route.
    [-6.0, -1.69, 3.73, 6.0, -1.51, 4.0, 4.0],
    [-3.1, -1.67, 3.67, -1.55, -1.53, 3.73, 7.0],
    [1.55, -1.67, 3.67, 3.1, -1.53, 3.73, 7.0],
    [-6.0, 2.31, 3.73, 6.0, 2.49, 4.0, 4.0],
    [-3.1, 2.33, 3.67, -1.55, 2.47, 3.73, 7.0],
    [1.55, 2.33, 3.67, 3.1, 2.47, 3.73, 7.0],
    [-6.0, 5.51, 3.73, 6.0, 5.69, 4.0, 4.0],
    [-3.1, 5.53, 3.67, -1.55, 5.67, 3.73, 7.0],
    [1.55, 5.53, 3.67, 3.1, 5.67, 3.73, 7.0],
    [-6.0, 9.51, 3.73, 6.0, 9.69, 4.0, 4.0],
    [-3.1, 9.53, 3.67, -1.55, 9.67, 3.73, 7.0],
    [1.55, 9.53, 3.67, 3.1, 9.67, 3.73, 7.0],
    // A low cabinet, a tool wall and benches along the perimeter.
    [-5.85, 0.55, 0.0, -5.04, 3.19, 0.88, 9.0],
    [-5.91, 0.46, 0.88, -4.96, 3.26, 0.98, 3.0],
    [-5.8, 2.1, 0.98, -5.25, 2.93, 1.54, 6.0],
    [-5.75, 1.2, 0.98, -5.24, 2.0, 1.25, 10.0],
    [5.89, -3.08, 0.97, 6.0, 2.78, 2.77, 9.0],
    [5.05, -3.25, 0.0, 5.93, 2.91, 0.91, 4.0],
    [4.98, -3.32, 0.91, 6.0, 3.0, 0.99, 3.0],
    [4.99, -2.9, 0.12, 5.05, -1.61, 0.82, 9.0],
    [4.96, -2.47, 0.69, 4.99, -2.04, 0.735, 11.0],
    [4.99, -1.46, 0.12, 5.05, -0.17, 0.82, 9.0],
    [4.96, -1.03, 0.69, 4.99, -0.6, 0.735, 11.0],
    [4.99, -0.02, 0.12, 5.05, 1.27, 0.82, 9.0],
    [4.96, 0.41, 0.69, 4.99, 0.84, 0.735, 11.0],
    [4.99, 1.42, 0.12, 5.05, 2.71, 0.82, 9.0],
    [4.96, 1.85, 0.69, 4.99, 2.28, 0.735, 11.0],
    [5.13, -1.26, 0.99, 5.85, 0.42, 1.18, 5.0],
    [5.24, 1.71, 0.99, 5.87, 2.41, 1.64, 6.0],
    [-5.68, 9.83, 0.0, -3.69, 11.6, 0.15, 3.0],
    [-5.53, 9.97, 0.15, -4.56, 11.34, 1.02, 6.0],
    [-4.42, 10.22, 0.15, -3.77, 11.26, 0.84, 6.0],
    [-5.45, 10.08, 1.02, -4.7, 10.93, 1.73, 6.0],
    // Sliding door, tracks and stacked crates in the rear bay.
    [1.97, 11.91, 0.0, 5.56, 12.0, 3.05, 9.0],
    [1.83, 11.76, 3.05, 5.71, 12.0, 3.18, 4.0],
    [2.22, 11.8, 0.85, 2.29, 11.91, 1.52, 5.0],
    [3.78, 8.85, 0.0, 5.67, 10.26, 0.15, 3.0],
    [3.87, 8.95, 0.15, 4.64, 10.07, 1.11, 6.0],
    [4.72, 8.97, 0.15, 5.51, 10.11, 0.94, 6.0],
    [4.05, 9.16, 1.11, 4.59, 9.93, 1.55, 5.0],
    [5.02, 5.83, 0.0, 5.85, 7.5, 1.67, 9.0],
    [4.96, 5.78, 1.67, 5.91, 7.55, 1.75, 4.0],
];

/// Push a spherical prop guard out of a box. A second pass resolves corners
/// where e.g. a window frame projects beyond its wall. Use the strongest
/// contact for the response, even if a later contact is only a graze.
pub fn collide(pos: [f64; 3], radius: f64) -> Option<Hit> {
    collide_in(BOXES, pos, radius).map(|(hit, _)| hit)
}
pub(crate) fn collide_in(boxes: &[[f64; 7]], pos: [f64; 3], radius: f64) -> Option<(Hit, f64)> {
    let mut material = 0.;
    let mut p = pos;
    let mut strongest = 0.0;
    let mut normal = [0.0; 3];
    for _ in 0..2 {
        let mut moved = false;
        for b in &boxes[1..] {
            if (0..3).any(|i| p[i] <= b[i] - radius || p[i] >= b[i + 3] + radius) {
                continue;
            }
            let delta: [f64; 3] = std::array::from_fn(|i| p[i] - p[i].clamp(b[i], b[i + 3]));
            let distance = delta.iter().map(|d| d * d).sum::<f64>().sqrt();
            if distance >= radius - 1e-10 {
                continue;
            }
            let (axis, depth) = if distance > 1e-10 {
                (delta.map(|v| v / distance), radius - distance)
            } else {
                // Starts inside, or has reached a thin panel between two steps.
                let mut axis = [0.; 3];
                let mut nearest = f64::INFINITY;
                for face in 0..6 {
                    let dist = (p[face % 3] - b[face]).abs();
                    if dist < nearest {
                        nearest = dist;
                        axis = [0.; 3];
                        axis[face % 3] = if face < 3 { -1. } else { 1. };
                    }
                }
                (axis, radius + nearest)
            };
            for i in 0..3 {
                p[i] += axis[i] * depth;
            }
            if depth > strongest {
                strongest = depth;
                material = b[6];
                normal = axis;
            }
            moved = true;
        }
        if !moved {
            break;
        }
    }
    (strongest > 0.0).then(|| {
        (
            Hit {
                push: std::array::from_fn(|i| p[i] - pos[i]),
                normal,
            },
            material,
        )
    })
}

const COLORS: [[f32; 3]; 33] = [
    [141., 142., 134.],
    [220., 214., 194.],
    [175., 179., 178.],
    [192., 143., 85.],
    [60., 73., 79.],
    [245., 112., 32.],
    [177., 131., 84.],
    [255., 247., 213.],
    [199., 229., 243.],
    [43., 102., 111.],
    [39., 45., 48.],
    [235., 236., 223.],
    [227., 219., 205.],
    [171., 116., 69.],
    [49., 43., 42.],
    [191., 174., 153.],
    [186., 71., 25.],
    [83., 68., 53.],
    [207., 155., 78.],
    [191., 101., 61.],
    [220., 203., 172.],
    [94., 102., 113.],
    [237., 171., 56.],
    [197., 48., 29.],
    [55., 60., 63.],
    [59., 246., 167.],
    [146., 98., 65.],
    [72., 99., 82.],
    [206., 195., 186.],
    [255., 63., 30.],
    [216., 203., 183.],
    [166., 95., 64.],
    [68., 109., 49.],
];

#[derive(Default, Clone, Copy)]
struct Pixel {
    inverse_depth: f32,
    material: u8,
    face: u8,
}

type Point = [f32; 3];

/// Clip a rectangular face against the near plane *before* projecting it.
/// In particular the floor and both side walls usually cross this plane.
fn project(quad: [Point; 4], center: [f32; 2], focal: f32, points: &mut [Point; 6]) -> usize {
    const NEAR: f32 = 0.006;
    let mut count = 0;
    let mut put = |[x, y, depth]: Point| {
        let q = depth.recip();
        points[count] = [center[0] + focal * x * q, center[1] - focal * y * q, q];
        count += 1;
    };
    let mut last = quad[3];
    for current in quad {
        if (last[2] < NEAR) != (current[2] < NEAR) {
            let t = (NEAR - last[2]) / (current[2] - last[2]);
            put([
                last[0] + (current[0] - last[0]) * t,
                last[1] + (current[1] - last[1]) * t,
                NEAR,
            ]);
        }
        if current[2] >= NEAR {
            put(current);
        }
        last = current;
    }
    count
}

// A clipped box face is convex. Interpolate reciprocal depth on each visible
// span, so one pixel costs a comparison even underneath several layers.
fn fill(polygon: &[Point], mut paint: Pixel, width: usize, depth: &mut [Pixel]) {
    let h = depth.len() / width;
    let first = polygon.iter().map(|p| p[1]).fold(h as f32, f32::min);
    let last = polygon.iter().map(|p| p[1]).fold(0., f32::max);
    for row in (first as usize)..(last.ceil() as usize).min(h) {
        let y = row as f32 + 0.5;
        let mut previous = polygon[polygon.len() - 1];
        let (mut left, mut right) = ([f32::INFINITY, 0.], [f32::NEG_INFINITY, 0.]);
        for &p in polygon {
            if (previous[1] > y) != (p[1] > y) {
                let t = (y - previous[1]) / (p[1] - previous[1]);
                let x = previous[0] + (p[0] - previous[0]) * t;
                let q = previous[2] + (p[2] - previous[2]) * t;
                if x < left[0] {
                    left = [x, q];
                }
                if x > right[0] {
                    right = [x, q];
                }
            }
            previous = p;
        }
        let start = (left[0] - 0.5).ceil() as usize;
        let end = ((right[0] - 0.5).ceil() as usize).min(width);
        if start >= end {
            continue;
        }
        let dq = (right[1] - left[1]) / (right[0] - left[0]);
        paint.inverse_depth = left[1] + (start as f32 + 0.5 - left[0]) * dq;
        for pixel in &mut depth[row * width + start..row * width + end] {
            if paint.inverse_depth > pixel.inverse_depth {
                *pixel = paint;
            }
            paint.inverse_depth += dq;
        }
    }
}

fn shade(pixel: Pixel, [x, y, z]: Point, room: crate::interiors::Interior) -> [u8; 3] {
    let mut base = COLORS[pixel.material as usize];
    let mut light = [1.01, 0.84, 0.61, 0.74, 0.91, 1.08][pixel.face as usize];
    // Warm shafts from the west windows. Keep the table's shadow as a nearby
    // speed cue even with the software camera and no graphics context.
    let window = (y + 3.0 - 0.28 * (x + 6.)).rem_euclid(8.);
    let height = z + 0.49 * (x + 6.);
    if room != crate::interiors::Interior::Garage
        && (1.05..3.25).contains(&height)
        && window < 5.8
        && window % 1.45 > 0.08
        && (height - 2.53).abs() > 0.05
    {
        light += 0.26;
    }
    use crate::interiors::Interior;
    match pixel.material {
        0 if room != Interior::Workshop => {
            let (material, width) = match room {
                Interior::Loft => (13, 0.2),
                Interior::Museum => (20, 1.5),
                _ => (21, 2.4),
            };
            base = COLORS[material];
            if x.rem_euclid(width) < 0.008 || y.rem_euclid(1.8) < 0.008 {
                light *= 0.7;
            }
            if x.hypot(y) < 0.56 {
                base = if x.hypot(y) > 0.51 {
                    COLORS[11]
                } else {
                    COLORS[14]
                };
            }
        }
        17 => {
            base = COLORS[[13, 16, 27, 15, 14][((x * 20.).floor() as i32).rem_euclid(5) as usize]]
        }
        19 => {
            if (x + y + z).sin() > 0. {
                base = COLORS[14];
            }
        }
        22 if z > 1.6 => base = COLORS[21],
        25 | 29 => light = 1.,
        0 => {
            if (x.hypot(y) - 0.7).abs() < 0.0325
                || ((x.abs() - 0.19).abs() < 0.04 && y.abs() <= 0.32)
                || (x.abs() < 0.19 && y.abs() <= 0.04)
            {
                base = COLORS[11];
            } else if (x - x.round()).abs() < 0.009 || (y - y.round()).abs() < 0.009 {
                light *= 0.81;
            }
            if x.abs() < 1.6 && (y - 7.).abs() < 0.7 {
                light *= 0.66;
            }
            light *= 0.8 + (6. - x.abs()).min(8. - (y - 4.).abs()).clamp(0., 1.) * 0.2;
        }
        1 if z < 0.85 => {
            base = if z < 0.8 { COLORS[9] } else { COLORS[5] };
        }
        3 | 6 => light *= 0.99 + 0.04 * ((y + z * 2. + x * 0.05) * 55.).fract(),
        7 | 8 => light = 1.0,
        _ => {}
    }
    base.map(|c| (c * light) as u8)
}

/// A software view of both rooms, also used without WebGL in camera tests.
pub fn render(p: &Pose, w: u32, h: u32) -> RgbFrame {
    let (width, height) = (w.max(2), h.max(2));
    let view = View::new(p);
    let center = [width as f32 * 0.5, height as f32 * 0.5];
    let focal = center[0] / p.hfov_tan() as f32;
    let mut pixels = vec![Pixel::default(); width as usize * height as usize];
    for b in p.interior.boxes() {
        let corners: [Point; 8] = std::array::from_fn(|bits| {
            let mut d: [f64; 3] =
                std::array::from_fn(|i| b[i + ((bits >> i) & 1) * 3] - view.pos[i]);
            if b[6] == crate::interiors::ARCH && bits & 4 == 0 {
                let x = b[(bits & 1) * 3];
                d[2] = 2.09 + (1.96 - x * x).max(0.).sqrt() - view.pos[2];
            }
            [view.r, view.u, view.f].map(|v| (v[0] * d[0] + v[1] * d[1] + v[2] * d[2]) as f32)
        });
        if corners.iter().all(|v| v[2] <= 0.) {
            continue;
        }
        for axis in 0..3 {
            let (side, face) = if view.pos[axis] < b[axis] {
                (0, axis)
            } else if view.pos[axis] > b[axis + 3] {
                (1 << axis, axis + 3)
            } else {
                continue;
            };
            let (a, b_axis) = (1 << ((axis + 1) % 3), 1 << ((axis + 2) % 3));
            let quad = [side, side | a, side | a | b_axis, side | b_axis].map(|i| corners[i]);
            let mut points = [[0.; 3]; 6];
            let count = project(quad, center, focal, &mut points);
            if count >= 3 {
                fill(
                    &points[..count],
                    Pixel {
                        material: b[6] as u8,
                        face: face as u8,
                        inverse_depth: 0.,
                    },
                    width as usize,
                    &mut pixels,
                );
            }
        }
    }
    let mut rgb = Vec::with_capacity(pixels.len() * 3);
    let [pos, f, u, r] = [view.pos, view.f, view.u, view.r].map(|v| v.map(|c| c as f32));
    for (row, line) in pixels.chunks_exact(width as usize).enumerate() {
        let dy = (center[1] - row as f32 - 0.5) / focal;
        let base: Point = std::array::from_fn(|i| f[i] + u[i] * dy);
        for (col, &pixel) in line.iter().enumerate() {
            let dx = (col as f32 + 0.5 - center[0]) / focal;
            let depth = pixel.inverse_depth.max(0.01).recip();
            let point = std::array::from_fn(|i| pos[i] + depth * (base[i] + r[i] * dx));
            rgb.extend_from_slice(&shade(pixel, point, p.interior));
        }
    }
    RgbFrame {
        width,
        height,
        rgb: rgb.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo_sim::DRONE_R;

    #[test]
    fn indoor_routes_and_their_software_cameras_use_the_selected_geometry() {
        use crate::interiors::Interior;
        let mut views = Vec::new();
        for (site, obstacle, aisle) in [
            (Interior::Loft, [2.4, 0., 0.68], -4.),
            (Interior::Museum, [0.74, 6.94, 1.5], -4.22),
            (Interior::Garage, [0., 7.72, 1.13], 1.53),
        ] {
            assert_eq!(Interior::from_id(site.id()), Some(site));
            let boxes = site.boxes();
            for b in boxes {
                assert!(b.iter().all(|v| v.is_finite()));
                assert!((0..3).all(|i| b[i] < b[i + 3]));
                assert!(b[6] >= 0. && (b[6] as usize) < COLORS.len());
            }
            assert!(collide_in(boxes, obstacle, DRONE_R).is_some());
            for i in -75..=275 {
                let y = f64::from(i) * 0.04;
                assert!(collide_in(boxes, [0., y, 1.56], DRONE_R).is_none());
                if site == Interior::Garage {
                    assert!(collide_in(boxes, [0., y, 0.47], DRONE_R).is_none());
                }
            }
            for y in [3.8, 4.1, 7.72, 8.91] {
                assert!(collide_in(boxes, [aisle, y, 1.2], DRONE_R).is_none());
            }
            let frame = render(
                &Pose {
                    up: 1.2,
                    workshop: true,
                    interior: site,
                    ..Default::default()
                },
                256,
                144,
            );
            assert_eq!(frame.rgb.len(), 256 * 144 * 3);
            assert!(frame.rgb.iter().any(|&v| v > 128));
            assert!(!views.contains(&frame.rgb));
            views.push(frame.rgb);
        }
    }

    #[test]
    fn actual_routes_are_open_and_walls_are_solid() {
        for b in BOXES {
            assert!((0..3).all(|i| b[i] < b[i + 3]));
            assert!(b[6] >= 0. && (b[6] as usize) < COLORS.len());
        }
        // Out of the door, under the table and back via the shelf.
        let route = [
            [0., 0., 0.],
            [0., 0., 1.2],
            [0., 5., 1.2],
            [0., 6., 0.6],
            [0., 8.3, 0.6],
            [3.6, 8.3, 1.4],
            [3.6, 2., 1.4],
            [0., 0., 1.2],
        ];
        for leg in route.windows(2) {
            for i in 0..=200 {
                let p =
                    std::array::from_fn(|k| leg[0][k] + i as f64 / 200. * (leg[1][k] - leg[0][k]));
                assert_eq!(collide(p, DRONE_R), None, "path obstructed at {p:?}");
            }
        }
        for (p, normal) in [
            ([0., 7., 1.01], [0., 0., -1.]),
            ([1.15, 4., 1.4], [-1., 0., 0.]),
            ([0., 4., 2.67], [0., 0., -1.]),
            ([3.6, 4., 1.04], [0., 0., 1.]),
            ([0., 0., 3.95], [0., 0., -1.]),
            ([5.97, 7.9, 2.], [-1., 0., 0.]),
            ([0., -3.98, 1.], [0., 1., 0.]),
        ] {
            let hit = collide(p, DRONE_R).expect("solid");
            assert_eq!(hit.normal, normal);
            assert!(collide(std::array::from_fn(|i| p[i] + hit.push[i]), DRONE_R).is_none());
        }
    }

    #[test]
    fn software_camera_sees_the_door_and_can_look_under_the_table() {
        let mut p = Pose {
            up: 1.2,
            ..Pose::default()
        };
        let image = render(&p, 320, 180);
        assert_eq!(image.rgb.len(), 320 * 180 * 3);
        let orange = image
            .rgb
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|c| c[0] > 170 && c[1] < 145 && c[2] < 55)
            .count();
        assert!(orange > 200, "door trim missing: {orange}");
        p.n = 6.4;
        p.up = 0.5;
        let below = render(&p, 320, 180);
        assert_ne!(&*image.rgb, &*below.rgb);
        assert!(below.rgb.as_chunks::<3>().0.iter().all(|c| c[0] > 0));
    }
}
