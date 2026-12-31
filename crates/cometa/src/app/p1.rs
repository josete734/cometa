//! Read the fixed "Air Unit Temp" row and check for a repeating HDMI picture.
//! No screenshots or models. Only a small patch of luma is sampled, even
//! for NV12 video. Unsupported layouts and ambiguous glyphs return None.
use std::sync::OnceLock;
use std::time::{Duration, Instant};

// Conservative advisory, not a manufacturer's shutdown setting.
pub(super) const WARN_C: u8 = 85;
const GAP: Duration = Duration::from_millis(850);
const N: usize = 14 * 21;
type Tile = [f32; N];

// Stroke centre lines in a 14 by 21 unit character cell. The 1 and 4
// have open stems, the 6 and 9 have diagonal tails.
const LINES: [&[&[(i8, i8)]]; 10] = [
    &[&[
        (7, 1),
        (4, 2),
        (2, 5),
        (2, 15),
        (4, 18),
        (7, 20),
        (10, 18),
        (12, 15),
        (12, 5),
        (10, 2),
        (7, 1),
    ]],
    &[&[(2, 5), (8, 1), (9, 1), (9, 20)]],
    &[&[
        (2, 5),
        (3, 3),
        (6, 1),
        (9, 1),
        (12, 4),
        (12, 7),
        (2, 19),
        (2, 20),
        (13, 20),
    ]],
    &[
        &[
            (2, 5),
            (3, 3),
            (6, 1),
            (9, 1),
            (12, 4),
            (11, 8),
            (8, 10),
            (5, 10),
        ],
        &[(8, 10), (12, 12), (12, 17), (9, 20), (5, 20), (2, 17)],
    ],
    &[&[(9, 1), (1, 14), (13, 14)], &[(10, 9), (10, 20)]],
    &[&[
        (11, 1),
        (4, 1),
        (3, 10),
        (7, 9),
        (10, 10),
        (12, 12),
        (12, 17),
        (9, 20),
        (5, 20),
        (2, 17),
    ]],
    &[&[
        (9, 1),
        (3, 10),
        (2, 13),
        (2, 16),
        (5, 20),
        (9, 20),
        (12, 17),
        (12, 12),
        (9, 9),
        (6, 9),
        (3, 11),
    ]],
    &[&[(1, 1), (12, 1), (4, 20)]],
    &[&[
        (7, 10),
        (3, 8),
        (2, 4),
        (5, 1),
        (9, 1),
        (12, 4),
        (11, 8),
        (7, 10),
        (3, 11),
        (2, 14),
        (2, 17),
        (5, 20),
        (9, 20),
        (12, 17),
        (12, 13),
        (10, 11),
        (7, 10),
    ]],
    &[&[
        (5, 20),
        (11, 11),
        (12, 7),
        (12, 4),
        (9, 1),
        (5, 1),
        (2, 4),
        (2, 9),
        (5, 12),
        (9, 12),
        (11, 10),
    ]],
];

fn templates() -> &'static [Tile; 10] {
    static T: OnceLock<[Tile; 10]> = OnceLock::new();
    T.get_or_init(|| {
        std::array::from_fn(|k| {
            let mut tile = std::array::from_fn(|i| {
                let x = (i % 14) as f32;
                let y = (i / 14) as f32;
                let mut ink = 0f32;
                for line in LINES[k] {
                    for pair in line.windows(2) {
                        let [(a, b), (c, d)] = [pair[0], pair[1]];
                        let (u, v) = (f32::from(c - a), f32::from(d - b));
                        let (px, py) = (x - f32::from(a), y - f32::from(b));
                        let f = ((px * u + py * v) / (u * u + v * v)).clamp(0., 1.);
                        ink = ink.max((1.85 - (px - f * u).hypot(py - f * v)).clamp(0., 1.));
                    }
                }
                ink
            });
            normalize(&mut tile);
            tile
        })
    })
}

fn normalize(tile: &mut Tile) -> f32 {
    let mean = tile.iter().sum::<f32>() / N as f32;
    let norm = tile.iter().map(|x| (x - mean).powi(2)).sum::<f32>().sqrt();
    for x in tile {
        *x = (*x - mean) / norm.max(0.001);
    }
    norm
}

