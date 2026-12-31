use super::*;
use crate::mission::history;
use crate::mission::{dt_text, dt_text_ms};
use cometa_core::mp4::Writer;
use std::time::Duration;
use std::{fs, io::Write};

const EPOCH: i64 = 1_791_794_520;

fn fixture(tag: &str) -> (PathBuf, Mission) {
    let dir = std::env::temp_dir().join(format!("cometa {tag} sesión {}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let csv = dir.join("vuelo 01.csv");
    let mut records = String::from("ts,alt_m,batt_soc\n");
    for i in 0..=25 {
        records.push_str(&format!("{},{},{}\n", EPOCH + i, i, 99 - i));
    }
    fs::write(&csv, records).unwrap();
    // Deliberately wrong, reverse directory timestamps. Recorded UTC wins.
    for (start, name) in [(0, "20261012-090115-000"), (15, "20261012-090100-000")] {
        let folder = dir.join(format!("video-{name}"));
        fs::create_dir_all(&folder).unwrap();
        let mut meta =
            std::io::BufWriter::new(fs::File::create(folder.join("timeline.jsonl")).unwrap());
        for track in ["clean", "hud"] {
            let mut writer = Writer::new(&folder.join(format!("{track}.mp4")), 96, 64).unwrap();
            for frame in 0..300 {
                let ms = (frame * 1000 + 15) / 30;
                let rgb = [
                    if start == 0 { 210 } else { 30 },
                    if track == "hud" { 190 } else { 20 },
                    (frame % 220) as u8,
                ]
                .repeat(96 * 64);
                writer.append(&rgb, ms).unwrap();
                if track == "clean" {
                    writeln!(
                        meta,
                        "{}",
                        serde_json::json!({"pts_ms":ms,"received_unix_ms":(EPOCH+start)*1000+ms,
                        "battery":87,"altitude_m":start as f64 + (ms as f64)/1000.,"sats":0})
                    )
                    .unwrap();
                }
            }
            writer.finish().unwrap();
        }
    }
    let mut mission = Mission::csv(&csv).unwrap();
    mission.attach(&dir);
    (dir, mission)
}

// Suspending playback disconnects the decoder without blocking the UI. On
// Windows the retiring reader may still hold the MP4 open for a final frame.
fn remove_playback_fixture(dir: PathBuf) {
    let start = Instant::now();
    loop {
        match fs::remove_dir_all(&dir) {
            Ok(()) => return,
            Err(error)
                if cfg!(windows)
                    && error.raw_os_error() == Some(32) // ERROR_SHARING_VIOLATION
                    && start.elapsed() < Duration::from_secs(2) =>
            {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(error) => panic!("failed to remove playback fixture {dir:?}: {error}"),
        }
    }
}

fn wait_for(p: &mut MissionPlayer, m: &Mission, at: f64) {
    let since = Instant::now();
    loop {
        p.poll(m, at);
        if p.picture.is_some() || p.error.is_some() {
            break;
        }
        assert!(since.elapsed() < Duration::from_secs(8), "timeout at {at}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn check_recordings(m: &Mission) {
    assert_eq!(m.videos.len(), 2);
    assert_eq!(m.playback_duration(), 25.);
    assert_eq!(m.videos[0].offset, 0.);
    assert_eq!(m.videos[1].offset, 15.);
    for t in [10., 12., 14.999, 25.] {
        assert!(m.clip_at(t, false).is_none(), "unexpected image at {t}");
    }
    for (at, local) in [(5., 5.), (18., 3.)] {
        for hud in [false, true] {
            let (clip, track) = m.clip_at(at, hud).unwrap();
            assert!(!clip.estimated && !clip.partial);
            assert!(track
                .path
                .ends_with(if hud { "hud.mp4" } else { "clean.mp4" }));
            let mut reader = VideoReader::open(&track.path).unwrap();
            for pos in [local, local + 0.02, local + 0.04, 9.999, 0., 0.035, local] {
                let image = reader.frame_at(pos).unwrap();
                assert!(
                    (image.time_s - pos).abs() <= 0.034,
                    "{} vs {pos}",
                    image.time_s
                );
                let row = clip.frame_data(image.time_s).unwrap();
                assert!((row.altitude.unwrap() - clip.offset - image.time_s).abs() <= 0.001);
                assert_eq!(row.sats, Some(0));
                if image.width == 96 {
                    assert_eq!(image.rgb[0] > 100, at < 10.);
                    assert_eq!(image.rgb[1] > 100, hud);
                } else {
                    // The external H.264 example has a red then blue stripe
                    // above the test pattern and a white footer only on HUD.
                    assert_eq!((image.width, image.height), (640, 360));
                    let pixel = |y: usize| {
                        let start = (y * 640 + 12) * 3;
                        [0, 1, 2].map(|i| image.rgb[start + i] > 128)
                    };
                    assert_eq!(pixel(10), [at < 10., false, at >= 15.]);
                    assert_eq!(pixel(349), [hud; 3]);
                }
            }
            assert!(reader.frame_at(10.).is_err());
            assert!(reader.frame_at(-1.).is_err());
        }
    }
}

#[test]
fn review_does_not_interpolate_a_stale_fix_or_use_it_for_the_route() {
    let m = Mission {
        samples: [1000., 1001., 40.]
            .into_iter()
            .enumerate()
            .map(|(i, age)| Sample {
                time: 20. + i as f64,
                link_age_ms: Some(age),
                gps: Some([10., 20. + i as f64]),
                altitude: Some(if i == 1 { 999. } else { 5. }),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    assert!(m.reading_at(0.).unwrap().gps.is_some());
    for at in [0.5, 1., 1.5] {
        let row = m.reading_at(at).unwrap();
        assert_eq!((row.gps, row.altitude), (None, None));
        assert!(row.link_age_ms.is_some());
    }
    assert_eq!(m.max_alt(), Some(5.));
    assert_eq!(m.segments().len(), 2);
    assert_eq!(m.points().count(), 2);
    assert!(m.distance().is_none());
    assert_eq!(m.samples[1].altitude, Some(999.));
}

#[test]
fn playback_clocks_round_milliseconds_before_formatting() {
    for (seconds, fixed, compact) in [
        (1.001, "00:01.001", "00:01.001"),
        (3.95, "00:03.950", "00:03.95"),
        (59.999_8, "01:00.000", "01:00"),
        (272., "04:32.000", "04:32"),
        (3_599.999_8, "1:00:00.000", "1:00:00"),
    ] {
        assert_eq!(dt_text_ms(seconds), fixed);
        assert_eq!(dt_text(seconds), compact);
    }
}

#[test]
fn final_stop_holds_the_last_image_and_offers_subtitles_on_the_actual_track() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("video-20261012-090115-000");
    fs::create_dir(&folder).unwrap();
    let mut meta = fs::File::create(folder.join("timeline.jsonl")).unwrap();
    let mut writer = Writer::new(&folder.join("clean.mp4"), 96, 64).unwrap();
    for (ms, battery) in [(0, 98), (1, 97), (1001, 90), (3900, 82), (3917, 81)] {
        writer.append(&[80; 96 * 64 * 3], ms).unwrap();
        writeln!(
            meta,
            "{}",
            serde_json::json!({"pts_ms": ms, "battery": battery, "sats": 8, "gps_lat_lon": [11., 21.]})
        )
        .unwrap();
    }
    writer.finish().unwrap();
    drop(meta);
    let mut m = history(dir.path()).pop().unwrap();
    m.attach(dir.path());
    let end = m.playback_duration();
    assert_eq!(m.duration(), "00:03.95");
    assert_eq!(dt_text_ms(end), "00:03.950");
    assert_eq!(m.videos[0].frame_data(0.001).unwrap().battery, Some(97.));
    // No MP4 frame exists between 1.001 and 3.900. This is variable frame
    // rate, not lost rows. The track still has a single continuous segment.
    assert_eq!(m.segments().len(), 1);
    assert_eq!(m.reading_at(2.).unwrap().gps, Some([11., 21.]));
    assert!(m.clip_at(end, false).is_none());
    let mut p = MissionPlayer {
        playing: true,
        last_tick: Some(Instant::now() - Duration::from_secs(1)),
        hud: true,
        ..Default::default()
    };
    let mut at = end - 0.1;
    p.advance(&mut at, end);
    assert_eq!(at, end);
    assert!(!p.playing);
    wait_for(&mut p, &m, at);
    assert!(p.picture.is_some(), "{:?}", p.error);
    assert!((p.shown_pts.unwrap() - 3.917).abs() < 0.000_001);
    assert_eq!(p.reading(&m, at).0.unwrap().battery, Some(81.));
    let (index, hud) = subtitle_track(&m, at, p.hud).unwrap();
    assert_eq!((index, hud), (0, false));
    let captions = subtitles::srt(&m, index, hud).unwrap();
    assert!(
        captions.contains("00:00:03,917 --> 00:00:03,950"),
        "{captions}"
    );
    assert!(captions.contains("81 %"));
    assert!(Review::new(&m).current_event(end - 0.02).is_none());
    p.suspend();
    for cursor in [end - 0.02, end] {
        let reading = m
            .reading_at(cursor)
            .expect("chart and map follow final frame");
        assert_eq!(reading.battery, Some(81.));
        assert_eq!(reading.gps, Some([11., 21.]));
    }
    assert!(m.reading_at(end + 0.01).is_none());
    // Clip duration alone is ambiguous: an earlier metadata row may be
    // less than a frame from the end if the final packet was very short.
    let path = folder.join("timeline.jsonl");
    let rows = fs::read_to_string(&path).unwrap();
    fs::write(&path, rows.lines().take(4).collect::<Vec<_>>().join("\n")).unwrap();
    // Reopen History. Attaching the old selection would simply reject the
    // changed file, leaving an empty session and a vacuous missing-row check.
    let mut m = history(dir.path()).pop().unwrap();
    m.attach(dir.path());
    assert_eq!(m.videos.len(), 1);
    assert_eq!(m.samples.len(), 4);
    assert_eq!(m.playback_duration(), end);
    assert_eq!(m.reading_at(3.9).unwrap().battery, Some(82.));
    assert!(m.reading_at(end).is_none());
    let review = Review::new(&m);
    assert_eq!(
        review.current_event(end - 0.02).unwrap().kind,
        review::Cause::NoTelemetry
    );
    let json = serde_json::to_value(&review).unwrap();
    assert_eq!(json["events"][0]["kind"], "no_telemetry");
    let captions = subtitles::srt(&m, 0, false).unwrap();
    assert!(
        captions.contains("00:00:03,900 --> 00:00:03,917"),
        "{captions}"
    );
    assert!(!captions.contains("00:00:03,950"));

    // Consecutive recorder PTS can differ by one millisecond. Remove
    // the second row, leaving the first intact as a negative control.
    let mut lines: Vec<_> = rows.lines().collect();
    lines.remove(1);
    fs::write(&path, lines.join("\n")).unwrap();
    let mut m = history(dir.path()).pop().unwrap();
    m.attach(dir.path());
    assert_eq!(m.videos[0].frame_data(0.).unwrap().battery, Some(98.));
    assert!(m.videos[0].frame_data(0.001).is_none());
    assert!(m.reading_at(0.001).is_none());
    assert_eq!(
        Review::new(&m).current_event(0.001).unwrap().kind,
        review::Cause::NoTelemetry
    );
    let captions = subtitles::srt(&m, 0, false).unwrap();
    assert!(
        captions.contains("00:00:00,000 --> 00:00:00,001"),
        "{captions}"
    );
}

#[test]
fn seeking_to_end_preserves_interior_gaps_and_trailing_telemetry() {
    let (dir, mut m) = fixture("endpoints");
    let mut p = MissionPlayer::default();
    let mut at = 0.;
    for hud in [false, true] {
        p.hud = hud;
        p.seek(&mut at, m.playback_duration());
        wait_for(&mut p, &m, at);
        assert!(p.picture.is_some(), "{:?}", p.error);
        assert_eq!(subtitle_track(&m, at, hud), Some((1, hud)));
        assert!(subtitles::srt(&m, 1, hud).is_ok());
        for gap in [10., 12., 14.999] {
            p.seek(&mut at, gap);
            p.poll(&m, at);
            assert!(p.picture.is_none() && p.worker.is_none());
            assert!(subtitle_track(&m, at, hud).is_none());
        }
    }
    // At a nonzero offset, subtraction would put 18.95 just inside 3.95.
    let second = &mut m.videos[1];
    second.clean.as_mut().unwrap().duration = 3.95;
    second.hud.as_mut().unwrap().duration = 3.95;
    for gap in [18.95, 19., 25.] {
        assert!(m.playback_clip_at(gap, false).is_none());
        assert!(subtitle_track(&m, gap, true).is_none());
    }
    m.samples.truncate(20);
    m.samples.last_mut().unwrap().time = EPOCH as f64 + 18.95;
    assert!(m.playback_clip_at(m.playback_duration(), false).is_some());
    m.samples.last_mut().unwrap().time += 0.001;
    assert!(m.playback_clip_at(m.playback_duration(), false).is_none());
    remove_playback_fixture(dir);
}

#[test]
fn overlapping_csvs_leave_ambiguous_clips_playable_on_their_own() {
    let (dir, mut m) = fixture("overlap");
    let original = m.csv_path.as_ref().unwrap();
    fs::copy(original, dir.join("copia.CSV")).unwrap();
    m.attach(&dir);
    assert_eq!(m.videos.len(), 2);
    assert_eq!(history(&dir).len(), 1);

    let sibling = dir.join("oaks.csv");
    fs::write(
        &sibling,
        include_bytes!("../../../../docs/examples/oaks.csv"),
    )
    .unwrap();
    let mut oaks = Mission::csv(&sibling).unwrap();
    assert_eq!(oaks.first(), m.first());
    oaks.attach(&dir);
    m.attach(&dir);
    assert!(oaks.videos.is_empty() && m.videos.is_empty());
    assert_eq!(oaks.reading_at(5.).unwrap().altitude, Some(7.2));
    assert_eq!(m.reading_at(5.).unwrap().altitude, Some(5.));
    let mut archive = history(&dir);
    assert_eq!(archive.len(), 4);
    for session in &mut archive {
        session.attach(&dir);
        assert_eq!(
            session.clip_at(5., false).is_some(),
            session.standalone.is_some()
        );
    }

    // A sibling covering only the first clip must not hide the second.
    fs::write(&sibling, format!("ts,alt_m\n{EPOCH},11\n")).unwrap();
    m.attach(&dir);
    assert!(m.clip_at(5., false).is_none());
    assert!(m.clip_at(18., false).is_some());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn explicit_owner_wins_and_orphan_is_not_claimed_by_a_csv() {
    let (dir, mut m) = fixture("owners");
    for (clip, owner) in m.videos.iter().zip(["flight-A", "flight-B"]) {
        let path = clip
            .primary()
            .unwrap()
            .path
            .parent()
            .unwrap()
            .join("timeline.jsonl");
        let rows = fs::read_to_string(&path).unwrap();
        fs::write(
            &path,
            rows.replace("{", &format!("{{\"journal_id\":\"{owner}\",")),
        )
        .unwrap();
    }
    let journal = serde_json::json!({"id":"flight-A", "source":"TEST", "samples":m.samples});
    fs::create_dir(dir.join("missions")).unwrap();
    fs::write(dir.join("missions/flight-A.json"), journal.to_string()).unwrap();
    m.attach(&dir);
    assert!(m.videos.is_empty());
    let mut archive = history(&dir);
    assert_eq!(archive.len(), 3);
    let owner = archive.iter_mut().find(|s| s.id == "flight-A").unwrap();
    owner.attach(&dir);
    assert_eq!(owner.videos.len(), 1);
    assert!(owner.clip_at(5., false).is_some());
    assert!(owner.clip_at(18., false).is_none());
    let orphan = archive.iter_mut().find(|s| s.standalone.is_some()).unwrap();
    orphan.attach(&dir);
    assert_eq!(orphan.first(), (EPOCH + 15) as f64);
    assert!(orphan.clip_at(3., false).is_some());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn paired_clips_use_presentation_time_and_clear_late_frames() {
    let (dir, m) = fixture("paired");
    check_recordings(&m);
    let mut p = MissionPlayer::default();
    p.select(&m, 1);
    wait_for(&mut p, &m, 5.);
    assert_eq!(p.shown_pts, Some(5.), "{:?}", p.error);
    assert_eq!(p.reading(&m, 5.).0.unwrap().battery, Some(87.));
    p.poll(&m, 12.);
    assert!(p.picture.is_none() && p.worker.is_none());
    assert_eq!(p.reading(&m, 12.).0.unwrap().battery, Some(87.));
    assert!(!p.reading(&m, 12.).1);
    wait_for(&mut p, &m, 18.);
    assert_eq!(p.shown_pts, Some(3.));
    p.hud = true;
    p.poll(&m, 18.);
    assert!(p.picture.is_none());
    wait_for(&mut p, &m, 18.);
    assert!(p.worker.as_ref().unwrap().path.ends_with("hud.mp4"));
    let mut cursor = 18.;
    p.playing = true;
    p.seek(&mut cursor, 2.1);
    assert!(p.picture.is_none() && !p.playing);
    p.poll(&m, cursor);
    assert!(p.worker.as_ref().unwrap().pending.is_some());
    let other = Mission::default();
    p.select(&other, 2);
    p.poll(&other, 0.);
    assert!(p.picture.is_none() && p.worker.is_none());
    p.select(&m, 3);
    wait_for(&mut p, &m, 5.);
    assert_eq!(p.shown_pts, Some(5.));
    let mut missing = m.videos[0].clean.clone().unwrap();
    missing.path = dir.join("missing.mp4");
    assert!(p.load(&missing, 1.).is_ok());
    assert!(p.picture.is_none());
    p.suspend();
    remove_playback_fixture(dir);
}

#[test]
fn same_duration_replacement_cannot_reuse_old_frame_data_or_subtitles() {
    let (dir, m) = fixture("same-duration");
    let first = m.videos[0].clean.as_ref().unwrap();
    let replacement = m.videos[1].clean.as_ref().unwrap();
    assert!(first.is_current());
    assert_eq!(first.duration, replacement.duration);
    assert!(subtitles::srt(&m, 0, false).is_ok());
    fs::copy(&replacement.path, &first.path).unwrap();
    assert!(!first.is_current());
    assert!(replacement.is_current());
    let changed = "El vídeo ha cambiado. Vuelve a abrir la sesión.";
    assert_eq!(subtitles::srt(&m, 0, false).unwrap_err(), changed);
    let mut p = MissionPlayer::default();
    wait_for(&mut p, &m, 5.);
    assert_eq!(p.error.as_deref(), Some(changed));
    assert!(p.picture.is_none() && p.shown_pts.is_none());
    p.suspend();
    remove_playback_fixture(dir);
}

#[test]
fn timing_markers_use_only_a_simultaneous_independent_reading() {
    let (dir, mut m) = fixture("empty-frame");
    let folder = m.videos[1].primary().unwrap().path.parent().unwrap();
    let rows = [
        serde_json::json!({"pts_ms":3000, "received_unix_ms":(EPOCH + 18) * 1000}),
        serde_json::json!({"pts_ms":3250}),
        serde_json::json!({"pts_ms":4000,"rx_age_s":1.5,"battery":88,"altitude_m":50}),
        serde_json::json!({"pts_ms":5000,"battery":52}),
        serde_json::json!({"pts_ms":6000,"rx_age_s":1.0,"battery":0}),
    ];
    fs::write(
        folder.join("timeline.jsonl"),
        rows.map(|r| r.to_string()).join("\n"),
    )
    .unwrap();
    m.attach(&dir);
    let mut p = MissionPlayer {
        shown_pts: Some(3.),
        ..Default::default()
    };
    // Clip 2 starts at 15 s. The displayed frame, not the cursor, selects
    // the real CSV reading. A blank marker cannot be filled by interpolation.
    assert_eq!(p.reading(&m, 18.2), (Some(m.samples[18]), false));
    p.shown_pts = Some(3.25);
    assert_eq!(p.reading(&m, 18.25), (None, false));

    p.shown_pts = Some(4.);
    let (stale, from_frame) = p.reading(&m, 19.);
    assert!(from_frame);
    assert_eq!(
        stale.unwrap(),
        Sample {
            time: 4.,
            link_age_ms: Some(1500.),
            ..Default::default()
        }
    );
    p.shown_pts = Some(5.);
    m.samples[20].link_age_ms = Some(1200.);
    let (warning, from_frame) = p.reading(&m, 20.);
    assert!(!from_frame);
    let warning = warning.unwrap();
    assert_eq!(stale_age(&warning), Some(1200.));
    assert_eq!(warning.battery, None);
    p.shown_pts = Some(6.);
    let (valid, from_frame) = p.reading(&m, 21.);
    assert!(from_frame);
    assert_eq!(valid.unwrap().battery, Some(0.));

    // The same recording on its own has no independent telemetry.
    fs::remove_file(m.csv_path.take().unwrap()).unwrap();
    let mut solo = history(&dir)
        .into_iter()
        .find(|row| row.first() == (EPOCH + 15) as f64)
        .unwrap();
    solo.attach(&dir);
    p.shown_pts = Some(3.);
    assert_eq!(p.reading(&solo, 3.), (None, false));
    p.shown_pts = None;
    assert_eq!(p.reading(&solo, 4.5), (None, false));
    p.error = Some("unreadable".into());
    assert_eq!(p.reading(&solo, 5.), (None, false));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn empty_journal_rows_and_interpolations_never_claim_telemetry() {
    let m = Mission {
        samples: vec![
            Sample {
                batt_mv: Some(7600.),
                ..Default::default()
            },
            Sample {
                time: 1.,
                ..Default::default()
            },
            Sample {
                time: 2.,
                link_age_ms: Some(1001.),
                gps: Some([40., 1.]),
                speed: Some(5.),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let p = MissionPlayer::default();
    assert_eq!(p.reading(&m, 0.), (Some(m.samples[0]), false));
    for time in [0.5, 1., 1.5] {
        assert_eq!(p.reading(&m, time), (None, false));
    }
    let (last, from_frame) = p.reading(&m, 2.);
    assert!(!from_frame);
    assert_eq!(
        last.unwrap(),
        Sample {
            time: 2.,
            link_age_ms: Some(1001.),
            ..Default::default()
        }
    );
}

#[test]
fn no_csv_and_late_first_sample_never_shift_values_to_the_start() {
    let (dir, m) = fixture("late-start");
    let folder = m.videos[0].primary().unwrap().path.parent().unwrap();
    fs::remove_file(m.csv_path.as_ref().unwrap()).unwrap();
    let data = [1, 3].map(|s| {
        serde_json::json!({"pts_ms":s*1000,"received_unix_ms":(EPOCH+s)*1000,"battery":80-s,
            "gps_lat_lon":[41.,2.],"altitude_m":s*10})
        .to_string()
    });
    fs::write(
        folder.join("timeline.jsonl"),
        format!("{{\"broken\"\n{}", data.join("\n")),
    )
    .unwrap();
    let mut m = history(&dir)
        .into_iter()
        .find(|m| m.first() == EPOCH as f64)
        .unwrap();
    m.attach(&dir);
    let mut p = MissionPlayer::default();
    let start = p.reading(&m, 0.).0;
    let first = p.reading(&m, 1.).0;
    p.shown_pts = Some(2.);
    let missing_frame = p.reading(&m, 2.).0;
    let captions = subtitles::srt(&m, 0, false).unwrap();
    assert!(
        captions.contains("00:00:01,000 --> 00:00:01,033"),
        "{captions}"
    );
    assert_eq!(
        Review::new(&m).current_event(2.).unwrap().kind,
        review::Cause::NoTelemetry
    );
    fs::remove_dir_all(dir).unwrap();
    assert!(
        start.is_none(),
        "late sample displayed on first frame: {start:?}"
    );
    assert_eq!(first.unwrap().battery, Some(79.));
    assert!(m.videos[0].partial && !m.videos[0].estimated);
    assert_eq!(m.samples.len(), 2);
    // The MP4 does contain frames between the two remaining rows. Their
    // timestamps must not produce a synthetic GPS fix or a battery reading.
    assert_eq!(m.videos[0].frame_samples().len(), 2);
    assert_eq!(m.segments().len(), 2);
    assert!(m.reading_at(0.).is_none());
    assert_eq!(m.reading_at(1.).unwrap().altitude, Some(10.));
    assert!(m.reading_at(2.).is_none());
    assert_eq!(m.reading_at(3.).unwrap().altitude, Some(30.));
    assert!(
        missing_frame.is_none(),
        "missing frame has no independent telemetry"
    );
}

#[test]
fn partial_and_legacy_tracks_work_without_a_csv_or_complete_metadata() {
    let (dir, mut m) = fixture("legacy");
    let folder = m.videos[0]
        .primary()
        .unwrap()
        .path
        .parent()
        .unwrap()
        .to_owned();
    fs::remove_file(m.csv_path.take().unwrap()).unwrap();
    fs::remove_file(folder.join("hud.mp4")).unwrap();
    fs::write(
        folder.join("timeline.jsonl"),
        "{\"pts_ms\":0,\"battery\":37}\n{\"pt",
    )
    .unwrap();
    let prior = folder.with_extension("partial");
    fs::rename(&folder, &prior).unwrap();
    let mut archive = history(&dir);
    assert_eq!(archive.len(), 2);
    for a in &mut archive {
        a.attach(&dir);
    }
    let legacy = archive.iter().find(|m| m.videos[0].estimated).unwrap();
    let clip = &legacy.videos[0];
    assert!(clip.partial && clip.estimated);
    assert_eq!(clip.frame_data(0.).unwrap().battery, Some(37.));
    assert!(clip.frame_data(1.).is_none());
    assert!(clip.at(0., true).unwrap().path.ends_with("clean.mp4"));
    assert!(legacy.playback_duration() > 9.9);
    fs::write(prior.join("clean.mp4"), b"broken").unwrap();
    // A row from the old scan cannot reopen a replaced file. A fresh
    // history scan still exposes the damaged clip for inspection.
    let mut stale = legacy.clone();
    stale.attach(&dir);
    assert!(stale.videos.is_empty() && stale.samples.is_empty());
    let mut damaged = history(&dir)
        .into_iter()
        .find(|m| m.id == legacy.id)
        .unwrap();
    damaged.attach(&dir);
    assert!(damaged.clip_at(0., false).is_none());
    assert!(damaged.videos[0].partial);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore = "Use scripts/replay-fixture.py and COMETA_REPLAY to test H.264 with B frames"]
fn external_b_frame_fixture() {
    let path = PathBuf::from(std::env::var_os("COMETA_REPLAY").unwrap());
    let mut m = Mission::csv(&path).unwrap();
    m.attach(path.parent().unwrap());
    check_recordings(&m);
}

#[test]
#[ignore = "Use scripts/verify_flight_review.py for HEVC and fragmented H.264"]
fn reverse_seek_matches_continuous_playback() {
    let csv = PathBuf::from(std::env::var_os("COMETA_REPLAY").unwrap());
    let dir = csv.parent().unwrap().parent().unwrap().join("seek");
    for name in ["hevc", "fragmented"] {
        let path = dir.join(format!("{name}.mp4"));
        // FFprobe's decoded presentation clock is independent of our seek index.
        let times: Vec<f64> =
            serde_json::from_slice(&fs::read(path.with_extension("json")).unwrap()).unwrap();
        assert!((200..=300).contains(&times.len()));
        let mut reader = VideoReader::open(&path).unwrap();
        let reference: Vec<_> = times
            .iter()
            .map(|&at| {
                let frame = reader.frame_at(at).unwrap();
                assert!((frame.time_s - at).abs() < 1e-6);
                frame.rgb
            })
            .collect();
        // Alternate exact boundaries and the instant just before them. The
        // key packet may already be decodable while the previous frame is due.
        for i in (0..times.len()).rev() {
            for (at, expected) in [(times[i], i), (times[i] - 0.0002, i.saturating_sub(1))] {
                if at < 0. {
                    continue;
                }
                let frame = reader
                    .frame_at(at)
                    .unwrap_or_else(|e| panic!("{name} at {at}: {e}"));
                assert!(
                    (frame.time_s - times[expected]).abs() < 1e-6,
                    "{name} at {at}"
                );
                assert!(
                    frame.rgb == reference[expected],
                    "{name} RGB mismatch at {at}"
                );
            }
        }
        assert!(reader.frame_at(-0.1).is_err());
        assert!(reader.frame_at(11.).is_err());
    }
}

/// Run against the same paired recording on Windows and macOS without a
/// display, a controller, or a connection to an aircraft. Ten complete cycles
/// through the orders of the page. The default is thirty minutes, a short
/// rehearsal is available for CI.
#[test]
#[ignore = "30-minute desktop soak; requires scripts/replay-fixture.py"]
fn review_soak() {
    use crate::app::CometaApp;
    use crate::bridge::Args;
    use crate::menu::Tab;
    use serde_json::{json, Value};
    let path = PathBuf::from(std::env::var_os("COMETA_REPLAY").expect("synthetic replay path"));
    let seconds = std::env::var("COMETA_SOAK_SECONDS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(1800)
        .clamp(10, 7200);
    let mut system = sysinfo::System::new();
    let pid = sysinfo::get_current_pid().unwrap();
    let mut app = crate::app::interaction::isolated_app();
    app.menu_open = true;
    app.menu_tab = Tab::Replay;
    app.missions.refresh = false;
    let order = |app: &mut CometaApp, name: &str, args: Value| {
        let zone = if name.starts_with("film.") {
            crate::app::film::ZONE
        } else {
            crate::app::flights::ZONE
        };
        (zone.command)(app, name, &Args::of(args)).unwrap();
    };
    let seek = |app: &mut CometaApp, to: f64| order(app, "film.seek", json!({"to": to}));
    let original = fs::read(&path).unwrap();
    let mut turns = 0;
    let mut frames = 0;
    let mut transitions = [[false; 3]; 2];
    for cycle in 1..=10 {
        let start = Instant::now();
        let mut m = Mission::csv(&path).unwrap();
        m.attach(path.parent().unwrap());
        assert_eq!(m.videos.len(), 2);
        let id = crate::report::report_id(&m);
        app.missions.history = vec![std::sync::Arc::new(m)];
        app.menu_tab = Tab::Replay;
        order(&mut app, "flights.open", json!({"id": id}));
        while app.missions.review.is_none() {
            app.web_tick();
            assert!(
                start.elapsed() < Duration::from_secs(8),
                "flight never opened"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        let mission = app.missions.chosen.clone().unwrap();
        let wide = cycle % 2 == 0;
        order(&mut app, "film.hud", json!({"on": wide}));
        let mut seek_ms = Vec::new();
        for (pos, expected) in [(5., 5.), (18., 3.), (2., 2.)] {
            let since = Instant::now();
            seek(&mut app, pos);
            while app.player.picture.is_none() {
                app.web_tick();
                assert!(app.player.error.is_none(), "{:?}", app.player.error);
                assert!(since.elapsed() < Duration::from_secs(8), "timeout at {pos}");
                std::thread::sleep(Duration::from_millis(1));
            }
            assert!((app.player.shown_pts.unwrap() - expected).abs() <= 0.034);
            seek_ms.push(since.elapsed().as_millis());
        }
        seek(&mut app, 12.);
        app.web_tick();
        assert!(app.player.picture.is_none());
        // A short CI cycle cannot play the entire flight. Approach each
        // boundary on both tracks and let playback cross it without seeking.
        let from = match (seconds, cycle) {
            (30..300, 3 | 4) => 9.,
            (30..300, 5 | 6) => 14.,
            (30..300, 7 | 8) => 24.,
            _ => 0.,
        };
        seek(&mut app, from);
        order(&mut app, "film.play", json!({"on": true}));
        let seen = &mut transitions[usize::from(wide)];
        let mut first_clip = false;
        let mut gap = false;
        let mut previous_frame = None;
        let mut advanced = false;
        let mut valid_frames = 0;
        let mut frame_times = vec![];
        while start.elapsed() < Duration::from_secs_f64(seconds as f64 / 10.) {
            let tick = Instant::now();
            app.web_tick();
            assert!(app.player.error.is_none(), "{:?}", app.player.error);
            let at = app.missions.cursor_s;
            if (10.0..15.0).contains(&at) {
                assert!(app.player.picture.is_none() && app.player.shown_pts.is_none());
                let (sample, from_frame) = app.player.reading(&mission, at);
                assert!(!from_frame && (sample.unwrap().altitude.unwrap() - at).abs() < 0.001);
                seen[0] |= first_clip;
                gap = true;
            }
            if let Some(pts) = app.player.shown_pts {
                let (clip, _) = mission.playback_clip_at(at, app.player.hud).unwrap();
                assert!((clip.offset + pts - at).abs() < 0.25);
                let frame_time = clip.offset + pts;
                advanced |= previous_frame.is_some_and(|last| frame_time > last);
                previous_frame = Some(frame_time);
                first_clip |= at < 10.;
                seen[1] |= gap && at >= 15.;
                valid_frames += 1;
            }
            if !app.player.playing {
                assert_eq!(at, mission.playback_duration());
                seen[2] = true;
                order(&mut app, "film.play", json!({"on": true}));
            }
            turns += 1;
            frame_times.push(tick.elapsed().as_micros());
            std::thread::sleep(Duration::from_millis(33).saturating_sub(tick.elapsed()));
        }
        assert!(valid_frames > 0);
        if seconds >= 30 {
            assert!(advanced, "playback stalled during cycle {cycle}");
        }
        frames += valid_frames;
        // Leaving the page lets go of the decoder.
        app.menu_tab = Tab::Settings;
        app.web_tick();
        assert!(app.player.worker.is_none() && app.player.picture.is_none() && !app.player.playing);
        order(&mut app, "flights.close", json!({}));
        frame_times.sort_unstable();
        system.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[pid]), true);
        let process = system.process(pid).unwrap();
        println!("cycle={cycle} rss_kib={} handles={:?} seeks_ms={seek_ms:?} turn_p95_us={} displayed={valid_frames} elapsed={:.2}",
            process.memory()/1024,process.open_files(), frame_times[frame_times.len()*95/100],start.elapsed().as_secs_f64());
    }
    assert_eq!(original, fs::read(&path).unwrap());
    if seconds >= 30 {
        assert_eq!(
            transitions, [[true; 3]; 2],
            "expected gap entry, video resumption and end on both tracks"
        );
    }
    println!("review soak complete: {turns} turns, {frames} displayed, no decoder errors");
}

/// Exercise local copies only. Never log paths, timestamps, positions or pictures.
/// The media and journal may be independent, so validate the MP4 rows against
/// the decoded frame clock without inventing a relationship to another flight.
#[test]
#[ignore = "isolated COMETA_REVIEW_ARCHIVE containing standalone recordings and a separate journal"]
fn review_external_archive() {
    let dir = PathBuf::from(std::env::var_os("COMETA_REVIEW_ARCHIVE").unwrap());
    let mut movies = 0;
    let mut journals = 0;
    let mut total = 0;
    let mut seeks = 0;
    for mut m in history(&dir) {
        m.attach(&dir);
        let review = Review::new(&m);
        assert!(review.duration_s > 0.);
        if m.standalone.is_none() {
            assert!(m.videos.is_empty());
            assert!(m.reading_at(0.).is_some());
            assert!(m.reading_at(m.playback_duration()).is_some());
            assert!(m.reading_at(m.playback_duration() + 0.1).is_none());
            println!(
                "COMETA_ARCHIVE journal rows={} events={}",
                m.samples.len(),
                review.events.len()
            );
            journals += 1;
            continue;
        }
        let clip = &m.videos[0];
        let track = clip.primary().unwrap();
        let mut reader = VideoReader::open(&track.path).unwrap();
        let rows = clip.frame_samples();
        assert!(rows.len() > 1);
        let end = m.playback_duration();
        // Inspect the middle of every display interval, including B frames.
        let at = |i: usize| {
            rows[i]
                .time
                .midpoint(rows.get(i + 1).map_or(end, |r| r.time))
        };
        for (i, row) in rows.iter().enumerate() {
            let frame = reader.frame_at(at(i)).unwrap();
            assert!((frame.time_s - row.time).abs() <= 0.001);
            total += 1;
        }
        for i in [
            0,
            rows.len() - 1,
            rows.len() / 3,
            1,
            rows.len() / 2,
            0,
            rows.len() - 1,
        ] {
            let frame = reader.frame_at(at(i)).unwrap();
            assert!((frame.time_s - rows[i].time).abs() <= 0.001);
            seeks += 1;
        }
        assert!(subtitles::srt(&m, 0, false).is_ok());
        let final_row = m.reading_at(end);
        println!(
            "COMETA_ARCHIVE movie frames={} final_reading={}",
            rows.len(),
            final_row.is_some()
        );
        assert_eq!(final_row.unwrap().altitude, rows.last().unwrap().altitude);
        movies += 1;
    }
    assert!(movies > 0 && journals > 0);
    println!(
        "COMETA_ARCHIVE summary movies={movies} journals={journals} frames={total} seeks={seeks}"
    );
}

#[test]
fn delayed_journal_tick_matches_the_player_charts_and_subtitles() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("video-20261012-090115-000");
    fs::create_dir(&folder).unwrap();
    let mut writer = Writer::new(&folder.join("clean.mp4"), 96, 64).unwrap();
    let mut meta = fs::File::create(folder.join("timeline.jsonl")).unwrap();
    for ms in [0, 200, 400, 666, 800, 900] {
        writer.append(&[14; 96 * 64 * 3], ms).unwrap();
        writeln!(
            meta,
            "{}",
            serde_json::json!({"pts_ms":ms,"received_unix_ms":EPOCH * 1000 + ms})
        )
        .unwrap();
    }
    drop(meta);
    writer.finish().unwrap();
    let csv = dir.path().join("delayed.csv");
    for ms in [200, 666, 800] {
        let tick = ms as f64 / 1000.;
        for record in [
            format!("ts,alt_m\n{EPOCH}.{ms},12\n"),
            format!("ts_ms,alt_m\n{},12\n", EPOCH * 1000 + ms),
        ] {
            fs::write(&csv, record).unwrap();
            let mut m = Mission::csv(&csv).unwrap();
            m.attach(dir.path());
            assert_eq!(m.first(), EPOCH as f64);
            let player = MissionPlayer {
                shown_pts: Some(tick),
                ..Default::default()
            };
            let (reading, from_frame) = player.reading(&m, tick);
            assert!(!from_frame);
            assert_eq!(reading.unwrap().altitude, Some(12.));
            let srt = subtitles::srt(&m, 0, false).unwrap();
            assert!(srt.contains(&format!("00:00:00,{ms} -->")) && srt.contains("12.0 m"));
            assert_eq!(
                m.reading_at(tick),
                reading,
                "missing chart sample at {ms} ms"
            );
            assert!(m.reading_at(tick.next_down()).is_none());
            assert!(m.reading_at(tick.next_up()).is_none());
        }
    }
}

#[test]
fn delayed_journal_tick_does_not_extend_a_gap_or_revive_stale_data() {
    let base = EPOCH as f64 + 0.123;
    let m = Mission {
        playback_origin: Some(base),
        samples: vec![
            Sample {
                time: EPOCH as f64 + 0.323,
                altitude: Some(12.),
                ..Default::default()
            },
            Sample {
                time: EPOCH as f64 + 6.789,
                altitude: Some(45.),
                link_age_ms: Some(1300.),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    for (tick, sample) in [0.2_f64, 6.666].into_iter().zip(&m.samples) {
        assert_eq!(m.reading_at(tick), Some(sample.for_review()));
        assert_eq!(m.reading_at(sample.time - base), Some(sample.for_review()));
    }
    for tick in [-1., 0., 0.199, 0.201, 0.2000005, 6.665, 6.667, f64::NAN] {
        assert!(m.reading_at(tick).is_none());
    }
}

#[test]
fn looping_keeps_subframe_remainder_and_forgets_the_old_image() {
    let mut p = MissionPlayer::default();
    let mut t = 0.;
    let start = std::time::Instant::now();
    p.repeat_range(&mut t, 5., 3., 5.).unwrap();
    p.speed = 0.25;
    p.advance_at(&mut t, 5., start);
    p.completed = Some(4.99);
    p.shown_pts = Some(4.99);
    p.advance_at(&mut t, 5., start + std::time::Duration::from_secs(8));
    assert_eq!(t, 3.);
    assert!(p.playing && p.completed.is_none() && p.shown_pts.is_none());
    p.speed = 4.;
    p.advance_at(&mut t, 5., start + std::time::Duration::from_millis(9625));
    assert_eq!(t, 3.5);
    p.advance_at(&mut t, 3., start + std::time::Duration::from_secs(10));
    assert!(p.repeat.is_none() && !p.playing);
    assert_eq!(t, 3.);
}

#[test]
fn repeating_across_a_gap_switches_tracks_and_clears_the_previous_picture() {
    let (dir, m) = fixture("loop");
    let mut p = MissionPlayer::default();
    let mut at = 0.;
    let start = Instant::now();
    for hud in [false, true] {
        p.hud = hud;
        p.repeat_range(&mut at, m.playback_duration(), 9., 17.)
            .unwrap();
        for (elapsed, expected, local) in [(0, 9., 9.), (3, 12., -1.), (7, 16., 1.), (8, 9., 9.)] {
            p.advance_at(
                &mut at,
                m.playback_duration(),
                start + Duration::from_secs(elapsed),
            );
            assert_eq!(at, expected);
            if elapsed == 8 {
                assert!(p.picture.is_none() && p.shown_pts.is_none());
            }
            if local < 0. {
                p.poll(&m, at);
                assert!(p.picture.is_none() && p.error.is_none());
                continue;
            }
            wait_for(&mut p, &m, at);
            assert!((p.shown_pts.unwrap() - local).abs() <= 0.034);
            let image = p.picture.as_ref().unwrap();
            assert_eq!(image.rgb[0] > 100, at < 10.);
            assert_eq!(image.rgb[1] > 100, hud);
        }
        p.suspend();
    }
    remove_playback_fixture(dir);
}
