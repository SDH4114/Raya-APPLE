//! The speech model. It lives in a process of its own, so that its memory is really given back when it has rested enough,
//! and so that a crash in it costs one sentence.

use crate::{RATE, sound};
use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use std::{
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use transcribe_cpp as cpp;

/// The argument with which the program starts itself as ears.
pub const ARGUMENT: &str = "--ears";

pub struct Model {
    pub id: &'static str,
    pub name: &'static str,
    pub file: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
    pub bytes: u64,
    /// Empty: about a hundred.
    pub languages: &'static [&'static str],
}

pub const MODELS: &[Model] = &[
    // The quickest and, for its languages, the most accurate of those tried (docs/benchmarks.md).
    Model {
        id: "gigaam",
        name: "GigaAM Multilingual v2",
        file: "gigaam-multilingual-v2-e2e-rnnt-Q4_K_M.gguf",
        url: "https://huggingface.co/handy-computer/gigaam-multilingual-v2-e2e-rnnt-gguf/resolve/900498822f139362454a97a487a9e9778ca57b01/gigaam-multilingual-v2-e2e-rnnt-Q4_K_M.gguf",
        sha256: "787de12c943d14c947376447260da75272e92a1ff3eb981203b3985fb82379b6",
        bytes: 465_101_952,
        languages: &[
            "ru", "en", "kk", "ky", "uz", "be", "fr", "es", "ba", "ka", "hy", "ro", "tk", "az", "tg", "de", "it", "nl", "pl", "pt", "tt",
        ],
    },
    // For all other languages.
    Model {
        id: "whisper",
        name: "Whisper Large v3 Turbo",
        file: "whisper-large-v3-turbo-Q4_K_M.gguf",
        url: "https://huggingface.co/handy-computer/whisper-large-v3-turbo-gguf/resolve/18ada752005f5fddef499256f9a458d0b37a203a/whisper-large-v3-turbo-Q4_K_M.gguf",
        sha256: "c6e172d0074f0fa9440b88247854b50643cd4bb58b8515c797bbed16d858c7df",
        bytes: 536_069_696,
        languages: &[],
    },
    // After the one for every language: these are only taken when the user chooses them.
    // Next to nothing to compute. Now and then it leaves out her name.
    Model {
        id: "light",
        name: "GigaAM v4",
        file: "gigaam-v4-e2e-rnnt-Q8_0.gguf",
        url: "https://huggingface.co/handy-computer/gigaam-v4-e2e-rnnt-gguf/resolve/442d9ac7b0e71f6db48ad8021600a51bf48509c8/gigaam-v4-e2e-rnnt-Q8_0.gguf",
        sha256: "debd6179b9948beba5c60c0944285e577f732610dd50dee1233884e4b46e3e29",
        bytes: 255_076_352,
        languages: &["ru", "en"],
    },
    Model {
        id: "parakeet",
        name: "Parakeet TDT v3",
        file: "parakeet-tdt-0.6b-v3-Q4_K_M.gguf",
        url: "https://huggingface.co/handy-computer/parakeet-tdt-0.6b-v3-gguf/resolve/d8d8c32cb2017c57e5307767343e97870f8a7f53/parakeet-tdt-0.6b-v3-Q4_K_M.gguf",
        sha256: "b68557be1e3c40207fd7c4bd9d63f1d3316b963f15325bfb0cc16a8bb0ffd181",
        bytes: 485_425_504,
        languages: &[
            "bg", "hr", "cs", "da", "nl", "en", "et", "fi", "fr", "de", "el", "hu", "it", "lv", "lt", "mt", "pl", "pt", "ro", "ru", "sk",
            "sl", "es", "sv", "uk",
        ],
    },
];

/// The model of that name, or the first that knows all the languages spoken here.
pub fn model(id: &str, languages: &[String]) -> &'static Model {
    let suits = |m: &&Model| m.languages.is_empty() || languages.iter().all(|l| m.languages.contains(&l.as_str()));
    MODELS.iter().find(|m| m.id == id).or_else(|| MODELS.iter().find(suits)).unwrap_or(&MODELS[0])
}

#[derive(Default, Serialize, Deserialize)]
struct Question {
    /// How many samples follow, as 32-bit floats.
    count: usize,
    languages: Vec<String>,
}

#[derive(Default, Serialize, Deserialize)]
struct Reply {
    text: String,
    error: Option<String>,
}

pub struct Ears {
    process: Child,
    input: Option<ChildStdin>,
    replies: mpsc::Receiver<Reply>,
    used: Instant,
}

