//! Apparent background translation between video frames. A pan of the camera
//! can produce the same image displacement as sideways travel. This module
//! has no attitude, range, control or aircraft-side information.

use crate::video::RgbFrame;
use std::time::{Duration, Instant};

const MAX_INTERVAL: Duration = Duration::from_millis(220);
const MAX_WIDTH: usize = 320;
const MAX_HEIGHT: usize = 192;
const COLS: usize = 12;
const ROWS: usize = 8;
const MIN_SUPPORT: usize = 10;
const PATCH: usize = 10;
const AREA: usize = PATCH * PATCH;

#[derive(Clone, Copy, Debug)]
pub struct Estimate {
    /// Fraction of the original picture width, positive towards the right.
    pub dx: f64,
    /// Fraction of the original picture height, positive downwards.
    pub dy: f64,
    /// Match quality and spatial agreement in 0..=1, not a probability.
    pub confidence: f64,
    /// Number of tiles supporting the median displacement.
    pub support: usize,
    /// Elapsed time between the two distinct images in seconds.
    pub dt_s: f64,
}

#[derive(Default)]
pub struct Tracker {
    previous: Vec<u8>,
    current: Vec<u8>,
    moments: Vec<Moments>,
    last: Option<(Instant, u32, u32)>,
    repeated: bool,
}

impl Tracker {
    pub fn reset(&mut self) {
        self.last = None;
        self.repeated = false;
    }

    /// The most recent valid thumbnail was identical to its reference.
    pub fn repeated(&self) -> bool {
        self.repeated
    }

    /// Compare consecutive pictures. A stale frame cannot replace a newer
    /// reference. Repeated pixels do not advance time or prove a steady view.
    pub fn observe(&mut self, frame: &RgbFrame, at: Instant) -> Option<Estimate> {
        self.repeated = false;
        if self.last.is_some_and(|(t, ..)| at <= t) {
            return None;
        }
        let Some((w, h, scale)) = thumbnail(frame, &mut self.current) else {
            self.reset();
            return None;
        };
        let dt = self.last.and_then(|(t, width, height)| {
            (width == frame.width && height == frame.height).then(|| at.duration_since(t))
        });
        if dt.is_some() && self.current == self.previous {
            self.repeated = true;
            return None;
        }
        self.last = Some((at, frame.width, frame.height));
        std::mem::swap(&mut self.current, &mut self.previous);
        let dt = dt.filter(|&dt| dt <= MAX_INTERVAL)?;
        Moments::fill(&self.previous, w, &mut self.moments);
        let mut estimate = translation(&self.current, &self.previous, &self.moments, w, h)?;
        estimate.dx *= scale as f64 / f64::from(frame.width);
        estimate.dy *= scale as f64 / f64::from(frame.height);
        estimate.dt_s = dt.as_secs_f64();
        Some(estimate)
    }
}

/// Integer box filter before decimation. Read NV12 luma directly when it
/// exists, without materialising a full-size RGB copy on the decoder path.
fn thumbnail(frame: &RgbFrame, out: &mut Vec<u8>) -> Option<(usize, usize, usize)> {
    let (width, height) = (frame.width as usize, frame.height as usize);
    if !(96..=8192).contains(&width) || !(64..=8192).contains(&height) {
        return None;
    }
    let scale = width.div_ceil(MAX_WIDTH).max(height.div_ceil(MAX_HEIGHT));
    let (w, h) = (width / scale, height / scale);
    if w < 96 || h < 64 {
        return None;
    }
    let (source, channels) = if let Some(planes) = frame.rgb.planes() {
        if (planes.width, planes.height) != (frame.width, frame.height) {
            return None;
        }
        (&planes.bytes[..], 1)
    } else {
        (&frame.rgb[..], 3)
    };
    let stride = width * channels;
    if source.len() < stride * height {
        return None;
    }
    out.resize(w * h, 0);
    let area = (scale * scale) as u32;
    for (row, group) in out
        .chunks_exact_mut(w)
        .zip(source.chunks_exact(scale * stride))
    {
        let mut sums = [0_u32; MAX_WIDTH];
        for line in group.chunks_exact(stride) {
            if channels == 1 {
                for (sum, chunk) in sums.iter_mut().zip(line.chunks_exact(scale)) {
                    *sum += chunk.iter().map(|&y| u32::from(y)).sum::<u32>();
                }
            } else {
                for (sum, chunk) in sums.iter_mut().zip(line.chunks_exact(3 * scale)) {
                    for rgb in chunk.as_chunks::<3>().0 {
                        *sum += (u32::from(rgb[0]) + 2 * u32::from(rgb[1]) + u32::from(rgb[2])) / 4;
                    }
                }
            }
        }
        for (pixel, sum) in row.iter_mut().zip(sums) {
            *pixel = ((sum + area / 2) / area) as u8;
        }
    }
    Some((w, h, scale))
}

