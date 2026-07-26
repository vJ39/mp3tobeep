use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

/// `python/.venv/bin`のようなvenvのbinディレクトリから、
/// スクリプト(`beat_track.py`等)が置かれているPythonプロジェクトルート(`python/`)を求める。
pub fn project_dir(python_bin_dir: &Path) -> Result<PathBuf> {
    python_bin_dir
        .parent() // .venv
        .and_then(|p| p.parent()) // python/
        .map(|p| p.to_path_buf())
        .with_context(|| {
            format!(
                "python_bin_dir must be nested two levels under the python project dir (e.g. python/.venv/bin), got {}",
                python_bin_dir.display()
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_two_levels_up() {
        let dir = project_dir(Path::new("python/.venv/bin")).unwrap();
        assert_eq!(dir, PathBuf::from("python"));
    }

    #[test]
    fn errors_on_too_shallow_path() {
        assert!(project_dir(Path::new("bin")).is_err());
    }
}
