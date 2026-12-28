//! Somebody speaks while Raya is talking: plays sound files (WAV, 16 kHz, mono, 16 bits) in a made-up room and prints what is heard
//! with and without her own voice taken out:
//! `cargo run --release -p raya-voice --example interrupt -- model.gguf ru,en her.wav stop.wav other.wav`.
//! With real recordings of a loudspeaker, `x_lpb.wav` beside `x_mic.wav` (github.com/microsoft/AEC-Challenge), it counts:
//! `… -- model.gguf ru,en stop.wav стоп *_lpb.wav`.
//! With what was played and what was heard, both recorded from the same moment on, it prints every look at it:
//! `… -- model.gguf ru,en played.wav heard.wav "what she said"`.

use raya_core::{language::Language, wake::cuts_in};
use raya_voice::{Ears, Echo, Phrases, RATE, ears};
use std::{path::Path, time::Instant};

fn main() -> anyhow::Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments[0] == ears::ARGUMENT {
        return ears::serve(Path::new(&arguments[1]), std::io::stdin(), std::io::stdout());
    }
    let languages: Vec<String> = arguments[1].split(',').filter(|l| !l.is_empty()).map(String::from).collect();
    let mut ears = Ears::start(Path::new(&arguments[0]))?;
    if arguments[4].ends_with("_lpb.wav") {
        return count(&mut ears, &languages, &read(&arguments[2])?, &arguments[3], &arguments[4..]);
    }
    if !arguments[4].ends_with(".wav") {
        let (her, heard) = (read(&arguments[2])?, read(&arguments[3])?);
        let mut phrases = Phrases::default();
        phrases.look_often(true);
        for (n, piece) in cleaned(&her, &heard).chunks(RATE / 100).enumerate() {
            phrases.add(piece);
            while let Some(phrase) = phrases.take() {
                let text = ears.hear(&phrase.samples, &languages)?;
                let what = cuts_in(&text, &arguments[4], Language::default());
                println!("{:5.1} s  {}{text}  →  {what:?}", n as f64 / 100.0, if phrase.is_over { "(over) " } else { "" });
            }
        }
        return Ok(());
    }
    let her = read(&arguments[2])?;
    let echo = room(&her);
    for file in &arguments[3..] {
        let said = read(file)?;
        println!("{file}");
        for (starts, louder) in [(2.0, 6.0), (2.0, 0.0), (6.0, 0.0), (6.0, -6.0), (10.0, -10.0)] {
            // As loud as her voice at the microphone, or so many decibels louder.
            let much = loudness(&echo) / loudness(&said) * 10_f32.powf(louder / 20.0);
            let at = (starts * RATE as f64) as usize;
            let mut seed = 1;
            let mut heard: Vec<f32> = echo.iter().map(|s| s + noise(&mut seed) * 0.001).collect();
            heard.iter_mut().skip(at).zip(&said).for_each(|(h, s)| *h += s * much);
            let start = Instant::now();
            let clean = cleaned(&her, &heard);
            let took = start.elapsed();
            let part = at.saturating_sub(RATE / 4)..(at + said.len() + RATE / 2).min(clean.len());
            let before = at - RATE..at - RATE / 10;
            println!(
                "  {starts:4.0} s {louder:+4.0} dB  echo {:.1} dB  {took:.0?}\n      as it was: {}\n      cleaned:   {}",
                20.0 * (loudness(&clean[before.clone()]) / loudness(&heard[before])).log10(),
                ears.hear(&heard[part.clone()], &languages)?,
                ears.hear(&clean[part], &languages)?,
            );
        }
    }
    Ok(())
}

fn cleaned(her: &[f32], heard: &[f32]) -> Vec<f32> {
    let (mut cleaner, mut clean) = (Echo::default(), vec![]);
    for (n, piece) in heard.chunks(RATE / 100).enumerate() {
        let from = n * RATE / 100;
        cleaner.play(&her[from.min(her.len())..(from + piece.len()).min(her.len())]);
        cleaner.clean(piece, &mut clean);
    }
    clean
}

