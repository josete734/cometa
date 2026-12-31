//! Offline bench: cargo run -p cometa-core --example visual_replay --locked -- FOLDER
//! Append --summary for aggregate JSON instead of per-picture CSV.
//! One CSV row per decoded picture. dx/dy describe the background in fractions
//! of the frame. Only state can report a sustained, sensor-checked observation.
use cometa_core::{
    mp4_reader::MAX_TIMELINE_ROWS,
    video::RgbFrame,
    visual_motion::Tracker,
    visual_watch::{image_candidate, Orientation, Side, State, Watch, EXPIRY, STRIDE},
};
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::{self, BufRead, BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdout, Command, Stdio},
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Deserialize)]
struct Row {
    pts_ms: u64,
    kind: Option<String>,
    gap_ms: Option<u64>,
    source: Option<String>,
    journal_id: Option<String>,
    dropped_pairs: Option<u64>,
    recovered_without_snapshot: Option<bool>,
    roll: Option<f64>,
    pitch: Option<f64>,
    attitude_yaw_deg: Option<f64>,
    attitude_age_s: Option<f64>,
    attitude_seq: Option<u64>,
    motion_centered: Option<bool>,
}

impl Row {
    // Older recordings can still yield image candidates. GPS course cannot
    // fill in a missing IMU yaw, and unknown controls cannot establish rest.
    fn orientation(&self) -> Option<Orientation> {
        self.motion_centered?;
        Some(Orientation {
            angles: [self.roll?, self.pitch?, self.attitude_yaw_deg?],
            seq: self.attitude_seq?,
            age_s: self.attitude_age_s?,
        })
    }
}

struct Picture {
    pts_ms: u64,
    reset: bool,
    pose: Option<Orientation>,
    centered: bool,
}

fn timeline(file: File) -> Result<Vec<Picture>> {
    let mut frames = Vec::new();
    let mut previous: Option<Row> = None;
    let mut last_pts = None;
    let mut input = BufReader::new(file);
    let mut line = Vec::new();
    for number in 1.. {
        line.clear();
        let size = input
            .by_ref()
            .take(1_048_576)
            .read_until(b'\n', &mut line)?;
        if size == 0 {
            break;
        }
        if number > MAX_TIMELINE_ROWS || (size == 1_048_576 && !line.ends_with(b"\n")) {
            return Err(format!("Timeline limit exceeded at line {number}").into());
        }
        let row: Row = serde_json::from_slice(&line)
            .map_err(|e| format!("Invalid timeline at line {number}: {e}"))?;
        if last_pts
            .replace(row.pts_ms)
            .is_some_and(|t| t >= row.pts_ms)
        {
            return Err(format!("Non-increasing PTS at line {number}").into());
        }
        // record.rs writes a gap between the two pictures, with no MP4 sample.
        if row.kind.as_deref() == Some("gap") || row.gap_ms.is_some() {
            previous = None;
            continue;
        }
        let recovered = row.recovered_without_snapshot == Some(true);
        let reset = recovered
            || previous.as_ref().is_none_or(|old| {
                old.source != row.source
                    || old.journal_id != row.journal_id
                    || old.dropped_pairs != row.dropped_pairs
                    || Duration::from_millis(row.pts_ms - old.pts_ms) > EXPIRY
            });
        frames.push(Picture {
            pts_ms: row.pts_ms,
            reset,
            pose: if recovered { None } else { row.orientation() },
            centered: row.motion_centered == Some(true),
        });
        previous = (!recovered).then_some(row);
    }
    if frames.is_empty() {
        return Err("No pictures in timeline".into());
    }
    Ok(frames)
}

// A bad timestamp, a short frame or a closed CSV pipe can leave the producer
// blocked on stdout. Reap it on every exit path, including unwinding.
struct Producer(Child);

