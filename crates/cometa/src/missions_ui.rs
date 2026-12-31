//! What the page draws of the flights: the list, one of them in full and the
//! rules that decide what belongs to whom. Built off the app's thread.
use crate::mission::{self, clock_sum, Mission, Photo};
use crate::player::Review;
use cometa_core::replay::{self, ReplaySample};
use serde_json::{json, Value};
use std::path::Path;

/// Samples of the silhouette of a flight in the list and under the player.
const THREAD: usize = 64;
const TIME_BAR: usize = 320;
/// The most readings the page is sent.
// Keep the first occurrence of each extreme even when thinning a long flight.
const MAX_ROWS: usize = 20_000;
// The first Unix date: an earlier time is a clock that starts at zero.
const FIRST_DATE_S: f64 = 946_684_800.;

#[derive(Debug, Default)]
pub(crate) struct Card {
    heights: Vec<Option<f64>>,
    duration: Option<f64>,
    distance: Option<f64>,
    max_alt: Option<f64>,
    video: bool,
    photos: usize,
    sightings: usize,
    gps: bool,
}

impl Card {
    /// From what the mission holds: exact once its media is attached.
    pub(crate) fn of(m: &Mission) -> Self {
        Self {
            heights: heights(m, THREAD),
            duration: (m.standalone.is_none() || !m.videos.is_empty())
                .then(|| m.playback_duration())
                .filter(|d| d.is_finite()),
            distance: m.distance(),
            max_alt: m.max_alt(),
            video: m.standalone.is_some() || !m.videos.is_empty(),
            photos: m.photos.len(),
            sightings: m.sightings(),
            gps: m.points().next().is_some(),
        }
    }
}

/// Run on the thread that reads the history: a video on its own is opened for
/// its length, the rest only counts what is beside it.
pub(crate) fn index(root: &Path, list: &mut [Mission]) {
    let counts = mission::media_counts(root, list);
    for (m, (video, photos, sightings)) in list.iter_mut().zip(counts) {
        let card = if m.standalone.is_some() {
            let mut full = m.clone();
            full.attach(root);
            Card::of(&full)
        } else {
            Card {
                video,
                photos,
                sightings,
                ..Card::of(m)
            }
        };
        m.card = Some(std::sync::Arc::new(card));
    }
}

/// The highest current height in each of `n` equal stretches of the flight.
/// A stretch without one is a gap, never a straight line over it.
fn heights(m: &Mission, n: usize) -> Vec<Option<f64>> {
    if m.mixed_altitudes() {
        return Vec::new();
    }
    let duration = m.playback_duration();
    if duration <= 0. || !duration.is_finite() {
        return Vec::new();
    }
    let mut out: Vec<Option<f64>> = vec![None; n];
    let place = |at: f64| ((at / duration * n as f64) as usize).min(n - 1);
    let mut before: Option<(f64, f64)> = None;
    let breaks = m.frame_breaks();
    for (i, s) in m.samples.iter().enumerate() {
        let at = clock_sum(s.time, -m.first());
        let Some(h) = s
            .for_review()
            .altitude
            .filter(|h| h.is_finite() && at >= 0.)
        else {
            before = None;
            continue;
        };
        // One decimal is finer than the line that draws it.
        let (slot, h) = (place(at), (h * 10.).round() / 10.);
        out[slot] = Some(out[slot].map_or(h, |old| old.max(h)));
        // Readings farther apart than a stretch still draw one continuous line.
        if let Some((t, was)) = before {
            if at - t <= replay::MAX_GAP_S && breaks.get(i) != Some(&true) {
                let from = place(t);
                for (k, out) in out.iter_mut().enumerate().take(slot).skip(from + 1) {
                    let part = (k - from) as f64 / (slot - from) as f64;
                    out.get_or_insert(was + (h - was) * part);
                }
            }
        }
        before = Some((at, h));
    }
    out
}

/// Metres flown up to each reading, never counted across a gap.
fn travelled(m: &Mission) -> Vec<Option<f64>> {
    let mut total = 0.;
    let mut previous: Option<ReplaySample> = None;
    let breaks = m.frame_breaks();
    m.samples
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let current = row.for_review();
            let before = previous.replace(current);
            let point = current.gps?;
            if let Some(prev) = before.filter(|s| {
                current.time - s.time <= replay::MAX_GAP_S && breaks.get(i) != Some(&true)
            }) {
                if let Some(other) = prev.gps {
                    total += cometa_core::atlas::distance(other, point);
                }
            }
            Some(total)
        })
        .collect()
}

