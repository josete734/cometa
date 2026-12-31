//! Loopback RTMP publisher for phase 6.
//!
//! The pilot must consent. The socket is always `127.0.0.1` and the scheme is
//! RTMP. RTMPS, WHIP and SRT are refused and never opened. The stream key stays
//! in memory: FFmpeg muxes FLV into a buffer or a pipe and never receives the
//! URL, the key, or an argv entry. Public RTMPS (F4) stays off.
//!
//! Without an encoder the worker rehearses in-process and does not connect.
//! Recording is a separate path; this module never starts or stops it.

use std::collections::{HashMap, VecDeque};
use std::io::{self, BufRead, BufReader, Read, Write};
#[cfg(feature = "ffmpeg")]
use std::io::{Seek, SeekFrom};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde_json::Value;

const QUEUE_CAP: usize = 3;
/// Largest side accepted from the app; bounds what one queued frame can allocate.
const MAX_SIDE: u32 = 8192;
/// Why `push_rgb` or the queue dropped a frame; index = `Shared::last_drop`.
const DROP_REASONS: [&str; 4] = ["", "invalid_frame", "queue_full", "queue_busy"];
const DROP_INVALID: u8 = 1;
const DROP_FULL: u8 = 2;
const DROP_BUSY: u8 = 3;
const CHUNK_OUT: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Preparing,
    Emitting,
    Cut,
    Retrying,
    Error,
    Finished,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    Library,
    Cli,
    Rehearsal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protocol {
    Rtmp,
    Rtmps,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reject {
    NeedsConsent,
    NotLoopback,
    ProtocolDenied,
    CredentialsInUrl,
    RtmpsDisabled,
    BadEndpoint,
}

impl Reject {
    pub fn code(self) -> &'static str {
        match self {
            Self::NeedsConsent => "needs_consent",
            Self::NotLoopback => "not_loopback",
            Self::ProtocolDenied => "protocol_denied",
            Self::CredentialsInUrl => "credentials_in_url",
            Self::RtmpsDisabled => "rtmps_disabled",
            Self::BadEndpoint => "bad_endpoint",
        }
    }
}

impl std::fmt::Display for Reject {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.code())
    }
}

impl std::error::Error for Reject {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    pub protocol: Protocol,
    pub port: u16,
    pub app: String,
}

#[derive(Clone, Copy)]
pub struct Metrics {
    pub bytes_sent: u64,
    pub bitrate_bps: u64,
    pub fps: f32,
    pub queue_depth: u32,
    /// Every dropped frame: invalid, queue overflow or queue lock busy.
    pub dropped: u64,
    /// Subset of `dropped`: frames whose size or length was not a valid RGB image.
    pub dropped_invalid: u64,
    /// Reason of the latest drop: "", "invalid_frame", "queue_full" or "queue_busy".
    pub drop_reason: &'static str,
    pub retries: u32,
    pub frames_sent: u64,
}

impl std::fmt::Debug for Metrics {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Metrics")
            .field("bytes_sent", &self.bytes_sent)
            .field("bitrate_bps", &self.bitrate_bps)
            .field("fps", &self.fps)
            .field("queue_depth", &self.queue_depth)
            .field("dropped", &self.dropped)
            .field("dropped_invalid", &self.dropped_invalid)
            .field("drop_reason", &self.drop_reason)
            .field("retries", &self.retries)
            .field("frames_sent", &self.frames_sent)
            .finish()
    }
}

impl Default for Metrics {
    fn default() -> Self {
        Self {
            bytes_sent: 0,
            bitrate_bps: 0,
            fps: 0.0,
            queue_depth: 0,
            dropped: 0,
            dropped_invalid: 0,
            drop_reason: "",
            retries: 0,
            frames_sent: 0,
        }
    }
}

pub struct Request {
    pub consent: bool,
    pub protocol: Protocol,
    pub port: u16,
    pub app: String,
    pub key: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate_kbps: u32,
    pub max_retries: u32,
    pub backoff: Duration,
    pub force_rehearsal: bool,
    pub pattern: bool,
}

impl Request {
    pub fn loopback(
        port: u16,
        app: impl Into<String>,
        key: impl Into<String>,
        consent: bool,
    ) -> Self {
        Self {
            consent,
            protocol: Protocol::Rtmp,
            port,
            app: app.into(),
            key: key.into(),
            width: 640,
            height: 360,
            fps: 30,
            bitrate_kbps: 2500,
            max_retries: 4,
            backoff: Duration::from_millis(200),
            force_rehearsal: false,
            pattern: false,
        }
    }

    pub fn try_url(url: &str, key: impl Into<String>, consent: bool) -> Result<Self, Reject> {
        let endpoint = vet_endpoint(url)?;
        let mut req = Self::loopback(endpoint.port, endpoint.app, key, consent);
        req.protocol = endpoint.protocol;
        Ok(req)
    }
}

impl std::fmt::Debug for Request {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Request")
            .field("consent", &self.consent)
            .field("protocol", &self.protocol)
            .field("port", &self.port)
            .field("key", &"redacted")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("fps", &self.fps)
            .field("bitrate_kbps", &self.bitrate_kbps)
            .field("force_rehearsal", &self.force_rehearsal)
            .field("pattern", &self.pattern)
            .finish()
    }
}

pub fn vet_endpoint(url: &str) -> Result<Endpoint, Reject> {
    let url = url.trim();
    if url.len() > 300
        || !url.is_ascii()
        || url.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(Reject::BadEndpoint);
    }
    if url.contains('@') || url.contains('?') || url.contains('#') || url.contains('\\') {
        return Err(Reject::CredentialsInUrl);
    }
    let Some((scheme, rest)) = url.split_once("://") else {
        return Err(Reject::ProtocolDenied);
    };
    let protocol = match scheme {
        "rtmp" => Protocol::Rtmp,
        "rtmps" => Protocol::Rtmps,
        _ => return Err(Reject::ProtocolDenied),
    };
    let Some((authority, path)) = rest.split_once('/') else {
        return Err(Reject::BadEndpoint);
    };
    if authority.is_empty() || path.is_empty() || path.contains("//") {
        return Err(Reject::BadEndpoint);
    }
    let (host, port) = split_host_port(authority, protocol)?;
    if host != "127.0.0.1" {
        return Err(Reject::NotLoopback);
    }
    if !valid_app(path) {
        return Err(Reject::BadEndpoint);
    }
    Ok(Endpoint {
        protocol,
        port,
        app: path.to_string(),
    })
}

fn split_host_port(authority: &str, protocol: Protocol) -> Result<(&str, u16), Reject> {
    if authority.contains('[') || authority.matches(':').count() > 1 {
        return Err(Reject::NotLoopback);
    }
    let (host, port) = if let Some((host, port)) = authority.rsplit_once(':') {
        if host.is_empty() || port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
            return Err(Reject::BadEndpoint);
        }
        let port: u16 = port.parse().map_err(|_| Reject::BadEndpoint)?;
        if port == 0 {
            return Err(Reject::BadEndpoint);
        }
        (host, port)
    } else {
        let port = match protocol {
            Protocol::Rtmp => 1935,
            Protocol::Rtmps => 443,
        };
        (authority, port)
    };
    if host.contains(':') {
        return Err(Reject::NotLoopback);
    }
    Ok((host, port))
}

fn valid_app(path: &str) -> bool {
    if path.len() > 160 || path.starts_with('/') || path.ends_with('/') {
        return false;
    }
    path.split('/').all(|seg| {
        !seg.is_empty()
            && seg != "."
            && seg != ".."
            && seg.len() <= 64
            && seg
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'~' | b'-'))
    })
}

/// What a publisher accepts as a stream key.
pub fn valid_key(key: &str) -> bool {
    // Shorter secrets are not redacted by filter_ffmpeg_text, so reject them.
    (4..=128).contains(&key.len()) && key.bytes().all(|b| (0x21..=0x7e).contains(&b))
}

fn valid_geometry(w: u32, h: u32, fps: u32, kbps: u32) -> bool {
    (160..=1920).contains(&w)
        && (90..=1080).contains(&h)
        && w.is_multiple_of(2)
        && h.is_multiple_of(2)
        && (1..=60).contains(&fps)
        && (100..=20_000).contains(&kbps)
        && w.checked_mul(h).and_then(|px| px.checked_mul(3)).is_some()
}

pub fn backoff_delay(attempt: u32, floor: Duration) -> Duration {
    let shift = attempt.min(4);
    let ms = floor.as_millis().saturating_mul(1u128 << shift);
    Duration::from_millis(u64::try_from(ms.min(4_000)).unwrap_or(4_000))
}

/// Drop legacy stream credentials from a settings document. The key never
/// returns in the cleaned text.
pub fn scrub_legacy_stream_secrets(raw: &str) -> String {
    let mentions_rtmp = raw.to_ascii_lowercase().contains("rtmp");
    // Behind the byte order mark of some Windows editors it is still JSON.
    let Ok(mut value) = serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}')) else {
        return scrub_loose(raw);
    };
    // A clean profile must survive a demo, upgrade or rollback byte for byte.
    if !scrub_value(&mut value, mentions_rtmp) {
        return raw.to_owned();
    }
    serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{}".into()) + "\n"
}

pub fn scrub_settings_file(path: &Path) -> io::Result<bool> {
    let raw = std::fs::read_to_string(path)?;
    let clean = scrub_legacy_stream_secrets(&raw);
    if clean == raw {
        return Ok(false);
    }
    crate::cred::atomic_write_text(path, &clean)?;
    Ok(true)
}

/// `***` stands for each line that goes: a blank file would read as a new one,
/// and nobody would be told that the settings were lost.
fn scrub_loose(raw: &str) -> String {
    let mut out = String::new();
    for line in raw.lines() {
        let lower = line.to_ascii_lowercase();
        let secret = ["key=", "rtmp://", "rtmps://"]
            .iter()
            .any(|mark| lower.contains(mark))
            || lower.split('"').any(secret_field);
        out.push_str(if secret { "***" } else { line });
        out.push('\n');
    }
    out
}

fn streamish_key(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    [
        "stream", "rtmp", "ingest", "publish", "server", "endpoint", "url",
    ]
    .iter()
    .any(|part| key.contains(part))
}

fn secret_field(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    matches!(
        key.as_str(),
        "stream_key"
            | "rtmp_key"
            | "ingest_key"
            | "publish_key"
            | "stream_secret"
            | "playpath"
            | "secret"
            | "token"
    )
}

fn scrub_value(value: &mut Value, mentions_rtmp: bool) -> bool {
    let mut changed = false;
    match value {
        Value::Object(map) => {
            let related = mentions_rtmp || map.keys().any(|k| streamish_key(k));
            let original_len = map.len();
            map.retain(|k, _| !(secret_field(k) || related && k.eq_ignore_ascii_case("key")));
            changed = map.len() != original_len;
            for child in map.values_mut() {
                changed |= scrub_value(child, related);
            }
        }
        Value::Array(items) => {
            for item in items {
                changed |= scrub_value(item, mentions_rtmp);
            }
        }
        Value::String(text) if is_stream_destination(text) => {
            text.clear();
            changed = true;
        }
        _ => {}
    }
    changed
}

fn is_stream_destination(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let streaming = [
        "rtmp://",
        "rtmps://",
        "rtmpt://",
        "rtmpe://",
        "rtmpte://",
        "srt://",
        "whip://",
        "udp://",
        "file://",
    ]
    .iter()
    .any(|scheme| lower.contains(scheme));
    streaming || (lower.contains("://") && (text.contains('@') || lower.contains("key=")))
}

pub fn filter_ffmpeg_text(text: &str, secret: &str) -> String {
    let mut out = redact_urls(text);
    out = redact_assignments(&out);
    if secret.len() >= 4 {
        out = out.replace(secret, "***");
    }
    out
}

