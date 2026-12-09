//! Seguidor de encuentros con fauna (port de `ally_neo/encounters.py`, Cometa 1.7.2).
//!
//! Puro y sin UI: recibe cajas por inferencia y devuelve eventos (`new`/`merge`) y los
//! índices de cajas confirmadas en la misma llamada. El servicio de detección lo posee
//! (apagar FAUNA no pierde la fusión) y el worker lo llama fuera del hilo de la UI.

use std::collections::BTreeSet;
use std::sync::Arc;

/// x1, y1, x2, y2, conf (coordenadas del frame).
/// Caja detectada: `[x1, y1, x2, y2, conf, class]` en píxeles del frame.
/// La clase va pegado a la caja porque el modo (Vigilancia/Censo/Incendio)
/// filtra por ella y el overlay colorea por clase, no por modelo.
pub type Box = [f64; 6];

/// Ventana de confirmación: 3 de las últimas 5 inferencias.
pub const CONFIRM_WINDOW: u64 = 5;
pub const CONFIRM_HITS: usize = 3;

#[derive(Debug, Clone)]
pub struct EncounterEvent {
    /// "new" | "merge".
    pub kind: &'static str,
    pub encounter_id: u64,
    pub seq: u64,
    pub boxes: Vec<Box>,
    pub best_conf: f64,
    pub pos: Option<(f64, f64)>,
    pub ts: f64,
    /// El frame que confirmó el avistamiento (RGB24, w×h×3).
    pub rgb: Arc<Vec<u8>>,
    pub w: u32,
    pub h: u32,
}

#[derive(Debug)]
struct Track {
    id: u64,
    last_box: Box,
    seqs: Vec<u64>,
    confirmed: bool,
    last_ts: f64,
    pos: Option<(f64, f64)>,
}

#[derive(Debug)]
struct Closed {
    id: u64,
    pos: Option<(f64, f64)>,
    ts: f64,
}

/// Distancia en metros entre dos (lat, lon) en grados.
pub fn haversine_m(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (lat1, lon1) = (a.0.to_radians(), a.1.to_radians());
    let (lat2, lon2) = (b.0.to_radians(), b.1.to_radians());
    let (dlat, dlon) = (lat2 - lat1, lon2 - lon1);
    let h = (dlat / 2.0).sin().powi(2) + lat1.cos() * lat2.cos() * (dlon / 2.0).sin().powi(2);
    2.0 * 6_371_000.0 * h.sqrt().min(1.0).asin()
}

fn iou(a: Box, b: Box) -> f64 {
    let (ax1, ay1, ax2, ay2) = (a[0], a[1], a[2], a[3]);
    let (bx1, by1, bx2, by2) = (b[0], b[1], b[2], b[3]);
    let (ix1, iy1) = (ax1.max(bx1), ay1.max(by1));
    let (ix2, iy2) = (ax2.min(bx2), ay2.min(by2));
    if ix2 <= ix1 || iy2 <= iy1 {
        return 0.0;
    }
    let inter = (ix2 - ix1) * (iy2 - iy1);
    let area_a = (ax2 - ax1) * (ay2 - ay1);
    let area_b = (bx2 - bx1) * (by2 - by1);
    let union = area_a + area_b - inter;
    if union > 0.0 {
        inter / union
    } else {
        0.0
    }
}

fn center(box_: Box) -> (f64, f64) {
    ((box_[0] + box_[2]) / 2.0, (box_[1] + box_[3]) / 2.0)
}

fn center_dist(a: Box, b: Box) -> f64 {
    let (ax, ay) = center(a);
    let (bx, by) = center(b);
    (ax - bx).hypot(ay - by)
}

fn diag(box_: Box) -> f64 {
    (box_[2] - box_[0]).hypot(box_[3] - box_[1])
}

/// 3 de 5 por `seq`, gracia 8 s y fusión a < 15 m y < 90 s de un encuentro cerrado.
#[derive(Debug)]
pub struct EncounterTracker {
    pub grace_s: f64,
    pub merge_m: f64,
    pub merge_s: f64,
    tracks: Vec<Track>,
    closed: Vec<Closed>,
    next_id: u64,
}

