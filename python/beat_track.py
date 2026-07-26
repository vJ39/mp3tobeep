"""ドラムステムからテンポ(BPM)とビート位置を検出し、JSONで出力する。

使い方: python beat_track.py <drums.wav> <output.json>
"""

import json
import sys

import librosa
import numpy as np


def main() -> None:
    audio_path = sys.argv[1]
    output_json = sys.argv[2]

    y, sr = librosa.load(audio_path, sr=None, mono=True)
    tempo, beat_frames = librosa.beat.beat_track(y=y, sr=sr)
    beat_times = librosa.frames_to_time(beat_frames, sr=sr)

    tempo_bpm = float(np.ravel(tempo)[0])

    with open(output_json, "w") as f:
        json.dump(
            {
                "tempo_bpm": tempo_bpm,
                "beat_times_s": [float(t) for t in beat_times],
            },
            f,
        )


if __name__ == "__main__":
    main()