fn digit(sample: &impl Fn(usize, usize) -> f32, x: usize) -> Option<u8> {
    let mut tile = std::array::from_fn(|i| sample(x + i % 14, 155 + i / 14));
    if normalize(&mut tile) < 170. {
        return None;
    }
    let mut best = (0, 0f32);
    let mut second = 0f32;
    for (n, pattern) in templates().iter().enumerate() {
        let score = tile.iter().zip(pattern).map(|(a, b)| a * b).sum::<f32>();
        if score > best.1 {
            second = best.1;
            best = (n as u8, score);
        } else {
            second = second.max(score);
        }
    }
    (best.1 >= 0.58 && best.1 - second > 0.065).then_some(best.0)
}

fn read(sample: impl Fn(usize, usize) -> f32) -> Option<u8> {
    // Require both separator dots, the descender of the "p" in Temp
    // and the small degree sign. Never scan for arbitrary numbers.
    for (left, count) in [(1712, 3), (1744, 2)] {
        let c = left - 5;
        let degree = left + 16 * count + 3;
        let contrast = |x: usize, y| sample(x, y) - (sample(x - 3, y) + sample(x + 3, y)) * 0.5;
        if contrast(c, 162) < 20.
            || contrast(c, 174) < 20.
            || contrast(left - 22, 179) < 16.
            || sample(degree, 153) - sample(degree, 156) < 18.
        {
            continue;
        }
        let mut value = 0u16;
        for i in 0..count {
            let d = digit(&sample, left + i * 16)?;
            if i == 0 && (d == 0 || (count == 3 && d != 1)) {
                return None;
            }
            value = value * 10 + u16::from(d);
        }
        if (10..=125).contains(&value) {
            return Some(value as u8);
        }
    }
    None
}

// Sparse stroke and space probes for the two English status labels on a
// 1080p P1. Coordinates are half-resolution pixels on the status strip.
// Reject partial labels, white backgrounds and a channel number on its own.
type Point = (usize, usize);
const SIGNAL_INK: &[Point] = &[
    (6, 4),
    (7, 17),
    (17, 4),
    (18, 17),
    (12, 11),
    (22, 13),
    (31, 13),
    (27, 9),
    (27, 18),
    (43, 5),
    (48, 4),
    (42, 8),
    (47, 10),
    (50, 15),
    (46, 18),
    (55, 4),
    (55, 12),
    (55, 18),
    (61, 13),
    (68, 13),
    (65, 18),
    (64, 23),
    (74, 11),
    (82, 16),
    (89, 13),
    (94, 16),
    (99, 5),
    (100, 18),
];
const SIGNAL_SPACE: &[Point] = &[
    (2, 12),
    (11, 5),
    (10, 16),
    (15, 8),
    (21, 4),
    (27, 13),
    (36, 9),
    (36, 16),
    (46, 7),
    (45, 14),
    (54, 1),
    (57, 21),
    (64, 13),
    (70, 5),
    (77, 14),
    (79, 17),
    (88, 5),
    (90, 16),
    (96, 5),
    (103, 14),
];
const UNIT_INK: &[Point] = &[
    (7, 3),
    (5, 9),
    (10, 9),
    (14, 7),
    (18, 6),
    (26, 4),
    (27, 9),
    (32, 10),
    (33, 5),
    (37, 9),
    (41, 6),
    (45, 8),
    (48, 6),
    (57, 3),
    (57, 9),
    (61, 2),
    (64, 7),
    (67, 6),
    (71, 5),
    (73, 11),
    (77, 8),
    (84, 7),
    (89, 8),
    (92, 6),
    (97, 9),
    (100, 10),
    (104, 5),
    (109, 7),
    (112, 8),
    (115, 8),
    (123, 7),
    (126, 11),
    (130, 8),
    (135, 7),
    (141, 4),
    (141, 9),
];
const UNIT_SPACE: &[Point] = &[
    (1, 7),
    (7, 6),
    (13, 4),
    (21, 9),
    (23, 6),
    (30, 6),
    (39, 9),
    (44, 3),
    (53, 6),
    (54, 10),
    (60, 7),
    (61, 9),
    (68, 3),
    (72, 9),
    (80, 8),
    (86, 8),
    (94, 8),
    (102, 9),
    (110, 4),
    (112, 10),
    (118, 8),
    (125, 9),
    (130, 4),
    (138, 8),
    (145, 9),
];

