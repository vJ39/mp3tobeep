use crate::beat::{build_beat_grid, detect_beats, quantize_track};
use crate::percussion::detect_percussion;
use crate::stems::separate_stems;
use crate::synth::{mix_tracks, synthesize_track, write_wav, Waveform};
use crate::transcribe::transcribe_stem;
use crate::types::{BeepCode, Note, Track};
use crate::voices::separate_voices;
use anyhow::{Context, Result};
use std::path::PathBuf;

/// 各ステムのボイス(単声トラック)数の上限
pub struct VoiceLimits {
    pub vocals: usize,
    pub bass: usize,
    pub other: usize,
}

impl VoiceLimits {
    fn for_stem(&self, name: &str) -> Option<usize> {
        match name {
            "vocals" => Some(self.vocals),
            "bass" => Some(self.bass),
            "other" => Some(self.other),
            _ => None,
        }
    }
}

pub struct PipelineConfig {
    pub input_mp3: PathBuf,
    pub out_dir: PathBuf,
    /// demucs/basic-pitchを含むPython venvのbinディレクトリ
    pub python_bin_dir: PathBuf,
    pub sample_rate: u32,
    pub waveform: Waveform,
    pub voice_limits: VoiceLimits,
    /// ドラムのビートに他トラックのタイミングを合わせるか
    pub quantize: bool,
    /// テンポ量子化のグリッド分解能(1拍をいくつに分割するか)
    pub quantize_subdivisions: u32,
}

pub fn run(config: &PipelineConfig) -> Result<BeepCode> {
    std::fs::create_dir_all(&config.out_dir)?;

    let work_dir = config.out_dir.join("work");
    let python_bin = config.python_bin_dir.join("python");
    let stems = separate_stems(&python_bin, &config.input_mp3, &work_dir).context("stem separation failed")?;

    let mut tracks: Vec<Track> = Vec::new();
    let mut duration_sec: f64 = 0.0;

    for (name, wav_path) in stems.transcribable() {
        let notes = transcribe_stem(&config.python_bin_dir, wav_path, &work_dir)
            .with_context(|| format!("transcription failed for stem {name}"))?;

        for n in &notes {
            duration_sec = duration_sec.max(n.end_sec());
        }

        let max_voices = config.voice_limits.for_stem(name);
        let voices = separate_voices(notes, max_voices);
        tracks.extend(notes_to_tracks(name, voices));
    }

    if config.quantize {
        let beat_times = detect_beats(&config.python_bin_dir, &stems.drums, &work_dir)
            .context("beat tracking failed")?;
        let grid = build_beat_grid(&beat_times, config.quantize_subdivisions, duration_sec);
        tracks = tracks.iter().map(|t| quantize_track(t, &grid)).collect();
    }

    let percussion = detect_percussion(&config.python_bin_dir, &stems.drums, &work_dir)
        .context("percussion detection failed")?;
    for n in percussion.low.iter().chain(percussion.high.iter()) {
        duration_sec = duration_sec.max(n.end_sec());
    }
    tracks.push(Track {
        name: "percussion_low".to_string(),
        notes: percussion.low,
    });
    tracks.push(Track {
        name: "percussion_high".to_string(),
        notes: percussion.high,
    });

    let beep_code = BeepCode {
        source: config.input_mp3.to_string_lossy().to_string(),
        duration_sec,
        tracks,
    };

    let json_path = config.out_dir.join("beepcode.json");
    let json = serde_json::to_string_pretty(&beep_code)?;
    std::fs::write(&json_path, json)?;

    let mut track_buffers = Vec::new();
    for track in &beep_code.tracks {
        let buf = synthesize_track(track, config.sample_rate, config.waveform, duration_sec);
        let wav_path = config.out_dir.join(format!("{}.wav", track.name));
        write_wav(&wav_path, &buf, config.sample_rate)?;
        track_buffers.push(buf);
    }

    let mixed = mix_tracks(&track_buffers);
    let mix_path = config.out_dir.join("mix.wav");
    write_wav(&mix_path, &mixed, config.sample_rate)?;

    Ok(beep_code)
}

/// 1ボイスしか無ければステム名をそのままトラック名にし、
/// 複数ボイスに分かれた場合は `{name}_voice{n}` として展開する。
fn notes_to_tracks(name: &str, voices: Vec<Vec<Note>>) -> Vec<Track> {
    if voices.len() <= 1 {
        let notes = voices.into_iter().next().unwrap_or_default();
        vec![Track {
            name: name.to_string(),
            notes,
        }]
    } else {
        voices
            .into_iter()
            .enumerate()
            .map(|(i, voice_notes)| Track {
                name: format!("{name}_voice{}", i + 1),
                notes: voice_notes,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(freq_hz: f64) -> Note {
        Note {
            freq_hz,
            start_sec: 0.0,
            duration_sec: 1.0,
            velocity: 1.0,
        }
    }

    #[test]
    fn single_voice_keeps_stem_name() {
        let tracks = notes_to_tracks("vocals", vec![vec![note(440.0)]]);
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].name, "vocals");
    }

    #[test]
    fn no_notes_still_yields_one_empty_track() {
        let tracks = notes_to_tracks("bass", vec![]);
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].name, "bass");
        assert!(tracks[0].notes.is_empty());
    }

    #[test]
    fn multiple_voices_get_indexed_names() {
        let tracks = notes_to_tracks("other", vec![vec![note(261.0)], vec![note(329.0)], vec![note(392.0)]]);
        let names: Vec<&str> = tracks.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, vec!["other_voice1", "other_voice2", "other_voice3"]);
    }

    #[test]
    fn voice_limits_map_known_stems_and_reject_unknown() {
        let limits = VoiceLimits {
            vocals: 1,
            bass: 1,
            other: 2,
        };
        assert_eq!(limits.for_stem("vocals"), Some(1));
        assert_eq!(limits.for_stem("bass"), Some(1));
        assert_eq!(limits.for_stem("other"), Some(2));
        assert_eq!(limits.for_stem("drums"), None);
    }
}