#[derive(Clone, Copy)]
struct Motion {
    x: f64,
    y: f64,
    dx: f64,
    dy: f64,
    score: f64,
    changed: bool,
}

/// A strong gradient in only one direction cannot locate a block in 2D.
/// det / trace bounds the weaker eigenvalue of the gradient matrix.
fn texture(image: &[u8], stride: usize, start: usize) -> f64 {
    let (mut xx, mut yy, mut xy) = (0., 0., 0.);
    for y in 0..PATCH - 1 {
        let offset = start + y * stride;
        for x in 0..PATCH - 1 {
            let i = offset + x;
            let gx = f64::from(image[i + 1]) - f64::from(image[i]);
            let gy = f64::from(image[i + stride]) - f64::from(image[i]);
            xx += gx * gx;
            yy += gy * gy;
            xy += gx * gy;
        }
    }
    (xx * yy - xy * xy) / (xx + yy).max(1.)
}

// Integral image of luminance and squared luminance. Every window
// sum is bounded by the thumbnail area (320 * 192 * 255² < u32::MAX).
#[derive(Clone, Copy, Default)]
struct Moments {
    sum: u32,
    squares: u32,
}

impl Moments {
    fn fill(image: &[u8], width: usize, table: &mut Vec<Self>) {
        table.resize(image.len(), Self::default());
        for (y, row) in image.chunks_exact(width).enumerate() {
            let mut line = Self::default();
            for (x, &value) in row.iter().enumerate() {
                let v = u32::from(value);
                line.sum += v;
                line.squares += v * v;
                let i = y * width + x;
                let above = if y > 0 {
                    table[i - width]
                } else {
                    Self::default()
                };
                table[i] = Self {
                    sum: above.sum + line.sum,
                    squares: above.squares + line.squares,
                };
            }
        }
    }

    fn patch(table: &[Self], stride: usize, start: usize) -> (i32, i32) {
        // The entire search stays inside the overlay margins.
        let i = start - stride - 1;
        let (a, b) = (table[i], table[i + PATCH]);
        let (c, d) = (table[i + stride * PATCH], table[i + stride * PATCH + PATCH]);
        let sum = (d.sum - c.sum) - (b.sum - a.sum);
        let squares = (d.squares - c.squares) - (b.squares - a.squares);
        (sum as i32, squares as i32)
    }
}

struct Template {
    pixels: [u8; AREA],
    sum: i32,
    variance: i32,
}

impl Template {
    fn new(image: &[u8], stride: usize, start: usize) -> Self {
        let mut pixels = [0; AREA];
        for (y, row) in pixels.as_chunks_mut::<PATCH>().0.iter_mut().enumerate() {
            let offset = start + y * stride;
            row.copy_from_slice(&image[offset..offset + PATCH]);
        }
        let sum = pixels.iter().map(|&x| i32::from(x)).sum::<i32>();
        let squares = pixels.iter().map(|&x| i32::from(x).pow(2)).sum::<i32>();
        Self {
            pixels,
            sum,
            variance: AREA as i32 * squares - sum * sum,
        }
    }

    /// Zero-mean normalised correlation tolerates a change of exposure.
    fn score(&self, image: &[u8], table: &[Moments], stride: usize, start: usize) -> f64 {
        let mut product = 0;
        let (sum, squares) = Moments::patch(table, stride, start);
        for (y, row) in self.pixels.as_chunks::<PATCH>().0.iter().enumerate() {
            let offset = start + y * stride;
            let target = &image[offset..offset + PATCH];
            for x in 0..PATCH {
                let b = i32::from(target[x]);
                product += i32::from(row[x]) * b;
            }
        }
        let variance = AREA as i32 * squares - sum * sum;
        if variance < 9 * (AREA * AREA) as i32 {
            return 0.;
        }
        let covariance = AREA as i32 * product - sum * self.sum;
        f64::from(covariance) / (f64::from(self.variance) * f64::from(variance)).sqrt()
    }
}