fn offline_label(frame: &RgbFrame) -> bool {
    if (frame.width, frame.height) != (1920, 1080) {
        return false;
    }
    let planes = frame.rgb.planes();
    let data: &[u8] = match planes {
        Some(p) if (p.width, p.height) == (1920, 1080) && p.bytes.len() >= 1920 * 1080 => &p.bytes,
        Some(_) => return false,
        None if frame.rgb.len() == 1920 * 1080 * 3 => &frame.rgb,
        None => return false,
    };
    let brightness = |i: usize| -> u16 {
        u16::from(if planes.is_some() {
            data[i]
        } else {
            data[3 * i].min(data[3 * i + 1]).min(data[3 * i + 2])
        })
    };
    let matches = |x: usize, y: usize, points: &[Point], ink: bool| {
        let mut errors = 0;
        for &(u, v) in points {
            let i = (y + 2 * v) * 1920 + x + 2 * u;
            let white =
                brightness(i) + brightness(i + 1) + brightness(i + 1920) + brightness(i + 1921)
                    >= 4 * 171;
            errors += usize::from(white != ink);
            if errors > points.len() / 6 {
                return false;
            }
        }
        true
    };
    // A single translation must fit both labels, including their gaps.
    (0..=8).any(|dy| {
        (0..=8).any(|dx| {
            let first = |points, ink| matches(58 + dx, 958 + dy, points, ink);
            let second = |points, ink| matches(1084 + dx, 992 + dy, points, ink);
            first(SIGNAL_INK, true)
                && first(SIGNAL_SPACE, false)
                && second(UNIT_INK, true)
                && second(UNIT_SPACE, false)
        })
    })
}

#[derive(Default)]
pub(super) struct Reader {
    offline_count: u8,
    last: Option<Instant>,
    candidate: Option<(u8, Instant)>,
    confirmed: Option<(u8, Instant)>,
    still: Option<Still>,
}

// A receiver can send the same picture at 60 Hz with fresh timestamps.
// Compare against the beginning of the run so slow movement accumulates.
// Omit the OSD margins. A stationary camera can also trigger this advisory.
const SAMPLES: usize = 24 * 14;
const PIXEL_DELTA: u8 = 10;
const STATIC_TIME: Duration = Duration::from_secs(2);
struct Still {
    reference: [[u8; 3]; SAMPLES],
    since: Instant,
    count: u8,
}

fn grid(frame: &RgbFrame) -> Option<[[u8; 3]; SAMPLES]> {
    let (w, h) = (frame.width as usize, frame.height as usize);
    if !(48..=8192).contains(&w) || !(28..=8192).contains(&h) {
        return None;
    }
    let (bytes, rgb) = match frame.rgb.planes() {
        Some(p) if p.width == frame.width && p.height == frame.height && p.bytes.len() >= w * h => {
            (&p.bytes, false)
        }
        Some(_) => return None,
        None if frame.rgb.len() == w * h * 3 => (&*frame.rgb, true),
        None => return None,
    };
    Some(std::array::from_fn(|i| {
        let x = (i % 24 + 3) * w / 29;
        let y = (i / 24 + 2) * h / 17;
        // Keep the colour channels separate. Equal brightness alone can
        // hide a change of scene. On NV12 sample Y without expanding to RGB.
        let i = y * w + x;
        let filtered = |i: usize, stride: usize| {
            let (a, b, c): (u8, u8, u8) = (bytes[i - stride], bytes[i], bytes[i + stride]);
            let median = b.clamp(a.min(c), a.max(c));
            // Reject only a large outlier relative to both neighbours.
            if b.abs_diff(median) > 2 * PIXEL_DELTA {
                median
            } else {
                b
            }
        };
        if rgb {
            std::array::from_fn(|ch| filtered(3 * i + ch, 3))
        } else {
            [filtered(i, 1); 3]
        }
    }))
}

