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
 → (Python/Demucs, CPU固定) ステム分離 → vocals.wav / drums.wav / bass.wav / other.wav
 → (Python/Basic Pitch) vocals/bass/otherをnote events csv化
 → (Rust) csvパース → ポリフォニックのnote events取得
 → (Rust) 同時発音するnoteを複数の単声(モノフォニック)トラックへ割り当て(ボイス分離、ステムごとに最大ボイス数の上限あり)
 → (Python/librosa) drumsのビートトラッキング(BPM+拍位置) → (Rust) 16分音符単位のグリッド生成
 → (Rust) vocals/bass/otherの各ノート開始時刻をビートグリッドへスナップ(テンポ量子化)
 → (Python/librosa) drumsのオンセット検出+スペクトル重心で低域/高域2バンドに分類(パーカッション)
 → (Rust) トラックごとのnote eventsをJSON出力
 → (Rust) 各トラックを矩形波/正弦波で合成 → トラック別wav + 全トラックミックスwav
```

### ドラム/パーカッション・テンポ量子化の追加(2026/07/26)

- Basic Pitchは打楽器の音高推定に不向きなため、drumsステムは別経路で処理する
  - `python/beat_track.py`: `librosa.beat.beat_track`でBPM・拍位置を検出
  - `python/percussion.py`: オンセット検出+スペクトル重心の中央値を閾値に低域/高域2バンドへ分類(固定閾値だと曲によって全部同バンドに寄ることが実測で判明したため中央値による適応的閾値に変更)
  - 低域=キック相当(100Hz固定)、高域=スネア/ハイハット相当(1200Hz固定)の短いクリック音としてビープ化。量子化はかけない(ドラム自体がテンポの基準のため)
- vocals/bass/otherは検出タイミングにブレがあるため、drumsのビートグリッドにノート開始時刻をスナップして揃える(量子化解像度は16分音符単位がデフォルト、CLIで変更可)
- 出力トラック数の調整: 各ステムのボイス分離に`--max-voices-{vocals,bass,other}`で上限を設定できるようにした。上限超過時は音高が最も近い既存ボイスへ強制マージする(ボイス分離アルゴリズム自体は据え置き、上限到達後の挙動だけ変更)
- Apple SiliconのMPSバックエンドはhtdemucsの一部畳み込み層(出力チャンネル数65536超)を未サポートでエラーになるため、demucsは`-d cpu`で固定実行する(実機検証で判明)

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

## リポジトリ構成

```
mp3tobeep/
  Cargo.toml
  src/
    main.rs        CLIエントリ(clap)
    pipeline.rs     全体オーケストレーション
    stems.rs        demucsサブプロセス呼び出し(-d cpu固定)
    transcribe.rs    basic-pitchサブプロセス呼び出し+note events csvパース(csv crate)
    voices.rs       ポリフォニック→モノフォニックのボイス分離(max_voices対応)
    beat.rs         ビートトラッキング呼び出し+グリッド生成+量子化
    percussion.rs    パーカッション検出呼び出し+低域/高域振り分け
    pyscript.rs     python_bin_dirからPythonプロジェクトルートを解決する共通ヘルパー
    synth.rs        矩形波/正弦波ビープ合成(hound使用)
    types.rs        Note/Track/BeepCode型定義
  python/
    requirements.txt   demucs, basic-pitch
    beat_track.py      ビートトラッキング
    percussion.py      オンセット検出+低域/高域分類
    (venvはuvで管理: uv venv / uv pip install -r requirements.txt。setuptools<81に固定=新版でpkg_resourcesが分離されresampyがImportErrorになるため)
  docs/
    design.md
```

## 検討したが不採用にした案

- **ADTLib等の専用ドラム分類モデル導入**: kick/snare/hihatを個別検出できるが、依存(madmom/tensorflow)が古くApple Silicon+Python3.11でのビルド失敗リスクが高いため、まずlibrosaベースの低域/高域2分類(既存依存のみで実装可能)を採用

## 検証方法
- 自動評価は困難なため、生成したビープ音wavを実際に聴いて元曲との対応(メロディ・和声の骨格が聴き取れるか)を人手で確認する
- JSON出力のnote数・トラック数・時間範囲が曲のdurationと整合しているかのサニティチェックをテストコードで実施