impl Ears {
    /// Begins to load the model and comes back at once: while one is still speaking, it gets ready.
    pub fn start(model: &Path) -> Result<Self> {
        if !model.is_file() {
            bail!("The speech model isn't downloaded yet.");
        }
        let mut command = Command::new(std::env::current_exe()?);
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
        command.arg(ARGUMENT).arg(model).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut process = command.spawn().context("The speech model couldn't be started.")?;
        let output = process.stdout.take().context("no output")?;
        let (found, replies) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                // Libraries sometimes write things of their own.
                if let Ok(reply) = serde_json::from_str(&line)
                    && found.send(reply).is_err()
                {
                    break;
                }
            }
        });
        Ok(Self { input: process.stdin.take(), process, replies, used: Instant::now() })
    }

    /// The words in a recording; empty when nothing was said.
    pub fn hear(&mut self, samples: &[f32], languages: &[String]) -> Result<String> {
        self.used = Instant::now();
        if !sound::has_speech(samples) {
            return Ok(String::new());
        }
        let input = self.input.as_mut().context("The speech model has ended.")?;
        write_question(input, samples, languages).context("The speech model has ended.")?;
        // Longer than any recording needs, the very first start included.
        let reply = self.replies.recv_timeout(Duration::from_secs(60)).map_err(|_| anyhow!("The speech model gave no answer."))?;
        self.used = Instant::now();
        match reply.error {
            Some(error) => Err(anyhow!(error)),
            None => Ok(reply.text),
        }
    }

    pub fn is_idle(&self, after: Duration) -> bool {
        self.used.elapsed() >= after
    }
    pub fn is_alive(&mut self) -> bool {
        matches!(self.process.try_wait(), Ok(None))
    }
}