impl Default for EncounterTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl EncounterTracker {
    pub fn new() -> Self {
        Self {
            grace_s: 8.0,
            merge_m: 15.0,
            merge_s: 90.0,
            tracks: Vec::new(),
            closed: Vec::new(),
            next_id: 1,
        }
    }

    /// Una inferencia: cajas detectadas, posición (lat, lon) opcional y el frame RGB.
    /// `now`: segundos monotónicos. Devuelve eventos nuevos y cajas confirmadas.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        seq: u64,
        boxes: &[Box],
        pos: Option<(f64, f64)>,
        rgb: Arc<Vec<u8>>,
        w: u32,
        h: u32,
        now: f64,
    ) -> (Vec<EncounterEvent>, BTreeSet<usize>) {
        let mut used: Vec<u64> = Vec::new();
        let mut matched: Vec<(usize, usize)> = Vec::new(); // (índice de caja, índice de track)
        for (bi, &box_) in boxes.iter().enumerate() {
            let ti = match self.associate(box_, &used) {
                Some(ti) => {
                    let track = &mut self.tracks[ti];
                    used.push(track.id);
                    track.last_box = box_;
                    track.seqs.push(seq);
                    if track.seqs.len() > CONFIRM_WINDOW as usize {
                        track.seqs.remove(0);
                    }
                    track.last_ts = now;
                    if pos.is_some() {
                        track.pos = pos;
                    }
                    ti
                }
                None => {
                    self.tracks.push(Track {
                        id: self.next_id,
                        last_box: box_,
                        seqs: vec![seq],
                        confirmed: false,
                        last_ts: now,
                        pos,
                    });
                    self.next_id += 1;
                    self.tracks.len() - 1
                }
            };
            matched.push((bi, ti));
        }

        let mut events: Vec<EncounterEvent> = Vec::new();
        let mut confirmed_idx: BTreeSet<usize> = BTreeSet::new();
        for (bi, ti) in matched {
            let track = &mut self.tracks[ti];
            if !track.confirmed && hits(track, seq) >= CONFIRM_HITS {
                track.confirmed = true;
                let mut kind = "new";
                let mut encounter_id = track.id;
                if let Some(p) = track.pos {
                    for closed in self.closed.iter_mut() {
                        let Some(cp) = closed.pos else { continue };
                        if now - closed.ts <= self.merge_s && haversine_m(p, cp) <= self.merge_m {
                            kind = "merge";
                            encounter_id = closed.id;
                            closed.ts = now;
                            closed.pos = Some(p);
                            break;
                        }
                    }
                }
                events.push(EncounterEvent {
                    kind,
                    encounter_id,
                    seq,
                    boxes: vec![boxes[bi]],
                    best_conf: boxes[bi][4],
                    pos: track.pos,
                    ts: now,
                    rgb: rgb.clone(),
                    w,
                    h,
                });
            }
            if track.confirmed {
                confirmed_idx.insert(bi);
            }
        }

        let mut alive: Vec<Track> = Vec::new();
        for track in self.tracks.drain(..) {
            if now - track.last_ts > self.grace_s {
                if track.confirmed {
                    self.closed.push(Closed {
                        id: track.id,
                        pos: track.pos,
                        ts: track.last_ts,
                    });
                }
            } else {
                alive.push(track);
            }
        }
        self.tracks = alive;
        let merge_s = self.merge_s;
        self.closed.retain(|c| now - c.ts <= merge_s * 2.0);
        (events, confirmed_idx)
    }

    /// ¿Hay algún encuentro vivo? (solo diagnóstico/estado)
    pub fn live_tracks(&self) -> usize {
        self.tracks.len()
    }
}

fn hits(track: &Track, seq: u64) -> usize {
    track
        .seqs
        .iter()
        .filter(|&&s| s + (CONFIRM_WINDOW - 1) >= seq)
        .count()
}