/// Reject clipped maxima and repeated patterns with more than one plausible
/// peak. Fit a parabola to adjacent scores to retain subpixel displacements.
fn peak(scores: &[f64], rx: usize, ry: usize) -> Option<(f64, f64, f64)> {
    let stride = 2 * rx + 1;
    let (i, &best) = scores
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))?;
    let (x, y) = (i % stride, i / stride);
    if best < 0.56 || x == 0 || y == 0 || x == 2 * rx || y == 2 * ry {
        return None;
    }
    if scores.iter().enumerate().any(|(j, &s)| {
        s > best - 0.025 && ((j % stride).abs_diff(x) > 1 || (j / stride).abs_diff(y) > 1)
    }) {
        return None;
    }
    let refine = |step: usize| {
        let (a, c) = (scores[i - step], scores[i + step]);
        0.5 * (c - a) / (2. * best - a - c).max(1e-9)
    };
    Some((
        x as f64 - rx as f64 + refine(1),
        y as f64 - ry as f64 + refine(stride),
        best,
    ))
}

fn translation(
    before: &[u8],
    after: &[u8],
    table: &[Moments],
    w: usize,
    h: usize,
) -> Option<Estimate> {
    let (rx, ry) = (w / 20, h / 20);
    // Both the reference and the search window stay clear of edge overlays.
    let (mx, my) = (w / 12 + rx, h / 10 + ry);
    let (span_x, span_y) = (w - 2 * mx - PATCH, h - 2 * my - PATCH);
    // A denser grid resolves different depths. Don't manufacture support
    // by packing it into a thumbnail smaller than the patch footprints.
    let cols = COLS.min(span_x / PATCH);
    let rows = ROWS.min(span_y / PATCH);
    let mut matches = Vec::with_capacity(cols * rows);
    let mut textured = 0;
    let mut scores = vec![0.; (2 * rx + 1) * (2 * ry + 1)];
    for row in 0..rows {
        for col in 0..cols {
            let (mut x, mut y, mut quality) = (0, 0, 0.);
            for sy in [1, 3, 5] {
                for sx in [1, 3, 5] {
                    let u = mx + span_x * (6 * col + sx) / (6 * cols);
                    let v = my + span_y * (6 * row + sy) / (6 * rows);
                    let q = texture(before, w, v * w + u);
                    if q > quality {
                        (x, y, quality) = (u, v, q);
                    }
                }
            }
            if quality < 4. * AREA as f64 {
                continue;
            }
            let block = Template::new(before, w, y * w + x);
            if block.variance < 9 * (AREA * AREA) as i32 {
                continue;
            }
            textured += 1;
            for (j, score) in scores.iter_mut().enumerate() {
                let start = (y - ry + j / (2 * rx + 1)) * w + x - rx + j % (2 * rx + 1);
                *score = block.score(after, table, w, start);
            }
            let Some((dx, dy, score)) = peak(&scores, rx, ry) else {
                continue;
            };
            let changed = (0..PATCH).any(|k| {
                let start = (y + k) * w + x;
                before[start..start + PATCH] != after[start..start + PATCH]
            });
            matches.push(Motion {
                x: (x + PATCH / 2) as f64,
                y: (y + PATCH / 2) as f64,
                dx,
                dy,
                score,
                changed,
            });
        }
    }
    consensus(&mut matches, textured, w as f64, h as f64)
}

fn median(points: &mut [Motion], component: fn(&Motion) -> f64) -> f64 {
    points.sort_unstable_by(|a, b| component(a).total_cmp(&component(b)));
    (component(&points[(points.len() - 1) / 2]) + component(&points[points.len() / 2])) * 0.5
}