impl Drop for Producer {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn pipe(cmd: &mut Command, consume: impl FnOnce(ChildStdout) -> Result<()>) -> Result<()> {
    let mut child = Producer(cmd.stdin(Stdio::null()).stdout(Stdio::piped()).spawn()?);
    consume(child.0.stdout.take().ok_or("Missing video pipe")?)?;
    let status = child.0.wait()?;
    if !status.success() {
        return Err(format!("{:?} exited with {status}", cmd.get_program()).into());
    }
    Ok(())
}

fn check_pts(video: &Path, frames: &[Picture]) -> Result<()> {
    let mut probe = Command::new("ffprobe");
    probe
        .args([
            "-loglevel",
            "error",
            "-protocol_whitelist",
            "file,pipe",
            "-select_streams",
            "v:0",
            "-show_entries",
            "frame=pts_time:frame_side_data=",
            "-of",
            "default=noprint_wrappers=1",
            "-i",
        ])
        .arg(video);
    pipe(&mut probe, |output| {
        let mut lines = BufReader::new(output).lines();
        let mut previous = None;
        for (i, frame) in frames.iter().enumerate() {
            let line = lines
                .next()
                .ok_or("Fewer video frames than timeline pictures")??;
            let pts: f64 = line
                .strip_prefix("pts_time=")
                .ok_or("Missing video PTS")?
                .parse()?;
            // Same half-millisecond tolerance as Cometa's paired clip reader.
            if !pts.is_finite()
                || previous.replace(pts).is_some_and(|last| pts <= last)
                || (pts * 1000. - frame.pts_ms as f64).abs() > 0.501
            {
                return Err(format!("Video PTS mismatch at picture {}", i + 1).into());
            }
        }
        if lines.next().transpose()?.is_some() {
            return Err("More video frames than timeline pictures".into());
        }
        Ok(())
    })
}

fn verdict(state: State) -> &'static str {
    match state {
        State::NoReference => "no_reference",
        State::Repeated => "repeated",
        State::NoAttitude => "no_attitude",
        State::Rotating => "rotating",
        State::Steering => "steering",
        State::Watching => "watching",
        State::Possible(Side::Left) => "possible_left",
        State::Possible(Side::Right) => "possible_right",
    }
}

#[derive(Default, Serialize)]
struct Summary {
    pictures: usize,
    sampled: usize,
    repeated: usize,
    longest_repeat_ms: u64,
    estimates: usize,
    candidates: usize,
    states: std::collections::BTreeMap<&'static str, usize>,
    advisory_runs: usize,
    first_advisory_ms: Option<u64>,
}

