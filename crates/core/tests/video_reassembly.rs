//! Port de port-base/tests/test_video.py: reensamblado type-0x02 del Neo, gating VPS,
//! duplicados con wrap de 16 bits, filtro SEI y REC en caliente del worker.

use std::time::{Duration, Instant};

use cometa_core::video::{
    reassemble, strip_hevc_sei, Decoder, NullDecoder, RgbFrame, VideoStream, VideoWorker,
    VIDEO_PAYLOAD_MAX,
};

const VPS_START: [u8; 5] = [0x00, 0x00, 0x00, 0x01, 0x40];

fn neo_body(fn_: u8, part: u16, payload: &[u8]) -> Vec<u8> {
    let mut b = vec![0u8; 8];
    b.push(fn_);
    b.push(0);
    b.extend_from_slice(&part.to_le_bytes());
    b.extend_from_slice(payload);
    b
}

fn wait_flag(f: impl Fn() -> bool, timeout: Duration) -> bool {
    let t0 = Instant::now();
    while t0.elapsed() < timeout {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    f()
}

#[test]
fn incremental_reassembly_multi_part_in_order() {
    let full_a = vec![b'A'; VIDEO_PAYLOAD_MAX];
    let full_b = vec![b'B'; VIDEO_PAYLOAD_MAX];
    let tail = vec![b'C'; 10];
    let mut vs = VideoStream::new(false);
    assert!(vs.push(&neo_body(1, 0, &full_a), Some(0)).is_none());
    assert!(vs.push(&neo_body(1, 0, &full_b), Some(8)).is_none());
    let out = vs.push(&neo_body(1, 1, &tail), Some(16)).unwrap();
    let mut expect = full_a.clone();
    expect.extend_from_slice(&full_b);
    expect.extend_from_slice(&tail);
    assert_eq!(out, expect);
    assert_eq!((vs.kept, vs.dropped), (1, 0));
    assert!(vs.push(&neo_body(2, 0, &full_a), Some(24)).is_none());
}

#[test]
fn incomplete_frame_dropped_when_part_has_only_one_mtu_packet() {
    let full_a = vec![b'A'; VIDEO_PAYLOAD_MAX];
    let tail = vec![b'C'; 10];
    let mut vs = VideoStream::new(false);
    vs.push(&neo_body(1, 0, &full_a), Some(0));
    vs.push(&neo_body(1, 1, &tail), Some(8)); // falta el 2º paquete de la parte 0
    vs.push(&neo_body(2, 0, &full_a), Some(16));
    vs.flush();
    assert_eq!((vs.kept, vs.dropped), (0, 2));
}

#[test]
fn duplicate_packet_cannot_fill_in_for_missing_packet() {
    let mut vs = VideoStream::new(false);
    let packet = neo_body(8, 0, &vec![b'A'; VIDEO_PAYLOAD_MAX]);
    vs.push(&packet, Some(8));
    vs.push(&packet, Some(8));
    assert!(vs.push(&neo_body(8, 1, b"tail"), Some(24)).is_none());
    assert!(vs.flush().is_none());
    assert_eq!((vs.dropped, vs.kept), (1, 0));
}

#[test]
fn duplicates_across_frames_and_wrap_preserve_exact_payloads() {
    let mut vs = VideoStream::new(false);
    let a = vec![b'A'; VIDEO_PAYLOAD_MAX];
    let b = vec![b'B'; VIDEO_PAYLOAD_MAX];
    let tail = neo_body(255, 1, b"tail");
    vs.push(&neo_body(255, 0, &a), Some(0xFFE8));
    vs.push(&neo_body(255, 0, &a), Some(0xFFE8)); // duplicado exacto
    vs.push(&neo_body(255, 0, &b), Some(0xFFF0));
    let out = vs.push(&tail, Some(0xFFF8)).unwrap();
    let mut expect = a.clone();
    expect.extend_from_slice(&b);
    expect.extend_from_slice(b"tail");
    assert_eq!(out, expect);
    // Frame 0 (wrap de fn): el tail duplicado de la ráfaga anterior no cuenta.
    vs.push(&neo_body(0, 0, &a), Some(0));
    assert!(vs.push(&tail, Some(0xFFF8)).is_none());
    vs.push(&neo_body(0, 0, &b), Some(8));
    let out = vs.push(&neo_body(0, 1, b"end"), Some(16)).unwrap();
    let mut expect = a.clone();
    expect.extend_from_slice(&b);
    expect.extend_from_slice(b"end");
    assert_eq!(out, expect);
    assert_eq!((vs.kept, vs.dropped), (2, 0));
}

#[test]
fn flush_allows_new_session_to_reuse_frame_and_sequence() {
    let mut vs = VideoStream::new(true);
    let mut p1 = VPS_START.to_vec();
    p1.extend_from_slice(b"first");
    assert_eq!(vs.push(&neo_body(3, 0, &p1), Some(16)).unwrap(), p1);
    assert!(vs.flush().is_none());
    vs.synced = false; // mismo reset que NeoSession tras un handshake SWUDP nuevo
    let mut p2 = VPS_START.to_vec();
    p2.extend_from_slice(b"second");
    assert_eq!(vs.push(&neo_body(3, 0, &p2), Some(16)).unwrap(), p2);
}

#[test]
fn push_without_sequence_numbers_preserves_arrival_order() {
    let mut vs = VideoStream::new(false);
    let a = vec![b'A'; VIDEO_PAYLOAD_MAX];
    let b = vec![b'B'; VIDEO_PAYLOAD_MAX];
    vs.push(&neo_body(1, 0, &a), None);
    vs.push(&neo_body(1, 0, &b), None);
    let out = vs.push(&neo_body(1, 1, b"end"), None).unwrap();
    let mut expect = a.clone();
    expect.extend_from_slice(&b);
    expect.extend_from_slice(b"end");
    assert_eq!(out, expect);
}

#[test]
fn waits_for_first_vps_keyframe() {
    let mut vs = VideoStream::new(true);
    assert!(vs
        .push(&neo_body(1, 0, &vec![b'P'; 100]), Some(0))
        .is_none());
    assert!(!vs.synced);
    assert_eq!(vs.skipped, 1);
    let mut payload = vec![0x99, 0x88];
    payload.extend_from_slice(&VPS_START);
    payload.extend_from_slice(b"vps_payload");
    let out = vs.push(&neo_body(2, 0, &payload), Some(8)).unwrap();
    assert!(vs.synced);
    assert_eq!(vs.kept, 1);
    let mut expect = VPS_START.to_vec();
    expect.extend_from_slice(b"vps_payload");
    assert_eq!(out, expect);
    assert!(vs.flush().is_none());
}

#[test]
fn reassemble_handles_16bit_seq_wrap() {
    let full_a = vec![b'A'; VIDEO_PAYLOAD_MAX];
    let full_b = vec![b'B'; VIDEO_PAYLOAD_MAX];
    let tail = vec![b'Z'; 20];
    let pkts = vec![
        (0xFFF8u16, neo_body(5, 0, &full_a)),
        (0x0000, neo_body(5, 0, &full_b)),
        (0x0008, neo_body(5, 1, &tail)),
    ];
    let (es, kept, dropped) = reassemble(&pkts, false);
    let mut expect = full_a.clone();
    expect.extend_from_slice(&full_b);
    expect.extend_from_slice(&tail);
    assert_eq!(es, expect);
    assert_eq!((kept, dropped), (1, 0));
}

#[test]
fn strip_hevc_sei_keeps_vps_sps_pps_idr_and_drops_39_40() {
    let vps = b"\x00\x00\x00\x01\x40\x01vps"; // tipo 32
    let sps = b"\x00\x00\x00\x01\x42\x01sps"; // 33
    let pps = b"\x00\x00\x00\x01\x44\x01pps"; // 34
    let prefix_sei = b"\x00\x00\x00\x01\x4e\x01dji_sei_garbage"; // 39
    let idr = b"\x00\x00\x00\x01\x26\x01idr_slice"; // 19
    let suffix_sei = b"\x00\x00\x01\x50\x01suffix_sei"; // 40
    let parts: Vec<&[u8]> = vec![vps, sps, pps, prefix_sei, idr, suffix_sei];
    let mut es = Vec::new();
    for part in &parts {
        es.extend_from_slice(part);
    }
    let cleaned = strip_hevc_sei(&es);
    let keep: Vec<&[u8]> = vec![vps, sps, pps, idr];
    let mut expect = Vec::new();
    for part in &keep {
        expect.extend_from_slice(part);
    }
    assert_eq!(cleaned, expect);
}

#[test]
fn video_worker_record_toggle_writes_and_stops() {
    let dir = std::env::temp_dir().join(format!("cometa-rec-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let target = dir.join("clip.hevc");
    let worker = VideoWorker::new(
        |stats| -> Box<dyn Decoder> { Box::new(NullDecoder { stats }) },
        8,
    );
    worker.start();
    assert!(!worker.recording.load(std::sync::atomic::Ordering::SeqCst));
    assert!(worker.set_record_path(Some(target.clone())));
    assert!(wait_flag(
        || worker.recording.load(std::sync::atomic::Ordering::SeqCst),
        Duration::from_secs(2)
    ));
    let mut chunk = VPS_START.to_vec();
    chunk.extend_from_slice(b"\x01recorded");
    worker.submit(chunk.clone());
    assert!(worker.set_record_path(None));
    assert!(wait_flag(
        || !worker.recording.load(std::sync::atomic::Ordering::SeqCst),
        Duration::from_secs(2)
    ));
    worker.submit(b"NOT-RECORDED".to_vec());
    worker.stop();
    assert!(worker.wait_rec_closed(Duration::from_secs(2)));
    let data = std::fs::read(&target).unwrap();
    assert_eq!(data, chunk);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn worker_photo_request_times_out_without_decoder() {
    let worker = VideoWorker::new(
        |stats| -> Box<dyn Decoder> { Box::new(NullDecoder { stats }) },
        8,
    );
    worker.start();
    // NullDecoder no produce frames: la foto devuelve None sin colgar.
    let photo: Option<RgbFrame> = worker.request_photo(Duration::from_millis(400));
    assert!(photo.is_none());
    worker.stop();
}
