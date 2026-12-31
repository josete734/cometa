//! The journal, CSV charts and video player share one timeline. Store the
//! original timestamps and accept elapsed seconds at the playback boundary.

use crate::flight::AltitudeReference;
use serde::{Deserialize, Serialize};
use std::{io::Read, path::Path};

/// The archive also uses this boundary when drawing GPS tracks.
pub const MAX_GAP_S: f64 = 5.;

/// Preserve the recorded age as a diagnostic even when measurements expire.
pub const STALE_MS: f64 = 1000.;

#[derive(Debug, Default, Clone)]
pub struct ReplayData {
    pub samples: Vec<ReplaySample>,
    pub skipped: usize,
    /// Content identity, independent of the file name and its parent folder.
    pub digest: String,
    pub source_bytes: u64,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ReplaySample {
    pub time: f64,
    pub gps: Option<[f64; 2]>,
    pub altitude: Option<f64>,
    #[serde(default, skip_serializing_if = "is_unknown_alt_ref")]
    pub altitude_ref: AltitudeReference,
    pub battery: Option<f64>,
    pub speed: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_age_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batt_mv: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sats: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yaw: Option<f64>,
}

fn is_unknown_alt_ref(r: &AltitudeReference) -> bool {
    *r == AltitudeReference::Unknown
}

impl ReplaySample {
    pub fn stale(&self) -> bool {
        self.link_age_ms.is_some_and(|age| age > STALE_MS)
    }

    /// Leave the journal untouched. Missing age in legacy files is allowed.
    pub fn for_review(&self) -> Self {
        if self.stale() {
            Self {
                time: self.time,
                link_age_ms: self.link_age_ms,
                ..Self::default()
            }
        } else {
            *self
        }
    }

