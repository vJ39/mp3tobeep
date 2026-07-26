use crate::types::Note;
use anyhow::{bail, Context, Result};
use std::path::Path;
use std::process::Command;

/// パーカッションのビープ音の長さ[秒]。クリック的な短い音にする。
const HIT_DURATION_SEC: f64 = 0.08;
/// 低域(キック相当)のビープ周波数[Hz]
const LOW_BAND_FREQ_HZ: f64 = 100.0;
/// 高域(スネア/ハイハット相当)のビープ周波数[Hz]
const HIGH_BAND_FREQ_HZ: f64 = 1200.0;

pub struct PercussionTracks {
    pub low: Vec<Note>,
    pub high: Vec<Note>,
}

/// ドラムステムのオンセットを検出し、低域/高域2トラック分のNote列に変換する。
pub fn detect_percussion(python_bin_dir: &Path, drums_wav: &Path, work_dir: &Path) -> Result<PercussionTracks> {
    std::fs::create_dir_all(work_dir)?;
    let script = crate::pyscript::project_dir(python_bin_dir)?.join("percussion.py");
    let python_bin = python_bin_dir.join("python");
    let output_csv = work_dir.join("percussion.csv");

    let status = Command::new(&python_bin)
        .arg(&script)
        .arg(drums_wav)
        .arg(&output_csv)
        .status()
        .with_context(|| format!("failed to spawn {} via {}", script.display(), python_bin.display()))?;

    if !status.success() {
        bail!("percussion.py exited with status {status}");
    }

    parse_percussion_csv(&output_csv)
}

fn parse_percussion_csv(csv_path: &Path) -> Result<PercussionTracks> {
    let mut reader = csv::ReaderBuilder::new()
        .from_path(csv_path)
        .with_context(|| format!("failed to open {}", csv_path.display()))?;

    let mut low = Vec::new();
    let mut high = Vec::new();

    for result in reader.records() {
        let record = result?;
        let onset_time_s: f64 = record.get(0).context("missing onset_time_s")?.parse()?;
        let band = record.get(1).context("missing band")?;
        let strength: f64 = record.get(2).context("missing strength")?.parse()?;

        let note = Note {
            freq_hz: if band == "low" { LOW_BAND_FREQ_HZ } else { HIGH_BAND_FREQ_HZ },
            start_sec: onset_time_s,
            duration_sec: HIT_DURATION_SEC,
            velocity: strength.clamp(0.0, 1.0),
        };

        if band == "low" {
            low.push(note);
        } else {
            high.push(note);
        }
    }

    Ok(PercussionTracks { low, high })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn write_temp_csv(name: &str, contents: &str) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!(
            "mp3tobeep-perc-test-{}-{:?}.csv",
            name,
            std::thread::current().id()
        ));
        let mut f = std::fs::File::create(&path).unwrap();
        f.write_all(contents.as_bytes()).unwrap();
        path
    }

    #[test]
    fn parses_low_and_high_bands_separately() {
        let path = write_temp_csv(
            "bands",
            "onset_time_s,band,strength\n\
             0.1,low,0.9\n\
             0.5,high,0.4\n\
             1.0,low,0.2\n",
        );
        let tracks = parse_percussion_csv(&path).unwrap();
        std::fs::remove_file(&path).ok();

        assert_eq!(tracks.low.len(), 2);
        assert_eq!(tracks.high.len(), 1);
        assert_eq!(tracks.low[0].freq_hz, LOW_BAND_FREQ_HZ);
        assert_eq!(tracks.high[0].freq_hz, HIGH_BAND_FREQ_HZ);
        assert!((tracks.low[0].velocity - 0.9).abs() < 1e-9);
        assert_eq!(tracks.low[0].duration_sec, HIT_DURATION_SEC);
    }

    #[test]
    fn empty_csv_yields_empty_tracks() {
        let path = write_temp_csv("empty", "onset_time_s,band,strength\n");
        let tracks = parse_percussion_csv(&path).unwrap();
        std::fs::remove_file(&path).ok();
        assert!(tracks.low.is_empty());
        assert!(tracks.high.is_empty());
    }
}