impl EncounterTracker {
    fn associate(&mut self, box_: Box, used: &[u64]) -> Option<usize> {
        let mut best: Option<usize> = None;
        let mut best_iou = 0.3;
        for (ti, track) in self.tracks.iter().enumerate() {
            if used.contains(&track.id) {
                continue;
            }
            let v = iou(box_, track.last_box);
            if v >= best_iou {
                best = Some(ti);
                best_iou = v;
            }
        }
        if best.is_some() {
            return best;
        }
        let mut best_dist = f64::INFINITY;
        for (ti, track) in self.tracks.iter().enumerate() {
            if used.contains(&track.id) {
                continue;
            }
            let dist = center_dist(box_, track.last_box);
            if dist <= 0.75 * diag(track.last_box) && dist < best_dist {
                best = Some(ti);
                best_dist = dist;
            }
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn box_(x: f64, y: f64, conf: f64, size: f64) -> Box {
        [x, y, x + size, y + size, conf, 0.0]
    }
    fn b100() -> Box {
        box_(100.0, 100.0, 0.9, 20.0)
    }
    fn feed(
        t: &mut EncounterTracker,
        seq: u64,
        boxes: &[Box],
        pos: Option<(f64, f64)>,
        now: f64,
    ) -> (Vec<EncounterEvent>, BTreeSet<usize>) {
        t.update(seq, boxes, pos, Arc::new(vec![b'A']), 100, 100, now)
    }

    #[test]
    fn two_of_five_does_not_confirm() {
        let mut t = EncounterTracker::new();
        let mut events = vec![];
        let mut conf = BTreeSet::new();
        for (i, has) in [true, false, true, false, false].into_iter().enumerate() {
            let boxes: &[Box] = if has { &[b100()] } else { &[] };
            let (out, c) = feed(&mut t, (i + 1) as u64, boxes, None, (i + 1) as f64 * 0.1);
            events.extend(out);
            conf = c;
        }
        assert!(events.is_empty());
        assert!(conf.is_empty());
    }

    #[test]
    fn three_of_five_confirms_once() {
        let mut t = EncounterTracker::new();
        let mut events = vec![];
        let mut confirmed_by_seq = vec![];
        for (i, has) in [true, false, true, true, false].into_iter().enumerate() {
            let boxes: &[Box] = if has { &[b100()] } else { &[] };
            let (out, c) = feed(&mut t, (i + 1) as u64, boxes, None, (i + 1) as f64 * 0.1);
            events.extend(out);
            confirmed_by_seq.push(c);
        }
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, "new");
        assert!(confirmed_by_seq[2].is_empty()); // seq 3: 2 de 5
        assert_eq!(confirmed_by_seq[3], BTreeSet::from([0])); // seq 4: 3 de 5
    }

    #[test]
    fn continuous_detection_never_repeats() {
        let mut t = EncounterTracker::new();
        let mut events = vec![];
        let mut confirmed = BTreeSet::new();
        for i in 1..=10u64 {
            let (out, c) = feed(&mut t, i, &[b100()], None, i as f64 * 0.1);
            events.extend(out);
            confirmed = c;
        }
        assert_eq!(events.len(), 1);
        assert_eq!(confirmed, BTreeSet::from([0]));
        assert!(t.tracks[0].confirmed);
    }

    #[test]
    fn reappearing_within_8s_does_not_alert() {
        let mut t = EncounterTracker::new();
        let mut events = vec![];
        for i in 1..=3u64 {
            events.extend(feed(&mut t, i, &[b100()], None, i as f64 * 0.1).0);
        }
        events.extend(feed(&mut t, 4, &[b100()], None, 7.0).0); // dentro de la gracia
        assert_eq!(events.len(), 1);
    }

    #[test]
    fn reappearing_after_8s_beyond_15m_is_new() {
        let mut t = EncounterTracker::new();
        let mut events = vec![];
        for i in 1..=3u64 {
            events.extend(feed(&mut t, i, &[b100()], Some((40.0, -3.0)), i as f64 * 0.1).0);
        }
        feed(&mut t, 4, &[], Some((40.0, -3.0)), 9.0); // cierra el track
        for i in 5..8u64 {
            events.extend(
                feed(
                    &mut t,
                    i,
                    &[b100()],
                    Some((40.001, -3.0)),
                    9.0 + i as f64 * 0.1,
                )
                .0,
            );
        }
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].kind, "new");
        assert_eq!(events[1].kind, "new");
        assert_ne!(events[0].encounter_id, events[1].encounter_id);
    }

    #[test]
    fn reappearing_after_8s_within_15m_and_90s_merges() {
        let mut t = EncounterTracker::new();
        let mut events = vec![];
        for i in 1..=3u64 {
            events.extend(feed(&mut t, i, &[b100()], Some((40.0, -3.0)), i as f64 * 0.1).0);
        }
        feed(&mut t, 4, &[], Some((40.0, -3.0)), 9.0);
        for i in 5..8u64 {
            events.extend(
                feed(
                    &mut t,
                    i,
                    &[b100()],
                    Some((40.00005, -3.0)),
                    9.0 + i as f64 * 0.1,
                )
                .0,
            );
        }
        assert_eq!(events.len(), 2);
        assert_eq!(events[1].kind, "merge");
        assert_eq!(events[1].encounter_id, events[0].encounter_id);
    }

    #[test]
    fn beyond_90s_within_15m_is_new() {
        let mut t = EncounterTracker::new();
        let mut events = vec![];
        for i in 1..=3u64 {
            events.extend(feed(&mut t, i, &[b100()], Some((40.0, -3.0)), i as f64 * 0.1).0);
        }
        feed(&mut t, 4, &[], Some((40.0, -3.0)), 9.0);
        for i in 5..8u64 {
            events.extend(
                feed(
                    &mut t,
                    i,
                    &[b100()],
                    Some((40.00005, -3.0)),
                    100.0 + i as f64 * 0.1,
                )
                .0,
            );
        }
        assert_eq!(events.len(), 2);
        assert_eq!(events[1].kind, "new");
    }

    #[test]
    fn two_simultaneous_tracks_come_out_together() {
        let mut t = EncounterTracker::new();
        let mut events = vec![];
        for i in 1..=3u64 {
            events.extend(
                feed(
                    &mut t,
                    i,
                    &[b100(), box_(500.0, 500.0, 0.9, 20.0)],
                    None,
                    i as f64 * 0.1,
                )
                .0,
            );
        }
        assert_eq!(events.len(), 2);
        assert_ne!(events[0].encounter_id, events[1].encounter_id);
    }

    #[test]
    fn no_position_never_merges_by_distance() {
        let mut t = EncounterTracker::new();
        let mut events = vec![];
        for i in 1..=3u64 {
            events.extend(feed(&mut t, i, &[b100()], None, i as f64 * 0.1).0);
        }
        feed(&mut t, 4, &[], None, 9.0);
        for i in 5..8u64 {
            events.extend(
                feed(
                    &mut t,
                    i,
                    &[b100()],
                    Some((40.0, -3.0)),
                    9.0 + i as f64 * 0.1,
                )
                .0,
            );
        }
        assert_eq!(events.len(), 2);
        assert_eq!(events[1].kind, "new");
    }

    #[test]
    fn haversine_known_distance() {
        let d = haversine_m((0.0, 0.0), (0.001, 0.0));
        assert!((d - 111.19).abs() < 1.0, "d={d}");
    }

    #[test]
    fn event_keeps_the_confirming_frame() {
        let mut t = EncounterTracker::new();
        let frame_a = Arc::new(vec![1, 2, 3]);
        let frame_b = Arc::new(vec![4, 5, 6]);
        let mut events = vec![];
        for i in 1..=3u64 {
            events.extend(
                t.update(
                    i,
                    &[b100()],
                    None,
                    frame_a.clone(),
                    100,
                    100,
                    i as f64 * 0.1,
                )
                .0,
            );
        }
        t.update(4, &[b100()], None, frame_b, 100, 100, 0.4);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].rgb, frame_a);
    }

    #[test]
    fn update_returns_confirmed_indices() {
        let mut t = EncounterTracker::new();
        for i in 1..=3u64 {
            feed(&mut t, i, &[b100()], None, i as f64 * 0.1);
        }
        let (_, confirmed) = feed(
            &mut t,
            4,
            &[b100(), box_(500.0, 500.0, 0.9, 20.0)],
            None,
            0.4,
        );
        assert_eq!(confirmed, BTreeSet::from([0])); // la segunda caja acaba de nacer
    }
}
