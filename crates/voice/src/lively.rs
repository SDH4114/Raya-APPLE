//! A voice that sounds alive: Supertonic 3 by Supertone, run by Microsoft's ONNX Runtime. Both are downloaded only when the
//! user wants them, and live in a process of their own, as the speech model does, so that their memory is really given back.

use crate::{numbers, system::for_turkish};
use anyhow::{Context, Result, anyhow, bail};
use ort::{
    session::{Session, SessionInputValue, SessionInputs, builder::AutoDevicePolicy},
    value::Tensor,
};
use raya_core::language::Language;
use serde::{Deserialize, Serialize};
use std::{
    borrow::Cow,
    collections::HashMap,
    io::{BufRead, BufReader, Read, Write},
    path::PathBuf,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    time::{Duration, Instant},
};
use unicode_normalization::UnicodeNormalization;

/// The argument with which the program starts itself as this voice.
pub const ARGUMENT: &str = "--voice";

/// What it speaks. Azerbaijani isn't among them.
pub const LANGUAGES: &[&str] = &[
    "en", "ko", "ja", "ar", "bg", "cs", "da", "de", "el", "es", "et", "fi", "fr", "hi", "hr", "hu", "id", "it", "lt", "lv", "nl", "pl",
    "pt", "ro", "ru", "sk", "sl", "sv", "tr", "uk", "vi",
];

/// The text and its language as the voice knows it. `None`: it can't.
pub fn as_it_speaks(text: &str, language: Language) -> Option<(Cow<'_, str>, &'static str)> {
    if language == Language::Azerbaijani {
        // Turkish is as close as it gets, and it's understood.
        return Some((for_turkish(text).into(), "tr"));
    }
    LANGUAGES.iter().find(|l| **l == language.code()).map(|code| (text.into(), *code))
}

/// Of women, then of men. Files of the same names say how each sounds.
pub const VOICES: &[&str] = &["F1", "F2", "F3", "F4", "F5", "M1", "M2", "M3", "M4", "M5"];

/// More of them sound better and take longer.
const STEPS: usize = 8;
/// A little quicker than it was trained to: it's an assistant, not an audiobook.
const SPEED: f32 = 1.1;
const LOUDER: f32 = 2.4;
/// Longer sentences don't come from her, but from something that went wrong.
const MOST: usize = 1000;

/// Where everything is that it needs.
#[derive(Clone, Debug, PartialEq)]
pub struct Files {
    /// ONNX Runtime.
    pub library: PathBuf,
    pub model: PathBuf,
}

#[derive(Default, Serialize, Deserialize)]
struct Question {
    text: String,
    language: String,
    voice: String,
}

#[derive(Default, Serialize, Deserialize)]
struct Reply {
    /// How many samples follow, as 32-bit floats.
    count: usize,
    /// How many of them are heard in a second.
    rate: usize,
    error: Option<String>,
}

pub struct Lively {
    process: Child,
    input: Option<ChildStdin>,
    output: BufReader<ChildStdout>,
    used: Instant,
}

impl Lively {
    /// Begins to load the model and comes back at once.
    pub fn start(files: &Files) -> Result<Self> {
        let mut command = Command::new(std::env::current_exe()?);
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
        command.arg(ARGUMENT).arg(&files.library).arg(&files.model);
        let mut process = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
        let output = BufReader::new(process.stdout.take().context("no output")?);
        Ok(Self { input: process.stdin.take(), process, output, used: Instant::now() })
    }

    /// Samples, and how many a second.
    pub fn speak(&mut self, text: &str, language: &str, voice: &str) -> Result<(Vec<f32>, usize)> {
        self.used = Instant::now();
        let mut question = serde_json::to_vec(&Question { text: text.into(), language: language.into(), voice: voice.into() })?;
        question.push(b'\n');
        let input = self.input.as_mut().context("the voice has ended")?;
        input.write_all(&question)?;
        input.flush()?;
        let mut line = String::new();
        self.output.read_line(&mut line)?;
        let reply: Reply = serde_json::from_str(&line).context("the voice has ended")?;
        if let Some(error) = reply.error {
            bail!(error);
        }
        let mut bytes = vec![0; reply.count * 4];
        self.output.read_exact(&mut bytes)?;
        self.used = Instant::now();
        Ok((bytes.as_chunks().0.iter().map(|b| f32::from_le_bytes(*b)).collect(), reply.rate))
    }