fn redact_urls(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < bytes.len() {
        if let Some(scheme_at) = find_scheme(text, i) {
            out.push_str(&text[i..scheme_at]);
            let token_end = text[scheme_at..]
                .find(|c: char| {
                    c.is_whitespace() || matches!(c, '"' | '\'' | ')' | ']' | ',' | ';')
                })
                .map(|n| scheme_at + n)
                .unwrap_or(text.len());
            out.push_str("***");
            i = token_end;
            continue;
        }
        let ch = text[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn find_scheme(text: &str, from: usize) -> Option<usize> {
    const SCHEMES: [&str; 10] = [
        "rtmpte://",
        "rtmpts://",
        "rtmps://",
        "rtmpe://",
        "rtmpt://",
        "rtmp://",
        "srt://",
        "whip://",
        "udp://",
        "file://",
    ];
    let rest = &text[from..];
    SCHEMES
        .iter()
        .filter_map(|scheme| {
            rest.find(scheme).and_then(|at| {
                let abs = from + at;
                (abs == 0 || !text.as_bytes()[abs - 1].is_ascii_alphanumeric()).then_some(abs)
            })
        })
        .min()
}

fn redact_assignments(text: &str) -> String {
    const KEYS: [&str; 8] = [
        "stream_key",
        "playpath",
        "password",
        "secret",
        "token",
        "pass",
        "pwd",
        "key",
    ];
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < bytes.len() {
        let matched = KEYS.iter().find_map(|key| {
            let kb = key.as_bytes();
            if bytes.len() - i >= kb.len()
                && bytes[i..i + kb.len()].eq_ignore_ascii_case(kb)
                && (i == 0 || !is_name(bytes[i - 1]))
                && (i + kb.len() == bytes.len() || !is_name(bytes[i + kb.len()]))
            {
                Some(kb.len())
            } else {
                None
            }
        });
        if let Some(len) = matched {
            let mut j = i + len;
            while j < bytes.len() && bytes[j] == b' ' {
                j += 1;
            }
            if j < bytes.len() && matches!(bytes[j], b'=' | b':') {
                out.push_str(&text[i..=j]);
                j += 1;
                while j < bytes.len() && bytes[j] == b' ' {
                    out.push(' ');
                    j += 1;
                }
                while j < bytes.len()
                    && !bytes[j].is_ascii_whitespace()
                    && !matches!(bytes[j], b',' | b';' | b')' | b']' | b'}')
                {
                    j += 1;
                }
                out.push_str("***");
                i = j;
                continue;
            }
        }
        let ch = text[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn is_name(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

pub(crate) fn encoder_candidates() -> &'static [&'static str] {
    if cfg!(target_os = "macos") {
        &["h264_videotoolbox", "libx264", "hevc_videotoolbox"]
    } else if cfg!(target_os = "windows") {
        &["h264_amf", "libx264", "hevc_amf"]
    } else {
        &["libx264"]
    }
}

fn cli_encode_args(encoder: &str, w: u32, h: u32, fps: u32, kbps: u32) -> Vec<String> {
    let mut args = vec![
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-nostdin".into(),
        "-f".into(),
        "rawvideo".into(),
        "-pix_fmt".into(),
        "rgb24".into(),
        "-s".into(),
        format!("{w}x{h}"),
        // `-framerate`, not `-r`: as an input option `-r` discards the timestamps.
        "-framerate".into(),
        fps.to_string(),
        // Timestamps follow the wall clock, so frames the app skipped leave a
        // gap instead of making the stream play fast.
        "-use_wallclock_as_timestamps".into(),
        "1".into(),
        "-i".into(),
        "pipe:0".into(),
        "-an".into(),
        "-fps_mode".into(),
        "vfr".into(),
        "-c:v".into(),
        encoder.into(),
    ];
    if encoder.contains("libx264") {
        args.extend([
            "-preset".into(),
            "veryfast".into(),
            "-tune".into(),
            "zerolatency".into(),
        ]);
    } else if encoder.contains("videotoolbox") {
        args.extend([
            "-allow_sw".into(),
            "1".into(),
            "-realtime".into(),
            "1".into(),
        ]);
    } else if encoder.contains("amf") {
        args.extend(["-usage".into(), "ultralowlatency".into()]);
    }
    args.extend([
        "-g".into(),
        fps.to_string(),
        "-b:v".into(),
        format!("{kbps}k"),
        "-f".into(),
        "flv".into(),
        "-flvflags".into(),
        "no_duration_filesize".into(),
        "pipe:1".into(),
    ]);
    args
}

struct Secret(String);

impl Secret {
    fn new(value: String) -> Self {
        Self(value)
    }

    fn expose(&self) -> &str {
        &self.0
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        zero(&mut self.0);
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret")
    }
}

fn zero(text: &mut String) {
    let mut bytes = std::mem::take(text).into_bytes();
    bytes.fill(0);
}

struct Status {
    phase: Phase,
    reason: &'static str,
    engine: Engine,
    encoder: &'static str,
}

struct Shared {
    status: Mutex<Status>,
    metrics: Mutex<Metrics>,
    queue: Mutex<VecDeque<Frame>>,
    socket: Mutex<Option<TcpStream>>,
    stop: AtomicBool,
    dropped: AtomicU64,
    dropped_invalid: AtomicU64,
    last_drop: AtomicU8,
}

/// A frame as the app produced it; the encoder thread fits it to the job size.
struct Frame {
    width: u32,
    height: u32,
    rgb: Vec<u8>,
}

impl Shared {
    fn note_drop(&self, reason: u8) {
        self.dropped.fetch_add(1, Ordering::Relaxed);
        if reason == DROP_INVALID {
            self.dropped_invalid.fetch_add(1, Ordering::Relaxed);
        }
        self.last_drop.store(reason, Ordering::Relaxed);
    }
}

pub struct Handle {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Handle {
    pub fn start(mut req: Request) -> Result<Self, Reject> {
        if !req.consent {
            zero(&mut req.key);
            return Err(Reject::NeedsConsent);
        }
        if let Err(err) = validate(&req) {
            zero(&mut req.key);
            return Err(err);
        }
        if req.protocol != Protocol::Rtmp {
            zero(&mut req.key);
            return Err(Reject::RtmpsDisabled);
        }
        let width = req.width;
        let height = req.height;
        let job = Job {
            port: req.port,
            app: std::mem::take(&mut req.app),
            secret: Secret::new(std::mem::take(&mut req.key)),
            width,
            height,
            fps: req.fps,
            bitrate_kbps: req.bitrate_kbps,
            max_retries: req.max_retries.min(8),
            backoff: Duration::from_millis(req.backoff.as_millis().clamp(10, 4_000) as u64),
            force_rehearsal: req.force_rehearsal,
            pattern: req.pattern,
        };
        let shared = Arc::new(Shared {
            status: Mutex::new(Status {
                phase: Phase::Preparing,
                reason: "",
                engine: Engine::Rehearsal,
                encoder: "pending",
            }),
            metrics: Mutex::new(Metrics::default()),
            queue: Mutex::new(VecDeque::new()),
            socket: Mutex::new(None),
            stop: AtomicBool::new(false),
            dropped: AtomicU64::new(0),
            dropped_invalid: AtomicU64::new(0),
            last_drop: AtomicU8::new(0),
        });
        let worker = Arc::clone(&shared);
        let thread = thread::Builder::new()
            .name("cometa-emit".into())
            .spawn(move || {
                let _ = std::panic::catch_unwind(AssertUnwindSafe(|| run_job(job, worker)));
            })
            .map_err(|_| Reject::BadEndpoint)?;
        Ok(Self {
            shared,
            thread: Some(thread),
        })
    }

    pub fn push_rgb(&self, rgb: &[u8], width: u32, height: u32) {
        if self.shared.stop.load(Ordering::Relaxed) {
            return;
        }
        let valid = (2..=MAX_SIDE).contains(&width)
            && (2..=MAX_SIDE).contains(&height)
            && rgb.len() == width as usize * height as usize * 3;
        if !valid {
            self.shared.note_drop(DROP_INVALID);
            return;
        }
        let frame = Frame {
            width,
            height,
            rgb: rgb.to_vec(),
        };
        let Some(mut queue) = try_lock(&self.shared.queue) else {
            self.shared.note_drop(DROP_BUSY);
            return;
        };
        if enqueue(&mut queue, QUEUE_CAP, frame) {
            self.shared.note_drop(DROP_FULL);
        }
    }

    pub fn phase(&self) -> Phase {
        lock(&self.shared.status).phase
    }

    pub fn reason(&self) -> &'static str {
        lock(&self.shared.status).reason
    }

    pub fn engine(&self) -> Engine {
        lock(&self.shared.status).engine
    }

    pub fn encoder(&self) -> &'static str {
        lock(&self.shared.status).encoder
    }

    pub fn metrics(&self) -> Metrics {
        let depth = lock(&self.shared.queue).len() as u32;
        let mut metrics = *lock(&self.shared.metrics);
        metrics.queue_depth = depth;
        metrics.dropped = self.shared.dropped.load(Ordering::Relaxed);
        metrics.dropped_invalid = self.shared.dropped_invalid.load(Ordering::Relaxed);
        metrics.drop_reason =
            DROP_REASONS[usize::from(self.shared.last_drop.load(Ordering::Relaxed))
                .min(DROP_REASONS.len() - 1)];
        metrics
    }

    pub fn cancel(&self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(tcp) = lock(&self.shared.socket).as_ref() {
            let _ = tcp.shutdown(Shutdown::Both);
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        self.cancel();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl std::fmt::Debug for Handle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let status = lock(&self.shared.status);
        f.debug_struct("Handle")
            .field("phase", &status.phase)
            .field("reason", &status.reason)
            .field("engine", &status.engine)
            .field("encoder", &status.encoder)
            .finish()
    }
}

fn validate(req: &Request) -> Result<(), Reject> {
    if req.port == 0 || !valid_app(&req.app) || !valid_key(&req.key) {
        return Err(Reject::BadEndpoint);
    }
    if !valid_geometry(req.width, req.height, req.fps, req.bitrate_kbps) {
        return Err(Reject::BadEndpoint);
    }
    Ok(())
}

fn enqueue<T>(queue: &mut VecDeque<T>, cap: usize, frame: T) -> bool {
    let mut dropped = false;
    if queue.len() >= cap {
        queue.pop_front();
        dropped = true;
    }
    queue.push_back(frame);
    dropped
}

fn try_lock<T>(mutex: &Mutex<T>) -> Option<MutexGuard<'_, T>> {
    match mutex.try_lock() {
        Ok(guard) => Some(guard),
        Err(TryLockError::WouldBlock) => None,
        Err(TryLockError::Poisoned(err)) => Some(err.into_inner()),
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    crate::sync::lock(mutex)
}

struct Job {
    port: u16,
    app: String,
    secret: Secret,
    width: u32,
    height: u32,
    fps: u32,
    bitrate_kbps: u32,
    max_retries: u32,
    backoff: Duration,
    force_rehearsal: bool,
    pattern: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Backend {
    Library,
    Cli,
}

#[derive(Debug)]
enum Fail {
    Connect,
    Publish,
    Cut,
    Cancelled,
    Encoder,
}

struct Finish<'a> {
    shared: &'a Shared,
}

impl Drop for Finish<'_> {
    fn drop(&mut self) {
        let mut status = lock(&self.shared.status);
        if matches!(status.phase, Phase::Error | Phase::Finished) {
            return;
        }
        if self.shared.stop.load(Ordering::Relaxed) {
            status.phase = Phase::Finished;
            status.reason = "";
        } else {
            status.phase = Phase::Error;
            if status.reason.is_empty() {
                status.reason = "internal";
            }
        }
    }
}

fn run_job(job: Job, shared: Arc<Shared>) {
    let _finish = Finish { shared: &shared };
    log_phase("phase=preparing");
    if job.force_rehearsal {
        rehearse(&job, &shared);
        return;
    }
    let mut backend = if library_ready() {
        Some(Backend::Library)
    } else if cli_ready() {
        Some(Backend::Cli)
    } else {
        None
    };
    if backend.is_none() {
        log_phase("phase=rehearsal reason=no_encoder");
        rehearse(&job, &shared);
        return;
    }
    let mut attempt = 0u32;
    loop {
        if shared.stop.load(Ordering::Relaxed) {
            return;
        }
        set_status(
            &shared,
            Phase::Preparing,
            "",
            engine_of(backend.unwrap_or(Backend::Cli)),
            "pending",
        );
        let result = match backend {
            Some(Backend::Library) => run_library(&job, &shared),
            Some(Backend::Cli) => run_cli(&job, &shared),
            None => Err(Fail::Encoder),
        };
        match result {
            Ok(()) | Err(Fail::Cancelled) => return,
            Err(Fail::Encoder) => {
                if backend == Some(Backend::Library) && cli_ready() {
                    log_phase("engine_fallback reason=library_open");
                    backend = Some(Backend::Cli);
                    continue;
                }
                log_phase("phase=rehearsal reason=encoder_unavailable");
                rehearse(&job, &shared);
                return;
            }
            Err(_) => {
                set_status(
                    &shared,
                    Phase::Cut,
                    "",
                    engine_of(backend.unwrap_or(Backend::Cli)),
                    "pending",
                );
                log_phase("phase=cut");
                if shared.stop.load(Ordering::Relaxed) {
                    return;
                }
                if attempt >= job.max_retries {
                    let encoder = lock(&shared.status).encoder;
                    set_status(
                        &shared,
                        Phase::Error,
                        "connect_failed",
                        engine_of(backend.unwrap_or(Backend::Cli)),
                        encoder,
                    );
                    log_phase("phase=error reason=connect_failed");
                    return;
                }
                attempt += 1;
                lock(&shared.metrics).retries = attempt;
                let encoder = lock(&shared.status).encoder;
                set_status(
                    &shared,
                    Phase::Retrying,
                    "",
                    engine_of(backend.unwrap_or(Backend::Cli)),
                    encoder,
                );
                log_phase(&format!("phase=retrying attempt={attempt}"));
                if !sleep_backoff(&shared, attempt, job.backoff) {
                    return;
                }
            }
        }
    }
}

fn engine_of(backend: Backend) -> Engine {
    match backend {
        Backend::Library => Engine::Library,
        Backend::Cli => Engine::Cli,
    }
}

fn set_status(
    shared: &Shared,
    phase: Phase,
    reason: &'static str,
    engine: Engine,
    encoder: &'static str,
) {
    let mut status = lock(&shared.status);
    status.phase = phase;
    status.reason = reason;
    status.engine = engine;
    if encoder != "pending" || status.encoder == "pending" {
        status.encoder = encoder;
    }
}

fn log_phase(msg: &str) {
    crate::logbuf::info("emit", msg);
}

fn rehearse(job: &Job, shared: &Shared) {
    set_status(shared, Phase::Emitting, "", Engine::Rehearsal, "rehearsal");
    log_phase("phase=emitting engine=rehearsal");
    let mut scratch = Vec::new();
    let mut index = 0u64;
    let mut next_at = Instant::now();
    while !shared.stop.load(Ordering::Relaxed) {
        if next_frame(job, shared, &mut scratch, &mut index, &mut next_at).is_none() {
            thread::sleep(Duration::from_millis(10));
        }
    }
    set_status(shared, Phase::Finished, "", Engine::Rehearsal, "rehearsal");
    log_phase("phase=finished");
}

fn sleep_backoff(shared: &Shared, attempt: u32, floor: Duration) -> bool {
    let total = backoff_delay(attempt.saturating_sub(1), floor);
    let start = Instant::now();
    while start.elapsed() < total {
        if shared.stop.load(Ordering::Relaxed) {
            return false;
        }
        let left = total.saturating_sub(start.elapsed());
        thread::sleep(left.min(Duration::from_millis(20)));
    }
    !shared.stop.load(Ordering::Relaxed)
}

fn next_frame(
    job: &Job,
    shared: &Shared,
    scratch: &mut Vec<u8>,
    index: &mut u64,
    next_at: &mut Instant,
) -> Option<Vec<u8>> {
    // Pop first: the lock must not be held while the frame is scaled.
    let queued = lock(&shared.queue).pop_front();
    if let Some(frame) = queued {
        return Some(fit_frame(frame, job.width, job.height));
    }
    if !job.pattern || Instant::now() < *next_at {
        return None;
    }
    let step = Duration::from_millis((1000 / u64::from(job.fps.max(1))).max(1));
    *next_at += step;
    let bytes = job.width as usize * job.height as usize * 3;
    if scratch.len() != bytes {
        scratch.resize(bytes, 0);
    }
    paint_bars(scratch, job.width, job.height, *index);
    *index += 1;
    Some(scratch.clone())
}

/// Fit a frame of any size into `w`x`h` keeping its aspect ratio: bilinear
/// scale, black bars where the shapes differ. Runs on the encoder thread.
fn fit_frame(frame: Frame, w: u32, h: u32) -> Vec<u8> {
    if (frame.width, frame.height) == (w, h) {
        return frame.rgb;
    }
    let (fw, fh, w, h) = (
        frame.width as usize,
        frame.height as usize,
        w as usize,
        h as usize,
    );
    let (dw, dh) = if fw * h <= fh * w {
        ((fw * h + fh / 2) / fh, h)
    } else {
        (w, (fh * w + fw / 2) / fw)
    };
    let (dw, dh) = (dw.clamp(1, w), dh.clamp(1, h));
    let (x0, y0) = ((w - dw) / 2, (h - dh) / 2);
    // (first index, second index, 8-bit weight of the second) for a destination pixel.
    let taps = |n: usize, src: usize, dst: usize| -> Vec<(usize, usize, u32)> {
        (0..dst)
            .map(|i| {
                let pos = ((i as f64 + 0.5) * src as f64 / dst as f64 - 0.5).max(0.0);
                let a = (pos as usize).min(src - 1);
                (
                    a * n,
                    (a + 1).min(src - 1) * n,
                    ((pos - a as f64) * 256.0) as u32,
                )
            })
            .collect()
    };
    let xs = taps(3, fw, dw);
    let mut out = vec![0u8; w * h * 3];
    for (y, (ra, rb, fy)) in taps(fw * 3, fh, dh).into_iter().enumerate() {
        let (top, bottom) = (&frame.rgb[ra..ra + fw * 3], &frame.rgb[rb..rb + fw * 3]);
        let row = &mut out[((y0 + y) * w + x0) * 3..][..dw * 3];
        for (x, &(a, b, fx)) in xs.iter().enumerate() {
            for c in 0..3 {
                let t = u32::from(top[a + c]) * (256 - fx) + u32::from(top[b + c]) * fx;
                let u = u32::from(bottom[a + c]) * (256 - fx) + u32::from(bottom[b + c]) * fx;
                row[x * 3 + c] = ((t * (256 - fy) + u * fy + 32768) >> 16) as u8;
            }
        }
    }
    out
}

/// Presentation time of the next encoded frame: the wall clock since the
/// session started, never repeating or going back, so gaps stay gaps.
#[cfg(any(feature = "ffmpeg", test))]
fn next_pts(last: &mut i64, elapsed: Duration) -> i64 {
    *last = (elapsed.as_millis() as i64).max(*last + 1);
    *last
}

fn paint_bars(rgb: &mut [u8], width: u32, height: u32, index: u64) {
    let w = width as usize;
    let colors: [[u8; 3]; 8] = [
        [235, 128, 128],
        [210, 16, 146],
        [170, 166, 16],
        [145, 54, 34],
        [106, 202, 222],
        [81, 90, 240],
        [41, 240, 110],
        [16, 128, 128],
    ];
    let cursor = ((index as usize).saturating_mul(3)) % w.max(1);
    for y in 0..height as usize {
        for x in 0..w {
            let band = (x * 8 / w.max(1)).min(7);
            let mut px = colors[band];
            if (x..x.saturating_add(4)).contains(&cursor) {
                px = [235, 128, 128];
            }
            let i = (y * w + x) * 3;
            rgb[i..i + 3].copy_from_slice(&px);
        }
    }
}

fn library_ready() -> bool {
    #[cfg(feature = "ffmpeg")]
    {
        library_probe()
    }
    #[cfg(not(feature = "ffmpeg"))]
    {
        false
    }
}

fn cli_ready() -> bool {
    ffmpeg_bin()
        .and_then(|bin| cli_encoder_name(&bin).map(|_| bin))
        .is_some()
}

fn ffmpeg_bin() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("COMETA_FFMPEG") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }
    crate::proc::command("ffmpeg")
        .arg("-hide_banner")
        .arg("-version")
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|_| PathBuf::from("ffmpeg"))
}

fn cli_encoder_name(bin: &Path) -> Option<&'static str> {
    let out = crate::proc::command(bin)
        .args(["-hide_banner", "-encoders"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    encoder_candidates()
        .iter()
        .copied()
        .find(|name| text.contains(name))
}

fn run_library(job: &Job, shared: &Shared) -> Result<(), Fail> {
    #[cfg(feature = "ffmpeg")]
    {
        session_library(job, shared)
    }
    #[cfg(not(feature = "ffmpeg"))]
    {
        let _ = (job, shared);
        Err(Fail::Encoder)
    }
}

fn run_cli(job: &Job, shared: &Shared) -> Result<(), Fail> {
    let bin = ffmpeg_bin().ok_or(Fail::Encoder)?;
    let encoder = cli_encoder_name(&bin).ok_or(Fail::Encoder)?;
    let args = cli_encode_args(encoder, job.width, job.height, job.fps, job.bitrate_kbps);
    let mut child = spawn_ffmpeg(&bin, &args).map_err(|_| Fail::Encoder)?;
    let mut stdin = child.stdin.take().ok_or(Fail::Encoder)?;
    let stdout = child.stdout.take().ok_or(Fail::Encoder)?;
    let stderr = child.stderr.take().ok_or(Fail::Encoder)?;
    let (tx, rx) = std::sync::mpsc::sync_channel(64);
    set_status(shared, Phase::Preparing, "", Engine::Cli, encoder);
    let mut conn = dial_and_publish(job.port, &job.app, &job.secret, &shared.stop)?;
    remember_socket(shared, &conn.tcp);
    set_status(shared, Phase::Emitting, "", Engine::Cli, encoder);
    log_phase(&format!("phase=emitting engine={encoder}"));
    let started = Instant::now();
    let pump = thread::scope(|scope| {
        scope.spawn(|| filter_stderr(stderr, job.secret.expose()));
        scope.spawn(|| read_flv_stdout(stdout, tx));
        let result = pump_cli(job, shared, &mut conn, &mut stdin, &rx, started);
        let _ = child.kill();
        result
    });
    clear_socket(shared);
    pump
}

fn spawn_ffmpeg(bin: &Path, args: &[String]) -> io::Result<Child> {
    let mut cmd = crate::proc::command(bin);
    cmd.env_clear();
    if let Some(path) = std::env::var_os("PATH") {
        cmd.env("PATH", path);
    }
    cmd.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
}

fn filter_stderr(stderr: impl Read, secret: &str) {
    let mut reader = BufReader::new(stderr);
    let mut line = String::new();
    while reader.read_line(&mut line).unwrap_or(0) > 0 {
        let clean = filter_ffmpeg_text(&line, secret);
        if !secret.is_empty() && clean.contains(secret) {
            crate::logbuf::warn("emit", "ffmpeg_stderr note=redacted");
        } else if clean.chars().any(|c| !c.is_whitespace()) {
            let note: String = clean
                .chars()
                .filter(|c| *c != '\n' && *c != '\r')
                .take(160)
                .collect();
            crate::logbuf::warn("emit", &format!("ffmpeg_stderr note={note}"));
        }
        line.clear();
    }
}

fn read_flv_stdout(stdout: impl Read, tx: std::sync::mpsc::SyncSender<Tag>) {
    let mut parser = FlvParser::default();
    let mut reader = BufReader::new(stdout);
    let mut tmp = [0u8; 8192];
    loop {
        match reader.read(&mut tmp) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                for tag in parser.push(&tmp[..n]) {
                    match tx.try_send(tag) {
                        Ok(()) => {}
                        Err(std::sync::mpsc::TrySendError::Full(_)) => {
                            // Never block cancellation on a full tag queue.
                        }
                        Err(std::sync::mpsc::TrySendError::Disconnected(_)) => return,
                    }
                }
            }
        }
    }
}

fn pump_cli(
    job: &Job,
    shared: &Shared,
    conn: &mut Conn,
    stdin: &mut ChildStdin,
    tags: &std::sync::mpsc::Receiver<Tag>,
    started: Instant,
) -> Result<(), Fail> {
    let mut scratch = Vec::new();
    let mut index = 0u64;
    let mut next_at = Instant::now();
    loop {
        if shared.stop.load(Ordering::Relaxed) {
            return Err(Fail::Cancelled);
        }
        poll_conn(conn, &shared.stop)?;
        while let Ok(tag) = tags.try_recv() {
            send_tag(conn, &tag, &shared.stop)?;
            publish_metrics(shared, conn, started);
        }
        if let Some(frame) = next_frame(job, shared, &mut scratch, &mut index, &mut next_at) {
            stdin.write_all(&frame).map_err(|_| Fail::Cut)?;
        } else {
            thread::sleep(Duration::from_millis(5));
        }
    }
}

fn remember_socket(shared: &Shared, tcp: &TcpStream) {
    *lock(&shared.socket) = tcp.try_clone().ok();
}

fn clear_socket(shared: &Shared) {
    *lock(&shared.socket) = None;
}

fn publish_metrics(shared: &Shared, conn: &Conn, started: Instant) {
    let secs = started.elapsed().as_secs_f64().max(0.05);
    let mut metrics = lock(&shared.metrics);
    metrics.bytes_sent = conn.media_bytes;
    metrics.frames_sent = conn.media_frames;
    metrics.bitrate_bps = (conn.media_bytes as f64 * 8.0 / secs) as u64;
    metrics.fps = conn.media_frames as f32 / secs as f32;
}

#[derive(Clone)]
struct Tag {
    kind: u8,
    ts: u32,
    payload: Vec<u8>,
}

#[derive(Default)]
struct FlvParser {
    buf: Vec<u8>,
    header_skipped: bool,
}

impl FlvParser {
    fn push(&mut self, data: &[u8]) -> Vec<Tag> {
        self.buf.extend_from_slice(data);
        let mut out = Vec::new();
        if !self.header_skipped {
            if self.buf.len() < 13 {
                return out;
            }
            self.buf.drain(..13);
            self.header_skipped = true;
        }
        loop {
            if self.buf.len() < 11 {
                break;
            }
            let size = u24(&self.buf[1..4]) as usize;
            let total = 11 + size + 4;
            if self.buf.len() < total {
                break;
            }
            let ts = u24(&self.buf[4..7]) | (u32::from(self.buf[7]) << 24);
            let kind = self.buf[0];
            let payload = self.buf[11..11 + size].to_vec();
            self.buf.drain(..total);
            if kind == 9 || kind == 18 {
                out.push(Tag { kind, ts, payload });
            }
        }
        out
    }
}

fn u24(bytes: &[u8]) -> u32 {
    (u32::from(bytes[0]) << 16) | (u32::from(bytes[1]) << 8) | u32::from(bytes[2])
}

struct Message {
    type_id: u8,
    #[allow(dead_code)]
    stream_id: u32,
    #[allow(dead_code)]
    timestamp: u32,
    data: Vec<u8>,
}

#[derive(Default)]
struct InState {
    ts: u32,
    delta: u32,
    len: u32,
    type_id: u8,
    stream_id: u32,
    data: Vec<u8>,
    ext: bool,
    have_header: bool,
}

struct Conn {
    tcp: TcpStream,
    buf: Vec<u8>,
    chunk_in: usize,
    chunk_out: usize,
    states: HashMap<u32, InState>,
    media_bytes: u64,
    media_frames: u64,
    read_bytes: u64,
    acked: u64,
    window: u64,
}

enum ChunkRead {
    Msg(Message),
    Need,
    Partial,
}

fn dial_and_publish(
    port: u16,
    app: &str,
    secret: &Secret,
    stop: &AtomicBool,
) -> Result<Conn, Fail> {
    if stop.load(Ordering::Relaxed) {
        return Err(Fail::Cancelled);
    }
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let tcp =
        TcpStream::connect_timeout(&addr, Duration::from_millis(400)).map_err(|_| Fail::Connect)?;
    tcp.set_nodelay(true).map_err(|_| Fail::Connect)?;
    tcp.set_read_timeout(Some(Duration::from_millis(200)))
        .map_err(|_| Fail::Connect)?;
    tcp.set_write_timeout(Some(Duration::from_millis(400)))
        .map_err(|_| Fail::Connect)?;
    let mut conn = Conn {
        tcp,
        buf: Vec::new(),
        chunk_in: 128,
        chunk_out: 128,
        states: HashMap::new(),
        media_bytes: 0,
        media_frames: 0,
        read_bytes: 0,
        acked: 0,
        window: 0,
    };
    handshake(&mut conn, stop)?;
    let chunk = 4096u32.to_be_bytes();
    write_message(&mut conn, 2, 1, 0, 0, &chunk, stop)?;
    conn.chunk_out = CHUNK_OUT;
    let window = 2_500_000u32.to_be_bytes();
    write_message(&mut conn, 2, 5, 0, 0, &window, stop)?;
    write_message(&mut conn, 3, 20, 0, 0, &amf_connect(app, port), stop)?;
    let deadline = Instant::now() + Duration::from_secs(2);
    let _ = wait_result(&mut conn, 1.0, deadline, stop)?;
    write_message(&mut conn, 3, 20, 0, 0, &amf_create_stream(), stop)?;
    let id = wait_result(&mut conn, 2.0, deadline, stop)?;
    let stream_id = if id < 1.0 { 1 } else { id as u32 };
    write_message(
        &mut conn,
        4,
        20,
        stream_id,
        0,
        &amf_publish(secret.expose()),
        stop,
    )?;
    watch_publish(&mut conn, stop)?;
    conn.tcp
        .set_read_timeout(Some(Duration::from_millis(20)))
        .map_err(|_| Fail::Cut)?;
    let _ = stream_id;
    conn.states.insert(
        0,
        InState {
            stream_id,
            ..InState::default()
        },
    );
    // The publish stream id travels with the connection via a side field stored in states[0].
    Ok(conn)
}

fn publish_stream_id(conn: &Conn) -> u32 {
    conn.states
        .get(&0)
        .map(|s| s.stream_id)
        .filter(|id| *id > 0)
        .unwrap_or(1)
}

fn handshake(conn: &mut Conn, stop: &AtomicBool) -> Result<(), Fail> {
    let mut c1 = vec![0u8; 1536];
    let mut x = 0xA5A5_1234u32;
    for byte in &mut c1[8..] {
        x = x.wrapping_mul(1664525).wrapping_add(1013904223);
        *byte = (x >> 16) as u8;
    }
    let mut c0c1 = Vec::with_capacity(1537);
    c0c1.push(3);
    c0c1.extend_from_slice(&c1);
    write_all(&mut conn.tcp, &c0c1, stop)?;
    let deadline = Instant::now() + Duration::from_secs(2);
    read_at_least(conn, 1537, deadline, stop)?;
    if conn.buf[0] != 3 {
        return Err(Fail::Connect);
    }
    let s1 = conn.buf[1..1537].to_vec();
    conn.buf.drain(..1537);
    write_all(&mut conn.tcp, &s1, stop)?;
    read_at_least(conn, 1536, deadline, stop)?;
    conn.buf.drain(..1536);
    Ok(())
}

fn read_at_least(
    conn: &mut Conn,
    n: usize,
    deadline: Instant,
    stop: &AtomicBool,
) -> Result<(), Fail> {
    while conn.buf.len() < n {
        if stop.load(Ordering::Relaxed) {
            return Err(Fail::Cancelled);
        }
        if Instant::now() >= deadline {
            return Err(Fail::Connect);
        }
        pull_some(conn, stop)?;
    }
    Ok(())
}

fn pull_some(conn: &mut Conn, stop: &AtomicBool) -> Result<(), Fail> {
    if stop.load(Ordering::Relaxed) {
        return Err(Fail::Cancelled);
    }
    let mut tmp = [0u8; 8192];
    match conn.tcp.read(&mut tmp) {
        Ok(0) => Err(Fail::Cut),
        Ok(n) => {
            conn.buf.extend_from_slice(&tmp[..n]);
            conn.read_bytes += n as u64;
            Ok(())
        }
        Err(err) if err.kind() == io::ErrorKind::Interrupted => Ok(()),
        Err(err)
            if err.kind() == io::ErrorKind::WouldBlock || err.kind() == io::ErrorKind::TimedOut =>
        {
            Ok(())
        }
        Err(_) => Err(if stop.load(Ordering::Relaxed) {
            Fail::Cancelled
        } else {
            Fail::Cut
        }),
    }
}

fn wait_result(
    conn: &mut Conn,
    txn: f64,
    deadline: Instant,
    stop: &AtomicBool,
) -> Result<f64, Fail> {
    while Instant::now() < deadline {
        if stop.load(Ordering::Relaxed) {
            return Err(Fail::Cancelled);
        }
        match next_message(conn, stop)? {
            None => continue,
            Some(msg) => {
                handle_control(conn, &msg, stop)?;
                if msg.type_id == 20 || msg.type_id == 17 {
                    let data = amf_body(&msg);
                    if is_rejected(data) {
                        return Err(Fail::Publish);
                    }
                    if let Some(extra) = result_extra(data, txn) {
                        return Ok(extra);
                    }
                }
            }
        }
    }
    Err(Fail::Connect)
}

fn watch_publish(conn: &mut Conn, stop: &AtomicBool) -> Result<(), Fail> {
    let deadline = Instant::now() + Duration::from_millis(200);
    while Instant::now() < deadline {
        if stop.load(Ordering::Relaxed) {
            return Err(Fail::Cancelled);
        }
        match next_message(conn, stop)? {
            None => return Ok(()),
            Some(msg) => {
                handle_control(conn, &msg, stop)?;
                if (msg.type_id == 20 || msg.type_id == 17) && is_rejected(amf_body(&msg)) {
                    return Err(Fail::Publish);
                }
            }
        }
    }
    Ok(())
}

fn poll_conn(conn: &mut Conn, stop: &AtomicBool) -> Result<(), Fail> {
    match next_message(conn, stop)? {
        None => Ok(()),
        Some(msg) => {
            handle_control(conn, &msg, stop)?;
            if (msg.type_id == 20 || msg.type_id == 17) && is_rejected(amf_body(&msg)) {
                Err(Fail::Publish)
            } else {
                Ok(())
            }
        }
    }
}

fn amf_body(msg: &Message) -> &[u8] {
    if msg.type_id == 17 && msg.data.first() == Some(&0) {
        &msg.data[1..]
    } else {
        &msg.data
    }
}

fn next_message(conn: &mut Conn, stop: &AtomicBool) -> Result<Option<Message>, Fail> {
    loop {
        match try_chunk(conn)? {
            ChunkRead::Msg(msg) => return Ok(Some(msg)),
            ChunkRead::Partial => continue,
            ChunkRead::Need => {
                let before = conn.buf.len();
                pull_some(conn, stop)?;
                if conn.buf.len() == before {
                    return Ok(None);
                }
            }
        }
    }
}

fn try_chunk(conn: &mut Conn) -> Result<ChunkRead, Fail> {
    if conn.buf.is_empty() {
        return Ok(ChunkRead::Need);
    }
    let b0 = conn.buf[0];
    let fmt = b0 >> 6;
    let mut csid = u32::from(b0 & 0x3f);
    let mut header = 1usize;
    if csid == 0 {
        if conn.buf.len() < 2 {
            return Ok(ChunkRead::Need);
        }
        csid = u32::from(conn.buf[1]) + 64;
        header = 2;
    } else if csid == 1 {
        if conn.buf.len() < 3 {
            return Ok(ChunkRead::Need);
        }
        csid = u32::from(u16::from_be_bytes([conn.buf[1], conn.buf[2]])) + 64;
        header = 3;
    }
    let rest = match fmt {
        0 => 11,
        1 => 7,
        2 => 3,
        _ => 0,
    };
    if conn.buf.len() < header + rest {
        return Ok(ChunkRead::Need);
    }
    let prior = conn.states.get(&csid).map(|s| {
        (
            s.ts,
            s.delta,
            s.len,
            s.type_id,
            s.stream_id,
            s.data.len(),
            s.ext,
            s.have_header,
        )
    });
    let (
        mut ts,
        mut delta,
        mut len,
        mut type_id,
        mut stream_id,
        mut filled,
        mut ext,
        mut have_header,
    ) = prior.unwrap_or((0, 0, 0, 0, 0, 0, false, false));
    if fmt < 3 {
        // A new message header cancels any partial body left on this chunk stream.
        filled = 0;
    }
    if fmt < 3 {
        let ts3 = u24(&conn.buf[header..]);
        ext = ts3 == 0x00FF_FFFF;
        if fmt <= 1 {
            len = u24(&conn.buf[header + 3..]);
            type_id = conn.buf[header + 6];
        }
        if fmt == 0 {
            stream_id = u32::from_le_bytes(conn.buf[header + 7..header + 11].try_into().unwrap());
        }
        have_header = true;
        let stamp = if ext {
            if conn.buf.len() < header + rest + 4 {
                return Ok(ChunkRead::Need);
            }
            u32::from_be_bytes(
                conn.buf[header + rest..header + rest + 4]
                    .try_into()
                    .unwrap(),
            )
        } else {
            ts3
        };
        if fmt == 0 {
            ts = stamp;
            delta = stamp;
        } else {
            delta = stamp;
            ts = ts.wrapping_add(stamp);
        }
    } else if !have_header {
        return Err(Fail::Cut);
    } else if filled == 0 {
        ts = ts.wrapping_add(delta);
    }
    let mut cursor = header + rest + usize::from(ext && fmt < 3);
    if fmt == 3 && ext {
        if conn.buf.len() < cursor + 4 {
            return Ok(ChunkRead::Need);
        }
        cursor += 4;
    }
    if filled > len as usize {
        return Err(Fail::Cut);
    }
    let remain = len as usize - filled;
    let take = remain.min(conn.chunk_in);
    if conn.buf.len() < cursor + take {
        return Ok(ChunkRead::Need);
    }
    let mut state = conn.states.remove(&csid).unwrap_or_default();
    if fmt < 3 {
        state.data.clear();
    }
    state.ts = ts;
    state.delta = delta;
    state.len = len;
    state.type_id = type_id;
    state.stream_id = stream_id;
    state.ext = ext;
    state.have_header = have_header;
    state
        .data
        .extend_from_slice(&conn.buf[cursor..cursor + take]);
    conn.buf.drain(..cursor + take);
    let done = state.data.len() >= state.len as usize;
    let msg = if done {
        Some(Message {
            type_id: state.type_id,
            stream_id: state.stream_id,
            timestamp: state.ts,
            data: std::mem::take(&mut state.data),
        })
    } else {
        None
    };
    conn.states.insert(csid, state);
    if let Some(msg) = msg {
        Ok(ChunkRead::Msg(msg))
    } else {
        Ok(ChunkRead::Partial)
    }
}

fn handle_control(conn: &mut Conn, msg: &Message, stop: &AtomicBool) -> Result<(), Fail> {
    match msg.type_id {
        1 if msg.data.len() >= 4 => {
            let n = u32::from_be_bytes(msg.data[..4].try_into().unwrap());
            if (1..=0x0100_0000).contains(&n) {
                conn.chunk_in = n as usize;
            }
        }
        2 if msg.data.len() >= 4 => {
            let csid = u32::from_be_bytes(msg.data[..4].try_into().unwrap());
            conn.states.remove(&csid);
        }
        4 if msg.data.len() >= 6 && u16::from_be_bytes([msg.data[0], msg.data[1]]) == 6 => {
            let mut pong = [0u8; 6];
            pong[1] = 7;
            pong[2..6].copy_from_slice(&msg.data[2..6]);
            write_message(conn, 2, 4, 0, 0, &pong, stop)?;
        }
        5 if msg.data.len() >= 4 => {
            conn.window = u64::from(u32::from_be_bytes(msg.data[..4].try_into().unwrap()));
        }
        _ => {}
    }
    if conn.window > 0 && conn.read_bytes.saturating_sub(conn.acked) > conn.window / 2 {
        let seq = (conn.read_bytes as u32).to_be_bytes();
        write_message(conn, 2, 3, 0, 0, &seq, stop)?;
        conn.acked = conn.read_bytes;
    }
    Ok(())
}

fn send_tag(conn: &mut Conn, tag: &Tag, stop: &AtomicBool) -> Result<(), Fail> {
    let stream_id = publish_stream_id(conn);
    write_message(conn, 6, tag.kind, stream_id, tag.ts, &tag.payload, stop)?;
    if tag.kind == 9 {
        conn.media_bytes += tag.payload.len() as u64;
        conn.media_frames += 1;
    }
    Ok(())
}

fn write_message(
    conn: &mut Conn,
    csid: u8,
    type_id: u8,
    stream_id: u32,
    timestamp: u32,
    data: &[u8],
    stop: &AtomicBool,
) -> Result<(), Fail> {
    let extended = timestamp >= 0x00FF_FFFF;
    let ts_field = if extended { 0x00FF_FFFFu32 } else { timestamp };
    let mut header = Vec::with_capacity(16);
    header.push(csid & 0x3f);
    header.extend_from_slice(&ts_field.to_be_bytes()[1..]);
    let len = data.len() as u32;
    header.extend_from_slice(&len.to_be_bytes()[1..]);
    header.push(type_id);
    header.extend_from_slice(&stream_id.to_le_bytes());
    if extended {
        header.extend_from_slice(&timestamp.to_be_bytes());
    }
    write_all(&mut conn.tcp, &header, stop)?;
    let mut offset = 0;
    while offset < data.len() {
        if offset > 0 {
            let mut cont = vec![(3 << 6) | (csid & 0x3f)];
            if extended {
                cont.extend_from_slice(&timestamp.to_be_bytes());
            }
            write_all(&mut conn.tcp, &cont, stop)?;
        }
        let end = (offset + conn.chunk_out).min(data.len());
        write_all(&mut conn.tcp, &data[offset..end], stop)?;
        offset = end;
    }
    Ok(())
}

fn write_all(tcp: &mut TcpStream, data: &[u8], stop: &AtomicBool) -> Result<(), Fail> {
    if stop.load(Ordering::Relaxed) {
        return Err(Fail::Cancelled);
    }
    tcp.write_all(data).map_err(|_| {
        if stop.load(Ordering::Relaxed) {
            Fail::Cancelled
        } else {
            Fail::Cut
        }
    })
}

fn amf_string(text: &str, out: &mut Vec<u8>) {
    let bytes = text.as_bytes();
    out.push(0x02);
    out.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
    out.extend_from_slice(bytes);
}

fn amf_number(n: f64, out: &mut Vec<u8>) {
    out.push(0x00);
    out.extend_from_slice(&n.to_be_bytes());
}

fn amf_prop_str(out: &mut Vec<u8>, key: &str, value: &str) {
    let bytes = key.as_bytes();
    out.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
    out.extend_from_slice(bytes);
    amf_string(value, out);
}

fn amf_connect(app: &str, port: u16) -> Vec<u8> {
    let mut out = Vec::new();
    amf_string("connect", &mut out);
    amf_number(1.0, &mut out);
    out.push(0x03);
    amf_prop_str(&mut out, "app", app);
    let tc = format!("rtmp://127.0.0.1:{port}/{app}");
    amf_prop_str(&mut out, "tcUrl", &tc);
    amf_prop_str(&mut out, "type", "nonprivate");
    amf_prop_str(&mut out, "flashVer", "FMLE/3.0");
    out.extend_from_slice(&[0, 0, 0x09]);
    out
}

fn amf_create_stream() -> Vec<u8> {
    let mut out = Vec::new();
    amf_string("createStream", &mut out);
    amf_number(2.0, &mut out);
    out.push(0x05);
    out
}

fn amf_publish(key: &str) -> Vec<u8> {
    let mut out = Vec::new();
    amf_string("publish", &mut out);
    amf_number(0.0, &mut out);
    out.push(0x05);
    amf_string(key, &mut out);
    amf_string("live", &mut out);
    out
}

fn result_extra(data: &[u8], txn: f64) -> Option<f64> {
    let mut i = 0;
    let name = read_string(data, &mut i)?;
    if name != b"_result" {
        return None;
    }
    let got = read_number(data, &mut i)?;
    if (got - txn).abs() > 0.01 {
        return None;
    }
    let _ = skip_value(data, &mut i);
    if let Some(id) = read_number(data, &mut i) {
        return Some(id);
    }
    Some(0.0)
}

fn is_rejected(data: &[u8]) -> bool {
    const BAD: [&[u8]; 4] = [
        b"_error",
        b"NetConnection.Connect.Rejected",
        b"NetStream.Publish.BadName",
        b"NetStream.Publish.Failed",
    ];
    BAD.iter()
        .any(|needle| data.windows(needle.len()).any(|w| w == *needle))
}

fn read_string<'a>(data: &'a [u8], i: &mut usize) -> Option<&'a [u8]> {
    if data.get(*i) != Some(&0x02) || *i + 3 > data.len() {
        return None;
    }
    let n = u16::from_be_bytes([data[*i + 1], data[*i + 2]]) as usize;
    let start = *i + 3;
    let end = start.checked_add(n)?;
    if end > data.len() {
        return None;
    }
    *i = end;
    Some(&data[start..end])
}

