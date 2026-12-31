//! Loopback server of the interface: the embedded page, whatever the app lends
//! to it (tiles, pictures, films) and one WebSocket.
//!
//! The page can fly the aircraft, so the address carries a 256-bit secret that
//! only the window knows. Without it every answer is 404. A second page takes
//! the link from the first one: two pages must never fly at once.

use super::{FromPage, Msg};
use crate::web_panel::http::{
    accept_loop, constant_eq, host_is_local, random_hex, read_request, send_bytes_under, Request,
};
use cometa_core::sync::lock;
use cometa_core::video::RgbFrame;
use std::borrow::Cow;
use std::collections::{HashMap, VecDeque};
use std::io::Write;
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use tungstenite::protocol::{Message, Role, WebSocket, WebSocketConfig};

include!(concat!(env!("OUT_DIR"), "/embedded.rs"));

/// MapLibre needs workers and pictures from `blob:`. Nothing leaves this machine.
const CSP: &str = "default-src 'self'; img-src 'self' data: blob:; worker-src 'self' blob:; connect-src 'self' ws://127.0.0.1:*; frame-ancestors 'none'; base-uri 'none'; form-action 'none'";
/// The largest thing the page sends is a picture of the simulator, 960×540 RGBA.
const MAX_MESSAGE: usize = 4 << 20;
/// Pictures on their way to the screen before the next one waits.
const IN_FLIGHT: u32 = 2;
/// Close code for a page that lost the link to a newer one.
const REPLACED: u16 = 4001;

pub(crate) const MAIN: usize = 0;
pub(crate) const INSET: usize = 1;
/// The film of a flight that is being reviewed.
pub(crate) const REPLAY: usize = 2;

/// What the app answers for an address it lends.
pub(crate) enum Loan {
    Bytes(&'static str, Cow<'static, [u8]>),
}
/// Receives what follows the name and the query of the address.
pub(crate) type Lender = Arc<dyn Fn(&str, &str) -> Option<Loan> + Send + Sync>;
pub(crate) type Lent = Arc<Mutex<HashMap<&'static str, Lender>>>;

struct Shared {
    secret: String,
    app: Mutex<Sender<Msg>>,
    lent: Lent,
    page: Mutex<Option<(u64, Arc<Outbox>)>>,
    next: AtomicU64,
}

/// Starts the server and returns the address of the page.
pub(crate) fn start(app: Sender<Msg>, lent: Lent) -> std::io::Result<String> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let port = listener.local_addr()?.port();
    let secret = random_hex(32);
    let url = format!("http://127.0.0.1:{port}/{secret}/");
    let shared = Arc::new(Shared {
        secret,
        app: Mutex::new(app),
        lent,
        page: Mutex::new(None),
        next: AtomicU64::new(1),
    });
    std::thread::Builder::new()
        .name("cometa-ui-server".into())
        .spawn(move || {
            accept_loop(&listener, &AtomicBool::new(false), move |stream, _| {
                let _ = serve(stream, &shared);
            });
        })?;
    Ok(url)
}

fn mime(name: &str) -> &'static str {
    match name.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("ttf") => "font/ttf",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    }
}

/// The path after the secret, or `None` when the request may not see anything.
fn admitted<'a>(req: &'a Request, secret: &str) -> Option<&'a str> {
    let (given, rest) = req.path.strip_prefix('/')?.split_once('/')?;
    // The page itself, or the development server that proxies to a debug build.
    let origin = req.headers.get("origin").is_none_or(|from| {
        cfg!(debug_assertions)
            || req
                .headers
                .get("host")
                .is_some_and(|host| from.strip_prefix("http://") == Some(host.as_str()))
    });
    (constant_eq(given, secret) && host_is_local(&req.headers) && origin && req.method == "GET")
        .then_some(rest)
}

