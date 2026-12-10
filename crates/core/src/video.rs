//! Reensamblado del vídeo HEVC del DJI Neo 1, filtro de SEI y worker de decodificación.
//!
//! Port de `ally_neo/video.py` (Cometa 1.7.2). Layout real verificado en vivo:
//!   datagrama type-0x02 = 8 B SWUDP + 12 B sub-cabecera de vídeo + slice HEVC Annex-B.
//!   Con `body = datagram[8:]`:
//!     - body[8]     : número de frame (uint8 cíclico)
//!     - body[10:12] : índice de parte (uint16 LE)
//!     - body[12:]   : bytes del stream elemental (máx 1452 B por paquete)
//!   Frame completo: partes contiguas pmin..pmax, cada parte no terminal con >= 2 paquetes,
//!   la terminal con un paquete corto (< 1452 B de payload). Se empieza a decodificar en
//!   el primer VPS HEVC (00 00 00 01 40 o 00 00 01 40).

use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

pub const VIDEO_SUB: usize = 12;
pub const VIDEO_PAYLOAD_MAX: usize = 1452;
/// ~medio segundo de tráfico de vídeo. Solo IDs de paquete, nunca payloads.
const RECENT_VIDEO_PACKETS: usize = 256;
const VPS3: [u8; 4] = [0x00, 0x00, 0x01, 0x40];
/// Access unit delimiter HEVC, pic_type 2 (I/P/B).
pub const HEVC_AUD: [u8; 6] = [0x00, 0x00, 0x01, 0x46, 0x01, 0x50];
/// Tope de lo pendiente de escribir en REC: con el disco atascado más de ~10 s
/// se tiran chunks (rec_drops) antes que llenar la RAM.
const REC_MAX_PENDING_BYTES: u64 = 64 * 1024 * 1024;
pub const REC_CLOSE_WAIT_S: f64 = 15.0;

fn part(body: &[u8]) -> u16 {
    body[10] as u16 | ((body[11] as u16) << 8)
}

/// Orden de seq de 16 bits seguro ante wrap relativo al primer paquete del frame.
fn seq_order(pkts: &[(u16, Vec<u8>)]) -> Vec<&(u16, Vec<u8>)> {
    let first = pkts[0].0;
    let mut refs: Vec<&(u16, Vec<u8>)> = pkts.iter().collect();
    refs.sort_by_key(|(s, _)| {
        let d = s.wrapping_sub(first);
        if d >= 0x8000 {
            d as i32 - 0x10000
        } else {
            d as i32
        }
    });
    refs
}

/// Bytes HEVC Annex-B reensamblados si el frame está completo; None si no.
pub fn frame_payload(pkts: &[(u16, Vec<u8>)]) -> Option<Vec<u8>> {
    if pkts.is_empty() {
        return None;
    }
    let mut count: std::collections::HashMap<u16, usize> = std::collections::HashMap::new();
    for (_, b) in pkts {
        if b.len() <= VIDEO_SUB {
            return None;
        }
        *count.entry(part(b)).or_insert(0) += 1;
    }
    let pmin = *count.keys().min().unwrap();
    let pmax = *count.keys().max().unwrap();
    if (pmax - pmin + 1) as usize != count.len() {
        return None;
    }
    if (pmin..pmax).any(|p| count.get(&p).copied().unwrap_or(0) < 2) {
        return None;
    }
    if !pkts
        .iter()
        .any(|(_, b)| part(b) == pmax && b.len() - VIDEO_SUB < VIDEO_PAYLOAD_MAX)
    {
        return None;
    }
    let mut out = Vec::new();
    for (_, b) in seq_order(pkts) {
        out.extend_from_slice(&b[VIDEO_SUB..]);
    }
    Some(out)
}

/// Reensamblador incremental type-0x02 que emite frames HEVC Annex-B completos.
pub struct VideoStream {
    pub synced: bool,
    pub kept: u64,
    pub dropped: u64,
    pub skipped: u64,
    pub packets: u64,
    pub last_frame_at: Option<Instant>,
    fn_: Option<u8>,
    done: bool,
    pkts: Vec<(u16, Vec<u8>)>,
    recent: HashSet<u32>,
    recent_order: VecDeque<u32>,
}