fn consensus(points: &mut Vec<Motion>, textured: usize, w: f64, h: f64) -> Option<Estimate> {
    let matched = points.len();
    if matched < MIN_SUPPORT {
        return None;
    }
    let dx = median(points, |p| p.dx);
    let dy = median(points, |p| p.dy);
    let tolerance = 0.8 + 0.3 * dx.hypot(dy);
    // Compare the rigid translation first. At mixed depths the foreground
    // and background can move different distances in the same direction.
    let mut rigid: Vec<_> = points
        .iter()
        .copied()
        .filter(|p| (p.dx - dx).hypot(p.dy - dy) <= tolerance)
        .collect();
    let primary = distributed(&mut rigid, matched, textured, w, h);
    if primary.is_some_and(|e| e.confidence >= 0.5 && e.support >= 12)
        || dx.abs() < 0.8
        || dy.abs() > 0.3 * dx.abs()
    {
        return primary;
    }
    // A depth layer only contributes if its own motion is predominantly
    // lateral. Require agreement across the frame, including both halves.
    points.retain(|p| {
        p.changed && p.dx * dx > 0. && p.dx.abs() >= 0.5 && p.dy.abs() <= 0.35 + 0.2 * p.dx.abs()
    });
    if points.len() * 4 < 3 * matched {
        return primary;
    }
    distributed(points, matched, textured, w, h)
        .filter(|e| e.confidence >= 0.5 && e.support >= 12)
        .or(primary)
}

