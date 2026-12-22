//! UI sounds synthesized in code and played with `PlaySoundW` (no asset files).

use std::f32::consts::TAU;
use std::sync::OnceLock;

use opit_core::audio::encode::encode_wav;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
use windows::core::PCWSTR;

use crate::platform::{Sound, Sounds};

const RATE: u32 = 44_100;
const NOTE_MS: u32 = 200;
const ATTACK_MS: u32 = 2;
const RELEASE_MS: u32 = 60;
/// A tapped wooden bar: frequency ratio, level and decay per second of each partial.
const PARTIALS: [(f32, f32, f32); 3] = [(1.0, 1.0, 26.0), (3.93, 0.3, 60.0), (9.2, 0.07, 120.0)];

#[derive(Clone, Copy)]
struct Note {
    hz: f32,
    start_ms: u32,
    gain: f32,
}

/// Volumes are set so that every cue sounds equally loud, whatever its pitch.
struct Cue {
    volume: f32,
    notes: &'static [Note],
}

const START: Cue = Cue {
    volume: 0.040,
    notes: &[Note { hz: 523.25, start_ms: 0, gain: 0.8 }, Note { hz: 783.99, start_ms: 85, gain: 0.9 }],
};
const DONE: Cue = Cue {
    volume: 0.038,
    notes: &[
        Note { hz: 783.99, start_ms: 0, gain: 0.8 },
        Note { hz: 783.99, start_ms: 70, gain: 0.5 },
        Note { hz: 1046.5, start_ms: 150, gain: 1.0 },
    ],
};
const CANCEL: Cue = Cue { volume: 0.0365, notes: &[Note { hz: 392.0, start_ms: 0, gain: 1.0 }] };
const ERROR: Cue = Cue {
    volume: 0.043,
    notes: &[Note { hz: 369.99, start_ms: 0, gain: 1.0 }, Note { hz: 311.13, start_ms: 120, gain: 1.0 }],
};

/// WAV files for every [`Sound`], built once. `SND_MEMORY | SND_ASYNC` reads the buffer while
/// playing, so it must live for the whole process: `'static` storage guarantees that.
static WAVS: OnceLock<[Vec<u8>; 4]> = OnceLock::new();

/// [`Sounds`] via the Win32 `PlaySoundW` API.
#[derive(Debug, Default, Clone, Copy)]
pub struct WinSounds;

impl WinSounds {
    pub fn new() -> Self {
        Self
    }

    /// Builds the WAV cache ahead of the first `play`.
    pub fn warm_up(&self) {
        wavs();
    }
}

