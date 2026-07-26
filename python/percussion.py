"""ドラムステムのオンセット(発音タイミング)を検出し、スペクトル重心で低域/高域の
2バンドに大まかに分類してCSVに出力する。

Basic Pitchのような音高推定は打楽器に不向きなため、この専用スクリプトで
「いつ・どれくらいの強さで・低域(キック相当)か高域(スネア/ハイハット相当)か」
だけを検出する。

低域/高域の閾値は曲ごとに音色特性が異なるため固定値ではなく、検出された
オンセットのスペクトル重心の中央値を閾値として使う(適応的な二分割)。

使い方: python percussion.py <drums.wav> <output.csv>
"""

import csv
import sys

import librosa
import numpy as np


def main() -> None:
    audio_path = sys.argv[1]
    output_csv = sys.argv[2]

    y, sr = librosa.load(audio_path, sr=None, mono=True)

    onset_env = librosa.onset.onset_strength(y=y, sr=sr)
    # ピーク位置(backtrack=False)でstrengthを取得し、タイミングはbacktrackした
    # 立ち上がり開始点を使う(ピーク位置のフレームはstrengthが小さくなりがちなため)
    peak_frames = librosa.onset.onset_detect(
        y=y, sr=sr, onset_envelope=onset_env, backtrack=False, units="frames"
    )
    onset_frames = librosa.onset.onset_backtrack(peak_frames, onset_env)
    onset_times = librosa.frames_to_time(onset_frames, sr=sr)

    centroid = librosa.feature.spectral_centroid(y=y, sr=sr)[0]
    band_hz_values = [
        float(centroid[f]) if f < len(centroid) else 0.0 for f in onset_frames
    ]
    threshold_hz = float(np.median(band_hz_values)) if band_hz_values else 0.0

    max_strength = float(np.max(onset_env)) if len(onset_env) else 1.0
    max_strength = max_strength if max_strength > 0 else 1.0

    with open(output_csv, "w", newline="") as f:
        writer = csv.writer(f)
        writer.writerow(["onset_time_s", "band", "strength"])
        for peak_frame, frame, t, band_hz in zip(
            peak_frames, onset_frames, onset_times, band_hz_values
        ):
            strength_raw = onset_env[peak_frame] if peak_frame < len(onset_env) else 0.0
            strength = float(strength_raw) / max_strength
            band = "low" if band_hz < threshold_hz else "high"
            writer.writerow([float(t), band, strength])


if __name__ == "__main__":
    main()
