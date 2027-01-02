use std::f32::consts::TAU;
use std::sync::{Condvar, Mutex, OnceLock};

const SAMPLE_RATE: u32 = 44_100;

#[derive(Debug, Clone)]
struct SoundRequest {
    style: String,
    cue: SoundCue,
    volume_pct: u8,
}

struct SoundWorker {
    pending: Mutex<Option<SoundRequest>>,
    wake: Condvar,
}

static SOUND_WORKER: OnceLock<&'static SoundWorker> = OnceLock::new();

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundCue {
    ResetReminder,
    ResetUrgent,
    LowQuotaWarn,
    LowQuotaCritical,
    Test,
}

#[derive(Debug, Clone, Copy)]
struct NoteSpec {
    start_ms: u32,
    duration_ms: u32,
    freq_hz: f32,
    gain: f32,
    overtone_mix: f32,
}

fn sound_worker() -> &'static SoundWorker {
    SOUND_WORKER.get_or_init(|| {
        let worker: &'static SoundWorker = Box::leak(Box::new(SoundWorker {
            pending: Mutex::new(None),
            wake: Condvar::new(),
        }));

        let _ = std::thread::Builder::new()
            .name("arsenal-sound".into())
            .spawn(move || {
                // Owned exclusively by this worker thread so SND_ASYNC playback
                // always reads valid memory until stop_sound() halts it before replacement.
                let mut active_wav: Vec<u8> = Vec::new();
                loop {
                    let req = {
                        let mut slot = worker.pending.lock().unwrap_or_else(|e| e.into_inner());
                        while slot.is_none() {
                            slot = worker.wake.wait(slot).unwrap_or_else(|e| e.into_inner());
                        }
                        slot.take().unwrap()
                    };

                    platform::stop_sound();
                    if req.style == "system" {
                        active_wav.clear();
                        let alias = match req.cue {
                            SoundCue::ResetUrgent | SoundCue::LowQuotaCritical => {
                                "SystemExclamation"
                            }
                            _ => "SystemNotification",
                        };
                        platform::play_system_alias_async(alias, req.volume_pct);
                    } else {
                        active_wav = build_wav_pcm16(&req.style, req.cue, req.volume_pct);
                        platform::play_wav_async(&active_wav);
                    }
                }
            });

        worker
    })
}