impl VideoStream {
    pub fn new(wait_keyframe: bool) -> Self {
        Self {
            synced: !wait_keyframe,
            kept: 0,
            dropped: 0,
            skipped: 0,
            packets: 0,
            last_frame_at: None,
            fn_: None,
            done: false,
            pkts: Vec::new(),
            recent: HashSet::new(),
            recent_order: VecDeque::new(),
        }
    }

    pub fn push(&mut self, body: &[u8], seq: Option<u16>) -> Option<Vec<u8>> {
        if body.len() <= VIDEO_SUB {
            return None;
        }
        self.packets += 1;
        let fn_ = body[8];
        if let Some(seq) = seq {
            let packet_id = ((fn_ as u32) << 16) | seq as u32;
            // Comprobar antes de cambiar de frame: un duplicado viejo puede llegar a mitad.
            if self.recent.contains(&packet_id) {
                return None;
            }
            self.recent.insert(packet_id);
            self.recent_order.push_back(packet_id);
            if self.recent_order.len() > RECENT_VIDEO_PACKETS {
                if let Some(old) = self.recent_order.pop_front() {
                    self.recent.remove(&old);
                }
            }
        }
        let mut out: Option<Vec<u8>> = None;
        if Some(fn_) != self.fn_ {
            let (_, closed) = self.close(true);
            out = closed;
            self.fn_ = Some(fn_);
            self.done = false;
        }
        if self.done {
            return out;
        }
        self.pkts.push((seq.unwrap_or(0), body.to_vec()));
        if body.len() - VIDEO_SUB < VIDEO_PAYLOAD_MAX {
            let (complete, early) = self.close(false);
            if complete {
                self.done = true;
            }
            if let Some(early) = early {
                out = Some(match out {
                    None => early,
                    Some(mut prev) => {
                        prev.extend_from_slice(&early);
                        prev
                    }
                });
            }
        }
        out
    }

    pub fn flush(&mut self) -> Option<Vec<u8>> {
        let (_, out) = self.close(true);
        self.fn_ = None;
        self.done = false;
        self.recent.clear();
        self.recent_order.clear();
        out
    }

    fn close(&mut self, final_: bool) -> (bool, Option<Vec<u8>>) {
        if self.pkts.is_empty() {
            return (false, None);
        }
        let es = frame_payload(&self.pkts);
        match es {
            None => {
                if final_ {
                    self.dropped += 1;
                    self.pkts.clear();
                }
                (false, None)
            }
            Some(es) => {
                self.pkts.clear();
                (true, self.gate(es))
            }
        }
    }

    fn gate(&mut self, mut es: Vec<u8>) -> Option<Vec<u8>> {
        if !self.synced {
            let k = es.windows(4).position(|w| w == VPS3);
            match k {
                None => {
                    self.skipped += 1;
                    return None;
                }
                Some(mut k) => {
                    if k > 0 && es[k - 1] == 0 {
                        k -= 1;
                    }
                    es = es.split_off(k);
                }
            }
            self.synced = true;
        }
        self.kept += 1;
        self.last_frame_at = Some(Instant::now());
        Some(es)
    }
}

/// Elimina los NAL SEI prefijo/sufijo HEVC (tipos 39 y 40) de un buffer Annex-B.
/// Ciertos SEI propietarios de DJI provocan errores del parser de FFmpeg que rompen
/// los P-frames siguientes. VPS/SPS/PPS/VCL se conservan tal cual.
pub fn strip_hevc_sei(es: &[u8]) -> Vec<u8> {
    if es.is_empty() {
        return Vec::new();
    }
    let mut starts: Vec<(usize, usize)> = Vec::new(); // (inicio, cabecera)
    let mut pos = 0usize;
    let n = es.len();
    while pos < n {
        let idx = match es[pos..].windows(3).position(|w| w == [0, 0, 1]) {
            Some(i) => pos + i,
            None => break,
        };
        let start = if idx > 0 && es[idx - 1] == 0 {
            idx - 1
        } else {
            idx
        };
        let hdr = idx + 3;
        starts.push((start, hdr));
        pos = hdr;
    }
    if starts.is_empty() {
        return es.to_vec();
    }
    let mut out = Vec::with_capacity(es.len());
    if starts[0].0 > 0 {
        out.extend_from_slice(&es[..starts[0].0]);
    }
    for (i, &(start, hdr)) in starts.iter().enumerate() {
        let end = if i + 1 < starts.len() {
            starts[i + 1].0
        } else {
            n
        };
        if hdr < end {
            let nal_type = (es[hdr] >> 1) & 0x3F;
            if nal_type == 39 || nal_type == 40 {
                continue;
            }
        }
        out.extend_from_slice(&es[start..end]);
    }
    out
}