impl Sounds for WinSounds {
    fn play(&self, sound: Sound) {
        let wav = &wavs()[index(sound)];
        if wav.is_empty() {
            return;
        }
        // SAFETY: `wav` is a complete RIFF/WAVE image in 'static memory, as SND_MEMORY requires.
        // With SND_ASYNC the call returns immediately; a later call replaces the playing sound.
        let ok = unsafe { PlaySoundW(PCWSTR(wav.as_ptr().cast()), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
        if !ok.as_bool() {
            tracing::debug!(?sound, "PlaySoundW failed");
        }
    }
}

fn index(sound: Sound) -> usize {
    match sound {
        Sound::Start => 0,
        Sound::Done => 1,
        Sound::Cancel => 2,
        Sound::Error => 3,
    }
}

fn wavs() -> &'static [Vec<u8>; 4] {
    WAVS.get_or_init(|| {
        [START, DONE, CANCEL, ERROR].map(|cue| {
            encode_wav(&render(&cue), RATE).unwrap_or_else(|e| {
                tracing::warn!(error = %e, "could not build a UI sound");
                Vec::new()
            })
        })
    })
}

fn render(cue: &Cue) -> Vec<i16> {
    let last = cue.notes.iter().map(|note| note.start_ms).max().unwrap_or(0);
    let mut mix = vec![0.0; (RATE * (last + NOTE_MS) / 1000) as usize];
    for note in cue.notes {
        let offset = (RATE * note.start_ms / 1000) as usize;
        for (out, sample) in mix[offset..].iter_mut().zip(tap(note.hz)) {
            *out += sample * note.gain;
        }
    }
    mix.into_iter().map(|sample| (sample * cue.volume * f32::from(i16::MAX)).round() as i16).collect()
}

/// One tap; starts and ends in silence, so it never clicks.
fn tap(hz: f32) -> impl Iterator<Item = f32> {
    let len = RATE * NOTE_MS / 1000;
    let edge = |samples: u32, ms: u32| {
        let part = (samples as f32 * 1000.0 / (RATE * ms) as f32).min(1.0);
        (part * TAU / 4.0).sin().powi(2)
    };
    (0..len).map(move |i| {
        let time = i as f32 / RATE as f32;
        let body: f32 = PARTIALS
            .iter()
            .map(|(ratio, level, decay)| level * (TAU * hz * ratio * time).sin() * (-decay * time).exp())
            .sum();
        body * edge(i, ATTACK_MS) * edge(len - 1 - i, RELEASE_MS)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peak(pcm: &[i16]) -> i16 {
        pcm.iter().map(|s| s.saturating_abs()).max().unwrap_or(0)
    }

    #[test]
    fn a_tap_is_short_and_fades_by_itself() {
        let pcm = render(&CANCEL);
        assert_eq!(pcm.len(), 8820);
        assert!(peak(&pcm[4410..]) < peak(&pcm) / 5, "still loud after 100 ms");
    }

    #[test]
    fn every_sound_is_a_short_wav() {
        for (i, wav) in wavs().iter().enumerate() {
            assert_eq!(&wav[..4], b"RIFF", "sound {i}");
            assert_eq!(&wav[8..12], b"WAVE", "sound {i}");
            let ms = (wav.len() - 44) as u32 / 2 * 1000 / RATE;
            assert!((150..=500).contains(&ms), "sound {i} is {ms} ms");
        }
    }

    #[test]
    fn cues_are_quiet_and_have_no_abrupt_edges() {
        for cue in [START, DONE, CANCEL, ERROR] {
            let pcm = render(&cue);
            assert_eq!(pcm[0], 0);
            assert_eq!(pcm[pcm.len() - 1], 0);
            assert!(peak(&pcm) < (0.115 * f32::from(i16::MAX)) as i16, "cue is too loud");
            let largest_step =
                pcm.windows(2).map(|pair| (i32::from(pair[1]) - i32::from(pair[0])).abs()).max().unwrap();
            assert!(largest_step < 450, "abrupt sample transition: {largest_step}");
        }
    }

    #[test]
    #[ignore = "writes a listening preview"]
    fn export_listening_preview() {
        let dir = std::path::PathBuf::from(std::env::var_os("OPIT_SOUND_PREVIEW_DIR").expect("preview directory"));
        std::fs::create_dir_all(&dir).unwrap();
        let mut combined = vec![0i16; RATE as usize / 4];
        for (name, cue) in [("start", START), ("done", DONE), ("cancel", CANCEL), ("error", ERROR)] {
            let pcm = render(&cue);
            std::fs::write(dir.join(format!("{name}.wav")), encode_wav(&pcm, RATE).unwrap()).unwrap();
            combined.extend(pcm);
            combined.resize(combined.len() + RATE as usize * 3 / 5, 0);
        }
        std::fs::write(dir.join("wooden-taps.wav"), encode_wav(&combined, RATE).unwrap()).unwrap();
    }

    /// Plays each sound. Run with `--ignored` (audible).
    #[test]
    #[ignore = "plays audio"]
    fn smoke_play_all() {
        let sounds = WinSounds::new();
        sounds.warm_up();
        for sound in [Sound::Start, Sound::Done, Sound::Cancel, Sound::Error] {
            println!("playing {sound:?}");
            sounds.play(sound);
            std::thread::sleep(std::time::Duration::from_millis(600));
        }
    }
}