fn serve(mut stream: TcpStream, shared: &Arc<Shared>) -> std::io::Result<()> {
    let Ok(req) = read_request(&mut stream) else {
        return Ok(());
    };
    let Some(path) = admitted(&req, &shared.secret) else {
        return send_bytes_under(CSP, &mut stream, 404, "text/plain", b"", "no-store");
    };
    if path == "ws" {
        return link(stream, &req, shared);
    }
    let name = if path.is_empty() { "index.html" } else { path };
    if let Some((_, bytes)) = EMBEDDED.iter().find(|(known, _)| *known == name) {
        // The self-contained file reader receives a File from the page. It
        // needs neither the simulator socket nor any network or script loads.
        let policy = if name == "blackbox.worker.js" {
            "default-src 'none'"
        } else {
            CSP
        };
        return send_bytes_under(policy, &mut stream, 200, mime(name), bytes, "no-store");
    }
    if let Some(lang) = name
        .strip_prefix("i18n/")
        .and_then(|file| file.strip_suffix(".json"))
    {
        let body = serde_json::to_vec(&crate::i18n::table(lang)).unwrap_or_default();
        return send_bytes_under(CSP, &mut stream, 200, "application/json", &body, "no-store");
    }
    let (kind, rest) = name.split_once('/').unwrap_or((name, ""));
    let lender = lock(&shared.lent).get(kind).cloned();
    match lender.and_then(|lend| lend(rest, &req.query)) {
        Some(Loan::Bytes(mime, body)) => {
            send_bytes_under(CSP, &mut stream, 200, mime, &body, "private, max-age=86400")
        }
        None => send_bytes_under(CSP, &mut stream, 404, "text/plain", b"", "no-store"),
    }
}

/// Upgrades the connection and reads it until it closes. A second thread writes.
fn link(mut stream: TcpStream, req: &Request, shared: &Arc<Shared>) -> std::io::Result<()> {
    let Some(key) = req.headers.get("sec-websocket-key") else {
        return send_bytes_under(CSP, &mut stream, 400, "text/plain", b"", "no-store");
    };
    let accept = tungstenite::handshake::derive_accept_key(key.as_bytes());
    write!(
        stream,
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
    )?;
    stream.set_nodelay(true)?;
    // Pages are idle for as long as they like. The app watches the heartbeat.
    stream.set_read_timeout(None)?;
    let writer = stream.try_clone()?;
    let id = shared.next.fetch_add(1, Ordering::Relaxed);
    let out = Arc::new(Outbox::default());
    if let Some((_, old)) = lock(&shared.page).replace((id, Arc::clone(&out))) {
        old.close(REPLACED);
    }
    let app = lock(&shared.app).clone();
    let _ = app.send(Msg::Open(id, Arc::clone(&out)));
    let outgoing = Arc::clone(&out);
    std::thread::Builder::new()
        .name("cometa-ui-writer".into())
        .spawn(move || {
            let _ = outgoing.write_to(&writer);
            // Unblocks the reader too, so a stuck page never keeps the link.
            let _ = writer.shutdown(Shutdown::Both);
        })?;
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_MESSAGE))
        .max_frame_size(Some(MAX_MESSAGE));
    let mut page = WebSocket::from_raw_socket(stream, Role::Server, Some(config));
    while let Ok(message) = page.read() {
        let parsed = match message {
            Message::Text(text) => match serde_json::from_str(&text) {
                Ok(FromPage::Ack { ch, seq }) => {
                    out.shown(ch, seq);
                    continue;
                }
                Ok(FromPage::See { ch, w, h }) => {
                    out.look(ch, (w, h));
                    continue;
                }
                Ok(parsed) => parsed,
                Err(_) => continue,
            },
            Message::Binary(bytes) => FromPage::Pixels(bytes.into()),
            Message::Close(_) => break,
            _ => continue,
        };
        if app.send(Msg::Page(id, parsed)).is_err() {
            break;
        }
    }
    out.close(1000);
    let _ = app.send(Msg::Closed(id));
    Ok(())
}

/// What waits to be written to one page. State keeps only its newest value, and
/// so does each picture: a slow page skips, it never falls behind.
#[derive(Default)]
pub(crate) struct Outbox {
    queue: Mutex<Queue>,
    wake: Condvar,
}

#[derive(Default)]
struct Queue {
    slices: Vec<(&'static str, String)>,
    replies: VecDeque<String>,
    pictures: [Channel; 3],
    closed: Option<u16>,
}

#[derive(Default)]
struct Channel {
    next: Option<Arc<RgbFrame>>,
    sent: u32,
    shown: u32,
    looking: (u32, u32),
}

impl Channel {
    fn ready(&self) -> bool {
        self.next.is_some() && self.looking.0 > 0 && self.sent.wrapping_sub(self.shown) < IN_FLIGHT
    }
}

enum Item {
    Text(String),
    Picture(usize, u32, Arc<RgbFrame>),
    Close(u16),
}

impl Outbox {
    /// What was said to the page, for the tests of who may steer it.
    #[cfg(test)]
    pub(crate) fn said(&self) -> Vec<String> {
        lock(&self.queue).replies.drain(..).collect()
    }

    pub(super) fn slice(&self, name: &'static str, body: String) {
        let mut queue = lock(&self.queue);
        match queue.slices.iter_mut().find(|(known, _)| *known == name) {
            Some(slot) => slot.1 = body,
            None => queue.slices.push((name, body)),
        }
        self.wake.notify_one();
    }