impl Reader {
    fn observe(&mut self, now: Instant, frame: Option<&RgbFrame>) {
        let was_still = self.repeated(now);
        let was_offline = self.offline_count >= 2;
        self.offline_count = if frame.is_some_and(offline_label) {
            if self
                .last
                .is_some_and(|last| now > last && now - last <= GAP)
            {
                self.offline_count.saturating_add(1)
            } else {
                1
            }
        } else {
            0
        };
        if was_offline && self.offline_count < 2 {
            self.candidate = None;
            self.confirmed = None;
        }
        let Some(samples) = frame.and_then(grid) else {
            self.candidate = None;
            self.confirmed = None;
            self.still = None;
            return;
        };
        if let Some(run) = &mut self.still {
            let continuous = self
                .last
                .is_some_and(|last| now > last && now - last <= GAP);
            let mut delta = 0usize;
            let mut changed = 0;
            for (a, b) in samples.iter().zip(&run.reference) {
                let d = a[0]
                    .abs_diff(b[0])
                    .max(a[1].abs_diff(b[1]))
                    .max(a[2].abs_diff(b[2]));
                delta += usize::from(d);
                changed += usize::from(d > PIXEL_DELTA);
            }
            if continuous && delta <= SAMPLES * 2 && changed <= SAMPLES / 50 {
                run.count = run.count.saturating_add(1);
                return;
            }
        }
        if was_still {
            // After motion resumes, confirm a new pair on the fresh feed.
            self.candidate = None;
            self.confirmed = None;
        }
        self.still = Some(Still {
            reference: samples,
            since: now,
            count: 1,
        });
    }

    fn offline(&self, now: Instant) -> bool {
        self.offline_count >= 2
            && self
                .last
                .and_then(|t| now.checked_duration_since(t))
                .is_some_and(|age| age <= GAP)
    }

    fn repeated(&self, now: Instant) -> bool {
        self.still
            .as_ref()
            .zip(self.last)
            .is_some_and(|(run, last)| {
                run.count >= 7
                    && last.saturating_duration_since(run.since) >= STATIC_TIME
                    && now
                        .checked_duration_since(last)
                        .is_some_and(|age| age <= GAP)
            })
    }

    fn push(&mut self, now: Instant, value: Option<u8>) {
        self.last = Some(now);
        if self.offline_count > 0 {
            self.candidate = None;
            return;
        }
        // An unread picture says nothing. Without another reading, GAP ends the value.
        let Some(v) = value else { return };
        if self
            .candidate
            .is_some_and(|(prev, at)| v.abs_diff(prev) <= 2 && now > at && now - at <= GAP)
        {
            self.confirmed = Some((v, now));
        } else {
            self.confirmed = None;
        }
        self.candidate = Some((v, now));
    }
    fn value(&self, now: Instant) -> Option<u8> {
        self.confirmed
            .filter(|(_, t)| now.checked_duration_since(*t).is_some_and(|d| d <= GAP))
            .map(|v| v.0)
    }
}

use super::{CometaApp, Tone};
use crate::i18n::t;
use cometa_core::video::RgbFrame;
use serde_json::Value;

fn image(frame: &RgbFrame) -> Option<u8> {
    let w = frame.width as usize;
    let h = frame.height as usize;
    if !(1280..=4096).contains(&w) || w * 9 != h * 16 {
        return None;
    }
    let planes = frame.rgb.planes();
    let bytes = if let Some(p) = planes {
        if p.width != frame.width || p.height != frame.height || p.bytes.len() < w * h {
            return None;
        }
        &p.bytes
    } else {
        if frame.rgb.len() != w * h * 3 {
            return None;
        }
        &*frame.rgb
    };
    read(|x, y| {
        let x = (2 * x + 1) * w / 3840;
        let y = (2 * y + 1) * h / 2160;
        let i = y * w + x;
        f32::from(if planes.is_some() {
            bytes[i]
        } else {
            bytes[3 * i + 1]
        })
    })
}

