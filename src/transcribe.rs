use crate::types::{midi_note_to_freq, Note};
use anyhow::{bail, Context, Result};
use std::path::Path;
use std::process::Command;

/// basic-pitchでステムwavをポリフォニック音高推定し、note events csvをパースして返す。
pub fn transcribe_stem(python_bin_dir: &Path, stem_wav: &Path, out_dir: &Path) -> Result<Vec<Note>> {
    std::fs::create_dir_all(out_dir)?;

    let basic_pitch_bin = python_bin_dir.join("basic-pitch");

    let status = Command::new(&basic_pitch_bin)
        .arg("--save-note-events")
        .arg(out_dir)
        .arg(stem_wav)
        .status()
        .with_context(|| format!("failed to spawn basic-pitch at {}", basic_pitch_bin.display()))?;

    if !status.success() {
        bail!("basic-pitch exited with status {status}");
    }

    let stem_name = stem_wav
        .file_stem()
        .context("stem wav has no file stem")?
        .to_string_lossy()
        .to_string();

    let csv_path = out_dir.join(format!("{stem_name}_basic_pitch.csv"));
    parse_note_events_csv(&csv_path)
}

/// basic-pitch --save-note-events が出力するCSV(start_time_s,end_time_s,pitch_midi,velocity,...)
/// をパースする。pitch_bend列は可変長かつ本ツールでは使わないため無視する。
fn parse_note_events_csv(csv_path: &Path) -> Result<Vec<Note>> {
    let mut reader = csv::ReaderBuilder::new()
        .flexible(true)
        .from_path(csv_path)
        .with_context(|| format!("failed to open {}", csv_path.display()))?;

    let mut notes = Vec::new();
    for result in reader.records() {
        let record = result?;
        let start_sec: f64 = record.get(0).context("missing start_time_s")?.parse()?;
        let end_sec: f64 = record.get(1).context("missing end_time_s")?.parse()?;
        let pitch_midi: f64 = record.get(2).context("missing pitch_midi")?.parse()?;
        let velocity_raw: f64 = record.get(3).context("missing velocity")?.parse()?;

        notes.push(Note {
            freq_hz: midi_note_to_freq(pitch_midi),
            start_sec,
            duration_sec: (end_sec - start_sec).max(0.0),
            velocity: (velocity_raw / 127.0).clamp(0.0, 1.0),
        });
    }

    Ok(notes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::path::PathBuf;

    fn write_temp_csv(name: &str, contents: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "mp3tobeep-test-{}-{:?}.csv",
            name,
            std::thread::current().id()
        ));
        let mut f = std::fs::File::create(&path).unwrap();
        f.write_all(contents.as_bytes()).unwrap();
        path
    }

    #[test]
    fn parses_basic_columns_and_ignores_pitch_bend() {
        let path = write_temp_csv(
            "parses_basic_columns",
            "start_time_s,end_time_s,pitch_midi,velocity,pitch_bend\n\
             1.0,1.5,69,127,1,1,1\n\
             2.0,2.25,81,64,0,0\n",
        );
        let notes = parse_note_events_csv(&path).unwrap();
        std::fs::remove_file(&path).ok();

        assert_eq!(notes.len(), 2);
        assert!((notes[0].freq_hz - 440.0).abs() < 1e-6);
        assert!((notes[0].start_sec - 1.0).abs() < 1e-9);
        assert!((notes[0].duration_sec - 0.5).abs() < 1e-9);
        assert!((notes[0].velocity - 1.0).abs() < 1e-6);

        assert!((notes[1].freq_hz - 880.0).abs() < 1e-6);
        assert!((notes[1].velocity - 64.0 / 127.0).abs() < 1e-6);
    }

    #[test]
    fn empty_csv_yields_no_notes() {
        let path = write_temp_csv(
            "empty_csv",
            "start_time_s,end_time_s,pitch_midi,velocity,pitch_bend\n",
        );
        let notes = parse_note_events_csv(&path).unwrap();
        std::fs::remove_file(&path).ok();
        assert!(notes.is_empty());
    }

    #[test]
    fn missing_csv_file_errors() {
        let result = parse_note_events_csv(Path::new("/nonexistent/path/notes.csv"));
        assert!(result.is_err());
    }
}