    /// Everything that is not state: answers and one-off notices, in order.
    /// Goes after the state already queued, so an answer never arrives before it.
    pub(super) fn say(&self, body: String) {
        let mut queue = lock(&self.queue);
        let state: Vec<_> = queue.slices.drain(..).map(|(_, body)| body).collect();
        queue.replies.extend(state);
        queue.replies.push_back(body);
        self.wake.notify_one();
    }

    pub(crate) fn picture(&self, channel: usize, frame: Arc<RgbFrame>) {
        lock(&self.queue).pictures[channel].next = Some(frame);
        self.wake.notify_one();
    }

    /// Size in pixels of the canvas that shows a channel; zero while none does.
    pub(crate) fn looking(&self, channel: usize) -> (u32, u32) {
        lock(&self.queue).pictures[channel].looking
    }

    fn look(&self, channel: u8, size: (u32, u32)) {
        if let Some(slot) = lock(&self.queue).pictures.get_mut(usize::from(channel)) {
            if slot.looking.0 == 0 {
                // What was on its way when the last canvas closed gets no answer.
                slot.shown = slot.sent;
            }
            slot.looking = size;
        }
        self.wake.notify_one();
    }

    fn shown(&self, channel: u8, sequence: u32) {
        if let Some(slot) = lock(&self.queue).pictures.get_mut(usize::from(channel)) {
            slot.shown = sequence;
        }
        self.wake.notify_one();
    }

    pub(super) fn close(&self, code: u16) {
        lock(&self.queue).closed.get_or_insert(code);
        self.wake.notify_one();
    }

    fn take(&self) -> Item {
        let mut queue = lock(&self.queue);
        loop {
            if let Some(code) = queue.closed {
                return Item::Close(code);
            }
            if let Some(body) = queue.replies.pop_front() {
                return Item::Text(body);
            }
            if !queue.slices.is_empty() {
                return Item::Text(queue.slices.remove(0).1);
            }
            for (index, channel) in queue.pictures.iter_mut().enumerate() {
                if channel.ready() {
                    channel.sent = channel.sent.wrapping_add(1);
                    if let Some(frame) = channel.next.take() {
                        return Item::Picture(index, channel.sent, frame);
                    }
                }
            }
            queue = self
                .wake
                .wait_timeout(queue, Duration::from_secs(5))
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .0;
        }
    }

    fn write_to(&self, mut stream: &TcpStream) -> std::io::Result<()> {
        loop {
            match self.take() {
                Item::Text(body) => {
                    stream.write_all(&frame_head(0x1, body.len()))?;
                    stream.write_all(body.as_bytes())?;
                }
                Item::Picture(channel, sequence, frame) => {
                    // Beyond 1080p the page only throws pixels away.
                    let small = cometa_core::video::fit_rgb_ref(&frame, 1920, 1080);
                    let frame = small.as_ref().unwrap_or(&frame);
                    let (pixels, need, matrix, full) = match frame.rgb.planes() {
                        Some(p) => (&p.bytes, p.bytes.len(), p.matrix, p.full_range),
                        None => {
                            let need = frame.width as usize * frame.height as usize * 3;
                            (&*frame.rgb, need, 0, false)
                        }
                    };
                    let Some(pixels) = pixels.get(..need).filter(|_| need > 0) else {
                        // Never leaves the channel waiting for an answer that cannot come.
                        self.shown(channel as u8, sequence);
                        continue;
                    };
                    let mut head = frame_head(0x2, PICTURE_HEAD + need);
                    head.extend_from_slice(&sequence.to_le_bytes());
                    head.extend_from_slice(&(frame.width as u16).to_le_bytes());
                    head.extend_from_slice(&(frame.height as u16).to_le_bytes());
                    head.extend_from_slice(&[channel as u8, matrix, full.into(), 0]);
                    stream.write_all(&head)?;
                    stream.write_all(pixels)?;
                }
                Item::Close(code) => {
                    let mut last = frame_head(0x8, 2);
                    last.extend_from_slice(&code.to_be_bytes());
                    return stream.write_all(&last);
                }
            }
        }
    }
}

/// Sequence (u32), width and height (u16), channel, matrix of the planes (zero is RGB),
/// whether they use the full range, and one spare byte.
const PICTURE_HEAD: usize = 12;

/// Header of an unfragmented server frame. Servers do not mask, so the pixels
/// go to the socket straight from the decoder's buffer.
fn frame_head(opcode: u8, length: usize) -> Vec<u8> {
    let mut head = Vec::with_capacity(10 + PICTURE_HEAD);
    head.push(0x80 | opcode);
    match length {
        0..=125 => head.push(length as u8),
        126..=0xffff => {
            head.push(126);
            head.extend_from_slice(&(length as u16).to_be_bytes());
        }
        _ => {
            head.push(127);
            head.extend_from_slice(&(length as u64).to_be_bytes());
        }
    }
    head
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::sync::mpsc::{channel, Receiver};

    fn served() -> (String, Receiver<Msg>) {
        let (tx, rx) = channel();
        (start(tx, Lent::default()).unwrap(), rx)
    }

    fn get(url: &str, extra: &str) -> String {
        let (host, path) = url
            .strip_prefix("http://")
            .and_then(|rest| rest.split_once('/'))
            .unwrap();
        let mut stream = TcpStream::connect(host).unwrap();
        write!(
            stream,
            "GET /{path} HTTP/1.1\r\nHost: {host}\r\n{extra}\r\n"
        )
        .unwrap();
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).unwrap();
        String::from_utf8_lossy(&answer).into_owned()
    }