fn distributed(
    points: &mut [Motion],
    matched: usize,
    textured: usize,
    w: f64,
    h: f64,
) -> Option<Estimate> {
    let support = points.len();
    if support < MIN_SUPPORT || 3 * support < 2 * matched || 3 * support < textured {
        return None;
    }
    let n = support as f64;
    let dx = median(points, |p| p.dx);
    let dy = median(points, |p| p.dy);
    let x = points.iter().map(|p| p.x).sum::<f64>() / n;
    let y = points.iter().map(|p| p.y).sum::<f64>() / n;
    let (mut xx, mut yy, mut expansion, mut rotation) = (0., 0., 0., 0.);
    let (mut quadrants, mut changed, mut quality) = (0_u8, 0, 0.);
    for p in points.iter() {
        let (u, v) = (p.x - x, p.y - y);
        xx += u * u;
        yy += v * v;
        expansion += u * (p.dx - dx) + v * (p.dy - dy);
        rotation += u * (p.dy - dy) - v * (p.dx - dx);
        quality += p.score;
        if p.changed {
            changed += 1;
            quadrants |= 1 << (u8::from(p.x >= 0.5 * w) + 2 * u8::from(p.y >= 0.5 * h));
        }
    }
    if quadrants.count_ones() < 3
        || 2 * changed < support
        || xx < n * (0.13 * w).powi(2)
        || yy < n * (0.11 * h).powi(2)
    {
        return None;
    }
    // RMS image motion explained by rotation and uniform scale about the
    // inlier centroid. A narrow or off-centre patch cannot vote for a pan.
    let radial = expansion.hypot(rotation) / (n * (xx + yy)).sqrt();
    if radial > 0.12_f64.max(0.55 * dx.hypot(dy)) {
        return None;
    }
    let confidence = (quality / matched as f64) * (n / 20.).min(1.);
    Some(Estimate {
        dx,
        dy,
        confidence: confidence.clamp(0., 1.),
        support,
        dt_s: 0.,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::video::Planes;

    fn image(w: u32, h: u32, pixel: impl Fn(i32, i32) -> u8) -> RgbFrame {
        let mut rgb = Vec::with_capacity((w * h * 3) as usize);
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                rgb.extend([pixel(x, y); 3]);
            }
        }
        RgbFrame {
            width: w,
            height: h,
            rgb: rgb.into(),
        }
    }

    fn pattern(x: i32, y: i32) -> u8 {
        let cell = |size| {
            let a = x.div_euclid(size) as u32;
            let b = y.div_euclid(size) as u32;
            let hash = a.wrapping_mul(0x243f6a89) ^ b.wrapping_mul(0x73c2a495);
            ((hash ^ (hash >> 15)).wrapping_mul(0x85ebca6b) >> 26) as u8
        };
        24 + cell(3) + cell(7) + cell(13)
    }

    fn pair(a: &RgbFrame, b: &RgbFrame) -> Option<Estimate> {
        let t = Instant::now();
        let mut tracker = Tracker::default();
        assert!(tracker.observe(a, t).is_none());
        tracker.observe(b, t + Duration::from_millis(100))
    }

    #[test]
    fn signs_and_dimensions_survive_exposure_and_resolution_changes() {
        for (w, h, dx, dy) in [
            (160, 90, -3, 2),
            (320, 180, 6, -3),
            (641, 361, 7, -4),
            (1280, 720, -9, 6),
            (1920, 1080, 15, 8),
        ] {
            let a = image(w, h, pattern);
            let b = image(w, h, |x, y| 23 + pattern(x - dx, y - dy));
            let e = pair(&a, &b).unwrap_or_else(|| panic!("{w}x{h}"));
            println!("{w}x{h} {dx} {dy}: {e:?}");
            let error = 0.3 + f64::from(w) * 0.0007;
            assert!((e.dx * f64::from(w) - f64::from(dx)).abs() < error);
            assert!((e.dy * f64::from(h) - f64::from(dy)).abs() < error);
            assert!((0.55..=1.).contains(&e.confidence) && e.support >= 20);
            assert!((e.dt_s - 0.1).abs() < 1e-9);
        }
    }

    #[test]
    fn integral_moments_match_direct_sums_even_at_maximum_brightness() {
        let mut table = Vec::new();
        for (w, h) in [(MAX_WIDTH, MAX_HEIGHT), (96, 64), (319, 178)] {
            let mut image = vec![255; w * h];
            for uniform in [true, false] {
                if !uniform {
                    for (i, pixel) in image.iter_mut().enumerate() {
                        *pixel = pattern((i % w) as i32, (i / w) as i32);
                    }
                }
                Moments::fill(&image, w, &mut table);
                for start in [w + 1, (h / 2) * w + w / 3, (h - PATCH) * w + w - PATCH] {
                    let direct = Template::new(&image, w, start);
                    let (sum, squares) = Moments::patch(&table, w, start);
                    assert_eq!(sum, direct.sum);
                    assert_eq!(AREA as i32 * squares - sum * sum, direct.variance);
                }
            }
        }
    }

    #[test]
    fn two_depths_can_agree_on_direction_but_opposing_layers_cannot() {
        let a = image(320, 180, pattern);
        for sign in [-1, 1] {
            let layers = |bottom| {
                image(320, 180, |x, y| {
                    pattern(x - sign * if y < 90 { 4 } else { bottom }, y)
                })
            };
            let e = pair(&a, &layers(11)).expect("both layers move together");
            assert!(e.dx * f64::from(sign) > 0. && e.dy.abs() < 0.001);
            assert!(e.support >= 12 && e.confidence >= 0.5);
            assert!(pair(&a, &layers(-11)).is_none());
            assert!(pair(&a, &layers(0)).is_none());
        }
    }

    #[test]
    fn ignores_overlays_and_a_small_independently_moving_object() {
        let a = image(320, 180, pattern);
        let moving = |x, y| (120..190).contains(&x) && (62..118).contains(&y);
        let b = image(320, 180, |x, y| {
            if moving(x, y) || y < 16 || x > 295 {
                pattern(x + 6, y - 2)
            } else {
                pattern(x - 4, y)
            }
        });
        let e = pair(&a, &b).unwrap();
        assert!((e.dx * 320. - 4.).abs() < 0.2 && (e.dy * 180.).abs() < 0.2);
        let local = image(320, 180, |x, y| {
            if moving(x, y) {
                pattern(x - 4, y)
            } else {
                pattern(x, y)
            }
        });
        assert!(pair(&a, &local).is_none());
        let island = |dx| {
            image(320, 180, |x, y| {
                if moving(x - dx, y) {
                    pattern(x - dx, y)
                } else {
                    82
                }
            })
        };
        assert!(pair(&island(0), &island(5)).is_none());
    }

    #[test]
    fn repeated_pixels_and_an_animated_border_do_not_prove_a_stationary_view() {
        let a = image(320, 180, pattern);
        assert!(pair(&a, &a).is_none());
        let border = image(320, 180, |x, y| if y < 15 { 200 } else { pattern(x, y) });
        assert!(pair(&a, &border).is_none());
        let live = image(320, 180, |x, y| pattern(x, y) + ((x + y) % 3) as u8);
        let e = pair(&a, &live).unwrap();
        assert!(e.dx.abs() < 0.0002 && e.dy.abs() < 0.0002);
        let mut tracker = Tracker::default();
        let t = Instant::now();
        tracker.observe(&a, t);
        tracker.observe(&a, t + Duration::from_millis(200));
        assert!(tracker.repeated());
        assert!(tracker
            .observe(&live, t + Duration::from_millis(250))
            .is_none());
        assert!(!tracker.repeated());
    }

    #[test]
    fn a_cut_rotation_zoom_or_ambiguous_texture_cannot_vote_for_translation() {
        let a = image(320, 180, pattern);
        for (scale, turn) in [(1.06, 0.), (0.97, 0.), (1., 0.045), (1., -0.02)] {
            let b = image(320, 180, |x, y| {
                let u = f64::from(x - 160);
                let v = f64::from(y - 90);
                pattern(
                    160 + (scale * u - turn * v).round() as i32,
                    90 + (turn * u + scale * v).round() as i32,
                )
            });
            assert!(pair(&a, &b).is_none(), "{scale} {turn}");
        }
        let cut = image(320, 180, |x, y| pattern(x + 224, y + 500));
        assert!(pair(&a, &cut).is_none());
        for f in [
            |_: i32, _: i32| 77_u8,
            |x, _| (x % 7) as u8 * 30,
            |x, y| ((x / 4 + y / 4) % 2) as u8 * 220,
        ] {
            assert!(pair(
                &image(320, 180, f),
                &image(320, 180, |x, y| 5 + f(x + 3, y))
            )
            .is_none());
        }
    }

    #[test]
    fn reject_invalid_frames_and_restart_on_resize_reset_or_long_gap() {
        let a = image(320, 180, pattern);
        let b = image(320, 180, |x, y| pattern(x + 4, y));
        let mut tracker = Tracker::default();
        let start = Instant::now();
        let t = |ms| start + Duration::from_millis(ms);
        tracker.observe(&a, t(10));
        assert!(tracker.observe(&b, t(9)).is_none());
        assert!(tracker.observe(&b, t(10)).is_none());
        assert!(tracker.observe(&b, t(230)).is_some());
        assert!(tracker.observe(&a, t(451)).is_none());
        assert!(tracker.observe(&b, t(481)).is_some());
        tracker.reset();
        assert!(tracker.observe(&a, t(510)).is_none());
        for (w, h) in [(0, 0), (u32::MAX, u32::MAX), (320, 180)] {
            let bad = RgbFrame {
                width: w,
                height: h,
                rgb: vec![0; 31].into(),
            };
            assert!(tracker.observe(&bad, t(520)).is_none());
        }
        assert!(tracker.observe(&b, t(560)).is_none());
        assert!(tracker.observe(&image(319, 179, pattern), t(590)).is_none());
    }

    fn nv12(w: u32, h: u32, dx: i32) -> RgbFrame {
        let mut bytes = vec![128; (w * h * 3 / 2) as usize];
        for (index, y) in bytes[..(w * h) as usize].iter_mut().enumerate() {
            *y = pattern(
                (index % w as usize) as i32 - dx,
                (index / w as usize) as i32,
            );
        }
        let planes = Planes {
            bytes,
            width: w,
            height: h,
            matrix: 1,
            full_range: false,
        };
        RgbFrame {
            width: w,
            height: h,
            rgb: planes.into(),
        }
    }

    #[test]
    fn nv12_stays_in_its_original_planes() {
        let (a, b) = (nv12(640, 360, 0), nv12(640, 360, 6));
        let held = a.rgb.held() + b.rgb.held();
        let e = pair(&a, &b).unwrap();
        assert!((e.dx * 640. - 6.).abs() < 0.2);
        assert_eq!(held, a.rgb.held() + b.rgb.held());
    }

    #[test]
    #[ignore = "timing only, run with optimisations and --include-ignored --nocapture"]
    fn cost_per_observation() {
        for (w, h) in [(320, 180), (1280, 720), (1920, 1080)] {
            for planes in [false, true] {
                let make = |dx| {
                    if planes {
                        nv12(w, h, dx)
                    } else {
                        image(w, h, |x, y| pattern(x - dx, y))
                    }
                };
                let frames = [make(0), make((w / 160) as i32)];
                let mut tracker = Tracker::default();
                let start = Instant::now();
                tracker.observe(&frames[0], start);
                let mut times = Vec::new();
                for i in 1..=110 {
                    let at = start + Duration::from_millis(i * 50);
                    let now = Instant::now();
                    let result = tracker.observe(&frames[(i % 2) as usize], at);
                    let elapsed = now.elapsed().as_secs_f64() * 1e3;
                    assert!(result.is_some());
                    if i > 10 {
                        times.push(elapsed);
                    }
                }
                times.sort_unstable_by(f64::total_cmp);
                println!(
                    "{w}x{h} NV12={planes} p50 {:.3} ms p95 {:.3} ms",
                    times[49], times[94]
                );
            }
        }
    }
}