    pub fn sanitize(&mut self) {
        self.battery = self.battery.filter(|v| (0.0..=100.0).contains(v));
        self.batt_mv = self.batt_mv.filter(|v| v.is_finite() && *v >= 0.);
        self.link_age_ms = self.link_age_ms.filter(|v| v.is_finite() && *v >= 0.);
        self.yaw = self
            .yaw
            .filter(|v| v.is_finite())
            .map(|v| v.rem_euclid(360.));
        self.altitude = self.altitude.filter(|v| v.is_finite());
        self.speed = self.speed.filter(|v| v.is_finite());
        self.gps = self.gps.and_then(|[lat, lon]| {
            if self.sats == Some(0) || self.link_age_ms.is_some_and(|age| age > 4000.) {
                return None;
            }
            let (lat, lon) = crate::sightings::clean_pos(Some((lat, lon)));
            Some([lat?, lon?])
        });
    }
}

/// Filter in acquisition order. Sorting a damaged file can interleave two runs.
pub fn validate(samples: &mut Vec<ReplaySample>) -> usize {
    let count = samples.len();
    let mut last = f64::NEG_INFINITY;
    samples.retain_mut(|s| {
        // Seconds (Unix or relative), through year 9999. Reject ms as seconds.
        if !(0.0..253_402_300_800.).contains(&s.time) || s.time <= last {
            return false;
        }
        s.sanitize();
        last = s.time;
        true
    });
    count - samples.len()
}

pub fn duration(samples: &[ReplaySample]) -> f64 {
    match (samples.first(), samples.last()) {
        (Some(a), Some(b)) => (b.time - a.time).max(0.),
        _ => 0.,
    }
}

fn angular_delta(a: f64, b: f64) -> f64 {
    (b - a + 180.).rem_euclid(360.) - 180.
}

/// Do not extrapolate into a hole or hold the last reading over a longer video.
pub fn sample_at(samples: &[ReplaySample], elapsed_s: f64) -> Option<ReplaySample> {
    if !elapsed_s.is_finite() || elapsed_s < 0. {
        return None;
    }
    // Use the same elapsed axis as the chart and duration. Adding the origin
    // back can move an exact point to either side of a gap by one float step.
    let origin = samples.first()?.time;
    let hi = samples.partition_point(|s| s.time - origin <= elapsed_s);
    let a = samples.get(hi.checked_sub(1)?)?;
    if a.time - origin == elapsed_s {
        return Some(a.for_review());
    }
    let b = samples.get(hi)?;
    let span = b.time - a.time;
    if span <= 0. || span > MAX_GAP_S {
        return None;
    }
    // A caller can also supply a decimal offset such as 0.2 for 100.2.
    // Preserve exact source readings inside a continuous segment.
    let time = origin + elapsed_s;
    if time == a.time {
        return Some(a.for_review());
    }
    if time == b.time {
        return Some(b.for_review());
    }
    // Reject stale endpoints *before* interpolation. Their average age
    // can look fresh enough to plot an entirely invented position.
    let (a, b) = (a.for_review(), b.for_review());
    let f = (time - a.time) / span;
    let lerp = |a: f64, b: f64| (1. - f) * a + f * b;
    let field = |x: Option<f64>, y: Option<f64>| x.zip(y).map(|(x, y)| lerp(x, y));
    let gps = a.gps.zip(b.gps).map(|([x, y], [u, v])| {
        [
            lerp(x, u),
            (y + f * angular_delta(y, v) + 180.).rem_euclid(360.) - 180.,
        ]
    });
    Some(ReplaySample {
        time,
        gps,
        altitude: if a.altitude_ref == b.altitude_ref {
            field(a.altitude, b.altitude)
        } else {
            None
        },
        altitude_ref: if a.altitude_ref == b.altitude_ref {
            a.altitude_ref
        } else {
            AltitudeReference::Unknown
        },
        battery: field(a.battery, b.battery),
        speed: field(a.speed, b.speed),
        link_age_ms: field(a.link_age_ms, b.link_age_ms),
        batt_mv: field(a.batt_mv, b.batt_mv),
        sats: a.sats.zip(b.sats).map(|(x, y)| if f < 0.5 { x } else { y }),
        yaw: a
            .yaw
            .zip(b.yaw)
            .map(|(x, y)| (x + f * angular_delta(x, y)).rem_euclid(360.)),
    })
}

impl ReplayData {
    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    pub fn sample_at(&self, elapsed_s: f64) -> Option<ReplaySample> {
        sample_at(&self.samples, elapsed_s)
    }
}

/// Cometa writes numeric columns with a decimal point and no quoting. Missing
/// columns or invalid values always remain absent, including in older files.
fn parse_csv(text: &str) -> ReplayData {
    let mut data = ReplayData::default();
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    let Some(header) = lines.next().filter(|h| h.len() < 65_536) else {
        return data;
    };
    let cols: Vec<_> = header.split(',').map(str::trim).collect();
    let idx = |key| cols.iter().position(|&s| s == key);
    let (ts, units_per_second) = match (idx("ts"), idx("ts_ms")) {
        (Some(i), _) => (i, 1.),
        (None, Some(i)) => (i, 1000.),
        _ => return data,
    };
    let alt_ref = idx("alt_ref");
    let [alt, soc, age, lat, lon, speed, mv, sats, yaw] = [
        "alt_m",
        "batt_soc",
        "link_age_ms",
        "lat",
        "lon",
        "speed_ms",
        "batt_mv",
        "sats",
        "yaw",
    ]
    .map(idx);
    let osd_age = idx("osd_age_ms");
    for line in lines.filter(|line| !line.trim().is_empty()) {
        if line.len() > 65_536 {
            data.skipped += 1;
            continue;
        }
        let fields: Vec<_> = line.split(',').take(cols.len()).collect();
        let number = |idx: Option<usize>| {
            fields
                .get(idx?)?
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite())
        };
        let Some(time) = number(Some(ts)) else {
            data.skipped += 1;
            continue;
        };
        if data.samples.len() >= 1_000_000 {
            return ReplayData::default(); // do not silently truncate an import
        }
        let count = number(sats)
            .filter(|n| n.fract() == 0. && (0.0..=255.).contains(n))
            .map(|n| n as u8);
        let gps = if sats.is_some() && count.is_none() {
            None
        } else {
            number(lat).zip(number(lon)).map(|(a, b)| [a, b])
        };
        data.samples.push(ReplaySample {
            // Divide like the MP4 clock. Multiplying by 0.001 can shift
            // an exact Unix millisecond by one floating-point step.
            time: time / units_per_second,
            gps,
            altitude: number(alt),
            altitude_ref: alt_ref
                .and_then(|i| fields.get(i))
                .map(|s| AltitudeReference::from_code(s))
                .unwrap_or(AltitudeReference::Unknown),
            battery: number(soc),
            speed: number(speed),
            link_age_ms: [number(age), number(osd_age)]
                .into_iter()
                .flatten()
                .filter(|v| *v >= 0.)
                .reduce(f64::max),
            batt_mv: number(mv),
            sats: count,
            yaw: number(yaw),
        });
    }
    data.skipped += validate(&mut data.samples);
    data.source_bytes = text.len() as u64;
    data.digest = crate::update::sha256_hex(text.as_bytes());
    data
}