    #[test]
    fn nothing_is_served_without_the_secret_or_from_another_host() {
        let (url, _app) = served();
        assert!(get(&url, "").starts_with("HTTP/1.1 200"));
        assert!(get(&format!("{url}app.js"), "").contains("text/javascript"));
        let decoder = get(&format!("{url}blackbox.worker.js"), "");
        assert!(decoder.starts_with("HTTP/1.1 200") && decoder.contains("text/javascript"));
        assert!(decoder
            .to_ascii_lowercase()
            .contains("content-security-policy: default-src 'none'"));
        assert!(get(&format!("{url}nothing.js"), "").starts_with("HTTP/1.1 404"));
        let (base, secret) = url.trim_end_matches('/').rsplit_once('/').unwrap();
        for wrong in [
            format!("{base}/"),
            format!("{base}/index.html"),
            format!("{base}/{}/", "0".repeat(secret.len())),
            format!("{base}/{}/", &secret[1..]),
            format!("{base}/{secret}x/ws"),
        ] {
            assert!(get(&wrong, "").starts_with("HTTP/1.1 404"), "{wrong}");
        }
        // A name that resolves here (DNS rebinding) is not this window.
        let host = url.strip_prefix("http://").unwrap();
        let (host, path) = host.split_once('/').unwrap();
        let mut stream = TcpStream::connect(host).unwrap();
        write!(stream, "GET /{path} HTTP/1.1\r\nHost: evil.example\r\n\r\n").unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        assert!(answer.starts_with("HTTP/1.1 404"));
    }

    #[test]
    fn missing_tiles_return_404_so_maplibre_can_use_the_parent() {
        let dir = tempfile::tempdir().unwrap();
        let shelf = crate::basemap::Shelf::new(dir.path().into());
        let lent = Lent::default();
        lock(&lent).insert(
            "tiles",
            Arc::new(move |address, _| match address {
                "streets/1/14/1/1" => Some(Loan::Bytes(
                    "application/x-protobuf",
                    Cow::Borrowed(b"parent"),
                )),
                _ => shelf.lend(address),
            }),
        );
        let (tx, _app) = channel();
        let url = start(tx, lent).unwrap();
        // A 204 would mark the tile as present but empty, suppressing the parent.
        for path in [
            "tiles/streets/1/15/2/2",
            "tiles/aerial/1/15/2/2",
            "tiles/heights/1/12/0/0",
            "tiles/streets/1/3/8/0",
            "tiles/unknown/1/3/0/0",
            "tiles/streets/1/3",
        ] {
            let reply = get(&format!("{url}{path}"), "");
            assert!(reply.starts_with("HTTP/1.1 404"), "{path}");
            assert!(reply.contains("Cache-Control: no-store"), "{path}");
        }
        let parent = get(&format!("{url}tiles/streets/1/14/1/1"), "");
        assert!(parent.starts_with("HTTP/1.1 200"));
        assert!(parent.ends_with("\r\n\r\nparent"));
        let (base, _) = url.trim_end_matches('/').rsplit_once('/').unwrap();
        let denied = get(&format!("{base}/wrong/tiles/streets/1/14/1/1"), "");
        assert!(denied.starts_with("HTTP/1.1 404"));
    }

    fn connect(url: &str) -> WebSocket<tungstenite::stream::MaybeTlsStream<TcpStream>> {
        let url = format!("{}ws", url.replacen("http", "ws", 1));
        tungstenite::connect(url.as_str()).unwrap().0
    }

