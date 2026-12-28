//! Reads sound files (WAV, 16 kHz, mono, 16 bits) aloud to a speech model and prints what it understood:
//! `cargo run --release -p raya-voice --example hear -- model.gguf ru,en a.wav b.wav`.

use raya_voice::{Ears, RATE, ears};
use std::{path::Path, time::Instant};

fn main() -> anyhow::Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments[0] == ears::ARGUMENT {
        return ears::serve(Path::new(&arguments[1]), std::io::stdin(), std::io::stdout());
    }
    let languages: Vec<String> = arguments[1].split(',').filter(|l| !l.is_empty()).map(String::from).collect();
    let start = Instant::now();
    let mut ears = Ears::start(Path::new(&arguments[0]))?;
    for file in &arguments[2..] {
        let bytes = std::fs::read(file)?;
        let at = bytes.windows(4).position(|w| w == b"data").expect("a WAV file") + 8;
        let samples: Vec<f32> = bytes[at..].chunks_exact(2).map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32_768.0).collect();
        let before = Instant::now();
        let text = ears.hear(&samples, &languages)?;
        println!("{:.1}s of sound in {:?}: {text}", samples.len() as f64 / RATE as f64, before.elapsed());
    }
    println!("all in {:?}", start.elapsed());
    Ok(())
}