fn notes_for(style: &str, cue: SoundCue) -> Vec<NoteSpec> {
    match style {
        "ping" => match cue {
            SoundCue::ResetUrgent | SoundCue::LowQuotaCritical => vec![
                NoteSpec {
                    start_ms: 0,
                    duration_ms: 240,
                    freq_hz: 1174.66, // D6
                    gain: 0.72,
                    overtone_mix: 0.14,
                },
                NoteSpec {
                    start_ms: 170,
                    duration_ms: 340,
                    freq_hz: 1479.98, // F#6
                    gain: 0.78,
                    overtone_mix: 0.16,
                },
            ],
            SoundCue::LowQuotaWarn => vec![NoteSpec {
                start_ms: 0,
                duration_ms: 360,
                freq_hz: 880.0, // A5
                gain: 0.72,
                overtone_mix: 0.14,
            }],
            SoundCue::ResetReminder | SoundCue::Test => vec![NoteSpec {
                start_ms: 0,
                duration_ms: 390,
                freq_hz: 1174.66, // D6
                gain: 0.75,
                overtone_mix: 0.18,
            }],
        },
        "radar" => match cue {
            SoundCue::ResetUrgent | SoundCue::LowQuotaCritical => vec![
                NoteSpec {
                    start_ms: 0,
                    duration_ms: 130,
                    freq_hz: 987.77, // B5
                    gain: 0.72,
                    overtone_mix: 0.08,
                },
                NoteSpec {
                    start_ms: 155,
                    duration_ms: 130,
                    freq_hz: 987.77, // B5
                    gain: 0.76,
                    overtone_mix: 0.08,
                },
                NoteSpec {
                    start_ms: 310,
                    duration_ms: 260,
                    freq_hz: 1318.51, // E6
                    gain: 0.82,
                    overtone_mix: 0.10,
                },
            ],
            SoundCue::LowQuotaWarn => vec![
                NoteSpec {
                    start_ms: 0,
                    duration_ms: 160,
                    freq_hz: 698.46, // F5
                    gain: 0.72,
                    overtone_mix: 0.08,
                },
                NoteSpec {
                    start_ms: 170,
                    duration_ms: 240,
                    freq_hz: 587.33, // D5
                    gain: 0.72,
                    overtone_mix: 0.08,
                },
            ],
            SoundCue::ResetReminder | SoundCue::Test => vec![
                NoteSpec {
                    start_ms: 0,
                    duration_ms: 160,
                    freq_hz: 783.99, // G5
                    gain: 0.70,
                    overtone_mix: 0.08,
                },
                NoteSpec {
                    start_ms: 165,
                    duration_ms: 280,
                    freq_hz: 987.77, // B5
                    gain: 0.76,
                    overtone_mix: 0.10,
                },
            ],
        },
        // Default: "chime" — warm harmonic bell chord
        _ => match cue {
            SoundCue::ResetUrgent => vec![
                NoteSpec {
                    start_ms: 0,
                    duration_ms: 210,
                    freq_hz: 659.25, // E5
                    gain: 0.62,
                    overtone_mix: 0.24,
                },
                NoteSpec {
                    start_ms: 120,
                    duration_ms: 220,
                    freq_hz: 783.99, // G5
                    gain: 0.66,
                    overtone_mix: 0.24,
                },
                NoteSpec {
                    start_ms: 240,
                    duration_ms: 240,
                    freq_hz: 987.77, // B5
                    gain: 0.70,
                    overtone_mix: 0.24,
                },
                NoteSpec {
                    start_ms: 360,
                    duration_ms: 340,
                    freq_hz: 1318.51, // E6
                    gain: 0.76,
                    overtone_mix: 0.22,
                },
            ],
            SoundCue::LowQuotaCritical => vec![
                NoteSpec {
                    start_ms: 0,
                    duration_ms: 170,
                    freq_hz: 1046.50, // C6
                    gain: 0.72,
                    overtone_mix: 0.22,
                },
                NoteSpec {
                    start_ms: 160,
                    duration_ms: 170,
                    freq_hz: 783.99, // G5
                    gain: 0.68,
                    overtone_mix: 0.22,
                },
                NoteSpec {
                    start_ms: 330,
                    duration_ms: 290,
                    freq_hz: 1046.50, // C6
                    gain: 0.78,
                    overtone_mix: 0.24,
                },
            ],
            SoundCue::LowQuotaWarn => vec![
                NoteSpec {
                    start_ms: 0,
                    duration_ms: 220,
                    freq_hz: 880.0, // A5
                    gain: 0.68,
                    overtone_mix: 0.22,
                },
                NoteSpec {
                    start_ms: 175,
                    duration_ms: 300,
                    freq_hz: 698.46, // F5
                    gain: 0.68,
                    overtone_mix: 0.22,
                },
            ],
            SoundCue::ResetReminder => vec![
                NoteSpec {
                    start_ms: 0,
                    duration_ms: 260,
                    freq_hz: 523.25, // C5
                    gain: 0.65,
                    overtone_mix: 0.25,
                },
                NoteSpec {
                    start_ms: 135,
                    duration_ms: 280,
                    freq_hz: 783.99, // G5
                    gain: 0.68,
                    overtone_mix: 0.25,
                },
                NoteSpec {
                    start_ms: 270,
                    duration_ms: 340,
                    freq_hz: 1046.50, // C6
                    gain: 0.72,
                    overtone_mix: 0.22,
                },
            ],
            SoundCue::Test => vec![
                NoteSpec {
                    start_ms: 0,
                    duration_ms: 240,
                    freq_hz: 523.25, // C5
                    gain: 0.64,
                    overtone_mix: 0.24,
                },
                NoteSpec {
                    start_ms: 120,
                    duration_ms: 250,
                    freq_hz: 659.25, // E5
                    gain: 0.66,
                    overtone_mix: 0.24,
                },
                NoteSpec {
                    start_ms: 240,
                    duration_ms: 330,
                    freq_hz: 783.99, // G5
                    gain: 0.70,
                    overtone_mix: 0.24,
                },
            ],
        },
    }
}

