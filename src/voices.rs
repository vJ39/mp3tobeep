use crate::types::Note;

const EPSILON_SEC: f64 = 1e-6;

struct Voice {
    last_end: f64,
    last_freq: f64,
    notes: Vec<Note>,
}

fn pitch_distance(v: &Voice, note: &Note) -> f64 {
    (v.last_freq.log2() - note.freq_hz.log2()).abs()
}

/// 時間的に空いている(前ノートが終わっている)ボイスの中で、直前の音高が最も近いものを探す。
fn find_free_voice(voices: &[Voice], note: &Note) -> Option<usize> {
    voices
        .iter()
        .enumerate()
        .filter(|(_, v)| v.last_end <= note.start_sec + EPSILON_SEC)
        .min_by(|(_, a), (_, b)| pitch_distance(a, note).partial_cmp(&pitch_distance(b, note)).unwrap())
        .map(|(i, _)| i)
}

/// 空き具合を問わず、直前の音高が最も近いボイスを探す(ボイス数上限到達時の強制マージ用)。
fn closest_voice(voices: &[Voice], note: &Note) -> Option<usize> {
    voices
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| pitch_distance(a, note).partial_cmp(&pitch_distance(b, note)).unwrap())
        .map(|(i, _)| i)
}

fn assign(voices: &mut [Voice], i: usize, note: Note) {
    voices[i].last_end = voices[i].last_end.max(note.end_sec());
    voices[i].last_freq = note.freq_hz;
    voices[i].notes.push(note);
}

/// ポリフォニック(同時発音を含む)なノート列を、各トラック内では時間的に重ならない
/// 複数のモノフォニックボイスへ割り当てる。
///
/// 貪欲法: 開始時刻順にノートを処理し、空いている(前ノートが終わっている)ボイスの中で
/// 直前の音高が最も近いもの(対数周波数距離)へ割り当てる。無ければ新規ボイスを作る。
///
/// `max_voices` を指定すると、ボイス数がその上限に達した後は新規ボイスを作らず、
/// 音高が最も近い既存ボイスへ強制的にマージする(時間的に重なっても構わず割り当てる)。
pub fn separate_voices(mut notes: Vec<Note>, max_voices: Option<usize>) -> Vec<Vec<Note>> {
    notes.sort_by(|a, b| a.start_sec.partial_cmp(&b.start_sec).unwrap());

    let mut voices: Vec<Voice> = Vec::new();

    for note in notes {
        if let Some(i) = find_free_voice(&voices, &note) {
            assign(&mut voices, i, note);
            continue;
        }

        if max_voices.is_none_or(|m| voices.len() < m) {
            voices.push(Voice {
                last_end: note.end_sec(),
                last_freq: note.freq_hz,
                notes: vec![note],
            });
            continue;
        }

        if let Some(i) = closest_voice(&voices, &note) {
            assign(&mut voices, i, note);
        } else {
            // max_voicesが0以下に設定された場合のフォールバック(通常は起きない)
            voices.push(Voice {
                last_end: note.end_sec(),
                last_freq: note.freq_hz,
                notes: vec![note],
            });
        }
    }

    voices.into_iter().map(|v| v.notes).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(freq_hz: f64, start_sec: f64, duration_sec: f64) -> Note {
        Note {
            freq_hz,
            start_sec,
            duration_sec,
            velocity: 1.0,
        }
    }

    #[test]
    fn non_overlapping_notes_stay_in_one_voice() {
        let notes = vec![note(440.0, 0.0, 1.0), note(494.0, 1.0, 1.0), note(523.0, 2.0, 1.0)];
        let voices = separate_voices(notes, None);
        assert_eq!(voices.len(), 1);
        assert_eq!(voices[0].len(), 3);
    }

    #[test]
    fn overlapping_chord_splits_into_multiple_voices() {
        // 完全に同時に鳴る3和音 → 3ボイスに分かれる
        let notes = vec![note(261.63, 0.0, 1.0), note(329.63, 0.0, 1.0), note(392.0, 0.0, 1.0)];
        let voices = separate_voices(notes, None);
        assert_eq!(voices.len(), 3);
        for v in &voices {
            assert_eq!(v.len(), 1);
        }
    }

    #[test]
    fn reused_voice_after_it_frees_up() {
        // 和音(2音)の後、片方が終わってからもう1音鳴る → 2ボイスで足りる
        let notes = vec![
            note(440.0, 0.0, 1.0),
            note(880.0, 0.0, 0.5),
            note(660.0, 0.6, 0.5), // 880Hzのボイスが空いた後に再利用されるはず
        ];
        let voices = separate_voices(notes, None);
        assert_eq!(voices.len(), 2);
        let total_notes: usize = voices.iter().map(|v| v.len()).sum();
        assert_eq!(total_notes, 3);
    }

    #[test]
    fn picks_closest_pitch_when_multiple_voices_free() {
        // 2つの空きボイス(直前100Hzと直前1000Hz)がある状態で110Hzの音が来たら
        // 音高が近い100Hz側のボイスに割り当てられる
        let notes = vec![
            note(100.0, 0.0, 0.5),
            note(1000.0, 0.0, 0.5),
            note(110.0, 0.5, 0.5),
        ];
        let voices = separate_voices(notes, None);
        assert_eq!(voices.len(), 2);
        let voice_with_100 = voices.iter().find(|v| v[0].freq_hz == 100.0).unwrap();
        assert_eq!(voice_with_100.len(), 2);
        assert_eq!(voice_with_100[1].freq_hz, 110.0);
    }

    #[test]
    fn empty_input_yields_no_voices() {
        let voices = separate_voices(vec![], None);
        assert!(voices.is_empty());
    }

    #[test]
    fn max_voices_caps_voice_count_by_forced_merge() {
        // 完全に同時に鳴る3和音だが max_voices=2 なので2ボイスに強制収束する
        let notes = vec![note(261.63, 0.0, 1.0), note(329.63, 0.0, 1.0), note(392.0, 0.0, 1.0)];
        let voices = separate_voices(notes, Some(2));
        assert_eq!(voices.len(), 2);
        let total_notes: usize = voices.iter().map(|v| v.len()).sum();
        assert_eq!(total_notes, 3);
    }

    #[test]
    fn max_voices_one_forces_everything_into_single_track() {
        let notes = vec![note(261.63, 0.0, 1.0), note(329.63, 0.0, 1.0), note(392.0, 0.5, 1.0)];
        let voices = separate_voices(notes, Some(1));
        assert_eq!(voices.len(), 1);
        assert_eq!(voices[0].len(), 3);
    }

    #[test]
    fn without_cap_more_voices_than_max_would_allow() {
        let notes = vec![note(261.63, 0.0, 1.0), note(329.63, 0.0, 1.0), note(392.0, 0.0, 1.0)];
        let voices = separate_voices(notes, None);
        assert_eq!(voices.len(), 3);
    }
}
