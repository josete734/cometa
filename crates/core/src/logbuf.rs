//! Ring buffer de log en memoria para el panel de registro + fichero en disco con rotación.
//! Port de `ally_neo/logbuf.py` y del logging de `__main__.py`.
//!
//! Los hilos de fondo (BLE/Wi-Fi/sesión/HEVC) añaden aquí; la UI drena en su tick.

use std::collections::VecDeque;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Debug = 10,
    Info = 20,
    Warn = 30,
    Error = 40,
    Crit = 50,
}

impl Level {
    pub fn name(self) -> &'static str {
        match self {
            Level::Debug => "DEBUG",
            Level::Info => "INFO",
            Level::Warn => "WARN",
            Level::Error => "ERROR",
            Level::Crit => "CRIT",
        }
    }
}

#[derive(Debug, Clone)]
pub struct LogLine {
    pub seq: u64,
    pub level: Level,
    pub stamp: String,
    pub text: String,
}

/// Ring acotado de líneas (seq, nivel, HH:MM:SS.mmm, texto).
pub struct LogBuffer {
    inner: Mutex<Inner>,
}

struct Inner {
    lines: VecDeque<LogLine>,
    seq: u64,
    maxlen: usize,
}

impl LogBuffer {
    pub fn new(maxlen: usize) -> Self {
        assert!(maxlen >= 2, "maxlen too small");
        Self {
            inner: Mutex::new(Inner {
                lines: VecDeque::new(),
                seq: 0,
                maxlen,
            }),
        }
    }

    pub fn append(&self, level: Level, text: impl Into<String>) {
        let now = chrono::Local::now();
        let stamp = now.format("%H:%M:%S%.3f").to_string();
        let mut inner = self.inner.lock().unwrap();
        inner.seq += 1;
        let seq = inner.seq;
        if inner.lines.len() >= inner.maxlen {
            inner.lines.pop_front();
        }
        inner.lines.push_back(LogLine {
            seq,
            level,
            stamp,
            text: text.into(),
        });
    }

    /// Líneas con seq > since_seq y el último seq (thread-safe).
    pub fn drain_since(&self, since_seq: u64) -> (Vec<LogLine>, u64) {
        let inner = self.inner.lock().unwrap();
        let items: Vec<LogLine> = inner
            .lines
            .iter()
            .filter(|l| l.seq > since_seq)
            .cloned()
            .collect();
        (items, inner.seq)
    }

    pub fn recent(&self, limit: usize) -> Vec<LogLine> {
        let inner = self.inner.lock().unwrap();
        inner
            .lines
            .iter()
            .rev()
            .take(limit)
            .rev()
            .cloned()
            .collect()
    }

    pub fn clear(&self) {
        self.inner.lock().unwrap().lines.clear();
    }
}

impl Default for LogBuffer {
    fn default() -> Self {
        Self::new(1200)
    }
}

/// Nivel a partir de la etiqueta del mensaje, para que los filtros Avisos/Errores sirvan.
pub fn level_from_msg(msg: &str) -> Level {
    let head: String = msg.chars().take(40).collect::<String>().to_lowercase();
    if head.starts_with("[error]") || head.starts_with("[crash]") {
        return Level::Error;
    }
    const WARN_WORDS: [&str; 7] = [
        "rechazad",
        "bloquead",
        "perdido",
        "sin respuesta",
        "desconectado",
        "silencio",
        "fuera de límite",
    ];
    let lower = msg.to_lowercase();
    if head.starts_with("[warn]")
        || head.starts_with("[failsafe]")
        || head.starts_with("[geo]")
        || WARN_WORDS.iter().any(|w| lower.contains(w))
    {
        return Level::Warn;
    }
    Level::Info
}

/// Fichero de log con rotación simple (5 MB × 2) y sello fecha + ms.
pub struct LogFile {
    path: PathBuf,
    fh: Option<std::fs::File>,
}

impl LogFile {
    const MAX_BYTES: u64 = 5 * 1024 * 1024;

    pub fn new(path: impl AsRef<Path>) -> std::io::Result<Self> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let fh = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)?;
        Ok(Self { path, fh: Some(fh) })
    }

    pub fn write(&mut self, level: Level, text: &str) {
        let Some(fh) = self.fh.as_mut() else { return };
        let now = chrono::Local::now();
        let line = format!(
            "{} {:5} {}\n",
            now.format("%Y-%m-%d %H:%M:%S%.3f"),
            level.name(),
            text
        );
        if fh.write_all(line.as_bytes()).is_err() {
            self.fh = None;
            return;
        }
        let _ = fh.flush();
        if let Ok(meta) = std::fs::metadata(&self.path) {
            if meta.len() > Self::MAX_BYTES {
                self.fh = None;
                let old = self.path.with_extension("log.1");
                let _ = std::fs::rename(&self.path, &old);
                self.fh = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&self.path)
                    .ok();
            }
        }
    }
}

/// Hook de pánico: deja rastro en crash.log antes de morir (como faulthandler del original).
pub fn install_crash_hook(config_dir: &Path) {
    let path = config_dir.join("crash.log");
    std::panic::set_hook(Box::new(move |info| {
        let now = chrono::Local::now();
        let thread = std::thread::current();
        let msg = format!(
            "{} [crash] Cometa {} hilo {:?}: {}\n{}\n",
            now.format("%Y-%m-%d %H:%M:%S%.3f"),
            crate::VERSION,
            thread.name(),
            info,
            std::backtrace::Backtrace::force_capture()
        );
        // Un bucle de pánicos no debe llenar el disco: a partir de 1 MB se aparta.
        if std::fs::metadata(&path).is_ok_and(|m| m.len() > 1024 * 1024) {
            let _ = std::fs::rename(&path, path.with_extension("log.1"));
        }
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
        {
            let _ = f.write_all(msg.as_bytes());
        }
        eprintln!("{msg}");
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_drain_and_bounds() {
        let buf = LogBuffer::new(4);
        for i in 0..6 {
            buf.append(Level::Info, format!("line {i}"));
        }
        let (lines, seq) = buf.drain_since(0);
        assert_eq!(lines.len(), 4);
        assert_eq!(seq, 6);
        assert_eq!(lines[0].text, "line 2");
        let (lines2, _) = buf.drain_since(5);
        assert_eq!(lines2.len(), 1);
        assert_eq!(lines2[0].text, "line 5");
        assert_eq!(buf.recent(2).len(), 2);
        buf.clear();
        assert!(buf.drain_since(0).0.is_empty());
    }

    #[test]
    fn level_from_msg_tags() {
        assert_eq!(level_from_msg("[error] algo"), Level::Error);
        assert_eq!(level_from_msg("[warn] cuidado"), Level::Warn);
        assert_eq!(level_from_msg("[failsafe] descenso"), Level::Warn);
        assert_eq!(level_from_msg("enlace perdido hace 8 s"), Level::Warn);
        assert_eq!(level_from_msg("[hb] tx=1 rx=2"), Level::Info);
    }
}