fn unwrap_seq(pkts: &[(u16, Vec<u8>)]) -> Vec<(i64, Vec<u8>)> {
    let mut out = Vec::with_capacity(pkts.len());
    let mut ext: i64 = 0;
    let mut last: Option<u16> = None;
    for (seq, body) in pkts {
        match last {
            None => ext = *seq as i64,
            Some(l) => {
                let d = seq.wrapping_sub(l);
                ext += if d >= 0x8000 {
                    d as i64 - 0x10000
                } else {
                    d as i64
                };
            }
        }
        last = Some(*seq);
        out.push((ext, body.clone()));
    }
    out
}

/// Reensamblado por lotes de [(seq, body)] -> (es_bytes, kept, dropped).
pub fn reassemble(pkts: &[(u16, Vec<u8>)], wait_keyframe: bool) -> (Vec<u8>, u64, u64) {
    let mut vs = VideoStream::new(wait_keyframe);
    let mut out = Vec::new();
    let mut unwrapped = unwrap_seq(pkts);
    unwrapped.sort_by_key(|(s, _)| *s);
    for (ext, body) in unwrapped {
        if let Some(chunk) = vs.push(&body, Some((ext & 0xFFFF) as u16)) {
            out.extend_from_slice(&chunk);
        }
    }
    if let Some(tail) = vs.flush() {
        out.extend_from_slice(&tail);
    }
    (out, vs.kept, vs.dropped)
}

// ---------------------------------------------------------------------------
// Worker de decodificación (hilo dedicado, cola acotada, REC en hilo aparte)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct RgbFrame {
    pub rgb: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// Estadísticas compartidas del decoder (las escribe el hilo de decode, las lee la UI).
pub struct VideoStats {
    pub frames_decoded: AtomicU64,
    pub decode_errors: AtomicU64,
    pub corrupt_frames: AtomicU64,
    pub last_error: Mutex<String>,
    /// Ruta hw del decoder en vivo: 0 = software, 1 = d3d11va (heartbeat hw=).
    pub hw_mode: AtomicU8,
}

impl Default for VideoStats {
    fn default() -> Self {
        Self {
            frames_decoded: AtomicU64::new(0),
            decode_errors: AtomicU64::new(0),
            corrupt_frames: AtomicU64::new(0),
            last_error: Mutex::new(String::new()),
            hw_mode: AtomicU8::new(0),
        }
    }
}

/// Decoder HEVC (implementación ffmpeg en `decode.rs`; nula sin la feature `ffmpeg`).
pub trait Decoder: Send {
    /// Decodifica Annex-B (todo, la cadena de referencias lo exige) y convierte solo el
    /// frame más reciente a RGB24, escalado a `size_for` si se pide (w, h, rápido).
    fn decode_latest(&mut self, es: &[u8], size_for: Option<(u32, u32, bool)>) -> Option<RgbFrame>;
    /// Último frame a resolución nativa (foto PNG); se convierte solo al pedirlo.
    fn last_full_frame(&mut self) -> Option<RgbFrame>;
}

/// Decoder nulo: cuenta los chunks pero no decodifica ( builds sin ffmpeg / demo).
pub struct NullDecoder {
    pub stats: Arc<VideoStats>,
}

impl Decoder for NullDecoder {
    fn decode_latest(
        &mut self,
        _es: &[u8],
        _size_for: Option<(u32, u32, bool)>,
    ) -> Option<RgbFrame> {
        None
    }
    fn last_full_frame(&mut self) -> Option<RgbFrame> {
        None
    }
}

