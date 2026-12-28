//! Plays sound files (WAV, 16 kHz, mono, 16 bits) to Raya as if they were said in the room, and prints what she makes of them:
//! `cargo run --release -p raya-voice --example overhear -- model.gguf ru,en a.wav b.wav`.

use raya_core::wake::{Moment, meant};
use raya_voice::{Ears, Phrases, RATE, ears};
use std::{
    path::Path,
    time::{Duration, Instant},
};

fn main() -> anyhow::Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments[0] == ears::ARGUMENT {
        return ears::serve(Path::new(&arguments[1]), std::io::stdin(), std::io::stdout());
    }
    let languages: Vec<String> = arguments[1].split(',').filter(|l| !l.is_empty()).map(String::from).collect();
    let mut ears = Ears::start(Path::new(&arguments[0]))?;
    for file in &arguments[2..] {
        let bytes = std::fs::read(file)?;
        let at = bytes.windows(4).position(|w| w == b"data").expect("a WAV file") + 8;
        let samples: Vec<f32> = bytes[at..].as_chunks().0.iter().map(|b| f32::from(i16::from_le_bytes(*b)) / 32_768.0).collect();
        let (mut phrases, mut cutting, mut hearing, mut looks) = (Phrases::default(), Duration::ZERO, Duration::ZERO, 0);
        println!("{file}: {:.1} s", samples.len() as f64 / RATE as f64);
        for (n, piece) in samples.chunks(RATE / 100).enumerate() {
            let start = Instant::now();
            phrases.add(piece);
            cutting += start.elapsed();
            while let Some(phrase) = phrases.take() {
                let start = Instant::now();
                let text = ears.hear(&phrase.samples, &languages)?;
                hearing += start.elapsed();
                looks += 1;
                let what = if phrase.is_over { format!("{:?}", meant(&text, Moment::default(), Default::default())) } else { "…".into() };
                println!("  {:6.1} s  {text}  →  {what}", n as f64 / 100.0);
            }
        }
        println!("  cutting {cutting:.1?}, hearing {hearing:.1?} in {looks} looks");
    }
    Ok(())
}