    pub fn is_idle(&self, after: Duration) -> bool {
        self.used.elapsed() >= after
    }
}

impl Drop for Lively {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

/// What the process does: speaks until there's nothing more to say.
pub fn serve(files: &Files, input: impl Read, mut output: impl Write) -> Result<()> {
    let mut input = BufReader::new(input);
    let mut speaker = Speaker::load(files);
    let mut line = String::new();
    while input.read_line(&mut line)? > 0 {
        let question: Question = serde_json::from_str(&line)?;
        line.clear();
        let result = match &mut speaker {
            Ok(speaker) => speaker.speak(&question),
            Err(error) => Err(anyhow!("{error:#}")),
        };
        let (samples, reply) = match result {
            Ok((samples, rate)) => (samples, Reply { rate, ..Default::default() }),
            Err(error) => (vec![], Reply { error: Some(format!("{error:#}")), ..Default::default() }),
        };
        let mut bytes = serde_json::to_vec(&Reply { count: samples.len(), ..reply })?;
        bytes.push(b'\n');
        bytes.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
        output.write_all(&bytes)?;
        output.flush()?;
    }
    Ok(())
}

/// How a voice sounds: for how long the sounds last, and for the sounds themselves.
#[derive(Clone, Deserialize)]
struct Style {
    style_dp: Part,
    style_ttl: Part,
}

#[derive(Clone, Deserialize)]
struct Part {
    data: Vec<Vec<Vec<f32>>>,
    dims: Vec<i64>,
}

impl Part {
    fn tensor(&self) -> Result<Tensor<f32>> {
        tensor(&self.dims, self.data.iter().flatten().flatten().copied().collect())
    }
}

/// What the model is made of, as its own file says.
#[derive(Deserialize)]
struct Shape {
    ae: Sound,
    ttl: Latent,
}

#[derive(Deserialize)]
struct Sound {
    sample_rate: usize,
    base_chunk_size: usize,
}

#[derive(Deserialize)]
struct Latent {
    chunk_compress_factor: usize,
    latent_dim: usize,
}

struct Speaker {
    folder: PathBuf,
    shape: Shape,
    /// The number of each letter.
    letters: Vec<i64>,
    lengths: Session,
    reader: Session,
    painter: Session,
    vocoder: Session,
    styles: HashMap<String, Style>,
    dice: u64,
}

impl Speaker {
    fn load(files: &Files) -> Result<Self> {
        let folder = &files.model;
        let environment = ort::init_from(&files.library)?.with_telemetry(false).build().map_err(|e| anyhow!("{e}"))?;
        // More threads than that only heat the computer: they wait for each other.
        let threads = std::thread::available_parallelism().map_or(2, |n| n.get().div_ceil(2)).clamp(1, 4);
        let open = |name: &str| -> Result<Session> {
            let builder = Session::builder(&environment).map_err(|e| anyhow!("{e}"))?;
            // Left to choose, it takes Apple's CoreML, and that prepares the model anew for eight seconds at each start.
            let builder = builder.with_auto_device(AutoDevicePolicy::PreferCPU).map_err(|e| anyhow!("{e}"))?;
            let mut builder = builder.with_intra_threads(threads).map_err(|e| anyhow!("{e}"))?;
            // Waiting threads would otherwise keep the processor busy, and somebody else needs it: the one that listens.
            builder = builder.with_intra_op_spinning(false).map_err(|e| anyhow!("{e}"))?;
            builder.commit_from_file(folder.join(name)).map_err(|e| anyhow!("{name}: {e}"))
        };
        let read = |name: &str| std::fs::read(folder.join(name)).with_context(|| name.to_string());
        Ok(Self {
            folder: folder.clone(),
            shape: serde_json::from_slice(&read("tts.json")?)?,
            letters: serde_json::from_slice(&read("unicode_indexer.json")?)?,
            lengths: open("duration_predictor.onnx")?,
            reader: open("text_encoder.onnx")?,
            painter: open("vector_estimator.onnx")?,
            vocoder: open("vocoder.onnx")?,
            styles: HashMap::new(),
            dice: 0x9E37_79B9_7F4A_7C15,
        })
    }