fn read_number(data: &[u8], i: &mut usize) -> Option<f64> {
    if data.get(*i) != Some(&0x00) || *i + 9 > data.len() {
        return None;
    }
    let n = f64::from_be_bytes(data[*i + 1..*i + 9].try_into().ok()?);
    *i += 9;
    Some(n)
}

fn skip_value(data: &[u8], i: &mut usize) -> bool {
    if *i >= data.len() {
        return false;
    }
    match data[*i] {
        0x00 => {
            if *i + 9 > data.len() {
                return false;
            }
            *i += 9;
            true
        }
        0x01 => {
            if *i + 2 > data.len() {
                return false;
            }
            *i += 2;
            true
        }
        0x02 => {
            if *i + 3 > data.len() {
                return false;
            }
            let n = u16::from_be_bytes([data[*i + 1], data[*i + 2]]) as usize;
            *i += 3 + n;
            *i <= data.len()
        }
        0x05 | 0x06 => {
            *i += 1;
            true
        }
        0x03 => {
            *i += 1;
            skip_props(data, i)
        }
        0x08 => {
            if *i + 5 > data.len() {
                return false;
            }
            *i += 5;
            skip_props(data, i)
        }
        0x0A => {
            if *i + 5 > data.len() {
                return false;
            }
            let n = u32::from_be_bytes(data[*i + 1..*i + 5].try_into().unwrap_or([0; 4])) as usize;
            *i += 5;
            for _ in 0..n {
                if !skip_value(data, i) {
                    return false;
                }
            }
            true
        }
        0x0B => {
            if *i + 11 > data.len() {
                return false;
            }
            *i += 11;
            true
        }
        0x0C => {
            if *i + 5 > data.len() {
                return false;
            }
            let n = u32::from_be_bytes(data[*i + 1..*i + 5].try_into().unwrap_or([0; 4])) as usize;
            *i += 5 + n;
            *i <= data.len()
        }
        _ => false,
    }
}