fn folder(m: &Mission) -> Option<&Path> {
    m.csv_path.as_deref().and_then(Path::parent)
}

/// The name of a file flight. Two copies of one file name their folder, and two
/// folders of one name get a number that does not move with the order.
fn row_title(m: &Mission, folders: &[&Path]) -> String {
    let name = m.title();
    let Some(parent) = folder(m).filter(|_| folders.len() > 1) else {
        return name;
    };
    let label = match parent.file_name() {
        Some(folder) => format!("{} · {name}", folder.to_string_lossy()),
        None => name,
    };
    if folders
        .iter()
        .any(|&p| p != parent && p.file_name() == parent.file_name())
    {
        let ordinal = folders.partition_point(|&p| p < parent) + 1;
        return format!("{ordinal} · {label}");
    }
    label
}

fn date(time: f64) -> Option<f64> {
    (time >= FIRST_DATE_S).then_some(time)
}

/// One row of the list for each flight, in the order of the history.
pub(crate) fn rows(history: &[std::sync::Arc<Mission>]) -> Vec<Value> {
    let mut copies = std::collections::HashMap::<_, Vec<_>>::new();
    for m in history {
        if let Some(folder) = folder(m) {
            copies.entry(m.id.as_str()).or_default().push(folder);
        }
    }
    for folders in copies.values_mut() {
        folders.sort_unstable();
    }
    history
        .iter()
        .map(|m| {
            let card = m.card.clone().unwrap_or_else(|| Card::of(m).into());
            let folders = copies.get(m.id.as_str()).map_or(&[][..], Vec::as_slice);
            json!({
                "id": crate::report::report_id(m),
                "name": m.csv_path.is_some().then(|| row_title(m, folders)),
                "when": date(m.first()),
                "source": m.source,
                "duration": card.duration,
                "distance": card.distance,
                "alt": card.max_alt,
                "heights": card.heights,
                "video": card.video,
                "photos": card.photos,
                "sightings": card.sightings,
                "gps": card.gps,
            })
        })
        .collect()
}

pub(crate) fn photo_kind(p: &Photo) -> &'static str {
    let model = p.model.to_lowercase();
    if model == "manual" || p.confidence.is_none() {
        "manual"
    } else if model.contains("fire") || model.contains("smoke") {
        "fire"
    } else if model.contains("tree") || model.contains("forest") {
        "trees"
    } else {
        "fauna"
    }
}

/// Heights of the bundled ground, only for a flight without a compass over it.
fn ground_column(m: &Mission) -> bool {
    m.samples.iter().all(|s| s.yaw.is_none())
        && m.points()
            .next()
            .and_then(crate::map_studio::bundled::elevation)
            .is_some()
}

fn review_row(mut sample: ReplaySample) -> ReplaySample {
    sample.sanitize();
    sample.batt_mv = sample.batt_mv.filter(|mv| *mv > 0.);
    sample.for_review()
}

const PEAKS: usize = 5;

fn anchors(samples: &[ReplaySample]) -> Vec<usize> {
    let mut peaks = [None::<(f64, usize)>; PEAKS];
    for (i, sample) in samples.iter().enumerate() {
        let s = review_row(*sample);
        let scores = [
            s.altitude,
            s.speed,
            s.battery.map(|x| -x),
            s.link_age_ms,
            s.batt_mv.map(|x| -x),
        ];
        for (peak, score) in peaks.iter_mut().zip(scores) {
            if let Some(value) = score {
                if peak.is_none_or(|(best, _)| value > best) {
                    *peak = Some((value, i));
                }
            }
        }
    }
    peaks.into_iter().flatten().map(|(_, i)| i).collect()
}

