mod pipeline;
mod stems;
mod synth;
mod transcribe;
mod types;
mod voices;

use anyhow::Result;
use clap::Parser;
use pipeline::PipelineConfig;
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
}

fn main() -> Result<()> {
    let args = Args::parse();

    let config = PipelineConfig {
        input_mp3: args.input,
        out_dir: args.out_dir,
        python_bin_dir: args.python_bin_dir,
        sample_rate: args.sample_rate,
        waveform: args.waveform,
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
