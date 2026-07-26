<p align="center">
  <img src="docs/assets/banner.png" alt="mp3tobeep" width="100%">
</p>

mp3を複数トラックの「beepコード」(周波数+タイミングのイベント列)に分解するツール。

## パイプライン

```
mp3
 → (Demucs, CPU固定) ステム分離 → vocals / drums / bass / other
 → (Basic Pitch) vocals/bass/otherのポリフォニック音高推定
 → (Rust) 同時発音するノートを複数の単声トラックへ分離(ステムごとに最大ボイス数の上限あり)
 → (librosa) drumsのビートトラッキング → 他トラックのノート開始時刻をビートグリッドへ量子化
 → (librosa) drumsのオンセット検出+低域/高域2バンド分類 → パーカッショントラック化
 → JSON(beepcode.json) + トラック別wav + 全トラックミックスwavを出力
```

詳細は [docs/design.md](docs/design.md) を参照。

## セットアップ

```sh
cd python
uv venv
source .venv/bin/activate
uv pip install -r requirements.txt
cd ..
cargo build --release
```

## 使い方

```sh
./target/release/mp3tobeep input.mp3 --out-dir out
```

### 主なオプション

| オプション | デフォルト | 説明 |
|---|---|---|
| `--out-dir` | `out` | 出力先ディレクトリ |
| `--python-bin-dir` | `python/.venv/bin` | demucs/basic-pitchを含むvenvのbinディレクトリ |
| `--waveform` | `square` | ビープ波形(`square`/`sine`) |
| `--sample-rate` | `44100` | 出力サンプルレート |
| `--max-voices-vocals` | `1` | vocalsステムの最大ボイス(トラック)数 |
| `--max-voices-bass` | `1` | bassステムの最大ボイス(トラック)数 |
| `--max-voices-other` | `2` | otherステムの最大ボイス(トラック)数 |
| `--quantize` | `true` | ドラムのビートに他トラックのタイミングを合わせる |
| `--quantize-subdivisions` | `4` | 量子化のグリッド分解能(1拍をいくつに分割するか。4=16分音符単位) |

デフォルト設定では vocals(1) + bass(1) + other(2) + パーカッション(低域/高域2) の計6トラックを出力する。

## 出力

- `beepcode.json`: トラックごとのノート列(`freq_hz`/`start_sec`/`duration_sec`/`velocity`)
- `<track_name>.wav`: トラック別の合成ビープ音
- `mix.wav`: 全トラックをミックスした合成ビープ音

## 技術構成

- Rust: 音声入出力・ボイス分離・テンポ量子化・ビープ合成・CLI
- Python(uv管理のvenv): [Demucs](https://github.com/facebookresearch/demucs)(ステム分離)、[Basic Pitch](https://github.com/spotify/basic-pitch)(ポリフォニック音高推定)、librosa(ビートトラッキング・オンセット検出)

ポリフォニック(複数音同時)のマルチピッチ推定に特化したRust純正クレートは実質存在しないため、精度が要るコア処理はPythonの学習済みモデルを使うハイブリッド構成にしている。