impl CometaApp {
    pub(super) fn observe_receiver(&mut self, at: Instant) {
        if self.demo.is_some()
            || !self.recorded_external()
            || self.capture.is_none()
            || !self.file_capture_current(at)
        {
            self.thermal = Reader::default();
            return;
        }
        if self
            .thermal
            .last
            .is_some_and(|last| !self.file_capture_current(last))
        {
            self.thermal = Reader::default();
        }
        if self
            .thermal
            .last
            .is_some_and(|last| at.saturating_duration_since(last) < Duration::from_millis(240))
        {
            return;
        }
        let was_offline = self.thermal.offline(at);
        let was_still = self.thermal.repeated(at);
        let frame = self.last_rgb.as_deref();
        self.thermal.observe(at, frame);
        self.thermal.push(at, frame.and_then(image));
        if !was_offline && self.thermal.offline(at) {
            cometa_core::logbuf::warn("capture", "p1_air_unit_disconnected source=osd");
        }
        if !was_still && self.thermal.repeated(at) {
            cometa_core::logbuf::warn("capture", "repeated_picture check_video=true");
        }
    }
    pub(super) fn repeated_hdmi(&self, now: Instant) -> bool {
        self.is_elrs() && self.receiver_current() && self.thermal.repeated(now)
    }
    pub(super) fn p1_offline(&self, now: Instant) -> bool {
        self.receiver_current() && self.thermal.offline(now)
    }
    fn receiver_current(&self) -> bool {
        self.demo.is_none()
            && self.recorded_external()
            && self.capture.is_some()
            && self.video_live
            && self.recent_frame()
            && self
                .thermal
                .last
                .is_some_and(|last| self.file_capture_current(last))
    }
    pub(super) fn temperature(&self, now: Instant) -> Option<u8> {
        if self.demo.is_some()
            || !self.recorded_external()
            || self.capture.is_none()
            || !self.file_capture_current(now)
            || !self.video_live
            || !self.recent_frame()
        {
            return None;
        }
        self.thermal
            .last
            .filter(|last| self.file_capture_current(*last))?;
        self.thermal.value(now)
    }
    pub(super) fn temperature_notice(&self, now: Instant) -> Option<Value> {
        self.temperature(now).filter(|v| *v >= WARN_C).map(|_| {
            super::cockpit::notice(
                if self.repeated_hdmi(now) || self.p1_offline(now) {
                    t("P1 · Última lectura alta · Imagen sin cambios")
                } else {
                    t("P1 · Temperatura alta")
                },
                t("En tierra, desconecta y deja enfriar"),
                Tone::Danger,
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_frame(value: u8, nv12: bool) -> RgbFrame {
        let rgb = if nv12 {
            cometa_core::video::Planes {
                bytes: vec![value; 96 * 56 * 3 / 2],
                width: 96,
                height: 56,
                matrix: 1,
                full_range: false,
            }
            .into()
        } else {
            vec![value; 96 * 56 * 3].into()
        };
        RgbFrame {
            width: 96,
            height: 56,
            rgb,
        }
    }

    #[test]
    fn p1_needs_both_labels_twice_and_expires_after_a_gap() {
        let start = Instant::now();
        for planes in [false, true] {
            let frame = |signal: bool, unit: bool, dx: usize| {
                let mut y = vec![40; 1920 * 1080 * 3 / 2];
                for (active, x, y0, ink) in
                    [(signal, 62, 962, SIGNAL_INK), (unit, 1088, 996, UNIT_INK)]
                {
                    if active {
                        for &(a, b) in ink {
                            let at = (y0 + b * 2) * 1920 + x + 2 * a + dx;
                            for i in [at, at + 1, at + 1920, at + 1921] {
                                y[i] = 231;
                            }
                        }
                    }
                }
                let rgb = if planes {
                    cometa_core::video::Planes {
                        bytes: y,
                        width: 1920,
                        height: 1080,
                        matrix: 1,
                        full_range: false,
                    }
                    .into()
                } else {
                    y[..1920 * 1080]
                        .iter()
                        .flat_map(|&p| [p; 3])
                        .collect::<Vec<_>>()
                        .into()
                };
                RgbFrame {
                    rgb,
                    width: 1920,
                    height: 1080,
                }
            };
            assert!(!offline_label(&frame(true, false, 0)));
            assert!(!offline_label(&frame(false, true, 0)));
            let lost = frame(true, true, 4);
            let mut reader = Reader::default();
            for ms in [0, 250, 1250, 1500] {
                let now = start + Duration::from_millis(ms);
                reader.observe(now, Some(&lost));
                reader.push(now, Some(95));
                assert_eq!(reader.offline(now), ms == 250 || ms == 1500);
                assert_eq!(reader.value(now), None);
            }
            assert!(!reader.offline(start + Duration::from_secs(3)));
            let at = start + Duration::from_millis(1750);
            reader.observe(at, Some(&frame(false, false, 0)));
            reader.push(at, Some(60));
            assert!(!reader.offline(at));
            assert_eq!(reader.value(at), None);
            let mut invalid = lost;
            invalid.rgb = vec![255; 4].into();
            assert!(!offline_label(&invalid));
        }
    }

    #[test]
    fn repeated_hdmi_requires_a_continuous_run_and_recovers_on_a_new_picture() {
        let t = Instant::now();
        for nv12 in [false, true] {
            let mut reader = Reader::default();
            for i in 0..=8 {
                let at = t + Duration::from_millis(i * 250);
                reader.observe(at, Some(&sample_frame(90 + (i % 2) as u8, nv12)));
                reader.push(at, Some(93));
                assert_eq!(reader.repeated(at), i == 8);
            }
            assert!(!reader.repeated(t + Duration::from_secs(3)));
            let at = t + Duration::from_millis(2250);
            reader.observe(at, Some(&sample_frame(130, nv12)));
            reader.push(at, Some(92));
            assert!(!reader.repeated(at));
            assert_eq!(reader.value(at), None);
            let fresh = at + Duration::from_millis(250);
            reader.push(fresh, Some(91));
            assert_eq!(reader.value(fresh), Some(91));
            let mut short = sample_frame(0, false);
            short.rgb = vec![0; 4].into();
            assert!(grid(&short).is_none());
            reader.observe(at, None);
            assert!(reader.still.is_none());
        }
    }

    #[test]
    fn rgb_motion_outside_green_and_isolated_pixel_noise_are_distinct() {
        let start = Instant::now();
        for motion in [true, false] {
            let mut reader = Reader::default();
            for n in 0..=12 {
                let mut frame = sample_frame(70, false);
                let mut bytes = vec![70; 96 * 56 * 3];
                if n % 2 == 1 {
                    if motion {
                        for px in bytes.as_chunks_mut::<3>().0 {
                            px[0] = 220;
                        }
                    } else {
                        for i in 0..12 {
                            let x = (i + 3) * 96 / 29;
                            let y = 2 * 56 / 17;
                            bytes[(y * 96 + x) * 3..(y * 96 + x) * 3 + 3].fill(200);
                        }
                    }
                }
                frame.rgb = bytes.into();
                let now = start + Duration::from_millis(n * 250);
                reader.observe(now, Some(&frame));
                reader.push(now, Some(90));
                assert_eq!(reader.repeated(now), !motion && n >= 8);
            }
        }
    }

    #[test]
    fn equally_bright_red_and_green_are_distinct_pictures() {
        let start = Instant::now();
        let mut reader = Reader::default();
        for n in 0..=10 {
            let mut frame = sample_frame(0, false);
            let color: [u8; 3] = if n % 2 == 0 { [255, 0, 0] } else { [0, 131, 0] };
            frame.rgb = color.repeat(96 * 56).into();
            let at = start + Duration::from_millis(n * 250);
            reader.observe(at, Some(&frame));
            reader.push(at, None);
            assert!(!reader.repeated(at));
        }
    }

    #[test]
    fn gaps_and_slow_changes_do_not_look_like_a_stuck_receiver() {
        let mut reader = Reader::default();
        let mut at = Instant::now();
        for i in 0..40 {
            at += Duration::from_millis(if i < 20 && i % 5 == 0 { 1000 } else { 250 });
            reader.observe(at, Some(&sample_frame(i.max(20), false)));
            reader.push(at, None);
            assert!(!reader.repeated(at));
        }
    }

    #[test]
    fn value_needs_a_pair_and_expires_even_if_the_last_frame_freezes() {
        let mut reader = Reader::default();
        let at = Instant::now();
        reader.push(at, Some(83));
        reader.push(at, Some(83));
        assert_eq!(reader.value(at), None);
        let later = at + Duration::from_millis(250);
        reader.push(later, Some(102));
        assert_eq!(reader.value(later), None);
        let confirmed = later + Duration::from_millis(250);
        reader.push(confirmed, Some(103));
        assert_eq!(reader.value(confirmed), Some(103));
        // An unread picture neither blinks the value nor keeps it alive.
        let unread = confirmed + Duration::from_millis(250);
        reader.push(unread, None);
        assert_eq!(reader.value(unread), Some(103));
        assert_eq!(
            reader.value(confirmed + GAP + Duration::from_millis(1)),
            None
        );
        let again = unread + Duration::from_millis(250);
        reader.push(again, Some(104));
        assert_eq!(reader.value(again), Some(104));
        reader.push(again + GAP + Duration::from_secs(1), Some(104));
        assert_eq!(reader.value(again + GAP + Duration::from_secs(1)), None);
    }

    /// The row on a bright scene. The "p" goes down in two columns between dark edges,
    /// with the brightness measured on a real picture.
    fn row(left: usize, digits: &[usize]) -> impl Fn(usize, usize) -> f32 + '_ {
        let right = left + digits.len() * 16;
        move |x, y| {
            let dot =
                (left - 6..left - 3).contains(&x) && [161, 162, 163, 173, 174, 175].contains(&y);
            let degree = (right + 2..right + 5).contains(&x) && (152..155).contains(&y);
            if dot || degree {
                240.
            } else if (left - 23..left - 19).contains(&x) && (160..182).contains(&y) {
                [125., 250., 200., 138.][x + 23 - left]
            } else if (left..right).contains(&x) && (155..176).contains(&y) && (x - left) % 16 < 14
            {
                let k = digits[(x - left) / 16];
                (templates()[k][14 * (y - 155) + (x - left) % 16] * 1000. + 105.).clamp(0., 255.)
            } else {
                153.
            }
        }
    }

    #[test]
    fn numeric_overlay_needs_its_anchors_and_legible_glyphs() {
        assert_eq!(read(|_, _| 255.), None);
        for (left, digits, expected) in [(1744, &[7, 6][..], 76), (1712, &[1, 0, 2][..], 102)] {
            let sample = row(left, digits);
            assert_eq!(read(&sample), Some(expected));
            assert_eq!(read(|x, y| if y == 179 { 50. } else { sample(x, y) }), None);
            assert_eq!(read(|x, y| sample(x, y) * 0.02), None);
        }
    }

    #[test]
    fn a_720p_picture_shows_the_same_value() {
        use cometa_core::video::Planes;
        let (w, h) = (1280, 720);
        for (left, digits, expected) in [(1744, &[7, 6][..], 76), (1712, &[1, 0, 2][..], 102)] {
            let sample = row(left, digits);
            let mut bytes = vec![0; w * h * 3 / 2];
            // Each pixel is the mean of the one and a half by one and a half that it covers.
            for (y, x) in (90..130).flat_map(|y| (1100..1200).map(move |x| (y, x))) {
                let sum: f32 = (0..9)
                    .map(|k| sample((3 * x + k % 3) / 2, (3 * y + k / 3) / 2))
                    .sum();
                bytes[y * w + x] = (sum / 9.) as u8;
            }
            let planes = Planes {
                bytes,
                width: w as u32,
                height: h as u32,
                matrix: 1,
                full_range: false,
            };
            let frame = RgbFrame {
                rgb: planes.into(),
                width: w as u32,
                height: h as u32,
            };
            assert_eq!(image(&frame), Some(expected));
        }
    }
}