pub fn load_csv(path: impl AsRef<Path>) -> ReplayData {
    const LIMIT: u64 = 128 * 1024 * 1024;
    let Ok(file) = std::fs::File::open(path) else {
        return ReplayData::default();
    };
    let mut text = String::new();
    if !file
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= LIMIT)
        || file.take(LIMIT + 1).read_to_string(&mut text).is_err()
        || text.len() as u64 > LIMIT
    {
        return ReplayData::default();
    }
    parse_csv(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elapsed_endpoints_survive_rounding_on_both_sides_of_a_gap() {
        for start in [1.1, 1.4] {
            let d = parse_csv(&format!(
                "ts,lat,lon,alt_m\n{start},,,10\n6.7,41.4,2.1,42\n"
            ));
            let end = duration(&d.samples);
            assert_ne!(start + end, d.samples[1].time);
            assert_eq!(d.sample_at(0.), Some(d.samples[0]));
            assert!(d.sample_at(0_f64.next_up()).is_none());
            assert!(d.sample_at(end / 2.).is_none());
            assert!(d.sample_at(end.next_down()).is_none());
            assert_eq!(d.sample_at(end), Some(d.samples[1]));
            assert!(d.sample_at(end.next_up()).is_none());
        }
    }

    #[test]
    fn elapsed_axis_keeps_nearby_samples_separate_across_a_cut() {
        let d = parse_csv("ts,alt_m\n1.1,10\n6.7,42\n6.7000002,\n6.7000004,43\n13.1,50\n");
        for row in &d.samples {
            assert_eq!(d.sample_at(row.time - d.samples[0].time), Some(*row));
        }
        let at = d.samples[1].time - d.samples[0].time;
        assert_eq!(d.sample_at(at + 0.0000001).unwrap().altitude, None);
        assert_eq!(d.sample_at(at + 0.0000003).unwrap().altitude, None);
        assert!(d.sample_at(at + 0.0000005).is_none());
    }

    #[test]
    fn regression_heading_crosses_north() {
        let d = parse_csv("ts,yaw,lat,lon\n100,359,3,179\n101,1,3,-179\n102,359,3,179\n");
        for t in [0.5, 1.5] {
            let s = d.sample_at(t).unwrap();
            assert_eq!(s.yaw, Some(0.));
            assert_eq!(s.gps.unwrap()[1].abs(), 180.);
        }
    }

    #[test]
    fn oaks_relative_and_absolute_match() {
        let original = include_str!("../../../docs/examples/oaks.csv");
        let d = parse_csv(original);
        let mut relative = format!("{}\n", original.lines().next().unwrap());
        for (i, line) in original.lines().skip(1).enumerate() {
            relative.push_str(&format!("{i},{}\n", line.split_once(',').unwrap().1));
        }
        let r = parse_csv(&relative);
        assert_eq!(d.samples[0].time, 1791794520.);
        assert_eq!(r.samples[0].time, 0.);
        for data in [&d, &r] {
            assert_eq!(data.samples.len(), 273);
            assert_eq!(data.skipped, 0);
            assert_eq!(duration(&data.samples), 272.);
            let s = data.sample_at(194.).unwrap();
            assert_eq!(
                (s.altitude, s.battery, s.link_age_ms, s.sats),
                (Some(26.8), Some(74.), Some(74.), None)
            );
        }
    }

    #[test]
    fn loads_series_with_gaps() {
        let d = parse_csv("\u{feff}ts,alt_m,batt_soc,link_age_ms,sats\n100,12.4,62,12,\n100.2,,61,,0\n100.4,13.0,60,20,7\nbasura\n");
        assert_eq!(d.skipped, 1);
        assert_eq!(d.samples.len(), 3);
        assert_eq!(d.sample_at(0.).unwrap().altitude, Some(12.4));
        assert_eq!(d.sample_at(0.1).unwrap().altitude, None);
        let s = d.sample_at(0.2).unwrap();
        assert_eq!(
            (s.altitude, s.link_age_ms, s.sats, s.battery),
            (None, None, Some(0), Some(61.))
        );
        assert_eq!(d.samples[0].sats, None);
        assert_eq!(d.samples[2].sats, Some(7));
    }

    #[test]
    fn invalid_timestamps_and_partial_values_do_not_create_readings() {
        let d = parse_csv("ts,alt_m\nNaN,1\n2,10\n2,45\n1,90\ninf,4\n7,NaN\n13,4\n-3,3\n1e200,0");
        assert_eq!(d.skipped, 6);
        assert_eq!(d.samples.len(), 3);
        assert!(d.sample_at(5.).unwrap().altitude.is_none());
        assert!(d.sample_at(7.).is_none());
        assert_eq!(d.sample_at(11.).unwrap().altitude, Some(4.));
        for t in [f64::NAN, f64::INFINITY, 12., -1.] {
            assert!(d.sample_at(t).is_none());
        }
        let single = parse_csv("ts_ms,alt_m\n3450,0");
        assert_eq!(duration(&single.samples), 0.);
        assert_eq!(single.sample_at(0.).unwrap().altitude, Some(0.));
        assert_eq!(single.sample_at(0.).unwrap().time, 3.45);
        assert!(single.sample_at(0.001).is_none());
    }

    #[test]
    fn empty_missing_and_malformed_files_are_safe() {
        assert!(load_csv("/no/existe.csv").is_empty());
        for text in ["", "ts\n", "other\n1\n", "ts\nbroken\n"] {
            assert!(parse_csv(text).sample_at(0.).is_none());
        }
    }

    #[test]
    fn interpolates_continuous_values_and_keeps_legacy_safe() {
        let d = parse_csv("ts,alt_m,batt_soc,link_age_ms,lat,lon,speed_ms,batt_mv,sats,yaw\n0.0,10.0,80,5,41.380,2.170,0.0,3800,12,0.0\n2.0,12.0,70,15,41.382,2.172,2.5,3700,14,90.0\n");
        let mid = d.sample_at(1.).unwrap();
        assert_eq!(mid.altitude, Some(11.));
        let [lat, lon] = mid.gps.unwrap();
        assert!((lat - 41.381).abs() < 1e-9 && (lon - 2.171).abs() < 1e-9);
        assert_eq!(
            (mid.speed, mid.batt_mv, mid.sats, mid.yaw),
            (Some(1.25), Some(3750.), Some(14), Some(45.))
        );
        assert_eq!(d.sample_at(2.).unwrap().yaw, Some(90.));
        let legacy = parse_csv("ts,alt_m,batt_soc,link_age_ms\n0,5,50,1\n2,7,40,2");
        let s = legacy.sample_at(1.).unwrap();
        assert_eq!(
            (s.gps, s.speed, s.batt_mv, s.altitude),
            (None, None, None, Some(6.))
        );
        let p = parse_csv("ts,lat,lon\n0,41.38,2.17\n2,41.382,");
        assert!(p.sample_at(0.).unwrap().gps.is_some());
        assert!(p.sample_at(1.).unwrap().gps.is_none());
    }

    #[test]
    fn altitude_reference_is_preserved_and_legacy_csv_is_unknown() {
        let legacy = parse_csv("ts,alt_m\n0,10\n2,12\n");
        let mid = legacy.sample_at(1.).unwrap();
        assert_eq!(mid.altitude, Some(11.));
        assert_eq!(mid.altitude_ref, AltitudeReference::Unknown);

        let tagged = parse_csv("ts,alt_m,alt_ref\n0,10,relative_home\n2,12,amsl\n");
        assert_eq!(
            tagged.samples[0].altitude_ref,
            AltitudeReference::RelativeHome
        );
        assert_eq!(tagged.samples[1].altitude_ref, AltitudeReference::Amsl);
        assert_eq!(tagged.sample_at(0.).unwrap().altitude, Some(10.));
        assert_eq!(tagged.sample_at(1.).unwrap().altitude, None);
        assert_eq!(tagged.sample_at(2.).unwrap().altitude, Some(12.));
        assert_eq!(
            tagged.sample_at(1.).unwrap().altitude_ref,
            AltitudeReference::Unknown
        );

        let same = parse_csv("ts,alt_m,alt_ref\n0,10,relative_takeoff\n2,12,relative_takeoff\n");
        assert_eq!(
            same.sample_at(1.).unwrap().altitude_ref,
            AltitudeReference::RelativeTakeoff
        );
    }
}