fn skip_props(data: &[u8], i: &mut usize) -> bool {
    loop {
        if *i + 3 > data.len() {
            return false;
        }
        if data[*i] == 0 && data[*i + 1] == 0 && data[*i + 2] == 0x09 {
            *i += 3;
            return true;
        }
        let n = u16::from_be_bytes([data[*i], data[*i + 1]]) as usize;
        *i += 2;
        if *i + n > data.len() {
            return false;
        }
        *i += n;
        if !skip_value(data, i) {
            return false;
        }
    }
}

#[cfg(feature = "ffmpeg")]
fn library_probe() -> bool {
    crate::decode::init_ffmpeg_public();
    encoder_candidates()
        .iter()
        .any(|name| ffmpeg_next::encoder::find_by_name(name).is_some())
}

#[cfg(feature = "ffmpeg")]
fn session_library(job: &Job, shared: &Shared) -> Result<(), Fail> {
    let _quiet = Quiet::new();
    let mut enc = open_library(job)?;
    let mut conn = dial_and_publish(job.port, &job.app, &job.secret, &shared.stop)?;
    remember_socket(shared, &conn.tcp);
    let mut mux = open_flv(&enc).map_err(|_| Fail::Encoder)?;
    let mut parser = FlvParser::default();
    set_status(shared, Phase::Emitting, "", Engine::Library, enc.name);
    log_phase(&format!("phase=emitting engine={}", enc.name));
    let started = Instant::now();
    let mut scratch = Vec::new();
    let mut index = 0u64;
    let mut next_at = Instant::now();
    let mut last_pts = -1i64;
    let failed = 'run: loop {
        if shared.stop.load(Ordering::Relaxed) {
            break Err(Fail::Cancelled);
        }
        if let Err(err) = poll_conn(&mut conn, &shared.stop) {
            break Err(err);
        }
        if let Some(frame) = next_frame(job, shared, &mut scratch, &mut index, &mut next_at) {
            let pts = next_pts(&mut last_pts, started.elapsed());
            if encode_frame(&mut enc, &mut mux, &frame, pts).is_err() {
                break Err(Fail::Encoder);
            }
            for tag in parser.push(&mux.drain()) {
                if let Err(err) = send_tag(&mut conn, &tag, &shared.stop) {
                    break 'run Err(err);
                }
                publish_metrics(shared, &conn, started);
            }
        } else {
            thread::sleep(Duration::from_millis(5));
        }
    };
    clear_socket(shared);
    failed
}

