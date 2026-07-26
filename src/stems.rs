use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct StemPaths {
    pub vocals: PathBuf,
    pub bass: PathBuf,
    pub other: PathBuf,
    pub drums: PathBuf,
}

impl StemPaths {
    /// ビープ化対象のステム(vocals/bass/other)。drumsは音高推定に不向きなため対象外
    /// (docs/design.md「未確定点」参照)。
    pub fn transcribable(&self) -> [(&'static str, &Path); 3] {
        [
            ("vocals", self.vocals.as_path()),
            ("bass", self.bass.as_path()),
            ("other", self.other.as_path()),
        ]
    }
}

/// demucs(htdemucsモデル)でmp3をvocals/drums/bass/otherの4ステムに分離する。
pub fn separate_stems(python_bin: &Path, input_audio: &Path, work_dir: &Path) -> Result<StemPaths> {
    std::fs::create_dir_all(work_dir)?;

    // -d cpu: Apple SiliconのMPSバックエンドはhtdemucsの一部畳み込み層(出力チャンネル数が
    // 65536を超える)を未サポートでエラーになるため、CPU実行に固定する。
    let status = Command::new(python_bin)
        .args(["-m", "demucs", "-n", "htdemucs", "-d", "cpu", "-o"])
        .arg(work_dir)
        .arg(input_audio)
        .status()
        .context("failed to spawn demucs")?;

    if !status.success() {
        bail!("demucs exited with status {status}");
    }

    let stem_name = input_audio
        .file_stem()
        .context("input audio has no file stem")?
        .to_string_lossy()
        .to_string();

    let out_dir = work_dir.join("htdemucs").join(&stem_name);

    let paths = StemPaths {
        vocals: out_dir.join("vocals.wav"),
        bass: out_dir.join("bass.wav"),
        other: out_dir.join("other.wav"),
        drums: out_dir.join("drums.wav"),
    };

    for p in [&paths.vocals, &paths.bass, &paths.other, &paths.drums] {
        if !p.exists() {
            bail!("expected demucs output not found: {}", p.display());
        }
    }

    Ok(paths)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transcribable_excludes_drums() {
        let paths = StemPaths {
            vocals: PathBuf::from("vocals.wav"),
            bass: PathBuf::from("bass.wav"),
            other: PathBuf::from("other.wav"),
            drums: PathBuf::from("drums.wav"),
        };
        let names: Vec<&str> = paths.transcribable().iter().map(|(n, _)| *n).collect();
        assert_eq!(names, vec!["vocals", "bass", "other"]);
    }

    #[test]
    fn separate_stems_fails_fast_on_missing_python() {
        let result = separate_stems(
            Path::new("/nonexistent/python-binary-for-test"),
            Path::new("input.mp3"),
            Path::new("/tmp/mp3tobeep-stems-test-nonexistent"),
        );
        assert!(result.is_err());
    }
}
