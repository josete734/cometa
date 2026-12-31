//! Alertas sonoras locales sintetizadas en PCM 16-bit (sin ficheros externos).
//! En Windows usa `PlaySoundW` en memoria (`SND_MEMORY`, `Win32_Media_Audio`);
//! en macOS usa `afplay`; en tests o con `COMETA_NO_AUDIO=1` es silencioso.

use std::f32::consts::TAU;
use std::sync::{Arc, OnceLock};

const SAMPLE_RATE: u32 = 22_050;

/// Avisos sonoros discretos de vuelo y detección.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AlertCue {
    Takeoff,
    Landing,
    Fauna,
    LowBattery,
    MotorLoad,
    LinkLost,
    LinkPoor,
    VideoPoor,
    Terrain,
    Traffic,
}

impl AlertCue {
    pub const ALL: [Self; 10] = [
        Self::Takeoff,
        Self::Landing,
        Self::Fauna,
        Self::LowBattery,
        Self::MotorLoad,
        Self::LinkLost,
        Self::LinkPoor,
        Self::VideoPoor,
        Self::Terrain,
        Self::Traffic,
    ];

    /// Secuencia de notas `(frecuencia_hz, duración_ms)` (0.0 Hz = silencio).
    fn notes(self) -> &'static [(f32, u32)] {
        match self {
            Self::Takeoff => &[(523.25, 80), (659.25, 80), (783.99, 140)],
            Self::Landing => &[(783.99, 80), (659.25, 80), (523.25, 160)],
            Self::Fauna => &[(880.0, 70), (0.0, 45), (1174.66, 110)],
            Self::LowBattery => &[(440.0, 140), (0.0, 80), (440.0, 140)],
            // A siren: the only one that asks for the hands right now.
            Self::MotorLoad => &[
                (1046.5, 90),
                (698.46, 90),
                (1046.5, 90),
                (698.46, 90),
                (1046.5, 180),
            ],
            Self::LinkPoor => &[(392.0, 100), (0.0, 55), (349.23, 100)],
            Self::VideoPoor => &[(587.33, 100)],
            Self::LinkLost => &[
                (349.23, 120),
                (0.0, 60),
                (349.23, 120),
                (0.0, 60),
                (293.66, 220),
            ],
            Self::Terrain => &[(261.63, 150), (0.0, 60), (220.0, 180)],
            Self::Traffic => &[(987.77, 70), (0.0, 50), (987.77, 70)],
        }
    }
}

/// Sintetiza el WAV PCM 16-bit mono (22 050 Hz) de un aviso con volumen `0.0..=1.0`.
pub fn synthesize_wav(cue: AlertCue, volume: f32) -> Vec<u8> {
    let vol = volume.clamp(0.0, 1.0);
    let mut pcm: Vec<i16> = Vec::new();
    for &(freq, ms) in cue.notes() {
        let count = ((SAMPLE_RATE as u64 * ms as u64) / 1000) as usize;
        let fade = (count / 10).clamp(1, 160);
        for i in 0..count {
            if freq <= 0.0 || vol <= 0.0 {
                pcm.push(0);
                continue;
            }
            let env = if i < fade {
                i as f32 / fade as f32
            } else if i + fade > count {
                (count - i) as f32 / fade as f32
            } else {
                1.0
            };
            let t = i as f32 / SAMPLE_RATE as f32;
            let sample = (TAU * freq * t).sin() * env * vol * 0.45;
            pcm.push((sample * i16::MAX as f32).round() as i16);
        }
    }

    let data_bytes = (pcm.len() * 2) as u32;
    let riff_size = 36u32.saturating_add(data_bytes);
    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&riff_size.to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes()); // PCM fmt chunk size
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes()); // byte rate
    wav.extend_from_slice(&2u16.to_le_bytes()); // block align
    wav.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());
    for s in pcm {
        wav.extend_from_slice(&s.to_le_bytes());
    }
    wav
}

/// The OS accepting a sound does not prove it was audible. The result cell is
/// set off the UI thread, after the platform routine reports success or failure.
#[derive(Debug)]
pub enum Dispatch {
    Suppressed,
    Submitted(Arc<OnceLock<bool>>),
    Failed,
}

pub fn dispatch(cue: AlertCue, volume: f32) -> Dispatch {
    if cfg!(test)
        || !volume.is_finite()
        || volume <= 0.01
        || std::env::var("COMETA_NO_AUDIO").as_deref() == Ok("1")
    {
        return Dispatch::Suppressed;
    }
    let result = Arc::new(OnceLock::new());
    let done = result.clone();
    match std::thread::Builder::new()
        .name("cometa-audio".into())
        .spawn(move || {
            let _ = done.set(play_blocking(&synthesize_wav(cue, volume)));
        }) {
        Ok(_) => Dispatch::Submitted(result),
        Err(_) => Dispatch::Failed,
    }
}

#[cfg(windows)]
fn play_blocking(wav: &[u8]) -> bool {
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_MEMORY, SND_NODEFAULT, SND_SYNC};
    // SAFETY: `wav` es un búfer RIFF/WAVE válido y permanece vivo durante `SND_SYNC`.
    unsafe {
        PlaySoundW(
            wav.as_ptr() as *const u16,
            std::ptr::null_mut(),
            SND_MEMORY | SND_SYNC | SND_NODEFAULT,
        ) != 0
    }
}

#[cfg(target_os = "macos")]
fn play_blocking(wav: &[u8]) -> bool {
    use std::io::Write;
    // Two simultaneous requests must never overwrite each other's sound.
    let Ok(mut file) = tempfile::Builder::new().suffix(".wav").tempfile() else {
        return false;
    };
    file.write_all(wav).is_ok()
        && crate::proc::command("/usr/bin/afplay")
            .arg(file.path())
            .status()
            .is_ok_and(|s| s.success())
}

#[cfg(not(any(windows, target_os = "macos")))]
fn play_blocking(_wav: &[u8]) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_cues_produce_valid_wav_headers() {
        for cue in AlertCue::ALL {
            let wav = synthesize_wav(cue, 0.8);
            assert!(wav.len() > 44, "wav demasiado corto para {cue:?}");
            assert_eq!(&wav[0..4], b"RIFF");
            assert_eq!(&wav[8..12], b"WAVE");
            assert_eq!(&wav[12..16], b"fmt ");
            assert_eq!(&wav[36..40], b"data");
            let data_len = u32::from_le_bytes([wav[40], wav[41], wav[42], wav[43]]) as usize;
            assert_eq!(wav.len(), 44 + data_len);
        }
    }

    #[test]
    fn no_two_cues_sound_the_same() {
        let heard: std::collections::HashSet<_> =
            AlertCue::ALL.map(|cue| synthesize_wav(cue, 0.8)).into();
        assert_eq!(heard.len(), AlertCue::ALL.len());
    }

    #[test]
    fn zero_volume_is_pure_silence() {
        let wav = synthesize_wav(AlertCue::Fauna, 0.0);
        assert!(wav[44..].iter().all(|&b| b == 0));
    }
}
