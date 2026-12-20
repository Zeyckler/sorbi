//! Subtle synthesized water-droplet sound for optional reminders.

use std::f32::consts::TAU;
use std::sync::OnceLock;

const SAMPLE_RATE: u32 = 22_050;

/// Synthesizes a short, gentle water-droplet "bloop" as a 16-bit mono PCM WAV.
fn drop_wav() -> Vec<u8> {
    let samples = (SAMPLE_RATE as usize * 95) / 1000;
    let data_len = (samples * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    out.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());

    let mut phase = 0.0_f32;
    let fade_in = (SAMPLE_RATE as f32 * 0.008).max(1.0);
    let fade_out = (SAMPLE_RATE as f32 * 0.010).max(1.0);
    for i in 0..samples {
        let u = i as f32 / samples as f32;
        let freq = 420.0 + 660.0 * (u * u);
        phase += TAU * freq / SAMPLE_RATE as f32;
        let attack = (i as f32 / fade_in).min(1.0);
        let release = ((samples - 1 - i) as f32 / fade_out).min(1.0);
        let env = attack * release * (-u * 4.2).exp();
        let sample = (phase.sin() * env * 0.26 * i16::MAX as f32).round().clamp(i16::MIN as f32, i16::MAX as f32) as i16;
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
}

fn wav_bytes() -> &'static [u8] {
    static WAV: OnceLock<Vec<u8>> = OnceLock::new();
    WAV.get_or_init(drop_wav)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn temp_wav() -> Option<std::path::PathBuf> {
    let path = std::env::temp_dir().join("sorbi-drop.wav");
    let wav = wav_bytes();
    if std::fs::metadata(&path).ok().is_some_and(|m| m.len() == wav.len() as u64) {
        return Some(path);
    }
    std::fs::write(&path, wav).ok().map(|()| path)
}

/// Plays the droplet sound without blocking the UI thread.
pub fn play() {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "winmm")]
        unsafe extern "system" {
            fn PlaySoundW(sound: *const u8, module: *mut core::ffi::c_void, flags: u32) -> i32;
        }
        const SND_ASYNC: u32 = 0x0001;
        const SND_NODEFAULT: u32 = 0x0002;
        const SND_MEMORY: u32 = 0x0004;
        let wav = wav_bytes();
        // SAFETY: `wav` is `'static` (`OnceLock`) so the memory stays valid while `SND_ASYNC` plays it.
        let _ = unsafe { PlaySoundW(wav.as_ptr(), std::ptr::null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
    }

    #[cfg(target_os = "macos")]
    {
        let Some(path) = temp_wav() else { return };
        if let Ok(mut child) = std::process::Command::new("afplay").arg(&path).spawn() {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
    }

    #[cfg(target_os = "linux")]
    {
        let Some(path) = temp_wav() else { return };
        for cmd in ["pw-play", "paplay", "aplay"] {
            let mut command = std::process::Command::new(cmd);
            if cmd == "aplay" {
                command.arg("-q");
            }
            if let Ok(mut child) = command.arg(&path).spawn() {
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn droplet_wav_is_valid_and_gentle() {
        let wav = drop_wav();
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(&wav[36..40], b"data");
        let data_len = u32::from_le_bytes(wav[40..44].try_into().unwrap()) as usize;
        assert_eq!(wav.len(), 44 + data_len);
        let peak = wav[44..].as_chunks::<2>().0.iter().map(|&c| i16::from_le_bytes(c).abs()).max().unwrap_or(0);
        assert!(peak > 500 && peak <= 12_000, "unexpected peak amplitude: {peak}");
    }
}
