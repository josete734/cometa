//! Descarga de la caja negra (Blackbox) por MSP v2 en modo 100 % solo lectura.
//!
//! Only `MSP_DATAFLASH_READ` (71, uncompressed blocks of up to 4096 B) and
//! `MSP_STATUS_EX` to confirm that the board is still disarmed. Never erases.
//! Trocea las cabeceras ASCII `H Product:` sin añadir ninguna dependencia nueva.

use super::link::{FcLink, LinkError, REPLY_TIMEOUT};
use super::proto::{self, FlashSummary, Status};
use crate::update::sha256_hex;
use serde::Serialize;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Tamaño pedido en cada transacción `MSP_DATAFLASH_READ` (4 KiB).
pub const CHUNK_SIZE: u16 = 4096;
/// Plazo por bloque de 4 KiB.
const CHUNK_TIMEOUT: Duration = Duration::from_millis(800);
/// Reintentos por bloque ante timeout transitorio.
const CHUNK_RETRIES: u8 = 2;
/// A block must not borrow time from the next disarm check.
const ARM_CHECK: Duration = Duration::from_secs(1);
/// In-memory copy budget. A larger chip with fewer used bytes is fine.
const MAX_COPY_BYTES: u32 = 256 * 1024 * 1024;

/// Cabecera resumida de un registro encontrado dentro de un `.bbl`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BblLogSummary {
    pub index: usize,
    pub offset: usize,
    /// Tamaño útil del registro (sin el relleno `0xFF` de cola).
    pub size_bytes: usize,
    pub product: String,
    pub firmware: Option<String>,
    /// Fecha de `H Log start datetime` (`None` si no hay RTC / `0000-01-01`).
    pub log_start_datetime: Option<String>,
    /// Tensión de referencia en centivoltios (`H vbatref:403` = 4,03 V).
    pub vbatref_cv: Option<u16>,
    pub craft_name: Option<String>,
}

/// Resultado de una descarga `.bbl` verificada en disco.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BlackboxDownload {
    /// Reports are shared: only the file name leaves, never the user's folders.
    #[serde(serialize_with = "file_name_only")]
    pub path: PathBuf,
    pub bytes: usize,
    pub sha256: String,
    pub verified: bool,
    pub logs: Vec<BblLogSummary>,
}

fn file_name_only<S: serde::Serializer>(path: &Path, out: S) -> Result<S::Ok, S::Error> {
    let name = path.file_name().unwrap_or_default();
    out.serialize_str(&name.to_string_lossy())
}

/// Estado visible de la descarga de Blackbox en la UI del banco.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub enum BlackboxState {
    #[default]
    Idle,
    Downloading {
        done: u32,
        total: u32,
    },
    Done(BlackboxDownload),
    Cancelled,
    Failed(String),
}

/// The caller has just requested STATUS_EX and DATAFLASH_SUMMARY. Only a
/// verified, complete copy from a disarmed board may replace the destination.
pub fn download_to_file(
    link: &mut FcLink,
    status: Option<&Status>,
    flash: Option<FlashSummary>,
    output_path: &Path,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(u32, u32),
) -> Result<BlackboxDownload, DownloadError> {
    if !link.v2 {
        return Err(DownloadError::V1Fallback);
    }
    disarmed(status)?;
    let mut copy = CopyGuard {
        link,
        cancel,
        confirmed: Instant::now(),
    };
    let summary = flash.ok_or(DownloadError::NotReady)?;
    if !summary.supported
        || !summary.ready
        || summary.sectors == 0
        || summary.total_bytes == 0
        || !summary.total_bytes.is_multiple_of(summary.sectors)
        || summary.used_bytes > summary.total_bytes
    {
        return Err(DownloadError::NotReady);
    }
    let total = summary.used_bytes;
    if total == 0 {
        return Err(DownloadError::Empty);
    }
    if total > MAX_COPY_BYTES {
        return Err(DownloadError::TooLarge);
    }

    copy.check_cancelled()?;
    let mut data = Vec::new();
    data.try_reserve_exact(total as usize)
        .map_err(|_| DownloadError::NoMemory)?;
    let mut offset: u32 = 0;
    on_progress(0, total);

    while offset < total {
        let remaining = total - offset;
        let ask = remaining.min(CHUNK_SIZE as u32) as u16;
        let chunk = copy.chunk(offset, ask)?;
        if chunk.compress != 0 {
            return Err(DownloadError::CompressedChunk(chunk.compress));
        }
        if chunk.address != offset {
            return Err(DownloadError::AddressMismatch {
                expected: offset,
                got: chunk.address,
            });
        }
        if chunk.data.is_empty() {
            return Err(DownloadError::Truncated { got: offset, total });
        }
        if chunk.data.len() > usize::from(ask) {
            return Err(DownloadError::OversizedChunk);
        }
        // A board may return less than requested, never more.
        data.extend_from_slice(&chunk.data);
        offset += chunk.data.len() as u32;
        on_progress(offset, total);
        copy.confirm()?;
    }

    let logs = parse_bbl_headers(&data);
    copy.check()?;
    let sha256 = sha256_hex(&data);
    copy.save(output_path, &data)?;
    Ok(BlackboxDownload {
        path: output_path.to_path_buf(),
        bytes: data.len(),
        sha256,
        verified: true,
        logs,
    })
}

