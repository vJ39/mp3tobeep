use crate::types::Track;
use anyhow::Result;
use std::f64::consts::PI;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Waveform {
    Sine,
    Square,
}

const FADE_SEC: f64 = 0.005;

/// トラック内の各ノートを矩形波/正弦波で合成し、モノラルのfloatバッファへ描画する。
/// ノート境界のクリックノイズを避けるため、開始・終了に短いフェードをかける。
pub fn synthesize_track(
    track: &Track,
    sample_rate: u32,
    waveform: Waveform,
    total_duration_sec: f64,
) -> Vec<f32> {
    let num_samples = (total_duration_sec * sample_rate as f64).ceil() as usize;
    let mut buffer = vec![0.0f64; num_samples];

    for note in &track.notes {
        if note.duration_sec <= 0.0 || note.freq_hz <= 0.0 {
            continue;
        }
        let start_sample = (note.start_sec * sample_rate as f64).round() as usize;
        let raw_end_sample = ((note.start_sec + note.duration_sec) * sample_rate as f64).round() as usize;
        let end_sample = raw_end_sample.min(num_samples);
        if start_sample >= end_sample {
            continue;
        }
        let note_len = end_sample - start_sample;
        let fade_samples = ((FADE_SEC * sample_rate as f64) as usize)
            .min(note_len / 2)
            .max(1);

        for (offset, i) in (start_sample..end_sample).enumerate() {
            let t = offset as f64 / sample_rate as f64;
            let phase = 2.0 * PI * note.freq_hz * t;
            let raw = match waveform {
                Waveform::Sine => phase.sin(),
                Waveform::Square => {
                    if phase.sin() >= 0.0 {
                        1.0
                    } else {
                        -1.0
                    }
                }
            };

            let envelope = if offset < fade_samples {
                offset as f64 / fade_samples as f64
            } else if offset >= note_len - fade_samples {
                (note_len - offset) as f64 / fade_samples as f64
            } else {
                1.0
            };

            buffer[i] += raw * note.velocity * envelope;
        }
    }

    buffer.iter().map(|&s| s as f32).collect()
}

/// 複数トラックのバッファを加算合成し、クリッピングしないよう正規化する。
pub fn mix_tracks(track_buffers: &[Vec<f32>]) -> Vec<f32> {
    let len = track_buffers.iter().map(|b| b.len()).max().unwrap_or(0);
    let mut mixed = vec![0.0f32; len];
    for buf in track_buffers {
        for (i, &s) in buf.iter().enumerate() {
            mixed[i] += s;
        }
    }
    normalize(&mut mixed);
    mixed
}

fn normalize(buffer: &mut [f32]) {
    let peak = buffer.iter().fold(0.0f32, |acc, &s| acc.max(s.abs()));
    if peak > 1.0 {
        for s in buffer.iter_mut() {
            *s /= peak;
        }
    }
}

pub fn write_wav(path: &Path, samples: &[f32], sample_rate: u32) -> Result<()> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(path, spec)?;
    for &s in samples {
        writer.write_sample(s)?;
    }
    writer.finalize()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Note;

    fn track_with(notes: Vec<Note>) -> Track {
        Track {
            name: "test".to_string(),
            notes,
        }
    }

    #[test]
    fn silence_outside_note_range() {
        let track = track_with(vec![Note {
            freq_hz: 440.0,
            start_sec: 0.5,
            duration_sec: 0.2,
            velocity: 1.0,
        }]);
        let buf = synthesize_track(&track, 1000, Waveform::Sine, 1.0);
        assert_eq!(buf.len(), 1000);
        // ノート開始前は無音
        assert_eq!(buf[0], 0.0);
        assert_eq!(buf[100], 0.0);
        // ノート範囲内は非ゼロのサンプルを含む
        let has_signal = buf[520..680].iter().any(|&s| s.abs() > 1e-6);
        assert!(has_signal);
    }

    #[test]
    fn fade_avoids_click_at_note_start() {
        let track = track_with(vec![Note {
            freq_hz: 440.0,
            start_sec: 0.0,
            duration_sec: 0.5,
            velocity: 1.0,
        }]);
        let buf = synthesize_track(&track, 44100, Waveform::Square, 0.5);
        // フェードインにより最初のサンプルは満振幅(1.0)より小さいはず
        assert!(buf[0].abs() < 0.5);
    }

    #[test]
    fn mix_normalizes_when_clipping() {
        let loud = vec![0.9f32, -0.9, 0.9];
        let also_loud = vec![0.9f32, -0.9, 0.9];
        let mixed = mix_tracks(&[loud, also_loud]);
        assert!(mixed.iter().all(|&s| s.abs() <= 1.0 + 1e-6));
    }

    #[test]
    fn mix_of_empty_tracks_is_empty() {
        let mixed = mix_tracks(&[]);
        assert!(mixed.is_empty());
    }

    #[test]
    fn zero_freq_note_is_skipped_without_panic() {
        let track = track_with(vec![Note {
            freq_hz: 0.0,
            start_sec: 0.0,
            duration_sec: 0.1,
            velocity: 1.0,
        }]);
        let buf = synthesize_track(&track, 1000, Waveform::Sine, 0.2);
        assert!(buf.iter().all(|&s| s == 0.0));
    }
}