enum RecItem {
    Data(Vec<u8>),
    Swap(Option<std::fs::File>),
    Quit,
}

type PhotoReply = mpsc::Sender<Option<RgbFrame>>;

/// Hilo dedicado de decode HEVC desacoplado del bucle RX de UDP.
/// Cola acotada que tira el chunk sin procesar más viejo si el decode se atrasa:
/// latencia glass-to-glass baja sin frenar nunca los ACK de SWUDP.
pub struct VideoWorker {
    queue: Arc<Mutex<VecDeque<Vec<u8>>>>,
    cond: Arc<Condvar>,
    stop: Arc<AtomicBool>,
    pub stats: Arc<VideoStats>,
    pub queue_drops: Arc<AtomicU64>,
    /// La cola descartó un GOP: el engine debe pedir keyframe al dron.
    pub needs_keyframe: Arc<AtomicBool>,
    pub rec_drops: Arc<AtomicU64>,
    pub recording: Arc<AtomicBool>,
    pub rec_closed: Arc<AtomicBool>,
    rec_pending: Arc<AtomicU64>,
    rec_tx: Mutex<Option<mpsc::Sender<RecItem>>>,
    /// Tamaño de salida que quiere la ventana (escalado en el decoder, no en la UI).
    pub size_provider: Arc<Mutex<Option<(u32, u32, bool)>>>,
    /// Último frame listo para pintar (la UI lo toma; si no hay, None).
    pub frame_slot: Arc<Mutex<Option<RgbFrame>>>,
    photo_req: Arc<Mutex<Option<PhotoReply>>>,
    pub rec_error: Arc<Mutex<String>>,
    threads: Mutex<WorkerThreads>,
    max_queue: usize,
    factory: Mutex<Option<DecoderFactory>>,
}

type DecoderFactory = Box<dyn FnOnce(Arc<VideoStats>) -> Box<dyn Decoder> + Send>;

#[derive(Default)]
struct WorkerThreads {
    decode: Option<std::thread::JoinHandle<()>>,
    rec: Option<std::thread::JoinHandle<()>>,
}

impl VideoWorker {
    pub fn new(
        decoder_factory: impl FnOnce(Arc<VideoStats>) -> Box<dyn Decoder> + Send + 'static,
        max_queue: usize,
    ) -> Self {
        let stats = Arc::new(VideoStats::default());
        Self {
            queue: Arc::new(Mutex::new(VecDeque::new())),
            cond: Arc::new(Condvar::new()),
            stop: Arc::new(AtomicBool::new(false)),
            stats: stats.clone(),
            queue_drops: Arc::new(AtomicU64::new(0)),
            needs_keyframe: Arc::new(AtomicBool::new(false)),
            rec_drops: Arc::new(AtomicU64::new(0)),
            recording: Arc::new(AtomicBool::new(false)),
            rec_closed: Arc::new(AtomicBool::new(true)),
            rec_pending: Arc::new(AtomicU64::new(0)),
            rec_tx: Mutex::new(None),
            size_provider: Arc::new(Mutex::new(None)),
            frame_slot: Arc::new(Mutex::new(None)),
            photo_req: Arc::new(Mutex::new(None)),
            rec_error: Arc::new(Mutex::new(String::new())),
            threads: Mutex::new(WorkerThreads::default()),
            max_queue,
            factory: Mutex::new(Some(Box::new(decoder_factory))),
        }
    }