fn disarmed(status: Option<&Status>) -> Result<(), DownloadError> {
    match status {
        None => Err(DownloadError::UnknownArmState),
        Some(s) if s.armed() => Err(DownloadError::Armed),
        Some(_) => Ok(()),
    }
}

struct CopyGuard<'a> {
    link: &'a mut FcLink,
    cancel: &'a AtomicBool,
    confirmed: Instant,
}

impl CopyGuard<'_> {
    fn check_cancelled(&self) -> Result<(), DownloadError> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(DownloadError::Cancelled);
        }
        Ok(())
    }

    /// Only a new, valid STATUS_EX permits another block. A missing status
    /// ends this copy immediately, even if a later request might succeed.
    fn confirm(&mut self) -> Result<(), DownloadError> {
        self.check_cancelled()?;
        match self.link.request(proto::cmd::STATUS_EX, REPLY_TIMEOUT) {
            Ok(d) => disarmed(proto::status(&d).as_ref())?,
            Err(LinkError::Gone(e)) => return Err(DownloadError::LinkGone(e)),
            Err(_) => return Err(DownloadError::UnknownArmState),
        }
        self.confirmed = Instant::now();
        self.check_cancelled()
    }

    fn check(&mut self) -> Result<(), DownloadError> {
        if self.confirmed.elapsed() >= ARM_CHECK {
            self.confirm()
        } else {
            self.check_cancelled()
        }
    }

    fn chunk(&mut self, offset: u32, size: u16) -> Result<proto::DataflashChunk, DownloadError> {
        let mut retries = CHUNK_RETRIES;
        loop {
            self.check()?;
            let left = ARM_CHECK.saturating_sub(self.confirmed.elapsed());
            match self
                .link
                .read_dataflash_chunk(offset, size, CHUNK_TIMEOUT.min(left))
            {
                Ok(chunk) => return Ok(chunk),
                Err(LinkError::Timeout(_)) if retries > 0 => {
                    retries -= 1;
                    self.confirm()?;
                }
                Err(LinkError::Gone(e)) => return Err(DownloadError::LinkGone(e)),
                Err(e) => return Err(DownloadError::Protocol(e.to_string())),
            }
        }
    }

    /// Stage in the destination directory. NamedTempFile uses create_new and
    /// owns cleanup, even when writing, verification or the final check fails.
    fn save(&mut self, path: &Path, data: &[u8]) -> Result<(), DownloadError> {
        let io = |e: std::io::Error| DownloadError::Io(e.to_string());
        self.check()?;
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        std::fs::create_dir_all(parent).map_err(io)?;
        let mut tmp = tempfile::NamedTempFile::new_in(parent).map_err(io)?;
        let mut buffer = [0; 16 * 1024];
        for bytes in data.chunks(buffer.len()) {
            self.check()?;
            tmp.write_all(bytes).map_err(io)?;
        }
        tmp.as_file().sync_all().map_err(io)?;
        let mut disk = tmp.reopen().map_err(io)?;
        if disk.metadata().map_err(io)?.len() != data.len() as u64 {
            return Err(DownloadError::ShaMismatch);
        }
        for bytes in data.chunks(buffer.len()) {
            self.check()?;
            let read = &mut buffer[..bytes.len()];
            disk.read_exact(read).map_err(io)?;
            if read != bytes {
                return Err(DownloadError::ShaMismatch);
            }
        }
        drop(disk);
        // Close before Windows' rename. A cancellation during the last
        // blocked read or sync must still leave the old file untouched.
        let tmp = tmp.into_temp_path();
        self.confirm()?;
        tmp.persist(path).map_err(|e| io(e.error))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DownloadError {
    V1Fallback,
    UnknownArmState,
    Armed,
    NotReady,
    Empty,
    TooLarge,
    NoMemory,
    Cancelled,
    OversizedChunk,
    CompressedChunk(u8),
    AddressMismatch {
        expected: u32,
        got: u32,
    },
    LinkGone(String),
    Protocol(String),
    Io(String),
    ShaMismatch,
    /// La FC dejó de devolver datos antes del tamaño que anunció el resumen.
    Truncated {
        got: u32,
        total: u32,
    },
}

impl DownloadError {
    /// What the pilot reads. The exact cause goes to the log with `{:?}`.
    pub fn message(&self) -> String {
        match self {
            Self::V1Fallback => "Esta versión de Betaflight no deja copiar la caja negra.",
            Self::UnknownArmState => {
                "No se puede descargar hasta confirmar que la placa está desarmada."
            }
            Self::Armed => "No se descarga la caja negra con el dron armado.",
            Self::NotReady => "La memoria de la caja negra no está lista.",
            Self::Empty => "La caja negra está vacía.",
            Self::TooLarge => "La copia de la caja negra supera el límite de 256 MiB.",
            Self::NoMemory => "No hay memoria suficiente para copiar la caja negra.",
            Self::Cancelled => "Descarga cancelada.",
            Self::CompressedChunk(_)
            | Self::AddressMismatch { .. }
            | Self::ShaMismatch
            | Self::OversizedChunk => "Los datos no han llegado bien. Repite la descarga.",
            Self::LinkGone(_) => "El cable se ha soltado durante la descarga.",
            Self::Protocol(_) => "La placa ha dejado de contestar durante la descarga.",
            Self::Io(e) => return format!("No se pudo guardar la caja negra: {e}"),
            Self::Truncated { .. } => "La descarga se ha quedado a medias. Repítela.",
        }
        .into()
    }
}

const MARKER: &[u8] = b"H Product:";

/// Localiza todas las cabeceras `H Product:` dentro de un volcado `.bbl` y
/// extrae sus metadatos principales sin decodificar las tramas binarias.
pub fn parse_bbl_headers(data: &[u8]) -> Vec<BblLogSummary> {
    let mut offsets = Vec::new();
    let mut pos = 0;
    while pos + MARKER.len() <= data.len() {
        if let Some(rel) = find_bytes(&data[pos..], MARKER) {
            let abs = pos + rel;
            offsets.push(abs);
            pos = abs + MARKER.len();
        } else {
            break;
        }
    }

    offsets
        .iter()
        .enumerate()
        .map(|(index, &start)| {
            let raw_end = offsets.get(index + 1).copied().unwrap_or(data.len());
            let slice = &data[start..raw_end];
            // Recortar relleno 0xFF de flash borrada al final del segmento.
            let trimmed_len = slice
                .iter()
                .rposition(|&b| b != 0xFF)
                .map_or(0, |last| last + 1);

            let mut product = String::new();
            let mut firmware = None;
            let mut log_start_datetime = None;
            let mut vbatref_cv = None;
            let mut craft_name = None;

            let mut cursor = 0;
            while cursor < trimmed_len {
                let rest = &slice[cursor..trimmed_len];
                if !rest.starts_with(b"H ") {
                    break;
                }
                let line_end = rest.iter().position(|&b| b == b'\n').unwrap_or(rest.len());
                let line_bytes = &rest[..line_end];
                let line = String::from_utf8_lossy(line_bytes)
                    .trim_end_matches('\r')
                    .to_string();
                if let Some((key, val)) = line[2..].split_once(':') {
                    let val = val.trim();
                    match key {
                        "Product" => product = val.to_string(),
                        "Firmware revision" if !val.is_empty() => {
                            firmware = Some(val.to_string());
                        }
                        "Log start datetime"
                            if !val.is_empty() && !val.starts_with("0000-01-01") =>
                        {
                            log_start_datetime = Some(val.to_string());
                        }
                        "vbatref" => {
                            vbatref_cv = val.parse::<u16>().ok();
                        }
                        "Craft name" if !val.is_empty() => {
                            craft_name = Some(val.to_string());
                        }
                        _ => {}
                    }
                }
                cursor += line_end + usize::from(line_end < rest.len());
            }

            BblLogSummary {
                index,
                offset: start,
                size_bytes: trimmed_len,
                product,
                firmware,
                log_start_datetime,
                vbatref_cv,
                craft_name,
            }
        })
        .collect()
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench::link::{is_allowed, FcLink};
    use crate::bench::mock::{MockFc, Scenario};
    use crate::bench::proto::cmd;
    use std::sync::Arc;

    fn summary(used_bytes: u32) -> FlashSummary {
        FlashSummary {
            supported: true,
            ready: true,
            sectors: 256,
            total_bytes: 16_777_216,
            used_bytes,
        }
    }

    fn board() -> MockFc {
        let mut sc = Scenario::usb_only();
        sc.flash_data = vec![42; 8];
        sc.flash_used = 8;
        sc.flash_max_chunk = 4;
        MockFc::new(sc)
    }

    // Intercept small single-frame replies before they reach the real MSP
    // parser. Returning zero simulates silence without spinning on the CPU.
    struct Cable<F>(MockFc, F);

    impl<F> Write for Cable<F> {
        fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
            self.0.write(data)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            self.0.flush()
        }
    }

    impl<F: FnMut(u16, &mut [u8], usize) -> usize> Read for Cable<F> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            match self.0.read(buf) {
                Ok(n) => {
                    let cmd = *self.0.shared.lock().unwrap().received.last().unwrap();
                    Ok(self.1(cmd, buf, n))
                }
                Err(e) if e.kind() == std::io::ErrorKind::TimedOut => Ok(0),
                Err(e) => Err(e),
            }
        }
    }

    fn cable(
        fc: MockFc,
        filter: impl FnMut(u16, &mut [u8], usize) -> usize + Send + 'static,
    ) -> FcLink {
        FcLink::new(Box::new(Cable(fc, filter)))
    }

    fn download(
        link: &mut FcLink,
        flash: FlashSummary,
        out: &Path,
    ) -> Result<BlackboxDownload, DownloadError> {
        download_to_file(
            link,
            Some(&Status::default()),
            Some(flash),
            out,
            &AtomicBool::new(false),
            |_, _| {},
        )
    }

    fn synthetic_bbl() -> Vec<u8> {
        let mut buf = Vec::new();
        // Registro 0 en offset 0 con fecha y vbatref 403 (4,03 V)
        buf.extend_from_slice(
            b"H Product:Blackbox flight data recorder by Nicholas Sherlock\n\
              H Firmware revision:Betaflight 4.5.3 (0e533ba76) STM32G47X\n\
              H Craft name:Meteor75 Pro\n\
              H Log start datetime:2026-01-15T10:20:30.000+00:00\n\
              H vbatref:403\n\
              I\x01\x02\x03\x04binary-log-zero-payload",
        );
        // Relleno 0xFF hasta el offset 4096 (simula alineación de páginas flash)
        buf.resize(4096, 0xFF);
        // Registro 1 en offset 4096 sin RTC (0000-01-01) y vbatref 422 (4,22 V)
        buf.extend_from_slice(
            b"H Product:Blackbox flight data recorder by Nicholas Sherlock\n\
              H Firmware revision:Betaflight 4.5.3 (0e533ba76) STM32G47X\n\
              H Craft name:Meteor75 Pro\n\
              H Log start datetime:0000-01-01T00:00:00.000+00:00\n\
              H vbatref:422\n",
        );
        // Añadir carga binaria de ~6 KB para forzar varias peticiones fragmentadas.
        for i in 0..6013usize {
            buf.push((i % 251) as u8);
        }
        buf
    }

    #[test]
    fn fragmented_download_verifies_sha256_and_splits_h_product_headers() {
        let bbl = synthetic_bbl();
        let mut scenario = Scenario::usb_only();
        scenario.flash_used = bbl.len() as u32;
        scenario.flash_data = bbl.clone();
        // Simular que la FC trunca cada respuesta a 1500 B aunque pidamos 4096 B.
        scenario.flash_max_chunk = 1500;

        let fc = MockFc::new(scenario);
        let log = fc.log();
        let mut link = FcLink::new(Box::new(fc));
        assert_eq!(link.handshake(), Ok((1, 46)));
        assert!(link.v2);

        let status = proto::status(&link.request(cmd::STATUS_EX, CHUNK_TIMEOUT).unwrap()).unwrap();
        let flash =
            proto::dataflash_summary(&link.request(cmd::DATAFLASH_SUMMARY, CHUNK_TIMEOUT).unwrap());

        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("test.bbl");
        let cancel = AtomicBool::new(false);
        let mut progress = Vec::new();

        let dl = download_to_file(&mut link, Some(&status), flash, &out, &cancel, |d, t| {
            progress.push((d, t));
        })
        .unwrap();

        assert!(dl.verified);
        assert_eq!(dl.bytes, bbl.len());
        assert_eq!(dl.sha256, sha256_hex(&bbl));
        assert_eq!(std::fs::read(&out).unwrap(), bbl);

        // Progreso monotónico y completo (7+ bloques por el truncado a 1500 B).
        assert!(progress.len() >= 8, "{progress:?}");
        assert_eq!(progress.first(), Some(&(0, bbl.len() as u32)));
        assert_eq!(progress.last(), Some(&(bbl.len() as u32, bbl.len() as u32)));
        assert!(progress.windows(2).all(|w| w[0].0 <= w[1].0));

        // Troceo de cabeceras H Product:
        assert_eq!(dl.logs.len(), 2);
        assert_eq!(dl.logs[0].offset, 0);
        assert_eq!(
            dl.logs[0].log_start_datetime.as_deref(),
            Some("2026-01-15T10:20:30.000+00:00")
        );
        assert_eq!(dl.logs[0].vbatref_cv, Some(403));
        assert_eq!(dl.logs[0].craft_name.as_deref(), Some("Meteor75 Pro"));
        assert!(dl.logs[0].size_bytes < 4096, "recorta relleno 0xFF");

        assert_eq!(dl.logs[1].offset, 4096);
        assert_eq!(dl.logs[1].log_start_datetime, None, "0000-01-01 = sin RTC");
        assert_eq!(dl.logs[1].vbatref_cv, Some(422));

        // Lista blanca: cero comandos prohibidos (nunca MSP_DATAFLASH_ERASE = 72).
        let received = log.lock().unwrap().received.clone();
        // After the handshake, initial status and summary: a status per
        // block plus one last confirmation before the atomic replacement.
        let blocks = progress.len() - 1;
        let mut expected = [cmd::DATAFLASH_READ, cmd::STATUS_EX].repeat(blocks);
        expected.push(cmd::STATUS_EX);
        assert_eq!(&received[3..], expected);
        assert!(received.contains(&cmd::DATAFLASH_READ));
        assert!(!received.contains(&72));
        assert!(received.iter().all(|c| is_allowed(*c)));
    }

    #[test]
    fn rejects_inconsistent_or_excessive_sizes_before_progress_or_any_request() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("size.bbl");
        let mut link = FcLink::new(Box::new(board()));
        for flash in [
            FlashSummary {
                sectors: 0,
                ..summary(4)
            },
            FlashSummary {
                total_bytes: 0,
                ..summary(0)
            },
            FlashSummary {
                total_bytes: 1025,
                ..summary(4)
            },
            FlashSummary {
                total_bytes: 256,
                ..summary(257)
            },
            FlashSummary {
                supported: false,
                ..summary(4)
            },
            FlashSummary {
                ready: false,
                ..summary(4)
            },
        ] {
            assert_eq!(
                download(&mut link, flash, &path),
                Err(DownloadError::NotReady)
            );
        }
        assert_eq!(
            download(&mut link, summary(0), &path),
            Err(DownloadError::Empty)
        );
        let large = FlashSummary {
            total_bytes: 512 * 1024 * 1024,
            ..summary(4)
        };
        for used_bytes in [MAX_COPY_BYTES + 1, large.total_bytes] {
            let result = download_to_file(
                &mut link,
                Some(&Status::default()),
                Some(FlashSummary {
                    used_bytes,
                    ..large
                }),
                &path,
                &AtomicBool::new(false),
                |_, _| panic!("untrusted size reached the progress callback"),
            );
            assert_eq!(result, Err(DownloadError::TooLarge));
        }
        assert_eq!(link.sent, 0);
        assert!(!path.exists());
        assert_eq!(download(&mut link, large, &path).unwrap().bytes, 4);
    }

    #[test]
    fn an_oversized_reply_is_not_trimmed_to_look_verified() {
        use crate::drivers::betaflight::msp::{MspPacket, MspPacketData, MspPacketDirection};
        let mut link = cable(board(), |code, buf, _| {
            assert_eq!(code, cmd::DATAFLASH_READ);
            let reply = MspPacket {
                cmd: code,
                direction: MspPacketDirection::FromFlightController,
                data: MspPacketData::from(&[0, 0, 0, 0, 2, 0, 0, 42, 42][..]),
            };
            let n = reply.packet_size_bytes_v2();
            reply.serialize_v2(&mut buf[..n]).unwrap();
            n
        });
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("extra.bbl");
        assert_eq!(
            download(&mut link, summary(1), &out),
            Err(DownloadError::OversizedChunk)
        );
        assert!(!out.exists());
    }

    #[test]
    fn a_single_block_and_the_first_of_two_both_need_a_new_disarmed_status() {
        for size in [4, 8] {
            for why in [
                DownloadError::Armed,
                DownloadError::UnknownArmState,
                DownloadError::Cancelled,
            ] {
                let fc = board();
                let log = fc.log();
                let mut link = FcLink::new(Box::new(fc));
                let cancel = AtomicBool::new(false);
                let dir = tempfile::tempdir().unwrap();
                let out = dir.path().join("cut.bbl");
                std::fs::write(&out, b"old").unwrap();
                let result = download_to_file(
                    &mut link,
                    Some(&Status::default()),
                    Some(summary(size)),
                    &out,
                    &cancel,
                    |done, _| {
                        if done == 4 {
                            match why {
                                DownloadError::Armed => {
                                    log.lock().unwrap().next = Some(Scenario::armed())
                                }
                                DownloadError::UnknownArmState => {
                                    let mut malformed = Scenario::usb_only();
                                    malformed.flag_count = 0;
                                    log.lock().unwrap().next = Some(malformed);
                                }
                                _ => cancel.store(true, Ordering::Relaxed),
                            }
                        }
                    },
                );
                let mut expected = vec![cmd::DATAFLASH_READ];
                if why != DownloadError::Cancelled {
                    expected.push(cmd::STATUS_EX);
                }
                assert_eq!(result, Err(why));
                assert_eq!(log.lock().unwrap().received, expected);
                assert_eq!(std::fs::read(&out).unwrap(), b"old");
                assert_eq!(dir.path().read_dir().unwrap().count(), 1);
            }
        }
    }

    #[test]
    fn a_missing_status_is_terminal_even_if_the_next_one_would_succeed() {
        let fc = board();
        let log = fc.log();
        let mut lost = false;
        let mut link = cable(fc, move |code, _, n| {
            if code == cmd::STATUS_EX && !std::mem::replace(&mut lost, true) {
                0
            } else {
                n
            }
        });
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("silent.bbl");
        assert_eq!(
            download(&mut link, summary(8), &out),
            Err(DownloadError::UnknownArmState)
        );
        assert_eq!(
            log.lock().unwrap().received,
            [cmd::DATAFLASH_READ, cmd::STATUS_EX]
        );
        assert!(!out.exists());
    }

    #[test]
    fn retrying_a_block_requires_a_new_confirmation_first() {
        for armed in [false, true] {
            let fc = board();
            let log = fc.log();
            let later = log.clone();
            let mut lost = false;
            let mut link = cable(fc, move |code, _, n| {
                if code == cmd::DATAFLASH_READ && !std::mem::replace(&mut lost, true) {
                    if armed {
                        later.lock().unwrap().next = Some(Scenario::armed());
                    }
                    return 0;
                }
                n
            });
            let dir = tempfile::tempdir().unwrap();
            let out = dir.path().join("retry.bbl");
            let result = download(&mut link, summary(4), &out);
            let mut expected = vec![cmd::DATAFLASH_READ, cmd::STATUS_EX];
            if armed {
                assert_eq!(result, Err(DownloadError::Armed));
                assert!(!out.exists());
            } else {
                assert!(result.unwrap().verified);
                assert_eq!(std::fs::read(out).unwrap(), [42; 4]);
                expected.extend([cmd::DATAFLASH_READ, cmd::STATUS_EX, cmd::STATUS_EX]);
            }
            assert_eq!(log.lock().unwrap().received, expected);
        }
    }

    #[test]
    fn a_stale_initial_confirmation_cannot_authorise_even_the_first_block() {
        let fc = MockFc::new(Scenario::armed());
        let log = fc.log();
        let mut link = FcLink::new(Box::new(fc));
        let mut copy = CopyGuard {
            link: &mut link,
            cancel: &AtomicBool::new(false),
            confirmed: Instant::now() - ARM_CHECK,
        };
        assert_eq!(copy.chunk(0, 4), Err(DownloadError::Armed));
        assert_eq!(log.lock().unwrap().received, [cmd::STATUS_EX]);
    }

    #[test]
    fn the_last_check_can_still_abort_after_the_file_was_staged() {
        for why in [
            DownloadError::Cancelled,
            DownloadError::Armed,
            DownloadError::UnknownArmState,
        ] {
            let dir = tempfile::tempdir().unwrap();
            let out = dir.path().join("old.bbl");
            let sibling = out.with_extension("bbl.tmp");
            std::fs::write(&out, b"old").unwrap();
            std::fs::write(&sibling, b"someone else's file").unwrap();
            let fc = board();
            let log = fc.log();
            let cancel = Arc::new(AtomicBool::new(false));
            let stop = cancel.clone();
            let fault = why.clone();
            let mut first = true;
            let mut link = cable(fc, move |code, _, n| {
                if code == cmd::STATUS_EX {
                    if std::mem::take(&mut first) {
                        if fault == DownloadError::Armed {
                            log.lock().unwrap().next = Some(Scenario::armed());
                        }
                    } else if fault == DownloadError::UnknownArmState {
                        return 0;
                    } else {
                        stop.store(fault == DownloadError::Cancelled, Ordering::Relaxed);
                    }
                }
                n
            });
            let result = download_to_file(
                &mut link,
                Some(&Status::default()),
                Some(summary(4)),
                &out,
                &cancel,
                |_, _| {},
            );
            assert_eq!(result, Err(why));
            assert_eq!(std::fs::read(&out).unwrap(), b"old");
            assert_eq!(std::fs::read(&sibling).unwrap(), b"someone else's file");
            assert_eq!(dir.path().read_dir().unwrap().count(), 2);
        }
    }

    #[test]
    fn neither_success_nor_a_failed_rename_touches_a_preexisting_sibling() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("copy.bbl");
        let sibling = path.with_extension("bbl.tmp");
        std::fs::write(&sibling, b"unrelated").unwrap();
        let mut link = FcLink::new(Box::new(board()));
        std::fs::create_dir(&path).unwrap();
        assert!(matches!(
            download(&mut link, summary(8), &path),
            Err(DownloadError::Io(_))
        ));
        assert!(path.is_dir());
        assert_eq!(std::fs::read(&sibling).unwrap(), b"unrelated");
        assert_eq!(dir.path().read_dir().unwrap().count(), 2);
        std::fs::remove_dir(&path).unwrap();
        std::fs::write(&path, b"previous").unwrap();
        assert!(download(&mut link, summary(8), &path).unwrap().verified);
        assert_eq!(std::fs::read(&path).unwrap(), [42; 8]);
        assert_eq!(std::fs::read(&sibling).unwrap(), b"unrelated");
        assert_eq!(dir.path().read_dir().unwrap().count(), 2);
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_at_the_old_tmp_name_is_never_followed_or_removed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("copy.bbl");
        let sibling = path.with_extension("bbl.tmp");
        let target = dir.path().join("original");
        std::fs::write(&target, b"unrelated").unwrap();
        std::os::unix::fs::symlink(&target, &sibling).unwrap();
        let mut link = FcLink::new(Box::new(board()));
        assert!(download(&mut link, summary(8), &path).unwrap().verified);
        assert_eq!(std::fs::read(&path).unwrap(), [42; 8]);
        assert_eq!(std::fs::read_link(&sibling).unwrap(), target);
        assert_eq!(std::fs::read(&target).unwrap(), b"unrelated");
        assert_eq!(dir.path().read_dir().unwrap().count(), 3);
    }

    /// Si la FC anuncia más bytes de los que entrega, el fichero no se acepta
    /// como verificado: antes se marcaba `verified: true` con datos truncados.
    #[test]
    fn a_short_download_is_rejected_instead_of_being_marked_verified() {
        let bbl = synthetic_bbl();
        let mut scenario = Scenario::usb_only();
        // Anuncia el doble de lo que hay: la FC se queda sin datos a mitad.
        scenario.flash_used = (bbl.len() as u32) * 2;
        scenario.flash_data = bbl.clone();

        let fc = MockFc::new(scenario);
        let mut link = FcLink::new(Box::new(fc));
        assert_eq!(link.handshake(), Ok((1, 46)));

        let status = proto::status(&link.request(cmd::STATUS_EX, CHUNK_TIMEOUT).unwrap()).unwrap();
        let flash =
            proto::dataflash_summary(&link.request(cmd::DATAFLASH_SUMMARY, CHUNK_TIMEOUT).unwrap());

        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("short.bbl");
        let cancel = AtomicBool::new(false);
        let err = download_to_file(&mut link, Some(&status), flash, &out, &cancel, |_, _| {})
            .expect_err("una descarga corta no puede darse por buena");
        assert!(
            matches!(err, DownloadError::Truncated { got, total } if got == bbl.len() as u32 && total == bbl.len() as u32 * 2),
            "{err:?}"
        );
    }

    #[test]
    fn refuses_download_on_v1_or_when_armed_or_cancelled() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("nope.bbl");
        let cancel = AtomicBool::new(false);
        let flash = Some(summary(4096));
        let disarmed = Status::default();

        // 1. Sesión caída a MSP v1 -> rechazo sin enviar DATAFLASH_READ.
        let mut fc_v1 = MockFc::new(Scenario::usb_only());
        fc_v1.v1_only = true;
        let log_v1 = fc_v1.log();
        let mut link_v1 = FcLink::new(Box::new(fc_v1));
        link_v1.handshake().unwrap();
        assert!(!link_v1.v2);
        assert_eq!(
            download_to_file(
                &mut link_v1,
                Some(&disarmed),
                flash,
                &out,
                &cancel,
                |_, _| {}
            ),
            Err(DownloadError::V1Fallback)
        );
        assert!(!log_v1
            .lock()
            .unwrap()
            .received
            .contains(&cmd::DATAFLASH_READ));

        // 2. Dron armado -> rechazo.
        let mut link = FcLink::new(Box::new(MockFc::new(Scenario::armed())));
        let armed = Status {
            mode_flags: 1,
            ..Default::default()
        };
        assert_eq!(
            download_to_file(&mut link, Some(&armed), flash, &out, &cancel, |_, _| {}),
            Err(DownloadError::Armed)
        );

        // 3. Sin MSP_STATUS -> rechazo.
        assert_eq!(
            download_to_file(&mut link, None, flash, &out, &cancel, |_, _| {}),
            Err(DownloadError::UnknownArmState)
        );

        // 4. Cancelado antes del primer bloque -> Cancelled.
        cancel.store(true, Ordering::Relaxed);
        assert_eq!(
            download_to_file(&mut link, Some(&disarmed), flash, &out, &cancel, |_, _| {}),
            Err(DownloadError::Cancelled)
        );
    }
}