/// In how many recordings the word is found, spoken over the loudspeaker as loud as it, and quieter; and what is heard when nobody speaks.
fn count(ears: &mut Ears, languages: &[String], said: &[f32], word: &str, files: &[String]) -> anyhow::Result<()> {
    let mut found = [[0; 2]; 3];
    for file in files {
        // The sound has to be known a little before it's heard.
        let (her, mut echo) = (read(file)?, vec![0.0; Echo::AHEAD]);
        echo.extend(read(&file.replace("_lpb.wav", "_mic.wav"))?);
        let alone = cleaned(&her, &echo);
        let mut phrases = Phrases::default();
        let mut own = vec![];
        for piece in alone.chunks(RATE / 100) {
            phrases.add(piece);
            while let Some(phrase) = phrases.take() {
                own.push(ears.hear(&phrase.samples, languages)?);
            }
        }
        let (all, half) = (RATE..echo.len(), echo.len() / 2..echo.len());
        let less =
            |part: std::ops::Range<usize>| 20.0 * (loudness(&alone[part.start..part.end.min(alone.len())]) / loudness(&echo[part])).log10();
        println!(
            "{:.60}  {:+.0} dB, later {:+.0} dB  heard of her: {own:?}",
            file.rsplit('/').next().unwrap_or(file),
            less(all),
            less(half)
        );
        let at = (echo.len() * 6 / 10).min(echo.len() - said.len());
        for (row, louder) in [0.0, -6.0, -12.0].into_iter().enumerate() {
            let much = loudness(&echo) / loudness(said) * 10_f32.powf(louder / 20.0);
            let mut heard = echo.clone();
            heard.iter_mut().skip(at).zip(said).for_each(|(h, s)| *h += s * much);
            let clean = cleaned(&her, &heard);
            for (column, sound) in [&heard, &clean].into_iter().enumerate() {
                let part = at.saturating_sub(RATE / 4)..(at + said.len() + RATE / 2).min(sound.len());
                let text = ears.hear(&sound[part], languages)?.to_lowercase();
                found[row][column] += u32::from(text.contains(word));
            }
        }
    }
    for (row, louder) in ["as loud", "-6 dB", "-12 dB"].into_iter().enumerate() {
        println!("{louder}: \"{word}\" found in {} of {} as it was, {} cleaned", found[row][0], files.len(), found[row][1]);
    }
    Ok(())
}

fn read(file: &str) -> anyhow::Result<Vec<f32>> {
    let bytes = std::fs::read(file)?;
    let at = bytes.windows(4).position(|w| w == b"data").expect("a WAV file") + 8;
    Ok(bytes[at..].as_chunks().0.iter().map(|b| f32::from(i16::from_le_bytes(*b)) / 32_768.0).collect())
}

/// How a small loudspeaker and a room change a sound: later, a little distorted, and with an echo from every wall.
fn room(sound: &[f32]) -> Vec<f32> {
    let mut seed = 7;
    let late = RATE * 9 / 100;
    let way: Vec<f32> = (0..RATE * 3 / 10)
        .map(|n| if n == 0 { 0.5 } else { noise(&mut seed) * 0.12 * (-6.9 * n as f32 / (RATE as f32 * 0.35)).exp() })
        .collect();
    let sound: Vec<f32> = sound.iter().map(|s| (s * 1.6).tanh() / 1.6 + 0.08 * s * s).collect();
    (0..sound.len())
        .map(|n| if n < late { 0.0 } else { way.iter().zip(sound[..=n - late].iter().rev()).map(|(w, s)| w * s).sum() })
        .collect()
}

/// Between -1 and 1, the same each time.
fn noise(seed: &mut u64) -> f32 {
    *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
    (*seed >> 40) as f32 / (1 << 23) as f32 - 1.0
}

/// Of the parts where something is said.
fn loudness(sound: &[f32]) -> f32 {
    let mut levels: Vec<f32> = sound.chunks(320).map(|f| (f.iter().map(|s| s * s).sum::<f32>() / f.len() as f32).sqrt()).collect();
    levels.sort_by(f32::total_cmp);
    levels[levels.len() * 7 / 10]
}