/// Everything about the chosen flight that does not move with the clock.
/// `lent` is the address its photos are lent under.
pub(crate) fn detail(m: &Mission, review: &Review, lent: &str) -> Value {
    let origin = m.first();
    let breaks = m.frame_breaks();
    let distance = travelled(m);
    let ground = ground_column(m);
    let (step, keep) = if m.samples.len() > MAX_ROWS {
        (
            m.samples.len().div_ceil(MAX_ROWS - PEAKS - 1),
            anchors(&m.samples),
        )
    } else {
        (1, Vec::new())
    };
    // Index by wire column. A lost GPS fix must break the track without
    // interrupting a voltage series that continued through the same interval.
    // Keep original values available in the table, but never combine datums
    // into a single graph, 3D curtain or maximum.
    let mut altitude_refs = m.mixed_altitudes().then(Vec::new);
    let mut holes: [Vec<usize>; 10] = Default::default();
    let mut hidden = [false; 10];
    let mut previous = [false; 10];
    let mut rows = Vec::new();
    let mut cuts = Vec::new();
    let mut before: Option<f64> = None;
    let mut cut = false;
    for (i, sample) in m.samples.iter().enumerate() {
        cut |= breaks.get(i) == Some(&true)
            || before.is_some_and(|t| sample.time - t > replay::MAX_GAP_S);
        before = Some(sample.time);
        let s = review_row(*sample);
        let show = i % step == 0 || i + 1 == m.samples.len() || keep.contains(&i);
        if step > 1 {
            for (column, present) in [
                (1, s.altitude.is_some()),
                (2, s.speed.is_some()),
                (3, s.battery.is_some()),
                (4, s.link_age_ms.is_some()),
                (6, s.gps.is_some()),
                (9, s.batt_mv.is_some()),
            ] {
                if show {
                    if std::mem::take(&mut hidden[column]) && previous[column] && present && !cut {
                        holes[column].push(rows.len());
                    }
                    previous[column] = present;
                } else {
                    hidden[column] |= !present;
                }
            }
        }
        if !show {
            continue;
        }
        if std::mem::take(&mut cut) {
            cuts.push(rows.len());
        }
        let at = clock_sum(sample.time, -origin);
        if let Some(refs) = &mut altitude_refs {
            refs.push(
                s.altitude
                    .map(|_| crate::i18n::text(s.altitude_ref.label_es())),
            );
        }
        rows.push(json!([
            at,
            s.altitude,
            s.speed,
            s.battery,
            s.link_age_ms,
            distance[i],
            s.gps.map(|p| p[0]),
            s.gps.map(|p| p[1]),
            s.gps
                .filter(|_| ground)
                .and_then(crate::map_studio::bundled::elevation),
            s.batt_mv.map(|mv| mv / 1000.),
        ]));
    }
    let events: Vec<_> = review
        .events()
        .iter()
        .map(|e| {
            json!({"kind": e.kind, "from": e.start_s, "to": e.end_s, "at": e.inspect(),
            "includeStart": e.active(e.start_s), "includeEnd": e.active(e.end_s)})
        })
        .collect();
    let clips: Vec<_> = m
        .videos
        .iter()
        .map(|c| {
            json!({
                "from": c.offset,
                "to": c.end(),
                "hud": c.hud.is_some(),
                "clean": c.clean.is_some(),
                "estimated": c.estimated,
                "partial": c.partial,
            })
        })
        .collect();
    let photos: Vec<_> = m
        .photos
        .iter()
        .enumerate()
        .map(|(n, p)| {
            json!({
                "src": format!("{lent}thumb/{n}"),
                "large": format!("{lent}photo/{n}"),
                "at": clock_sum(p.time, -origin).clamp(0., review.duration_s),
                "kind": photo_kind(p),
                "model": if p.confidence.is_some() { p.model.as_str() } else { "" },
                "confidence": p.confidence,
                "lat": p.gps.map(|g| g[0]),
                "lon": p.gps.map(|g| g[1]),
            })
        })
        .collect();
    json!({
        "name": m.csv_path.is_some().then(|| m.title()),
        "when": date(origin),
        "source": m.source,
        "length": review.duration_s,
        "distance": m.distance(),
        "alt": m.max_alt(),
        "speed": m.max_speed(),
        "battery": m.min_battery(),
        "samples": m.samples.len(),
        "skipped": m.skipped,
        "every": step,
        "altitudeRefs": altitude_refs,
        "rows": rows,
        "cuts": cuts,
        "holes": holes,
        "trace": heights(m, TIME_BAR),
        "events": events,
        "truncated": review.events_truncated,
        "unreadable": review.unreadable_clips,
        "dropped": review.dropped_pairs,
        "clips": clips,
        "photos": photos,
    })
}