fn replay(mut input: impl Read, frames: &[Picture], mut csv: impl Write) -> Result<Summary> {
    let mut report = Summary {
        pictures: frames.len(),
        ..Summary::default()
    };
    let mut previous_side = None;
    let mut distinct_pts = 0;
    let origin = Instant::now();
    let mut tracker = Tracker::default();
    let mut watch = Watch::default();
    let mut last = None;
    let mut previous_pose: Option<Orientation> = None;
    let mut pixels = vec![0; 320 * 180 * 3];
    writeln!(
        csv,
        "pts_ms,sampled,dx,dy,confidence,support,candidate,state,repeated,pairs,poses,dwell_ms"
    )?;
    for frame in frames {
        input.read_exact(&mut pixels)?;
        let pts = frame.pts_ms;
        let now = origin
            .checked_add(Duration::from_millis(pts))
            .ok_or("PTS overflow")?;
        if frame.reset {
            tracker.reset();
            watch = Watch::default();
            last = None;
            previous_pose = None;
        }
        let pose = frame.pose.filter(|p| p.current());
        let inconsistent = pose
            .zip(previous_pose)
            .is_some_and(|(p, old)| p.discontinuous(old));
        let turning = pose
            .zip(previous_pose)
            .is_some_and(|(p, old)| p.turned_since(old));
        previous_pose = pose.filter(|_| !inconsistent);
        if frame.reset || !frame.centered || pose.is_none() || turning || inconsistent {
            previous_side = None;
            watch = Watch::default();
        }
        if last.is_some_and(|t| now.duration_since(t) < STRIDE) {
            writeln!(csv, "{pts},0,,,,,none,skipped,,,,")?;
            continue;
        }
        last = Some(now);
        let rgb = RgbFrame {
            width: 320,
            height: 180,
            rgb: pixels.into(),
        };
        let motion = tracker.observe(&rgb, now);
        pixels = rgb.rgb.into_vec();
        let state = if inconsistent {
            State::NoAttitude
        } else if frame.centered && turning {
            State::Rotating
        } else {
            watch.update(now, motion, frame.pose, frame.centered)
        };
        report.sampled += 1;
        if tracker.repeated() {
            report.repeated += 1;
            report.longest_repeat_ms = report.longest_repeat_ms.max(pts - distinct_pts);
        } else {
            distinct_pts = pts;
        }
        if state.side().is_some() && state.side() != previous_side {
            report.advisory_runs += 1;
            report.first_advisory_ms.get_or_insert(pts);
        }
        previous_side = state.side();
        let state = verdict(state.with_repetition(tracker.repeated()));
        *report.states.entry(state).or_default() += 1;
        let repeated = u8::from(tracker.repeated());
        let [[pairs, _], [poses, _], [ms, _]] = watch.progress().unwrap_or_default();
        if let Some(e) = motion {
            report.estimates += 1;
            let side = image_candidate(e);
            report.candidates += usize::from(side.is_some());
            let candidate = match side {
                Some(Side::Left) => "left",
                Some(Side::Right) => "right",
                None => "none",
            };
            writeln!(
                csv,
                "{pts},1,{:.8},{:.8},{:.6},{},{candidate},{state},{repeated},{pairs},{poses},{ms}",
                e.dx, e.dy, e.confidence, e.support
            )?;
        } else {
            writeln!(
                csv,
                "{pts},1,,,,,none,{state},{repeated},{pairs},{poses},{ms}"
            )?;
        }
    }
    if input.read(&mut [0])? != 0 {
        return Err("Unexpected extra decoded video data".into());
    }
    csv.flush()?;
    Ok(report)
}

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let usage = "Usage: visual_replay FOLDER [--summary]";
    let folder = args.next().ok_or(usage)?;
    let summary = match (args.next(), args.next()) {
        (None, None) => false,
        (Some(flag), None) if flag == "--summary" => true,
        _ => return Err(usage.into()),
    };
    let folder = PathBuf::from(folder).canonicalize()?;
    let video = folder.join("clean.mp4");
    let metadata = folder.join("timeline.jsonl");
    if !video.is_file() || !metadata.is_file() {
        return Err("Expected clean.mp4 and timeline.jsonl in FOLDER".into());
    }
    let frames = timeline(File::open(metadata)?)?;
    check_pts(&video, &frames)?;
    let mut decoder = Command::new("ffmpeg");
    decoder
        .args([
            "-nostdin",
            "-loglevel",
            "error",
            "-protocol_whitelist",
            "file,pipe",
            "-i",
        ])
        .arg(video)
        .args([
            "-map",
            "0:v:0",
            "-vf",
            "scale=320:180",
            "-fps_mode",
            "passthrough",
            // A nominal frame-rate clock can merge adjacent VFR timestamps.
            // Keep the millisecond clock used by Cometa's MP4 writer.
            "-enc_time_base",
            "1:1000",
            "-pix_fmt",
            "rgb24",
            "-f",
            "rawvideo",
            "pipe:1",
        ]);
    // Emit a summary only after the decoder has exited successfully.
    let mut report = None;
    pipe(&mut decoder, |input| {
        if summary {
            report = Some(replay(input, &frames, io::sink())?);
        } else {
            replay(input, &frames, BufWriter::new(io::stdout().lock()))?;
        }
        Ok(())
    })?;
    if let Some(data) = report {
        writeln!(
            io::stdout().lock(),
            "{}",
            serde_json::to_string_pretty(&data)?
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_separates_duplicate_pixels_from_missing_pose_and_untextured_video() {
        let frames: Vec<_> = [0, 100, 120, 200, 300, 400]
            .into_iter()
            .enumerate()
            .map(|(i, pts_ms)| Picture {
                pts_ms,
                reset: i == 0,
                pose: (i != 4).then_some(Orientation {
                    angles: [0.; 3],
                    seq: i as u64 + 1,
                    age_s: 0.,
                }),
                centered: true,
            })
            .collect();
        let size = 320 * 180 * 3;
        let mut pixels = vec![0; size * frames.len()];
        pixels[size * 3..].fill(42);
        let mut result = Vec::new();
        let stats = replay(&pixels[..], &frames, &mut result).unwrap();
        assert_eq!((stats.pictures, stats.sampled, stats.repeated), (6, 5, 3));
        assert_eq!(stats.longest_repeat_ms, 200);
        assert_eq!(stats.states["repeated"], 1);
        assert_eq!(stats.advisory_runs, 0);
        let report = String::from_utf8(result).unwrap();
        let rows: Vec<_> = report
            .lines()
            .map(|l| l.split(',').collect::<Vec<_>>())
            .collect();
        assert!(rows.iter().all(|r| r.len() == 12));
        assert_eq!(&rows[2][7..], ["repeated", "1", "0", "0", "0"]);
        assert_eq!(rows[3][7], "skipped");
        assert_eq!(&rows[4][7..9], ["no_reference", "0"]);
        assert_eq!(&rows[5][7..9], ["no_attitude", "1"]);
        assert_eq!(rows[6][7], "watching");
    }
}