#[cfg(feature = "ffmpeg")]
struct Quiet {
    prev: ffmpeg_next::log::Level,
}

#[cfg(feature = "ffmpeg")]
impl Quiet {
    fn new() -> Self {
        let prev = ffmpeg_next::log::get_level().unwrap_or(ffmpeg_next::log::Level::Info);
        ffmpeg_next::log::set_level(ffmpeg_next::log::Level::Quiet);
        Self { prev }
    }
}

#[cfg(feature = "ffmpeg")]
impl Drop for Quiet {
    fn drop(&mut self) {
        ffmpeg_next::log::set_level(self.prev);
    }
}

#[cfg(feature = "ffmpeg")]
struct LibEnc {
    name: &'static str,
    video: ffmpeg_next::encoder::video::Encoder,
    convert: ffmpeg_next::software::scaling::Context,
    rgb: ffmpeg_next::frame::Video,
    yuv: ffmpeg_next::frame::Video,
}

#[cfg(feature = "ffmpeg")]
struct FlvMux {
    output: ffmpeg_next::format::context::Output,
    buf: SharedBuf,
}

/// Bytes the muxer wrote and nobody has taken yet. `take` hands them over and
/// forgets them, so memory stays bounded however long the stream runs.
#[cfg(feature = "ffmpeg")]
#[derive(Default)]
struct Spool {
    data: Vec<u8>,
    /// Stream offset of `data[0]`.
    base: u64,
    pos: u64,
}