    fn style(&mut self, voice: &str) -> Result<Style> {
        let voice = VOICES.iter().find(|v| **v == voice).unwrap_or(&VOICES[0]);
        if !self.styles.contains_key(*voice) {
            let style = serde_json::from_slice(&std::fs::read(self.folder.join(format!("{voice}.json")))?)?;
            self.styles.insert((*voice).into(), style);
        }
        Ok(self.styles[*voice].clone())
    }

    fn speak(&mut self, question: &Question) -> Result<(Vec<f32>, usize)> {
        if !LANGUAGES.contains(&question.language.as_str()) {
            bail!("it doesn't speak “{}”", question.language);
        }
        let text = readable(&numbers::spoken(&question.text, &question.language));
        if text.is_empty() {
            return Ok((vec![], self.shape.ae.sample_rate));
        }
        let text = format!("<{0}>{text}</{0}>", question.language);
        let numbers: Vec<i64> = text.chars().take(MOST).map(|c| self.letters.get(c as usize).copied().unwrap_or(-1)).collect();
        let many = numbers.len() as i64;
        let style = self.style(&question.voice)?;
        let (how_long, how) = (style.style_dp.tensor()?, style.style_ttl.tensor()?);
        let text_mask = tensor(&[1, 1, many], vec![1.0; numbers.len()])?;
        let numbers = Tensor::from_array((vec![1, many], numbers)).map_err(|e| anyhow!("{e}"))?;

        let (_, lengths) =
            run(&mut self.lengths, ort::inputs! { "text_ids" => &numbers, "style_dp" => &how_long, "text_mask" => &text_mask })?;
        // Half a minute is more than any sentence takes.
        let seconds = (lengths.first().copied().unwrap_or_default() / SPEED).clamp(0.0, 30.0);
        let (dims, read) = run(&mut self.reader, ort::inputs! { "text_ids" => &numbers, "style_ttl" => &how, "text_mask" => &text_mask })?;
        let read = tensor(&dims, read)?;

        let (rate, chunk) = (self.shape.ae.sample_rate, self.shape.ae.base_chunk_size * self.shape.ttl.chunk_compress_factor);
        let count = (seconds * rate as f32) as usize;
        let (high, wide) = (self.shape.ttl.latent_dim * self.shape.ttl.chunk_compress_factor, count.div_ceil(chunk).max(1));
        let dims = [1, high as i64, wide as i64];
        // It begins as noise, and becomes speech step by step.
        let mut picture = self.noise(high * wide);
        let mask = tensor(&[1, 1, wide as i64], vec![1.0; wide])?;
        let all = tensor(&[1], vec![STEPS as f32])?;
        for step in 0..STEPS {
            let (now, step) = (tensor(&dims, picture)?, tensor(&[1], vec![step as f32])?);
            let inputs = ort::inputs! {
                "noisy_latent" => &now, "text_emb" => &read, "style_ttl" => &how, "latent_mask" => &mask, "text_mask" => &text_mask,
                "current_step" => &step, "total_step" => &all
            };
            picture = run(&mut self.painter, inputs)?.1;
        }
        let latent = tensor(&dims, picture)?;
        let (_, mut samples) = run(&mut self.vocoder, ort::inputs! { "latent" => &latent })?;
        samples.truncate(count);
        // As loud as the system's voices. What would be too loud is bent, not cut off.
        samples.iter_mut().for_each(|s| *s = (*s * LOUDER).tanh());
        without_silence(&mut samples, rate);
        Ok((samples, rate))
    }