    pub fn start(&self) {
        let mut threads = self.threads.lock().unwrap();
        if threads
            .decode
            .as_ref()
            .map(|t| t.is_finished())
            .unwrap_or(true)
        {
            self.stop.store(false, Ordering::SeqCst);
            let factory = self
                .factory
                .lock()
                .unwrap()
                .take()
                .unwrap_or_else(|| Box::new(|stats| Box::new(NullDecoder { stats })));
            let decoder = factory(self.stats.clone());
            let queue = self.queue.clone();
            let cond = self.cond.clone();
            let stop = self.stop.clone();
            let slot = self.frame_slot.clone();
            let size = self.size_provider.clone();
            let photo = self.photo_req.clone();
            threads.decode = Some(
                std::thread::Builder::new()
                    .name("cometa-hevc".into())
                    .spawn(move || {
                        let mut decoder = decoder;
                        loop {
                            if stop.load(Ordering::SeqCst) {
                                break;
                            }
                            // Foto nativa pedida por la UI: se convierte entre frames.
                            if let Some(reply) = photo.lock().unwrap().take() {
                                let _ = reply.send(decoder.last_full_frame());
                            }
                            let item = {
                                let mut q = queue.lock().unwrap();
                                if q.is_empty() {
                                    let (guard, _) =
                                        cond.wait_timeout(q, Duration::from_millis(100)).unwrap();
                                    q = guard;
                                }
                                q.pop_front()
                            };
                            let Some(es) = item else { continue };
                            // El reensamblador emite frames completos: marcar el límite para el
                            // parser de FFmpeg y que suelte la última imagen de la ráfaga ya.
                            let mut data = es;
                            data.extend_from_slice(&HEVC_AUD);
                            let target = *size.lock().unwrap();
                            if let Some(frame) = decoder.decode_latest(&data, target) {
                                *slot.lock().unwrap() = Some(frame);
                            }
                        }
                    })
                    .expect("spawn hevc thread"),
            );
            self.start_rec_writer(&mut threads);
        }
    }

    fn start_rec_writer(&self, threads: &mut WorkerThreads) {
        if threads
            .rec
            .as_ref()
            .map(|t| !t.is_finished())
            .unwrap_or(false)
        {
            return;
        }
        let (tx, rx) = mpsc::channel::<RecItem>();
        *self.rec_tx.lock().unwrap() = Some(tx);
        let pending = self.rec_pending.clone();
        let recording = self.recording.clone();
        let rec_closed = self.rec_closed.clone();
        let rec_error = self.rec_error.clone();
        threads.rec = Some(
            std::thread::Builder::new()
                .name("cometa-rec".into())
                .spawn(move || {
                    let mut file: Option<std::fs::File> = None;
                    for item in rx {
                        match item {
                            RecItem::Data(es) => {
                                if let Some(f) = file.as_mut() {
                                    use std::io::Write;
                                    if let Err(e) = f.write_all(&es) {
                                        // Disco lleno o USB fuera: parar la grabación para que la UI no siga marcando REC.
                                        *rec_error.lock().unwrap() =
                                            format!("grabación detenida: {e}");
                                        file = None;
                                        recording.store(false, Ordering::SeqCst);
                                    }
                                }
                                pending.fetch_sub(es.len() as u64, Ordering::SeqCst);
                            }
                            RecItem::Swap(new) => {
                                if let Some(mut old) = file.take() {
                                    use std::io::Write;
                                    let _ = old.flush();
                                    drop(old);
                                }
                                if new.is_none() {
                                    rec_closed.store(true, Ordering::SeqCst);
                                }
                                file = new;
                                recording.store(file.is_some(), Ordering::SeqCst);
                            }
                            RecItem::Quit => break,
                        }
                    }
                    if let Some(mut old) = file.take() {
                        use std::io::Write;
                        let _ = old.flush();
                    }
                    rec_closed.store(true, Ordering::SeqCst);
                    recording.store(false, Ordering::SeqCst);
                })
                .expect("spawn rec thread"),
        );
    }

