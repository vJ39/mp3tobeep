use crate::types::{Note, Track};
use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Deserialize)]
struct BeatTrackOutput {
    #[allow(dead_code)]
    tempo_bpm: f64,
    beat_times_s: Vec<f64>,
}

/// ドラムステムに対しビートトラッキングを実行し、検出されたビート位置[秒]を返す。
pub fn detect_beats(python_bin_dir: &Path, drums_wav: &Path, work_dir: &Path) -> Result<Vec<f64>> {
    std::fs::create_dir_all(work_dir)?;
    let script = crate::pyscript::project_dir(python_bin_dir)?.join("beat_track.py");
    let python_bin = python_bin_dir.join("python");
    let output_json = work_dir.join("beat.json");

    let status = Command::new(&python_bin)
        .arg(&script)
        .arg(drums_wav)
        .arg(&output_json)
        .status()
        .with_context(|| format!("failed to spawn {} via {}", script.display(), python_bin.display()))?;

    if !status.success() {
        bail!("beat_track.py exited with status {status}");
    }

    let content = std::fs::read_to_string(&output_json)
        .with_context(|| format!("failed to read {}", output_json.display()))?;
    let parsed: BeatTrackOutput = serde_json::from_str(&content)?;
    Ok(parsed.beat_times_s)
}

/// 実測ビート位置列を`subdivisions`等分してビートグリッドを生成する。
/// 先頭ビートより前・末尾ビートより後の区間は、隣接するビート間隔を使って
/// `total_duration_sec`まで外挿する。
pub fn build_beat_grid(beat_times: &[f64], subdivisions: u32, total_duration_sec: f64) -> Vec<f64> {
    if beat_times.len() < 2 || subdivisions == 0 {
        return beat_times.to_vec();
    }

    let mut grid = Vec::new();

    let first_interval = beat_times[1] - beat_times[0];
    let sub = first_interval / subdivisions as f64;
    let mut lead_points = Vec::new();
    let mut t = beat_times[0] - sub;
    while t > 0.0 {
        lead_points.push(t);
        t -= sub;
    }
    lead_points.reverse();
    grid.extend(lead_points);

    for w in beat_times.windows(2) {
        let (a, b) = (w[0], w[1]);
        let interval = (b - a) / subdivisions as f64;
        for i in 0..subdivisions {
            grid.push(a + interval * i as f64);
        }
    }
    grid.push(*beat_times.last().unwrap());

    let last_interval = beat_times[beat_times.len() - 1] - beat_times[beat_times.len() - 2];
    let sub_end = last_interval / subdivisions as f64;
    let mut point = *beat_times.last().unwrap() + sub_end;
    while point <= total_duration_sec {
        grid.push(point);
        point += sub_end;
    }

    grid
}

/// `time`に最も近いグリッド点を返す(グリッドは昇順ソート済み前提)。
pub fn snap_to_grid(time: f64, grid: &[f64]) -> f64 {
    if grid.is_empty() {
        return time;
    }
    match grid.binary_search_by(|probe| probe.partial_cmp(&time).unwrap()) {
        Ok(i) => grid[i],
        Err(0) => grid[0],
        Err(i) if i >= grid.len() => grid[grid.len() - 1],
        Err(i) => {
            let before = grid[i - 1];
            let after = grid[i];
            if (time - before).abs() <= (after - time).abs() {
                before
            } else {
                after
            }
        }
    }
}

/// トラック内の各ノートの開始時刻をビートグリッドへスナップする(長さは維持)。
pub fn quantize_track(track: &Track, grid: &[f64]) -> Track {
    let notes = track
        .notes
        .iter()
        .map(|n| Note {
            start_sec: snap_to_grid(n.start_sec, grid),
            ..*n
        })
        .collect();
    Track {
        name: track.name.clone(),
        notes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_covers_between_beats_with_subdivisions() {
        let beats = vec![1.0, 2.0, 3.0];
        let grid = build_beat_grid(&beats, 4, 3.0);
        // 1.0と2.0の間に0.25刻みで4点(1.0, 1.25, 1.5, 1.75)入るはず
        assert!(grid.contains(&1.0));
        assert!(grid.iter().any(|&g| (g - 1.25).abs() < 1e-9));
        assert!(grid.iter().any(|&g| (g - 1.5).abs() < 1e-9));
        assert!(grid.iter().any(|&g| (g - 1.75).abs() < 1e-9));
        assert!(grid.contains(&2.0));
        assert!(grid.contains(&3.0));
    }

    #[test]
    fn grid_extrapolates_before_first_beat() {
        let beats = vec![1.0, 2.0];
        let grid = build_beat_grid(&beats, 4, 2.0);
        // 先頭ビート(1.0)より前にも0.25刻みの点が外挿されているはず(0.25, 0.5, 0.75)
        assert!(grid.iter().any(|&g| (g - 0.25).abs() < 1e-9));
        assert!(grid.iter().any(|&g| (g - 0.75).abs() < 1e-9));
        assert!(grid.iter().all(|&g| g >= 0.0));
    }

    #[test]
    fn grid_extrapolates_after_last_beat() {
        let beats = vec![1.0, 2.0];
        let grid = build_beat_grid(&beats, 4, 3.0);
        assert!(grid.iter().any(|&g| (g - 2.5).abs() < 1e-9));
        assert!(grid.iter().any(|&g| (g - 2.75).abs() < 1e-9));
    }

    #[test]
    fn snap_picks_nearest_point() {
        let grid = vec![0.0, 1.0, 2.0, 3.0];
        assert_eq!(snap_to_grid(0.4, &grid), 0.0);
        assert_eq!(snap_to_grid(0.6, &grid), 1.0);
        assert_eq!(snap_to_grid(-5.0, &grid), 0.0);
        assert_eq!(snap_to_grid(50.0, &grid), 3.0);
    }

    #[test]
    fn snap_with_empty_grid_returns_original() {
        let grid: Vec<f64> = Vec::new();
        assert_eq!(snap_to_grid(1.234, &grid), 1.234);
    }

    #[test]
    fn quantize_track_snaps_start_but_keeps_duration() {
        let track = Track {
            name: "vocals".to_string(),
            notes: vec![Note {
                freq_hz: 440.0,
                start_sec: 1.05,
                duration_sec: 0.4,
                velocity: 0.9,
            }],
        };
        let grid = vec![0.0, 1.0, 2.0];
        let quantized = quantize_track(&track, &grid);
        assert_eq!(quantized.notes[0].start_sec, 1.0);
        assert_eq!(quantized.notes[0].duration_sec, 0.4);
    }

    #[test]
    fn too_few_beats_returns_beats_unchanged() {
        let beats = vec![1.5];
        let grid = build_beat_grid(&beats, 4, 10.0);
        assert_eq!(grid, beats);
    }
}