#[cfg(feature = "ffmpeg")]
impl Spool {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let at =
            self.pos
                .checked_sub(self.base)
                .ok_or_else(|| io::Error::other("write before drained data"))? as usize;
        let end = at + bytes.len();
        if self.data.len() < end {
            self.data.resize(end, 0);
        }
        self.data[at..end].copy_from_slice(bytes);
        self.pos += bytes.len() as u64;
        Ok(bytes.len())
    }

    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let end = self.base + self.data.len() as u64;
        let pos = match to {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(d) => self.pos.checked_add_signed(d),
            SeekFrom::End(d) => end.checked_add_signed(d),
        }
        .ok_or_else(|| io::Error::other("bad seek"))?;
        self.pos = pos;
        Ok(pos)
    }

    fn take(&mut self) -> Vec<u8> {
        self.base += self.data.len() as u64;
        std::mem::take(&mut self.data)
    }
}

#[cfg(feature = "ffmpeg")]
#[derive(Clone)]
struct SharedBuf {
    inner: Arc<Mutex<Spool>>,
}

#[cfg(feature = "ffmpeg")]
impl Write for SharedBuf {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        lock(&self.inner).write(data)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(feature = "ffmpeg")]
impl Seek for SharedBuf {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        lock(&self.inner).seek(pos)
    }
}

#[cfg(feature = "ffmpeg")]
impl FlvMux {
    fn drain(&mut self) -> Vec<u8> {
        lock(&self.buf.inner).take()
    }
}

#[cfg(feature = "ffmpeg")]
fn open_library(job: &Job) -> Result<LibEnc, Fail> {
    crate::decode::init_ffmpeg_public();
    for name in encoder_candidates() {
        if ffmpeg_next::encoder::find_by_name(name).is_none() {
            continue;
        }
        if let Ok(enc) = open_named(name, job) {
            return Ok(enc);
        }
    }
    Err(Fail::Encoder)
}

#[cfg(feature = "ffmpeg")]
fn open_named(name: &'static str, job: &Job) -> Result<LibEnc, ffmpeg_next::Error> {
    use ffmpeg_next as ff;
    let codec = ff::encoder::find_by_name(name).ok_or(ff::Error::EncoderNotFound)?;
    let mut enc = ff::codec::context::Context::new_with_codec(codec)
        .encoder()
        .video()?;
    enc.set_width(job.width);
    enc.set_height(job.height);
    enc.set_format(ff::format::Pixel::YUV420P);
    enc.set_time_base((1, 1000));
    enc.set_frame_rate(Some((job.fps as i32, 1)));
    enc.set_max_b_frames(0);
    enc.set_gop(job.fps);
    enc.set_bit_rate(job.bitrate_kbps as usize * 1000);
    enc.set_flags(ff::codec::Flags::GLOBAL_HEADER);
    let mut opts = ff::Dictionary::new();
    if name.contains("libx264") {
        opts.set("preset", "veryfast");
        opts.set("tune", "zerolatency");
    } else if name.contains("videotoolbox") {
        opts.set("allow_sw", "1");
        opts.set("realtime", "1");
    } else if name.contains("amf") {
        opts.set("usage", "ultralowlatency");
    }
    let video = match enc.open_with(opts) {
        Ok(video) => video,
        Err(_) => {
            let codec = ff::encoder::find_by_name(name).ok_or(ff::Error::EncoderNotFound)?;
            let mut enc = ff::codec::context::Context::new_with_codec(codec)
                .encoder()
                .video()?;
            enc.set_width(job.width);
            enc.set_height(job.height);
            enc.set_format(ff::format::Pixel::YUV420P);
            enc.set_time_base((1, 1000));
            enc.set_frame_rate(Some((job.fps as i32, 1)));
            enc.set_max_b_frames(0);
            enc.set_gop(job.fps);
            enc.set_bit_rate(job.bitrate_kbps as usize * 1000);
            enc.set_flags(ff::codec::Flags::GLOBAL_HEADER);
            enc.open()?
        }
    };
    let src = ff::format::Pixel::RGB24;
    let dst = ff::format::Pixel::YUV420P;
    Ok(LibEnc {
        name,
        convert: ff::software::scaling::Context::get(
            src,
            job.width,
            job.height,
            dst,
            job.width,
            job.height,
            ff::software::scaling::Flags::FAST_BILINEAR,
        )?,
        rgb: ff::frame::Video::new(src, job.width, job.height),
        yuv: ff::frame::Video::new(dst, job.width, job.height),
        video,
    })
}

#[cfg(feature = "ffmpeg")]
fn open_flv(enc: &LibEnc) -> Result<FlvMux, ffmpeg_next::Error> {
    use ffmpeg_next as ff;
    let buf = SharedBuf {
        inner: Arc::new(Mutex::new(Spool::default())),
    };
    let io = ff::format::context::StreamIo::from_write_seek_with_capacity(buf.clone(), 4096)?;
    let mut output = ff::format::output_to_stream(io, None, Some("flv"))?;
    let codec_id = if enc.name.contains("hevc") || enc.name.contains("265") {
        ff::codec::Id::HEVC
    } else {
        ff::codec::Id::H264
    };
    let mut stream = output.add_stream(ff::encoder::find(codec_id))?;
    stream.set_time_base((1, 1000));
    stream.set_parameters(&enc.video);
    let mut opts = ff::Dictionary::new();
    opts.set("flvflags", "no_duration_filesize");
    output
        .write_header_with(opts)
        .map_err(|_| ff::Error::InvalidData)?;
    // SAFETY: `pb` is the AVIOContext owned by this output for its whole life.
    unsafe {
        let pb = (*output.as_mut_ptr()).pb;
        if !pb.is_null() {
            ff::ffi::avio_flush(pb);
        }
    }
    Ok(FlvMux { output, buf })
}