    fn next(app: &Receiver<Msg>) -> Msg {
        app.recv_timeout(Duration::from_secs(5)).unwrap()
    }

    #[test]
    fn a_second_page_takes_the_link_from_the_first() {
        let (url, app) = served();
        let mut first = connect(&url);
        let Msg::Open(1, _) = next(&app) else {
            panic!()
        };
        let mut second = connect(&url);
        let Msg::Open(2, out) = next(&app) else {
            panic!()
        };
        let Ok(Message::Close(Some(reason))) = first.read() else {
            panic!("the first page must hear why it was closed");
        };
        assert_eq!(u16::from(reason.code), REPLACED);
        out.say(r#"{"t":"ready"}"#.into());
        assert_eq!(second.read().unwrap(), Message::text(r#"{"t":"ready"}"#));
        second
            .send(Message::text(r#"{"t":"c","id":7,"n":"menu"}"#))
            .unwrap();
        loop {
            match next(&app) {
                Msg::Closed(1) => {}
                Msg::Page(2, FromPage::C { id: 7, n, .. }) => break assert_eq!(n, "menu"),
                _ => panic!(),
            }
        }
    }

    #[test]
    fn pictures_wait_for_the_page_and_state_keeps_only_its_newest_value() {
        let (url, app) = served();
        let mut page = connect(&url);
        let Msg::Open(_, out) = next(&app) else {
            panic!()
        };
        let frame = |fill| {
            Arc::new(RgbFrame {
                rgb: vec![fill; 4 * 2 * 3].into(),
                width: 4,
                height: 2,
            })
        };
        // Nobody looks at the picture yet.
        out.picture(MAIN, frame(9));
        out.say("first".into());
        assert_eq!(page.read().unwrap(), Message::text("first"));
        page.send(Message::text(r#"{"t":"see","ch":0,"w":640,"h":360}"#))
            .unwrap();
        for fill in 9..11 {
            let Message::Binary(data) = page.read().unwrap() else {
                panic!()
            };
            assert_eq!(data.len(), PICTURE_HEAD + 24);
            assert_eq!(&data[4..9], &[4, 0, 2, 0, 0]);
            assert_eq!(data[PICTURE_HEAD], fill);
            out.picture(MAIN, frame(fill + 1));
        }
        // Two pictures without an answer: the third waits and the newest wins.
        out.picture(MAIN, frame(77));
        out.say("still here".into());
        assert_eq!(page.read().unwrap(), Message::text("still here"));
        page.send(Message::text(r#"{"t":"ack","ch":0,"seq":2}"#))
            .unwrap();
        let Message::Binary(data) = page.read().unwrap() else {
            panic!()
        };
        assert_eq!((data[0], data[PICTURE_HEAD]), (3, 77));
        assert_eq!(out.looking(MAIN), (640, 360));
        // The canvas closes with two of them on their way, and opens again.
        out.picture(MAIN, frame(78));
        assert!(matches!(page.read().unwrap(), Message::Binary(_)));
        for size in [r#""w":0,"h":0"#, r#""w":640,"h":360"#] {
            page.send(Message::text(format!(r#"{{"t":"see","ch":0,{size}}}"#)))
                .unwrap();
        }
        out.picture(MAIN, frame(79));
        let Message::Binary(data) = page.read().unwrap() else {
            panic!()
        };
        assert_eq!(data[PICTURE_HEAD], 79);
        // The planes of the decoder go as they are, with how to read them.
        let planes = cometa_core::video::Planes {
            bytes: (0..12).collect(),
            width: 4,
            height: 2,
            matrix: 1,
            full_range: true,
        };
        out.picture(
            MAIN,
            Arc::new(RgbFrame {
                rgb: planes.into(),
                width: 4,
                height: 2,
            }),
        );
        let Message::Binary(data) = page.read().unwrap() else {
            panic!()
        };
        assert_eq!(data[4..11], [4, 0, 2, 0, 0, 1, 1]);
        assert_eq!(data[PICTURE_HEAD..], (0..12).collect::<Vec<u8>>());

        let quiet = Outbox::default();
        quiet.slice("flight", "old".into());
        quiet.slice("view", "view".into());
        quiet.slice("flight", "new".into());
        let read = |out: &Outbox| match out.take() {
            Item::Text(body) => body,
            _ => panic!(),
        };
        assert_eq!((read(&quiet), read(&quiet)), ("new".into(), "view".into()));
        // An answer never overtakes the state it speaks about.
        quiet.slice("flight", "after".into());
        quiet.say("reply".into());
        assert_eq!(
            (read(&quiet), read(&quiet)),
            ("after".into(), "reply".into())
        );
    }
}