impl Drop for Ears {
    fn drop(&mut self) {
        // It ends by itself when nothing more can come, and is made to if it's in the middle of something.
        self.input = None;
        for _ in 0..20 {
            if !self.is_alive() {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

fn write_question(to: &mut impl Write, samples: &[f32], languages: &[String]) -> Result<()> {
    let mut bytes = serde_json::to_vec(&Question { count: samples.len(), languages: languages.to_vec() })?;
    bytes.push(b'\n');
    bytes.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    to.write_all(&bytes)?;
    Ok(to.flush()?)
}

/// What the process does: answers questions until there are no more.
pub fn serve(model: &Path, input: impl Read, mut output: impl Write) -> Result<()> {
    cpp::disable_logging();
    #[cfg(windows)]
    without_vulkan();
    let mut input = BufReader::new(input);
    let mut listener = Listener::load(model);
    let mut line = String::new();
    while input.read_line(&mut line)? > 0 {
        let question: Question = serde_json::from_str(&line)?;
        line.clear();
        // Five minutes: more was never recorded.
        if question.count > 300 * RATE {
            bail!("too long");
        }
        let mut bytes = vec![0; question.count * 4];
        input.read_exact(&mut bytes)?;
        let samples: Vec<f32> = bytes.as_chunks().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
        let result = match &mut listener {
            Ok(listener) => listener.hear(&samples, &question.languages),
            Err(error) => Err(anyhow!("The speech model can't be loaded: {error}")),
        };
        let reply = result.map_or_else(|e| Reply { error: Some(e.to_string()), ..Default::default() }, |text| Reply { text, error: None });
        serde_json::to_writer(&mut output, &reply)?;
        output.write_all(b"\n")?;
        output.flush()?;
    }
    Ok(())
}

struct Listener {
    session: cpp::Session,
    languages: Vec<String>,
}

impl Listener {
    fn load(file: &Path) -> Result<Self> {
        let model = cpp::Model::load_with(file, &cpp::ModelOptions { backend: cpp::Backend::Auto, ..Default::default() })?;
        Ok(Self { languages: model.capabilities()?.languages, session: model.session()? })
    }

    fn hear(&mut self, samples: &[f32], languages: &[String]) -> Result<String> {
        let mut text = vec![];
        for piece in sound::pieces(samples) {
            let clip = &samples[piece];
            if sound::has_speech(clip) {
                text.push(self.read(clip, languages)?.trim().to_string());
            }
        }
        Ok(tidy(&text.join(" ")))
    }

    /// In one of the languages that are spoken here, if the user named any.
    fn read(&mut self, clip: &[f32], spoken: &[String]) -> Result<String> {
        let spoken: Vec<&String> = spoken.iter().filter(|l| self.languages.contains(l)).collect();
        if let [only] = spoken[..] {
            return Ok(self.run(clip, Some(only.clone()))?.text);
        }
        let found = self.run(clip, None)?;
        let is_known = spoken.is_empty() || found.language.as_ref().is_none_or(|l| l.is_empty() || spoken.contains(&l));
        if is_known {
            return Ok(found.text);
        }
        // Short Russian phrases are often taken for Ukrainian or Bulgarian: the reading that is surest in a language of theirs.
        let all = spoken.into_iter().cloned().map(|l| self.run(clip, Some(l))).collect::<Result<Vec<_>>>()?;
        Ok(all.into_iter().max_by(|a, b| sureness(a).total_cmp(&sureness(b))).unwrap_or(found).text)
    }

    fn run(&mut self, clip: &[f32], language: Option<String>) -> Result<cpp::Transcript> {
        let run = cpp::RunOptions { language, timestamps: cpp::TimestampKind::None, ..Default::default() };
        self.session.run(clip, &run).or_else(|error| match error {
            // It began to repeat itself. What it had by then is better than nothing.
            cpp::Error::OutputTruncated { partial: Some(found), .. } | cpp::Error::OutputRepetition { partial: Some(found), .. } => {
                Ok(*found)
            }
            other => Err(other.into()),
        })
    }
}

fn sureness(found: &cpp::Transcript) -> f32 {
    let sure: Vec<f32> = found.tokens.iter().map(|t| t.p).filter(|p| p.is_finite() && *p > 0.0).map(f32::ln).collect();
    if sure.is_empty() { f32::MIN } else { sure.iter().sum::<f32>() / sure.len() as f32 }
}

/// Whisper learned from subtitles, and in noise it hears what stands at their end.
fn tidy(text: &str) -> String {
    const MADE_UP: &[&str] = &[
        "продолжение следует",
        "субтитры",
        "спасибо за просмотр",
        "thanks for watching",
        "thank you for watching",
        "subtitles by",
        "редактор субтитров",
    ];
    let text = text.trim();
    let plain = text.to_lowercase();
    let is_made_up =
        plain.chars().count() < 80 && MADE_UP.iter().any(|m| plain.trim_start_matches(|c: char| !c.is_alphanumeric()).starts_with(m));
    // "[music]", "(applause)"
    let is_note = text.starts_with(['[', '(', '*', '♪']) && text.ends_with([']', ')', '*', '♪', '.']);
    if is_made_up || is_note { String::new() } else { text.into() }
}

/// Vulkan comes with the graphics driver. Where there is none, ggml's first call to it would end the program, so it's told
/// to leave it alone and use the processor.
#[cfg(windows)]
fn without_vulkan() {
    use std::ffi::{c_char, c_int, c_void};
    unsafe extern "system" {
        fn LoadLibraryA(name: *const c_char) -> *mut c_void;
    }
    unsafe extern "C" {
        // C keeps its own copy of the environment, which `std::env::set_var` doesn't reach.
        fn _putenv_s(name: *const c_char, value: *const c_char) -> c_int;
    }
    // SAFETY: both are given texts that end in a zero, and this runs once, before ggml reads the variable.
    unsafe {
        if LoadLibraryA(c"vulkan-1.dll".as_ptr()).is_null() {
            _putenv_s(c"GGML_DISABLE_VULKAN".as_ptr(), c"1".as_ptr());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_model_is_reported_and_the_process_goes_on() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut questions = vec![];
        write_question(&mut questions, &[0.1; 100], &["ru".into()]).unwrap();
        write_question(&mut questions, &[], &[]).unwrap();
        let mut output = vec![];
        serve(file.path(), &questions[..], &mut output).unwrap();
        let replies: Vec<Reply> = String::from_utf8(output).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert!(replies.len() == 2 && replies.iter().all(|r| r.error.is_some()));
    }

    #[test]
    fn nonsense_does_not_ask_for_all_the_memory() {
        let question = format!("{{\"count\":{},\"languages\":[]}}\n", usize::MAX / 8);
        assert!(serve(Path::new("none"), question.as_bytes(), vec![]).is_err());
    }

    #[test]
    fn what_whisper_makes_up() {
        for made_up in ["Продолжение следует...", " Субтитры сделал DimaTorzok", "[музыка]", "(applause)", "Thanks for watching!"]
        {
            assert_eq!(tidy(made_up), "", "{made_up}");
        }
        for said in ["Открой Сафари.", "Найди субтитры к фильму"] {
            assert_eq!(tidy(said), said);
        }
    }

    #[test]
    fn which_model() {
        let id = |id: &str, languages: &[&str]| model(id, &languages.iter().map(|l| l.to_string()).collect::<Vec<_>>()).id;
        assert_eq!(
            (id("", &[]), id("", &["ru", "en"]), id("", &["ja", "en"]), id("whisper", &["ru"])),
            ("gigaam", "gigaam", "whisper", "whisper")
        );
    }
}