#[cfg(feature = "ffmpeg")]
fn encode_frame(enc: &mut LibEnc, mux: &mut FlvMux, rgb: &[u8], pts: i64) -> Result<(), ()> {
    use ffmpeg_next as ff;
    let row = enc.rgb.width() as usize * 3;
    let stride = enc.rgb.stride(0);
    if rgb.len() != row * enc.rgb.height() as usize {
        return Err(());
    }
    for (src, dst) in rgb
        .chunks_exact(row)
        .zip(enc.rgb.data_mut(0).chunks_mut(stride))
    {
        dst[..row].copy_from_slice(src);
    }
    enc.convert.run(&enc.rgb, &mut enc.yuv).map_err(|_| ())?;
    enc.yuv.set_pts(Some(pts));
    enc.video.send_frame(&enc.yuv).map_err(|_| ())?;
    let mut packet = ff::Packet::empty();
    loop {
        match enc.video.receive_packet(&mut packet) {
            Ok(()) => {
                packet.set_stream(0);
                if packet.duration() == 0 {
                    packet.set_duration(33);
                }
                let tb = mux
                    .output
                    .stream(0)
                    .map(|s| s.time_base())
                    .unwrap_or(ff::Rational::new(1, 1000));
                packet.rescale_ts((1, 1000), tb);
                packet.write_interleaved(&mut mux.output).map_err(|_| ())?;
            }
            Err(ff::Error::Eof)
            | Err(ff::Error::Other {
                errno: ff::error::EAGAIN,
            }) => break,
            Err(_) => return Err(()),
        }
    }
    // SAFETY: `pb` belongs to `mux.output` and is only flushed, never freed here.
    unsafe {
        let pb = (*mux.output.as_mut_ptr()).pb;
        if !pb.is_null() {
            ff::ffi::avio_flush(pb);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::ErrorKind;
    use std::net::TcpListener;
    use std::process::Command;
    use std::sync::Barrier;

    const SECRET: &str = "pilot-secret-value";

    #[test]
    fn endpoint_whitelist_accepts_only_loopback_rtmp() {
        let ok = vet_endpoint("rtmp://127.0.0.1/live").unwrap();
        assert_eq!(ok.protocol, Protocol::Rtmp);
        assert_eq!(ok.port, 1935);
        assert_eq!(ok.app, "live");
        assert_eq!(
            vet_endpoint("rtmp://127.0.0.1:1935/live/nested")
                .unwrap()
                .app,
            "live/nested"
        );
        assert_eq!(
            vet_endpoint("rtmps://127.0.0.1/live").unwrap().protocol,
            Protocol::Rtmps
        );
        for url in [
            "srt://127.0.0.1/live",
            "whip://127.0.0.1/live",
            "udp://127.0.0.1/live",
            "rtmpe://127.0.0.1/live",
            "rtmpt://127.0.0.1/live",
            "http://127.0.0.1/live",
            "file:///tmp/live",
        ] {
            assert_eq!(vet_endpoint(url), Err(Reject::ProtocolDenied), "{url}");
        }
        for url in [
            "rtmp://localhost/live",
            "rtmp://127.0.0.2/live",
            "rtmp://evil.example/live",
            "rtmp://[::1]/live",
            "rtmp://0.0.0.0/live",
        ] {
            assert_eq!(vet_endpoint(url), Err(Reject::NotLoopback), "{url}");
        }
        for url in [
            "rtmp://user:pilot-secret-value@127.0.0.1/live",
            "rtmp://127.0.0.1/live?key=pilot-secret-value",
            "rtmp://127.0.0.1/live#pilot-secret-value",
        ] {
            assert_eq!(vet_endpoint(url), Err(Reject::CredentialsInUrl), "{url}");
            assert!(!format!("{:?}", vet_endpoint(url)).contains(SECRET));
        }
        assert_eq!(vet_endpoint("rtmp://127.0.0.1"), Err(Reject::BadEndpoint));
        assert_eq!(vet_endpoint("rtmp://127.0.0.1/"), Err(Reject::BadEndpoint));
        assert_eq!(
            vet_endpoint("rtmp://127.0.0.1:0/live"),
            Err(Reject::BadEndpoint)
        );
    }

    #[test]
    fn request_debug_and_errors_omit_the_key() {
        let req = Request::loopback(1935, "live", SECRET, true);
        let text = format!("{req:?}");
        assert!(!text.contains(SECRET));
        assert!(text.contains("redacted"));
        let err = Request::try_url(
            "rtmps://user:pilot-secret-value@127.0.0.1/live",
            SECRET,
            true,
        );
        let err = err.unwrap_err();
        assert_eq!(err, Reject::CredentialsInUrl);
        assert!(!format!("{err:?}").contains(SECRET));
    }

    #[test]
    fn scrub_preserves_clean_profile_bytes_across_startups() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        for raw in [
            "{\"check_updates\":false,\"fast_render\":true}\n",
            "{ \"z\":1, \"a\":2 }\r\n",
            "{\"gain\":0.60}",
            "\u{feff}{\"gain\":0.60}\r\n",
        ] {
            std::fs::write(&path, raw).unwrap();
            assert!(!scrub_settings_file(&path).unwrap());
            assert_eq!(std::fs::read_to_string(&path).unwrap(), raw);
        }
        let raw = r#"{"targets":["rtmps://host/pilot-secret-value",{"stream_key":"pilot-secret-value"}]}"#;
        std::fs::write(&path, raw).unwrap();
        assert!(scrub_settings_file(&path).unwrap());
        assert!(!std::fs::read_to_string(&path).unwrap().contains(SECRET));
        assert!(!scrub_settings_file(&path).unwrap());
    }

    #[test]
    fn scrub_removes_legacy_stream_keys_from_settings() {
        let raw = r#"{
  "gain": 0.6,
  "stream_key": "pilot-secret-value",
  "stream_url": "rtmp://127.0.0.1/live?key=pilot-secret-value",
  "server": "rtmps://user:pilot-secret-value@evil.example/live",
  "nested": { "rtmp": true, "key": "pilot-secret-value" }
}
"#;
        let clean = scrub_legacy_stream_secrets(raw);
        assert!(!clean.contains(SECRET), "{clean}");
        assert!(clean.contains("0.6"));
        let loose = scrub_legacy_stream_secrets("note key=pilot-secret-value\nkeep\n");
        assert!(!loose.contains(SECRET));
        assert!(loose.contains("keep"));
        // Damaged and on one line, it must not end up blank, as a new file would.
        for raw in [
            r#"{"gain":0.6,"url":"rtmp://127.0.0.1/pilot-secret-value","#,
            r#"{"gain":0.6,"stream_key":"pilot-secret-value","#,
        ] {
            assert_eq!(scrub_legacy_stream_secrets(raw), "***\n", "{raw}");
        }
        let path = std::env::temp_dir().join(format!(
            "cometa-emit-scrub-{}-{}.json",
            std::process::id(),
            Instant::now().elapsed().as_nanos()
        ));
        std::fs::write(&path, raw).unwrap();
        scrub_settings_file(&path).unwrap();
        let stored = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(!stored.contains(SECRET));
    }

    #[test]
    fn ffmpeg_stderr_filter_drops_urls_and_the_key() {
        let raw = "failed rtmp://user:pilot-secret-value@127.0.0.1/live key=pilot-secret-value playpath: pilot-secret-value srt://127.0.0.1:9000";
        let clean = filter_ffmpeg_text(raw, SECRET);
        assert!(!clean.contains(SECRET), "{clean}");
        assert!(!clean.contains("rtmp://"));
        assert!(!clean.contains("srt://"));
        assert!(clean.contains("***"));
        // Non-ASCII stderr (accents, emoji) must neither panic nor corrupt UTF-8.
        let unicode = "error de conexión ✈ rtmp://x/y?key=pilot-secret-value salida";
        let clean = filter_ffmpeg_text(unicode, SECRET);
        assert!(
            clean.contains("conexión ✈") && clean.contains("salida"),
            "{clean}"
        );
        assert!(!clean.contains(SECRET) && !clean.contains("rtmp://"));
        let clean = filter_ffmpeg_text("contraseña=secreta ñandú", SECRET);
        assert!(clean.contains("ñandú"), "{clean}");
        // Nested stream objects inherit the RTMP context when scrubbing.
        let raw = r#"{"stream":{"key":"pilot-secret-value","url":"rtmp://x"}}"#;
        let clean = scrub_legacy_stream_secrets(raw);
        assert!(!clean.contains(SECRET), "{clean}");
    }

    #[test]
    fn cli_arguments_have_no_destination_or_key() {
        let args = cli_encode_args("libx264", 160, 90, 10, 400);
        let joined = args.join(" ");
        assert!(!joined.to_ascii_lowercase().contains("rtmp"));
        assert!(!joined.contains(SECRET));
        assert!(args.iter().any(|a| a == "pipe:0"));
        assert!(args.iter().any(|a| a == "pipe:1"));
        assert!(args.iter().any(|a| a == "-an"));
        let at = |flag: &str| args.iter().position(|a| a == flag).unwrap();
        assert!(at("-use_wallclock_as_timestamps") < at("pipe:0"));
        // As an input option `-r` discards the wall-clock timestamps.
        assert!(!args[..at("pipe:0")].iter().any(|a| a == "-r"));
        assert_eq!(args[at("-framerate") + 1], "10");
        assert_eq!(args[at("-fps_mode") + 1], "vfr");
    }

    #[test]
    fn backoff_is_bounded() {
        let floor = Duration::from_millis(200);
        assert_eq!(backoff_delay(0, floor), floor);
        assert_eq!(backoff_delay(1, floor), Duration::from_millis(400));
        assert_eq!(backoff_delay(10, floor), Duration::from_millis(3_200));
        assert_eq!(
            backoff_delay(10, Duration::from_millis(1_000)),
            Duration::from_millis(4_000)
        );
    }

    #[test]
    fn queue_drops_the_oldest_frame() {
        let mut q = VecDeque::new();
        assert!(!enqueue(&mut q, 2, vec![1]));
        assert!(!enqueue(&mut q, 2, vec![2]));
        assert!(enqueue(&mut q, 2, vec![3]));
        assert_eq!(q.len(), 2);
        assert_eq!(q.front().unwrap(), &vec![2]);
    }

    #[test]
    fn read_flv_stdout_drops_tags_instead_of_blocking_on_a_full_queue() {
        let mut raw = vec![b'F', b'L', b'V', 1, 1, 0, 0, 0, 9, 0, 0, 0, 0];
        for i in 0..200u32 {
            raw.push(9);
            raw.extend_from_slice(&[0, 0, 1, 0, 0, i as u8, 0, 0, 0, 0, 0, 0x17]);
            raw.extend_from_slice(&0u32.to_be_bytes());
        }
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            read_flv_stdout(std::io::Cursor::new(raw), tx);
            let _ = done_tx.send(());
        });
        assert!(
            done_rx.recv_timeout(Duration::from_secs(2)).is_ok(),
            "reader must not block on a full tag queue"
        );
        assert!(rx.try_recv().is_ok());
    }

    #[test]
    fn flv_parser_keeps_video_and_drops_audio() {
        let mut raw = vec![b'F', b'L', b'V', 1, 1, 0, 0, 0, 9, 0, 0, 0, 0];
        raw.push(9);
        raw.extend_from_slice(&[0, 0, 3, 0, 0, 40, 0, 0, 0, 0, 0x17, 0x00, 0x00]);
        raw.extend_from_slice(&14u32.to_be_bytes());
        raw.push(8);
        raw.extend_from_slice(&[0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0xAF]);
        raw.extend_from_slice(&15u32.to_be_bytes());
        let mut parser = FlvParser::default();
        assert!(parser.push(&raw[..10]).is_empty());
        let tags = parser.push(&raw[10..]);
        assert_eq!(tags.len(), 1);
        assert_eq!(tags[0].kind, 9);
        assert_eq!(tags[0].ts, 40);
        assert_eq!(tags[0].payload, vec![0x17, 0x00, 0x00]);
    }

    #[test]
    fn amf_result_skips_objects_and_reads_the_stream_id() {
        let mut body = Vec::new();
        amf_string("_result", &mut body);
        amf_number(2.0, &mut body);
        body.push(0x05);
        amf_number(1.0, &mut body);
        assert_eq!(result_extra(&body, 2.0), Some(1.0));
        let mut connect = Vec::new();
        amf_string("_result", &mut connect);
        amf_number(1.0, &mut connect);
        connect.push(0x03);
        amf_prop_str(&mut connect, "fmsVer", "FMS/3,0,0");
        connect.extend_from_slice(&[0, 0, 0x09]);
        assert_eq!(result_extra(&connect, 1.0), Some(0.0));
        assert!(!is_rejected(&connect));
        assert!(is_rejected(b"_error"));
    }

    #[test]
    fn push_does_not_block_while_the_queue_lock_is_held() {
        let mut req = Request::loopback(9, "live", SECRET, true);
        req.force_rehearsal = true;
        req.width = 160;
        req.height = 90;
        req.fps = 10;
        req.bitrate_kbps = 400;
        let handle = Handle::start(req).unwrap();
        let gate = Arc::new(Barrier::new(2));
        let shared = Arc::clone(&handle.shared);
        let started = Arc::clone(&gate);
        let holder = thread::spawn(move || {
            let _guard = lock(&shared.queue);
            started.wait();
            thread::sleep(Duration::from_millis(200));
        });
        gate.wait();
        let frame = vec![0u8; 160 * 90 * 3];
        let began = Instant::now();
        handle.push_rgb(&frame, 160, 90);
        assert!(began.elapsed() < Duration::from_millis(80));
        assert!(handle.metrics().dropped >= 1);
        holder.join().unwrap();
        assert!(!format!("{handle:?}").contains(SECRET));
        handle.cancel();
    }

    #[test]
    fn consent_and_rehearsal_open_no_socket() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let mut silent = Request::loopback(port, "live", SECRET, false);
        silent.width = 160;
        silent.height = 90;
        silent.fps = 10;
        silent.bitrate_kbps = 400;
        assert_eq!(Handle::start(silent).unwrap_err(), Reject::NeedsConsent);
        let mut rehearsal = Request::loopback(port, "live", SECRET, true);
        rehearsal.force_rehearsal = true;
        rehearsal.width = 160;
        rehearsal.height = 90;
        rehearsal.fps = 10;
        rehearsal.bitrate_kbps = 400;
        let handle = Handle::start(rehearsal).unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        while handle.phase() == Phase::Preparing && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(handle.phase(), Phase::Emitting);
        assert_eq!(handle.engine(), Engine::Rehearsal);
        thread::sleep(Duration::from_millis(150));
        match listener.accept() {
            Err(err) if err.kind() == ErrorKind::WouldBlock => {}
            other => panic!("rehearsal accepted a socket: {other:?}"),
        }
        handle.cancel();
        let deadline = Instant::now() + Duration::from_secs(2);
        while handle.phase() != Phase::Finished && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(handle.phase(), Phase::Finished);
        assert!(!format!("{handle:?}").contains(SECRET));
    }

    #[test]
    fn rtmps_is_refused_before_connect() {
        let mut req = Request::try_url("rtmps://127.0.0.1/live", SECRET, true).unwrap();
        req.width = 160;
        req.height = 90;
        req.fps = 10;
        req.bitrate_kbps = 400;
        assert_eq!(Handle::start(req).unwrap_err(), Reject::RtmpsDisabled);
    }

    #[test]
    fn refused_port_does_not_echo_the_key() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let secret = Secret::new(SECRET.into());
        let stop = AtomicBool::new(false);
        match dial_and_publish(port, "live", &secret, &stop) {
            Err(err) => {
                assert!(matches!(err, Fail::Connect));
                assert!(!format!("{err:?}").contains(SECRET));
            }
            Ok(_) => panic!("closed port connected"),
        }
    }

    #[test]
    fn publish_name_reaches_loopback_and_stays_out_of_debug() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&seen);
        let server = thread::spawn(move || {
            let (mut tcp, _) = listener.accept().unwrap();
            tcp.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            tcp.set_write_timeout(Some(Duration::from_secs(2))).unwrap();
            server_handshake(&mut tcp).unwrap();
            write_server_result(&mut tcp, 1.0, None).unwrap();
            write_server_result(&mut tcp, 2.0, Some(1.0)).unwrap();
            let mut buf = Vec::new();
            let mut tmp = [0u8; 2048];
            let deadline = Instant::now() + Duration::from_secs(2);
            while Instant::now() < deadline {
                match tcp.read(&mut tmp) {
                    Ok(0) => break,
                    Ok(n) => {
                        buf.extend_from_slice(&tmp[..n]);
                        if buf.windows(SECRET.len()).any(|w| w == SECRET.as_bytes()) {
                            flag.store(true, Ordering::Relaxed);
                            break;
                        }
                    }
                    Err(err)
                        if err.kind() == ErrorKind::WouldBlock
                            || err.kind() == ErrorKind::TimedOut => {}
                    Err(_) => break,
                }
            }
        });
        let secret = Secret::new(SECRET.into());
        let stop = AtomicBool::new(false);
        let conn = dial_and_publish(port, "live", &secret, &stop);
        let debug = format!("{secret:?}");
        drop(conn);
        server.join().unwrap();
        assert!(
            seen.load(Ordering::Relaxed),
            "loopback peer did not observe the publish"
        );
        assert_eq!(debug, "Secret");
        assert!(!debug.contains(SECRET));
    }

    fn server_handshake(tcp: &mut TcpStream) -> io::Result<()> {
        let mut c0c1 = [0u8; 1537];
        tcp.read_exact(&mut c0c1)?;
        if c0c1[0] != 3 {
            return Err(io::Error::other("handshake"));
        }
        let mut s1 = vec![0u8; 1536];
        s1[0] = 1;
        let mut out = Vec::with_capacity(1 + 1536 + 1536);
        out.push(3);
        out.extend_from_slice(&s1);
        out.extend_from_slice(&c0c1[1..]);
        tcp.write_all(&out)?;
        let mut c2 = [0u8; 1536];
        tcp.read_exact(&mut c2)?;
        Ok(())
    }

    fn write_server_result(tcp: &mut TcpStream, txn: f64, extra: Option<f64>) -> io::Result<()> {
        let mut body = Vec::new();
        amf_string("_result", &mut body);
        amf_number(txn, &mut body);
        body.push(0x05);
        if let Some(id) = extra {
            amf_number(id, &mut body);
        }
        let mut header = Vec::new();
        header.push(3u8);
        header.extend_from_slice(&0u32.to_be_bytes()[1..]);
        header.extend_from_slice(&(body.len() as u32).to_be_bytes()[1..]);
        header.push(20);
        header.extend_from_slice(&0u32.to_le_bytes());
        tcp.write_all(&header)?;
        tcp.write_all(&body)?;
        Ok(())
    }

    /// An ffmpeg RTMP listener on a free loopback port; None when it cannot run here.
    fn spawn_listener() -> Option<(Child, u16)> {
        let Some(bin) = ffmpeg_bin() else {
            eprintln!("ignored: ffmpeg binary missing for the loopback listener");
            return None;
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let mut child = Command::new(&bin);
        child.env_clear();
        if let Some(path) = std::env::var_os("PATH") {
            child.env("PATH", path);
        }
        let url = format!("rtmp://127.0.0.1:{port}/live/{SECRET}");
        let mut child = match child
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-listen",
                "1",
                "-rw_timeout",
                "15000000",
                "-i",
                &url,
                "-c",
                "copy",
                "-t",
                "12",
                "-f",
                "null",
                "-",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
        {
            Ok(child) => child,
            Err(_) => {
                eprintln!("ignored: ffmpeg listener did not start");
                return None;
            }
        };
        thread::sleep(Duration::from_millis(400));
        if child.try_wait().ok().flatten().is_some() {
            eprintln!("ignored: ffmpeg listener exited before publish");
            return None;
        }
        Some((child, port))
    }

    #[test]
    fn loopback_media_when_an_encoder_exists() {
        if !library_ready() && !cli_ready() {
            eprintln!("ignored: no ffmpeg encoder for loopback media");
            return;
        }
        let Some((mut child, port)) = spawn_listener() else {
            return;
        };
        let mut req = Request::loopback(port, "live", SECRET, true);
        req.width = 160;
        req.height = 90;
        req.fps = 10;
        req.bitrate_kbps = 400;
        req.pattern = true;
        req.max_retries = 1;
        req.backoff = Duration::from_millis(30);
        let handle = match Handle::start(req) {
            Ok(handle) => handle,
            Err(err) => {
                let _ = child.kill();
                panic!("start refused consented loopback: {err}");
            }
        };
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut ok = false;
        while Instant::now() < deadline {
            let metrics = handle.metrics();
            if metrics.bytes_sent > 0 && handle.phase() == Phase::Emitting {
                ok = true;
                break;
            }
            if matches!(handle.phase(), Phase::Error | Phase::Finished) && metrics.bytes_sent == 0 {
                break;
            }
            thread::sleep(Duration::from_millis(40));
        }
        let phase = handle.phase();
        let bytes = handle.metrics().bytes_sent;
        let debug = format!("{handle:?}");
        handle.cancel();
        let _ = child.kill();
        let _ = child.wait();
        assert!(
            !debug.contains(SECRET),
            "handle debug leaked the stream key"
        );
        assert!(
            ok,
            "loopback publish produced no media bytes (phase={phase:?}, bytes={bytes})"
        );
    }

    #[test]
    fn loopback_delivers_frames_pushed_at_another_size() {
        if !library_ready() && !cli_ready() {
            eprintln!("ignored: no ffmpeg encoder for loopback media");
            return;
        }
        let Some((mut child, port)) = spawn_listener() else {
            return;
        };
        let mut req = Request::loopback(port, "live", SECRET, true);
        req.width = 1280;
        req.height = 720;
        req.fps = 20;
        req.bitrate_kbps = 800;
        req.max_retries = 1;
        req.backoff = Duration::from_millis(30);
        let handle = Handle::start(req).unwrap();
        // The app captures 960x540 while the encoder is 1280x720.
        let frame = vec![90u8; 960 * 540 * 3];
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline && handle.metrics().frames_sent < 5 {
            handle.push_rgb(&frame, 960, 540);
            thread::sleep(Duration::from_millis(50));
        }
        let metrics = handle.metrics();
        handle.cancel();
        let _ = child.kill();
        let _ = child.wait();
        assert_eq!(metrics.dropped_invalid, 0, "{metrics:?}");
        assert!(metrics.frames_sent >= 5, "no video arrived: {metrics:?}");
    }

    #[test]
    fn pushed_frames_of_any_valid_size_are_queued_and_bad_ones_say_why() {
        let mut req = Request::loopback(9, "live", SECRET, true);
        req.force_rehearsal = true;
        req.width = 160;
        req.height = 90;
        req.fps = 10;
        req.bitrate_kbps = 400;
        let handle = Handle::start(req).unwrap();
        for _ in 0..3 {
            handle.push_rgb(&vec![7u8; 96 * 54 * 3], 96, 54);
            thread::sleep(Duration::from_millis(30));
        }
        // On a busy computer the queue may overflow, but no good frame is ever called invalid.
        assert_eq!(handle.metrics().dropped_invalid, 0);
        handle.push_rgb(&[0u8; 10], 96, 54);
        let m = handle.metrics();
        assert_eq!(m.dropped_invalid, 1, "{m:?}");
        assert_eq!(m.drop_reason, "invalid_frame");
        handle.cancel();
    }

    #[test]
    fn fit_keeps_the_aspect_ratio_with_black_bars() {
        let wide = |w, h| Frame {
            width: w,
            height: h,
            rgb: vec![200; (w * h * 3) as usize],
        };
        let same = fit_frame(wide(32, 18), 32, 18);
        assert!(same.iter().all(|&b| b == 200));
        // 16:9 into 16:9, scaled: no bars.
        assert!(fit_frame(wide(48, 27), 64, 36).iter().all(|&b| b == 200));
        // 4:3 into 16:9: 48 of 64 columns used, 8 black on each side.
        let out = fit_frame(wide(40, 30), 64, 36);
        assert_eq!(out.len(), 64 * 36 * 3);
        let px = |x: usize, y: usize| out[(y * 64 + x) * 3];
        assert_eq!((px(0, 10), px(7, 10), px(56, 10), px(63, 10)), (0, 0, 0, 0));
        assert_eq!((px(8, 10), px(32, 10), px(55, 10)), (200, 200, 200));
    }

    #[test]
    fn presentation_time_follows_the_clock_and_never_repeats() {
        let mut last = -1;
        let ms = Duration::from_millis;
        assert_eq!(next_pts(&mut last, ms(0)), 0);
        assert_eq!(next_pts(&mut last, ms(0)), 1);
        // Frames stopped for 2 s: the gap shows in the timestamps.
        assert_eq!(next_pts(&mut last, ms(2000)), 2000);
        assert_eq!(next_pts(&mut last, ms(1999)), 2001);
    }

    #[cfg(feature = "ffmpeg")]
    #[test]
    fn muxer_buffer_stays_bounded_over_thousands_of_frames() {
        let mut spool = Spool::default();
        let mut all = Vec::new();
        for i in 0..5000u32 {
            let chunk = [i as u8; 1500];
            spool.write(&chunk).unwrap();
            assert!(spool.data.len() <= 1500);
            all.extend(spool.take());
        }
        assert_eq!(all.len(), 5000 * 1500);
        assert_eq!(all[1500 * 4999], (4999u32 % 256) as u8);
        assert_eq!(spool.base, 5000 * 1500);
        if !library_ready() {
            eprintln!("ignored: no in-process encoder for the muxer check");
            return;
        }
        let job = Job {
            port: 9,
            app: "live".into(),
            secret: Secret::new(SECRET.into()),
            width: 160,
            height: 90,
            fps: 30,
            bitrate_kbps: 400,
            max_retries: 0,
            backoff: Duration::from_millis(10),
            force_rehearsal: false,
            pattern: false,
        };
        let mut enc = open_library(&job).unwrap_or_else(|_| panic!("encoder"));
        let mut mux = open_flv(&enc).unwrap();
        let mut rgb = vec![0u8; 160 * 90 * 3];
        let (mut last, mut total, mut peak) = (-1i64, 0usize, 0usize);
        for i in 0..3000u64 {
            paint_bars(&mut rgb, 160, 90, i);
            let pts = next_pts(&mut last, Duration::from_millis(i * 33));
            encode_frame(&mut enc, &mut mux, &rgb, pts).unwrap();
            peak = peak.max(lock(&mux.buf.inner).data.len());
            total += mux.drain().len();
        }
        assert!(total > 10_000, "muxer produced {total} bytes");
        assert!(peak < 200_000, "muxer kept {peak} bytes unread");
    }
}
