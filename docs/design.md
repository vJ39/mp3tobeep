# mp3tobeep 設計書

## 目的
mp3を、複数トラックの「beepコード」(周波数+タイミングのイベント列)に分解する。
題材: `/Users/work/Downloads/地底のダンス.mp3`(2分37秒, 44.1kHz stereo)

## 決定事項(質問への回答より)
- 出力形式: コード列(JSON)と合成ビープ音(wav)の両方
- トラック分解: 音源分離(ステム分離)でパートに分けた上、各パートがさらに和音を含む場合はポリフォニック分解もかける
- 精度とRust純正の競合: ハイブリッド構成。音高推定のコア(マルチピッチ推定)はPythonの学習済みモデルを使い、それ以外(音声入出力・ビープ合成・CLI・トラック管理)はRustで実装

## 技術選定の理由
- ポリフォニック(複数音同時)のマルチピッチ推定に特化したRust純正クレートは実質存在しない(調査済み: pyin-rs/pitch/qzn3t-pitch-detectionはいずれもmonophonic中心)
- 現状もっとも精度が出る手法はSpotify製 [Basic Pitch](https://github.com/spotify/basic-pitch)(CNN, polyphonic対応, ONNX配布あり)。Rustで内製する場合はCQT+スペクトルピーク検出等の自作になり精度が劣る
- ステム分離(ボーカル/ドラム/ベース/その他)はDemucs(PyTorch)が現状の標準的な高精度ツール
- 上記2つはいずれも既存のCLIツールとしてそのまま呼べるため、Python側は「呼び出すだけ」で済み、独自にPythonコードを書く量は最小限
- 環境: Apple M1 / Metal 3確認済み → PyTorchのMPS backendで推論を多少高速化できる見込み(必須ではない)

## パイプライン全体像

```
mp3
 → (Rust) ffmpeg-mp3ラッパー or symphoniaでwav化
 → (Python/Demucs) ステム分離 → vocals.wav / drums.wav / bass.wav / other.wav
 → (Python/Basic Pitch) 各ステムをMIDI化(vocals/bass/otherのみ。drumsは対象外→下記「未確定点」参照)
 → (Rust) note events csvパース(crate: csv) → ポリフォニックのnote events取得
 → (Rust) 同時発音するnoteを複数の単声(モノフォニック)トラックへ割り当て(ボイス分離)
 → (Rust) トラックごとのnote eventsをJSON出力
 → (Rust) 各トラックを矩形波/正弦波で合成 → トラック別wav + 全トラックミックスwav
```

## 出力フォーマット(JSON例)

```json
{
  "source": "地底のダンス.mp3",
  "duration_sec": 157.26,
  "tracks": [
    {
      "name": "vocals",
      "notes": [
        {"freq_hz": 440.0, "start_sec": 1.234, "duration_sec": 0.5, "velocity": 0.8}
      ]
    },
    {
      "name": "other_voice1",
      "notes": [ ... ]
    },
    {
      "name": "other_voice2",
      "notes": [ ... ]
    }
  ]
}
```

- 1ステムに複数の同時発音がある場合、`other_voice1`, `other_voice2`のようにボイス番号を付けて動的にトラックを増やす

## リポジトリ構成案

```
mp3tobeep/
  Cargo.toml
  src/
    main.rs        CLIエントリ(clap)
    pipeline.rs     全体オーケストレーション
    stems.rs        demucsサブプロセス呼び出し
    transcribe.rs    basic-pitchサブプロセス呼び出し+note events csvパース(csv crate)
    voices.rs       ポリフォニック→モノフォニックのボイス分離
    synth.rs        矩形波/正弦波ビープ合成(hound使用)
    types.rs        Note/Track/BeepCode型定義
  python/
    requirements.txt   demucs, basic-pitch
    (venvはuvで管理: uv venv / uv pip install -r requirements.txt)
  docs/
    design.md
```

## 未確定点(提案。要合意)

1. **ドラムステムの扱い**: Basic Pitchは打楽器の音高推定には向かない(旋律/和声楽器向けモデル)。専用のドラム自動採譜は別のモデル体系が必要でスコープが広がる。
   - 提案: まずドラムはビープ化の対象外とし、vocals/bass/otherの3ステムのみを旋律・和声パートとしてビープトラック化する。ドラムのビープ化(固定周波数のクリック音化等)は後続の拡張として切り離す
2. **同時発音数(ボイス数)の上限**: 特に上限を設けず、実際に検出された音符数に応じて可変にトラックを生成する(`other_voice1`, `other_voice2`, ...と増えていく)。ただし理論上ボイス数が多い曲では出力トラックが増えすぎる可能性がある
   - 提案: 上限は設けず可変生成。ただし極端に短い/小さい音符(ノイズ的な誤検出)は閾値でフィルタして誤ボイス発生を抑える

## 検証方法
- 自動評価は困難なため、生成したビープ音wavを実際に聴いて元曲との対応(メロディ・和声の骨格が聴き取れるか)を人手で確認する
- JSON出力のnote数・トラック数・時間範囲が曲のdurationと整合しているかのサニティチェックをテストコードで実施