    /// Cambia el destino de grabación en caliente (botón REC). None = parar.
    /// False si no se pudo abrir (rec_error dice por qué). Parar no espera al disco.
    pub fn set_record_path(&self, path: Option<PathBuf>) -> bool {
        let new = match path {
            None => None,
            Some(p) => {
                if let Some(parent) = p.parent() {
                    if let Err(e) = std::fs::create_dir_all(parent) {
                        *self.rec_error.lock().unwrap() = format!("{}: {e}", p.display());
                        return false;
                    }
                }
                // Reconectar no trunca: HEVC crudo se concatena.
                match std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&p)
                {
                    Ok(f) => Some(f),
                    Err(e) => {
                        *self.rec_error.lock().unwrap() = format!("{}: {e}", p.display());
                        return false;
                    }
                }
            }
        };
        let tx = self.rec_tx.lock().unwrap();
        let Some(tx) = tx.as_ref() else {
            if new.is_none() {
                self.recording.store(false, Ordering::SeqCst);
                self.rec_closed.store(true, Ordering::SeqCst);
            }
            return false;
        };
        if new.is_none() && !self.recording.load(Ordering::SeqCst) {
            // Ya estaba cerrado (p. ej. tras error de disco): aun así pasar por la cola pero sin colgar wait_rec_closed.
            let _ = tx.send(RecItem::Swap(None));
            return true;
        }
        self.rec_closed.store(false, Ordering::SeqCst);
        if tx.send(RecItem::Swap(new)).is_ok() {
            true
        } else {
            self.rec_closed.store(true, Ordering::SeqCst);
            false
        }
    }

    /// Foto a resolución nativa: la convierte el hilo de decode (≤ un frame de espera).
    pub fn request_photo(&self, timeout: Duration) -> Option<RgbFrame> {
        let (tx, rx) = mpsc::channel();
        *self.photo_req.lock().unwrap() = Some(tx);
        self.cond.notify_one();
        rx.recv_timeout(timeout).ok().flatten()
    }

    pub fn submit(&self, es: Vec<u8>) {
        if es.is_empty() || self.stop.load(Ordering::SeqCst) {
            return;
        }
        // REC: submit corre en el hilo RX del enlace; el disco (o el antivirus) no puede
        // frenar el ACK a 30 Hz: escribe un hilo aparte, en orden.
        if self.recording.load(Ordering::SeqCst) {
            let len = es.len() as u64;
            if self.rec_pending.fetch_add(len, Ordering::SeqCst) + len > REC_MAX_PENDING_BYTES {
                self.rec_pending.fetch_sub(len, Ordering::SeqCst);
                self.rec_drops.fetch_add(1, Ordering::SeqCst);
            } else if let Some(tx) = self.rec_tx.lock().unwrap().as_ref() {
                if tx.send(RecItem::Data(es.clone())).is_err() {
                    self.rec_pending.fetch_sub(len, Ordering::SeqCst);
                }
            } else {
                self.rec_pending.fetch_sub(len, Ordering::SeqCst);
            }
        }
        let mut q = self.queue.lock().unwrap();
        if q.len() >= self.max_queue {
            // Descartar UN chunk intermedio rompe la cadena de referencias HEVC:
            // el decoder sigue produciendo frames marcados como corruptos (4.056
            // en un vuelo de un minuto) y el vídeo se ve con artefactos. Si la
            // cola no da abasto se tira el GOP entero y se pide keyframe: un
            // corte limpio de un instante en vez de basura durante minutos.
            let dropped = q.len();
            q.clear();
            self.queue_drops
                .fetch_add(dropped as u64 + 1, Ordering::SeqCst);
            self.needs_keyframe.store(true, Ordering::SeqCst);
        }
        q.push_back(es);
        self.cond.notify_one();
    }

    /// El consumidor llama esto tras pedir keyframe: el flag se limpia cuando el
    /// engine ya lo ha visto, para no pedir uno por cada chunk descartado.
    pub fn take_keyframe_request(&self) -> bool {
        self.needs_keyframe.swap(false, Ordering::SeqCst)
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        self.cond.notify_all();
        let mut threads = self.threads.lock().unwrap();
        if let Some(t) = threads.decode.take() {
            let _ = t.join();
        }
        if let Some(tx) = self.rec_tx.lock().unwrap().take() {
            let _ = tx.send(RecItem::Quit);
        }
        if let Some(t) = threads.rec.take() {
            let _ = t.join();
        }
    }

    /// Espera a que el escritor cierre el último .hevc (el remux lo espera, no la UI).
    pub fn wait_rec_closed(&self, timeout: Duration) -> bool {
        let t0 = Instant::now();
        while !self.rec_closed.load(Ordering::SeqCst) {
            if t0.elapsed() > timeout {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video_body(fn_: u8, part: u16, payload_len: usize, fill: u8) -> Vec<u8> {
        let mut b = vec![0u8; VIDEO_SUB];
        b[8] = fn_;
        b[10] = (part & 0xFF) as u8;
        b[11] = (part >> 8) as u8;
        b.extend_from_slice(&vec![fill; payload_len]);
        b
    }

    #[test]
    fn complete_frame_needs_two_packets_per_nonterminal_part() {
        // Frame 1: parte 0 con 2 paquetes llenos, parte 1 terminal corta.
        let pkts = vec![
            (100u16, video_body(1, 0, VIDEO_PAYLOAD_MAX, 0xAA)),
            (108, video_body(1, 0, VIDEO_PAYLOAD_MAX, 0xBB)),
            (116, video_body(1, 1, 500, 0xCC)),
        ];
        let es = frame_payload(&pkts).unwrap();
        assert_eq!(es.len(), VIDEO_PAYLOAD_MAX * 2 + 500);
        // Sin el segundo paquete de la parte 0: incompleto.
        assert!(frame_payload(&pkts[1..]).is_none());
        // Terminal sin paquete corto: incompleto.
        let bad = vec![
            (100u16, video_body(1, 0, VIDEO_PAYLOAD_MAX, 0xAA)),
            (108, video_body(1, 0, VIDEO_PAYLOAD_MAX, 0xBB)),
            (116, video_body(1, 1, VIDEO_PAYLOAD_MAX, 0xCC)),
        ];
        assert!(frame_payload(&bad).is_none());
    }

    #[test]
    fn stream_syncs_on_first_vps() {
        let mut vs = VideoStream::new(true);
        // Frame sin VPS: se descarta (skipped).
        let mut payload = vec![0x00, 0x00, 0x01, 0x41]; // NAL tipo 32? (0x41>>1)=32 SPS... usar slice no VPS
        payload.extend_from_slice(&[0xAB; 100]);
        let b1 = video_body(1, 0, VIDEO_PAYLOAD_MAX, 0x11);
        let mut b1tail = video_body(1, 0, payload.len(), 0);
        b1tail[VIDEO_SUB..].copy_from_slice(&payload);
        assert!(vs.push(&b1, Some(8)).is_none());
        assert!(vs.push(&b1tail, Some(16)).is_none());
        assert_eq!(vs.skipped, 1);
        assert!(!vs.synced);
        // Frame con VPS: sincroniza y recorta el prefijo anterior al VPS.
        let mut vps_payload = vec![0xFF, 0xFF];
        vps_payload.extend_from_slice(&[0x00, 0x00, 0x00, 0x01, 0x40, 0x01, 0x0C]);
        vps_payload.extend_from_slice(&[0x22; 80]);
        let b2a = video_body(2, 0, VIDEO_PAYLOAD_MAX, 0x33);
        let mut b2b = video_body(2, 0, vps_payload.len(), 0);
        b2b[VIDEO_SUB..].copy_from_slice(&vps_payload);
        assert!(vs.push(&b2a, Some(24)).is_none());
        let out = vs.push(&b2b, Some(32)).unwrap();
        assert!(vs.synced);
        assert_eq!(&out[..5], &[0x00, 0x00, 0x00, 0x01, 0x40]);
        assert_eq!(vs.kept, 1);
    }

    #[test]
    fn duplicate_packets_ignored() {
        let mut vs = VideoStream::new(false);
        let b = video_body(7, 0, 100, 0x44);
        assert!(vs.push(&b, Some(100)).is_some()); // terminal corta -> frame completo
        assert!(vs.push(&b, Some(100)).is_none()); // duplicado exacto
        assert_eq!(vs.packets, 2);
        assert_eq!(vs.kept, 1);
    }

    #[test]
    fn sei_strip_removes_39_40_keeps_rest() {
        // NALs: VPS(40>>1=32? no: type=(byte>>1)&0x3F) -> construir con tipos explícitos.
        fn nal(t: u8, body: &[u8]) -> Vec<u8> {
            let mut v = vec![0x00, 0x00, 0x00, 0x01, t << 1];
            v.extend_from_slice(body);
            v
        }
        let mut es = nal(32, &[1, 2]); // VPS
        es.extend_from_slice(&nal(39, &[9, 9, 9])); // SEI prefijo: fuera
        es.extend_from_slice(&nal(1, &[7])); // VCL: queda
        es.extend_from_slice(&nal(40, &[8, 8])); // SEI sufijo: fuera
        let out = strip_hevc_sei(&es);
        let mut expect = nal(32, &[1, 2]);
        expect.extend_from_slice(&nal(1, &[7]));
        assert_eq!(out, expect);
        // Sin start codes: se devuelve tal cual.
        assert_eq!(strip_hevc_sei(&[1, 2, 3]), vec![1, 2, 3]);
    }

    #[test]
    fn batch_reassemble_wrap_safe() {
        // Seq cruza el wrap de 16 bits: 0xFFF8, 0x0000, 0x0008.
        let pkts = vec![
            (0xFFF8u16, video_body(9, 0, VIDEO_PAYLOAD_MAX, 0x51)),
            (0x0000, video_body(9, 0, VIDEO_PAYLOAD_MAX, 0x52)),
            (0x0008, video_body(9, 1, 300, 0x53)),
        ];
        let (es, kept, dropped) = reassemble(&pkts, false);
        assert_eq!(kept, 1);
        assert_eq!(dropped, 0);
        assert_eq!(es.len(), VIDEO_PAYLOAD_MAX * 2 + 300);
        assert_eq!(es[0], 0x51);
        assert_eq!(es[VIDEO_PAYLOAD_MAX], 0x52);
    }

    #[test]
    fn worker_null_decoder_counts_and_stops() {
        let w = VideoWorker::new(|stats| Box::new(NullDecoder { stats }), 8);
        w.start();
        w.submit(vec![0x00, 0x00, 0x01, 0x40, 1, 2, 3]);
        std::thread::sleep(Duration::from_millis(150));
        w.stop();
        assert!(w.frame_slot.lock().unwrap().is_none());
    }

    #[test]
    fn queue_overflow_drops_the_whole_gop_and_asks_for_keyframe() {
        let w = VideoWorker::new(|stats| Box::new(NullDecoder { stats }), 2);
        // Sin start: la cola se llena. Tirar un chunk suelto rompía la cadena
        // HEVC; ahora se vacía el GOP y se pide keyframe.
        for i in 0..5 {
            w.submit(vec![i as u8; 10]);
        }
        assert!(w.queue_drops.load(Ordering::SeqCst) >= 3);
        assert!(
            w.take_keyframe_request(),
            "tras descartar un GOP hay que pedir keyframe"
        );
        assert!(!w.take_keyframe_request(), "el flag se consume una vez");
        // El worker sigue vivo y acepta el siguiente chunk.
        w.start();
        w.submit(vec![9u8; 10]);
        std::thread::sleep(Duration::from_millis(80));
        w.stop();
    }

    #[test]
    fn worker_rec_close_drops_handle_and_never_hangs_when_already_stopped() {
        let dir = std::env::temp_dir().join(format!("cometa-video-rec-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rec_path = dir.join("clip.hevc");
        let w = VideoWorker::new(|stats| Box::new(NullDecoder { stats }), 4);
        // Sin arrancar: set_record_path devuelve false y deja rec_closed=true.
        assert!(!w.set_record_path(None));
        assert!(w.wait_rec_closed(Duration::from_millis(50)));

        w.start();
        assert!(w.set_record_path(Some(rec_path.clone())));
        // Esperar a que el hilo cometa-rec procese Swap(Some).
        let t0 = std::time::Instant::now();
        while !w.recording.load(Ordering::SeqCst) && t0.elapsed() < Duration::from_secs(1) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(w.recording.load(Ordering::SeqCst));
        w.submit(vec![0x00, 0x00, 0x00, 0x01, 0x40, 0x01, 0xAA, 0xBB]);
        assert!(w.set_record_path(None));
        assert!(w.wait_rec_closed(Duration::from_secs(1)));
        assert_eq!(
            std::fs::read(&rec_path).unwrap(),
            vec![0x00, 0x00, 0x00, 0x01, 0x40, 0x01, 0xAA, 0xBB]
        );
        // Parar de nuevo cuando ya estaba parado no deja rec_closed colgado en false.
        assert!(w.set_record_path(None));
        assert!(w.wait_rec_closed(Duration::from_millis(100)));
        w.stop();
        std::fs::remove_dir_all(&dir).ok();
    }
}