/// Synthesizes a 16-bit mono PCM RIFF/WAVE audio buffer in memory.
pub fn build_wav_pcm16(style: &str, cue: SoundCue, volume_pct: u8) -> Vec<u8> {
    let notes = notes_for(style, cue);
    let total_ms = notes
        .iter()
        .map(|n| n.start_ms + n.duration_ms)
        .max()
        .unwrap_or(200)
        + 30;
    let total_samples = ((total_ms as u64 * SAMPLE_RATE as u64) / 1000) as usize;
    let mut mix = vec![0.0_f32; total_samples];

    let vol = (volume_pct.clamp(10, 100) as f32) / 100.0;

    for note in notes {
        let start_idx = ((note.start_ms as u64 * SAMPLE_RATE as u64) / 1000) as usize;
        let len_samples = ((note.duration_ms as u64 * SAMPLE_RATE as u64) / 1000) as usize;
        if len_samples == 0 {
            continue;
        }
        let attack_samples = ((10_u64 * SAMPLE_RATE as u64) / 1000).max(1) as f32;
        let release_samples = ((25_u64 * SAMPLE_RATE as u64) / 1000).max(1) as f32;

        for i in 0..len_samples {
            let idx = start_idx + i;
            if idx >= total_samples {
                break;
            }
            let t = i as f32 / SAMPLE_RATE as f32;
            let progress = i as f32 / len_samples as f32;

            // Raised-cosine soft attack + smooth exponential decay + tail fade-out
            let attack = if (i as f32) < attack_samples {
                0.5 * (1.0 - ((i as f32 / attack_samples) * std::f32::consts::PI).cos())
            } else {
                1.0
            };
            let decay = (-4.2 * progress).exp();
            let tail_rem = (len_samples - 1 - i) as f32;
            let release = if tail_rem < release_samples {
                (tail_rem / release_samples).clamp(0.0, 1.0)
            } else {
                1.0
            };

            let env = attack * decay * release;
            let fundamental = (TAU * note.freq_hz * t).sin();
            let h2 = (TAU * note.freq_hz * 2.0 * t).sin() * note.overtone_mix;
            let h3 = (TAU * note.freq_hz * 3.0 * t).sin() * (note.overtone_mix * 0.25);

            mix[idx] += (fundamental + h2 + h3) * env * note.gain * vol * 0.55;
        }
    }

    let data_bytes = (total_samples * 2) as u32;
    let riff_size = 36 + data_bytes;
    let mut wav = Vec::with_capacity(44 + data_bytes as usize);

    // RIFF header
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&riff_size.to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    // fmt chunk
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16_u32.to_le_bytes()); // PCM chunk size
    wav.extend_from_slice(&1_u16.to_le_bytes()); // AudioFormat = 1 (PCM)
    wav.extend_from_slice(&1_u16.to_le_bytes()); // NumChannels = 1 (mono)
    wav.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes()); // ByteRate
    wav.extend_from_slice(&2_u16.to_le_bytes()); // BlockAlign
    wav.extend_from_slice(&16_u16.to_le_bytes()); // BitsPerSample
    // data chunk
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());

    for sample in mix {
        let clamped = sample.clamp(-0.98, 0.98);
        let pcm = (clamped * i16::MAX as f32).round() as i16;
        wav.extend_from_slice(&pcm.to_le_bytes());
    }

    wav
}

#[cfg(target_os = "windows")]
mod platform {
    use std::ffi::c_void;

    const SND_ASYNC: u32 = 0x0001;
    const SND_NODEFAULT: u32 = 0x0002;
    const SND_MEMORY: u32 = 0x0004;
    const SND_ALIAS: u32 = 0x0001_0000;

    #[link(name = "winmm")]
    extern "system" {
        fn PlaySoundW(psz_sound: *const c_void, hmod: isize, fdw_sound: u32) -> i32;
    }

    /// SAFETY: Caller must guarantee `wav` remains alive and unmodified until
    /// `stop_sound()` is called before mutating or dropping it.
    pub fn play_wav_async(wav: &[u8]) {
        if wav.is_empty() {
            return;
        }
        unsafe {
            let _ = PlaySoundW(
                wav.as_ptr().cast::<c_void>(),
                0,
                SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
            );
        }
    }