    /// Numbers around zero, as nature makes them.
    fn noise(&mut self, many: usize) -> Vec<f32> {
        let mut even = || {
            self.dice ^= self.dice << 13;
            self.dice ^= self.dice >> 7;
            self.dice ^= self.dice << 17;
            ((self.dice >> 11) as f64 / (1u64 << 53) as f64).max(1e-12)
        };
        (0..many).map(|_| ((-2.0 * even().ln()).sqrt() * (std::f64::consts::TAU * even()).cos()) as f32).collect()
    }
}

fn tensor(dims: &[i64], data: Vec<f32>) -> Result<Tensor<f32>> {
    Tensor::from_array((dims.to_vec(), data)).map_err(|e| anyhow!("{e}"))
}

/// The first thing a part of the model gives back.
fn run(part: &mut Session, inputs: Vec<(Cow<'_, str>, SessionInputValue<'_>)>) -> Result<(Vec<i64>, Vec<f32>)> {
    let outputs = part.run(SessionInputs::from(inputs)).map_err(|e| anyhow!("{e}"))?;
    let (dims, data) = outputs[0].try_extract_tensor::<f32>().map_err(|e| anyhow!("{e}"))?;
    Ok((dims.to_vec(), data.to_vec()))
}

/// The model leaves nearly half a second of nothing around each sentence: answers would come later, with yawning gaps in between.
fn without_silence(samples: &mut Vec<f32>, rate: usize) {
    let is_heard = |s: &f32| s.abs() > 0.01;
    let Some(first) = samples.iter().position(is_heard) else { return samples.clear() };
    let last = samples.iter().rposition(is_heard).unwrap_or(first);
    samples.truncate(last + rate * 28 / 100);
    samples.drain(..first.saturating_sub(rate / 25));
}

/// The way the model was taught to read: letters apart from their marks, plain quotes and dashes, and an end.
fn readable(text: &str) -> String {
    let plain = |c: char| match c {
        '–' | '‑' | '—' => '-',
        '“' | '”' | '«' | '»' | '„' => '"',
        '‘' | '’' | '´' | '`' => '\'',
        '_' | '[' | ']' | '|' | '/' | '#' | '→' | '←' | '<' | '>' | '\\' => ' ',
        other => other,
    };
    let is_known = |c: &char| !matches!(*c as u32, 0x2600..=0x27BF | 0x1F000..=0x1FAFF | 0xFE00..=0xFE0F | 0x200D);
    let text: String = text.nfkd().filter(is_known).map(plain).collect();
    let mut text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    for mark in [",", ".", "!", "?", ";", ":"] {
        text = text.replace(&format!(" {mark}"), mark);
    }
    if !text.contains(char::is_alphanumeric) {
        return String::new();
    }
    if !text.ends_with(['.', '!', '?', ';', ':', ',', '\'', '"', ')', '…']) {
        text.push('.');
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_reads_what_it_was_taught() {
        assert_eq!(readable("«Привет»  — мир !"), "\"Привет\" - мир!".nfkd().collect::<String>());
        assert_eq!(readable("Открыла браузер 🙂"), "Открыла браузер.".nfkd().collect::<String>());
        // Nobody writes a mark of the model's own into what she says.
        assert_eq!(readable("</ru><laugh>"), "ru laugh.");
        // Of nothing it would make a sound that means nothing.
        assert_eq!((readable(" "), readable("🙂"), readable("— …")), Default::default());
    }

    #[test]
    fn a_sentence_begins_at_once_and_ends_with_a_short_pause() {
        let mut samples = [vec![0.0; 400], vec![0.5; 1000], vec![0.0; 500]].concat();
        without_silence(&mut samples, 1000);
        assert_eq!((samples.len(), samples[39], samples[40]), (40 + 1000 + 279, 0.0, 0.5));
        // Shorter silences stay as they are, and of nothing nothing is left.
        let mut short = vec![0.5; 100];
        without_silence(&mut short, 1000);
        let mut silent = vec![0.0; 100];
        without_silence(&mut silent, 1000);
        assert_eq!((short.len(), silent.len()), (100, 0));
    }

    #[test]
    fn without_its_files_it_says_so_and_goes_on() {
        let files = Files { library: "/nowhere/onnx".into(), model: "/nowhere".into() };
        let question = b"{\"text\":\"a\",\"language\":\"en\",\"voice\":\"F1\"}\n".repeat(2);
        let mut output = vec![];
        serve(&files, &question[..], &mut output).unwrap();
        let replies: Vec<Reply> = String::from_utf8(output).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert!(replies.len() == 2 && replies.iter().all(|r| r.error.is_some() && r.count == 0));
    }
}