// The journal completes asynchronously, possibly after the user has selected
// a different flight. Keep this check entirely in memory. An existing
// directory alone cannot identify a report.
pub(crate) fn selected_report(center: &crate::atlas_ui::Center) -> Option<&Path> {
    if center.is_loading() {
        return None;
    }
    let id = crate::report::report_id(center.chosen.as_ref()?);
    let dir = center.report.as_deref()?;
    (dir.file_name() == Some(id.as_ref())).then_some(dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn incompatible_altitudes_keep_labels_and_never_share_a_peak() {
        use cometa_core::flight::AltitudeReference::*;
        let m = Mission {
            samples: vec![
                ReplaySample {
                    time: 0.,
                    altitude: Some(10.),
                    altitude_ref: RelativeHome,
                    ..Default::default()
                },
                ReplaySample {
                    time: 2.,
                    altitude: Some(710.),
                    altitude_ref: Amsl,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let out = detail(&m, &Review::new(&m), "flight/1/");
        assert!(out["alt"].is_null() && out["trace"] == json!([]));
        assert_eq!(out["rows"][0][1], 10.);
        assert_eq!(out["rows"][1][1], 710.);
        assert_ne!(out["altitudeRefs"][0], out["altitudeRefs"][1]);
    }

    #[test]
    fn readings_break_at_gaps_and_never_measure_with_a_stale_row() {
        let session = Mission {
            samples: [0., 1., 2., 9., 10.]
                .into_iter()
                .map(|time| ReplaySample {
                    time: time + 10.,
                    gps: Some([40. + time * 0.001, -3.]),
                    altitude: Some(if time == 1. { 999. } else { 5. }),
                    link_age_ms: (time == 1.).then_some(1500.),
                    ..Default::default()
                })
                .collect(),
            playback_origin: Some(8.),
            ..Default::default()
        };
        let dist = travelled(&session);
        assert_eq!(&dist[..4], &[Some(0.), None, Some(0.), Some(0.)]);
        assert_eq!(dist[4], session.distance());
        let out = detail(&session, &Review::new(&session), "flight/1/");
        assert_eq!(out["cuts"], json!([3]));
        assert_eq!(out["rows"][1][0], 3.);
        // The stale row keeps its age and nothing that could pass for a reading.
        assert_eq!(out["rows"][1][1], Value::Null);
        assert_eq!(out["rows"][1][4], 1500.);
        assert_eq!(out["rows"][1][6], Value::Null);
        // Nothing is drawn across the seven seconds without readings.
        let trace = heights(&session, 12);
        assert_eq!(trace[2], Some(5.));
        assert!(trace[5..10].iter().all(Option::is_none), "{trace:?}");
        assert_eq!(session.max_alt(), Some(5.));
    }

    #[test]
    fn thinning_keeps_extremes_and_only_breaks_the_signals_that_disappeared() {
        let session = Mission {
            samples: (0..MAX_ROWS + 2)
                .map(|i| ReplaySample {
                    time: i as f64,
                    altitude: Some(if i == 105 { 68. } else { 6. }),
                    speed: Some(if i == 107 { 9. } else { 1. }),
                    battery: Some(if i == 109 { 12. } else { 70. }),
                    batt_mv: Some(match i {
                        101 | 113 => 3210.,
                        111 => 100.,
                        129 => 0.,
                        _ => 4000.,
                    }),
                    link_age_ms: Some(match i {
                        103 => 2100.,
                        111 => 1500.,
                        _ => 20.,
                    }),
                    gps: (i != 133).then_some([41., -2.]),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        let out = detail(&session, &Review::new(&session), "flight/2/");
        let rows = out["rows"].as_array().unwrap();
        assert!(rows.len() <= MAX_ROWS);
        assert_eq!(rows.last().unwrap()[0], (MAX_ROWS + 1) as f64);
        let pos = |n: f64| rows.iter().position(|row| row[0] == n).unwrap();
        for (time, column, value) in [
            (101., 9, 3.21),
            (103., 4, 2100.),
            (105., 1, 68.),
            (107., 2, 9.),
            (109., 3, 12.),
        ] {
            assert_eq!(rows[pos(time)][column], value);
        }
        assert!(rows[pos(103.)][9].is_null());
        assert_eq!(out["holes"][9], json!([pos(112.), pos(130.)]));
        assert_eq!(out["holes"][6], json!([pos(112.), pos(134.)]));
        assert_eq!(out["holes"][1], json!([pos(112.)]));
        assert_eq!(out["holes"][4], json!([]));
    }

    #[test]
    fn identical_copies_are_told_apart_and_listed_once_each() {
        let copy = |folder: &str| {
            Arc::new(Mission {
                id: "csv-same-content".into(),
                csv_path: Some(Path::new("hidden").join(folder).join("vuelo.csv")),
                ..Default::default()
            })
        };
        let out = rows(&[copy("Vuelos"), copy("Tarjeta")]);
        assert_eq!(out[0]["name"], "Vuelos · vuelo.csv");
        assert_eq!(out[1]["name"], "Tarjeta · vuelo.csv");
        assert_ne!(out[0]["id"], out[1]["id"]);
        // No path of this computer goes to the page.
        assert!(!serde_json::to_string(&out).unwrap().contains("hidden"));
    }

    #[test]
    fn manual_photos_are_not_classified_as_fauna() {
        let manual = crate::mission::Photo {
            path: std::path::PathBuf::new(),
            gps: None,
            model: "Manual".into(),
            confidence: Some(1.0),
            time: 0.,
        };
        assert_eq!(photo_kind(&manual), "manual");
        let fauna = crate::mission::Photo {
            model: "animal".into(),
            confidence: Some(0.8),
            ..manual
        };
        assert_eq!(photo_kind(&fauna), "fauna");
        for (model, kind) in [("Smoke v2", "fire"), ("DeepForest", "trees")] {
            let other = crate::mission::Photo {
                model: model.into(),
                ..fauna.clone()
            };
            assert_eq!(photo_kind(&other), kind);
        }
    }

    #[test]
    fn identical_csv_rows_distinguish_the_folder_and_only_link_their_own_report() {
        let copy = |folder: &str| {
            Arc::new(Mission {
                id: "csv-same-content".into(),
                csv_path: Some(Path::new("hidden").join(folder).join("vuelo.csv")),
                ..Default::default()
            })
        };
        let local = copy("Vuelos");
        let external = copy("Tarjeta");
        let folders = [Path::new("hidden/Tarjeta"), Path::new("hidden/Vuelos")];
        assert_eq!(row_title(&local, &[]), "vuelo.csv");
        assert_eq!(row_title(&local, &folders), "Vuelos · vuelo.csv");
        assert_eq!(row_title(&external, &folders), "Tarjeta · vuelo.csv");
        let cards = [Path::new("hidden/A/cometa"), Path::new("hidden/B/cometa")];
        assert_eq!(
            row_title(&copy("A/cometa"), &cards),
            "1 · cometa · vuelo.csv"
        );
        assert_eq!(
            row_title(&copy("B/cometa"), &cards),
            "2 · cometa · vuelo.csv"
        );
        let mut center = crate::atlas_ui::Center::default();
        let report = Path::new("reports").join(crate::report::report_id(&local));
        center.report = Some(report.clone());
        center.chosen = Some(local);
        assert_eq!(selected_report(&center), Some(report.as_path()));
        center.chosen = Some(external);
        assert!(selected_report(&center).is_none());
    }

    #[test]
    fn only_the_selected_archived_flight_can_show_its_completed_report() {
        let mut center = crate::atlas_ui::Center::default();
        let flight = |id: &str| {
            Arc::new(Mission {
                id: id.into(),
                ..Default::default()
            })
        };
        let report = Path::new("reports/flight-A");
        center.chosen = Some(flight("flight-A"));
        assert!(selected_report(&center).is_none());
        center.report = Some(report.to_owned());
        assert_eq!(selected_report(&center), Some(report));
        center.clear_selection();
        center.chosen = Some(flight("flight-B"));
        // A background export can finish after the selection has changed.
        center.report = Some(report.to_owned());
        assert!(selected_report(&center).is_none());
    }
}
