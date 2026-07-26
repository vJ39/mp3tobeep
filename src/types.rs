use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub freq_hz: f64,
    pub start_sec: f64,
    pub duration_sec: f64,
    pub velocity: f64,
}

impl Note {
    pub fn end_sec(&self) -> f64 {
        self.start_sec + self.duration_sec
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Track {
    pub name: String,
    pub notes: Vec<Note>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BeepCode {
    pub source: String,
    pub duration_sec: f64,
    pub tracks: Vec<Track>,
}

/// MIDIノート番号(0-127)を周波数[Hz]に変換する(A4=69=440Hz基準の平均律)
pub fn midi_note_to_freq(note_number: f64) -> f64 {
    440.0 * 2f64.powf((note_number - 69.0) / 12.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a4_is_440hz() {
        assert!((midi_note_to_freq(69.0) - 440.0).abs() < 1e-9);
    }

    #[test]
    fn a5_is_double_a4() {
        assert!((midi_note_to_freq(81.0) - 880.0).abs() < 1e-6);
    }

    #[test]
    fn note_end_sec() {
        let n = Note {
            freq_hz: 440.0,
            start_sec: 1.0,
            duration_sec: 0.5,
            velocity: 0.8,
        };
        assert!((n.end_sec() - 1.5).abs() < 1e-9);
    }
}
