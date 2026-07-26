mod beat;
mod percussion;
mod pipeline;
mod pyscript;
mod stems;
mod synth;
mod transcribe;
mod types;
mod voices;

use anyhow::Result;
use clap::Parser;
use pipeline::{PipelineConfig, VoiceLimits};
use std::path::PathBuf;
use synth::Waveform;

/// mp3を複数トラックのbeepコード(周波数+タイミング列)に分解する
#[derive(Parser, Debug)]
#[command(name = "mp3tobeep")]
struct Args {
    /// 入力mp3ファイル
    input: PathBuf,

    /// 出力先ディレクトリ
    #[arg(short, long, default_value = "out")]
    out_dir: PathBuf,

    /// demucs/basic-pitchを含むPython venvのbinディレクトリ
    #[arg(long, default_value = "python/.venv/bin")]
    python_bin_dir: PathBuf,

    /// ビープ波形
    #[arg(long, value_enum, default_value = "square")]
    waveform: Waveform,

    /// 出力サンプルレート
    #[arg(long, default_value_t = 44100)]
    sample_rate: u32,

    /// vocalsステムの最大ボイス(トラック)数
    #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..))]
    max_voices_vocals: u32,

    /// bassステムの最大ボイス(トラック)数
    #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..))]
    max_voices_bass: u32,

    /// otherステムの最大ボイス(トラック)数
    #[arg(long, default_value_t = 2, value_parser = clap::value_parser!(u32).range(1..))]
    max_voices_other: u32,

    /// ドラムのビートに他トラックのタイミングを合わせる(テンポ量子化)
    #[arg(long, default_value_t = true)]
    quantize: bool,

    /// テンポ量子化のグリッド分解能(1拍をいくつに分割するか。4=16分音符単位)
    #[arg(long, default_value_t = 4)]
    quantize_subdivisions: u32,
}

fn main() -> Result<()> {
    let args = Args::parse();

    let config = PipelineConfig {
        input_mp3: args.input,
        out_dir: args.out_dir,
        python_bin_dir: args.python_bin_dir,
        sample_rate: args.sample_rate,
        waveform: args.waveform,
        voice_limits: VoiceLimits {
            vocals: args.max_voices_vocals as usize,
            bass: args.max_voices_bass as usize,
            other: args.max_voices_other as usize,
        },
        quantize: args.quantize,
        quantize_subdivisions: args.quantize_subdivisions,
    };

    let beep_code = pipeline::run(&config)?;

    println!(
        "done: {} tracks, duration {:.2}s -> {}",
        beep_code.tracks.len(),
        beep_code.duration_sec,
        config.out_dir.display()
    );

    Ok(())
}