    pub fn play_system_alias_async(alias: &str, _volume_pct: u8) {
        let wide: Vec<u16> = alias.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let _ = PlaySoundW(
                wide.as_ptr().cast::<c_void>(),
                0,
                SND_ALIAS | SND_ASYNC | SND_NODEFAULT,
            );
        }
    }

    pub fn stop_sound() {
        unsafe {
            let _ = PlaySoundW(std::ptr::null(), 0, 0);
        }
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use std::path::Path;
    use std::process::{Child, Command, Stdio};
    use std::sync::{Mutex, OnceLock};

    static ACTIVE_PLAYER: OnceLock<Mutex<Option<Child>>> = OnceLock::new();

    fn player_slot() -> &'static Mutex<Option<Child>> {
        ACTIVE_PLAYER.get_or_init(|| Mutex::new(None))
    }

    fn spawn_afplay(path: &Path, volume: Option<f32>) {
        if !path.exists() {
            return;
        }
        let mut cmd = Command::new("/usr/bin/afplay");
        if let Some(v) = volume {
            cmd.args(["-v", &format!("{:.2}", v.clamp(0.1, 1.0))]);
        }
        if let Ok(child) = cmd
            .arg(path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            let mut slot = player_slot().lock().unwrap_or_else(|e| e.into_inner());
            *slot = Some(child);
        }
    }

    fn wav_temp_path() -> std::path::PathBuf {
        std::env::temp_dir().join(format!("ai-arsenal-audio-{}.wav", std::process::id()))
    }

    pub fn play_wav_async(wav: &[u8]) {
        if wav.is_empty() {
            return;
        }
        let wav_path = wav_temp_path();
        if std::fs::write(&wav_path, wav).is_ok() {
            // Synthesized WAV already has volume baked into PCM16 amplitude
            spawn_afplay(&wav_path, None);
        }
    }

    pub fn play_system_alias_async(alias: &str, volume_pct: u8) {
        let vol = (volume_pct.clamp(10, 100) as f32) / 100.0;
        let candidates: &[&str] = match alias {
            "SystemExclamation" => &[
                "/System/Library/Sounds/Sosumi.aiff",
                "/System/Library/Sounds/Funk.aiff",
                "/System/Library/Sounds/Ping.aiff",
            ],
            _ => &[
                "/System/Library/Sounds/Glass.aiff",
                "/System/Library/Sounds/Pop.aiff",
                "/System/Library/Sounds/Ping.aiff",
            ],
        };
        for candidate in candidates {
            let p = Path::new(candidate);
            if p.exists() {
                spawn_afplay(p, Some(vol));
                return;
            }
        }
    }

    pub fn stop_sound() {
        let mut slot = player_slot().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(mut child) = slot.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    pub fn cleanup_temp() {
        stop_sound();
        let _ = std::fs::remove_file(wav_temp_path());
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
mod platform {
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::sync::Mutex;

    static ACTIVE_PLAYER: Mutex<Option<Child>> = Mutex::new(None);

    /// Player commands to try in order: PipeWire, PulseAudio, then plain ALSA.
    /// ALSA's `aplay` has no volume option and only reads WAV files.
    pub(super) fn player_commands(path: &Path, volume: f32) -> Vec<(&'static str, Vec<String>)> {
        let file = path.to_string_lossy().into_owned();
        let volume = volume.clamp(0.1, 1.0);
        let mut commands = vec![
            ("pw-play", vec![format!("--volume={:.2}", volume), file.clone()]),
            (
                "paplay",
                vec![
                    format!("--volume={}", (volume * 65536.0).round() as u32),
                    file.clone(),
                ],
            ),
        ];
        if path.extension().is_some_and(|ext| ext == "wav") {
            commands.push(("aplay", vec!["-q".to_string(), file]));
        }
        commands
    }

    fn play_file(path: &Path, volume: f32) {
        for (program, args) in player_commands(path, volume) {
            // A player that isn't installed fails to spawn, so the next one gets a turn
            if let Ok(child) = Command::new(program)
                .args(&args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                *ACTIVE_PLAYER.lock().unwrap_or_else(|e| e.into_inner()) = Some(child);
                return;
            }
        }
    }

    fn wav_temp_path() -> PathBuf {
        std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|dir| dir.is_dir())
            .unwrap_or_else(std::env::temp_dir)
            .join(format!("ai-arsenal-audio-{}.wav", std::process::id()))
    }

    pub fn play_wav_async(wav: &[u8]) {
        if wav.is_empty() {
            return;
        }
        let path = wav_temp_path();
        let _ = std::fs::remove_file(&path);
        // `create_new` refuses to follow a link someone else left at this path
        let written = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .and_then(|mut file| file.write_all(wav));
        if written.is_ok() {
            // The synthesized WAV already has the volume baked in
            play_file(&path, 1.0);
        }
    }

    pub fn play_system_alias_async(alias: &str, volume_pct: u8) {
        let name = match alias {
            "SystemExclamation" => "dialog-warning",
            _ => "complete",
        };
        let path = PathBuf::from(format!("/usr/share/sounds/freedesktop/stereo/{}.oga", name));
        if path.exists() {
            play_file(&path, f32::from(volume_pct) / 100.0);
        }
    }

    pub fn stop_sound() {
        let mut slot = ACTIVE_PLAYER.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(mut child) = slot.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    pub fn cleanup_temp() {
        stop_sound();
        let _ = std::fs::remove_file(wav_temp_path());
    }
}

/// Stops active playback and cleans up any temporary audio files on app exit.
pub fn cleanup_sound() {
    #[cfg(not(target_os = "windows"))]
    platform::cleanup_temp();
    #[cfg(target_os = "windows")]
    platform::stop_sound();
}

/// Enqueues a notification sound on the single background audio worker.
/// Never blocks Tokio threads, never spawns unbounded threads, and immediately
/// supersedes any previous playback when triggered rapidly.
pub fn play_notification_sound(style: &str, cue: SoundCue, volume_pct: u8) {
    let worker = sound_worker();
    let mut slot = worker.pending.lock().unwrap_or_else(|e| e.into_inner());
    *slot = Some(SoundRequest {
        style: style.to_string(),
        cue,
        volume_pct,
    });
    worker.wake.notify_one();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    #[test]
    fn linux_players_only_offer_aplay_for_wav_files() {
        let names = |file: &str| -> Vec<&str> {
            platform::player_commands(std::path::Path::new(file), 0.5)
                .into_iter()
                .map(|(program, _)| program)
                .collect()
        };
        assert_eq!(names("/x/a.wav"), ["pw-play", "paplay", "aplay"]);
        assert_eq!(names("/x/a.oga"), ["pw-play", "paplay"]);
    }

    #[test]
    fn builds_valid_riff_wave_buffer() {
        let wav = build_wav_pcm16("chime", SoundCue::ResetReminder, 75);
        assert!(wav.len() > 44);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(&wav[36..40], b"data");

        let data_len = u32::from_le_bytes([wav[40], wav[41], wav[42], wav[43]]) as usize;
        assert_eq!(wav.len(), 44 + data_len);

        // Verify audio is non-silent
        let peak = wav[44..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| i16::from_le_bytes(*c).unsigned_abs())
            .max()
            .unwrap_or(0);
        assert!(peak > 1000, "Expected audible waveform, peak={}", peak);
    }

    #[test]
    fn volume_scales_peak_amplitude_monotonically() {
        let quiet = build_wav_pcm16("ping", SoundCue::Test, 20);
        let loud = build_wav_pcm16("ping", SoundCue::Test, 90);

        let peak = |buf: &[u8]| -> u16 {
            buf[44..]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| i16::from_le_bytes(*c).unsigned_abs())
                .max()
                .unwrap_or(0)
        };
        assert!(peak(&loud) > peak(&quiet) * 3);
    }

    #[test]
    fn all_styles_and_cues_produce_non_empty_wav() {
        for style in ["chime", "ping", "radar", "unknown_fallback"] {
            for cue in [
                SoundCue::ResetReminder,
                SoundCue::ResetUrgent,
                SoundCue::LowQuotaWarn,
                SoundCue::LowQuotaCritical,
                SoundCue::Test,
            ] {
                let wav = build_wav_pcm16(style, cue, 60);
                assert!(wav.len() > 1000, "style={} cue={:?}", style, cue);
            }
        }
    }
}
