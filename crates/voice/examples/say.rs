//! Says a text with the lively voice into a sound file:
//! `cargo run --release -p raya-voice --example say -- <ONNX Runtime> <folder of the model> ru F1 out.wav "Привет!"`.
//! With `{}` in the name each text gets a file of its own.

use raya_voice::lively::{self, Files, Lively};
use std::{io::Write, time::Instant};

fn main() -> anyhow::Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments[0] == lively::ARGUMENT {
        let files = Files { library: arguments[1].clone().into(), model: arguments[2].clone().into() };
        return lively::serve(&files, std::io::stdin(), std::io::stdout());
    }
    let [library, model, language, voice, file, texts @ ..] = &arguments[..] else { anyhow::bail!("see above") };
    let mut lively = Lively::start(&Files { library: library.into(), model: model.into() })?;
    let mut all = vec![];
    let mut rate = 0;
    for (n, text) in texts.iter().enumerate() {
        let start = Instant::now();
        let (samples, of) = lively.speak(text, language, voice)?;
        println!("{:.1} s of sound in {:?}: {text}", samples.len() as f64 / of as f64, start.elapsed());
        rate = of;
        all.extend(samples);
        if file.contains("{}") {
            write(&file.replace("{}", &n.to_string()), &std::mem::take(&mut all), rate)?;
        }
    }
    if all.is_empty() { Ok(()) } else { write(file, &all, rate) }
}

fn write(file: &str, samples: &[f32], rate: usize) -> anyhow::Result<()> {
    let bytes: Vec<u8> = samples.iter().flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()).collect();
    let mut out = std::fs::File::create(file)?;
    out.write_all(b"RIFF")?;
    out.write_all(&(36 + bytes.len() as u32).to_le_bytes())?;
    out.write_all(b"WAVEfmt \x10\0\0\0\x01\0\x01\0")?;
    out.write_all(&(rate as u32).to_le_bytes())?;
    out.write_all(&(rate as u32 * 2).to_le_bytes())?;
    out.write_all(b"\x02\0\x10\0data")?;
    out.write_all(&(bytes.len() as u32).to_le_bytes())?;
    Ok(out.write_all(&bytes)?)
}
