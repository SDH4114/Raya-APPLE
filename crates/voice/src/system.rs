//! The voices that come with the system: they cost neither memory nor a download.

use crate::wave;
use raya_core::language::Language;
use std::{
    io::Write,
    process::{Child, Command, Stdio},
};

/// What a voice made of a sentence.
pub enum Spoken {
    /// Samples, and how many a second.
    Sound(Vec<f32>, usize),
    /// This program plays it itself, and can only be ended.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Itself(Child),
}

/// Says a sentence with the best voice the system has for a language. `None` on a computer without one.
pub fn speak(sentence: &str, language: Language) -> Option<Spoken> {
    voice::speak(sentence, language)
}

/// The text goes in as input, never as part of a command.
#[cfg(unix)]
fn give(command: &mut Command, text: &str) -> Option<Child> {
    let mut child = command.stdin(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    child.stdin.take()?.write_all(text.as_bytes()).ok()?;
    Some(child)
}

/// No system has an Azerbaijani voice. A Turkish one is understood, once the letters it doesn't know are written its way.
pub fn for_turkish(text: &str) -> String {
    let letter = |c| match c {
        'ə' => 'e',
        'Ə' => 'E',
        'x' => 'h',
        'X' => 'H',
        'q' => 'g',
        'Q' => 'G',
        other => other,
    };
    text.chars().map(letter).collect()
}

/// The best one the user has for a language. Among the rest are bells and bubbles.
#[cfg(any(target_os = "macos", test))]
fn best(list: &str, language: &str) -> Option<String> {
    #[rustfmt::skip]
    const KNOWN: &[&str] = &[
        "(Premium)", "(Enhanced)", "Samantha", "Milena", "Daniel", "Yuri", "Lesya", "Yelda", "Anna", "Thomas", "Mónica", "Paulina",
        "Luciana", "Joana", "Alice", "Amélie", "Jacques",
    ];
    let voices = list.lines().filter_map(|line| {
        let (name, code) = line.split('#').next()?.trim_end().rsplit_once(' ')?;
        code.starts_with(language).then(|| name.trim().to_string())
    });
    voices.filter_map(|v| Some((KNOWN.iter().position(|k| v.contains(k))?, v))).min().map(|(_, v)| v)
}

#[cfg(target_os = "macos")]
mod voice {
    use super::*;
    use std::sync::{
        OnceLock,
        atomic::{AtomicU32, Ordering::Relaxed},
    };

    pub fn speak(sentence: &str, language: Language) -> Option<Spoken> {
        static VOICES: OnceLock<String> = OnceLock::new();
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let voices = VOICES.get_or_init(|| {
            Command::new("say").args(["-v", "?"]).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
        });
        let (mut voice, mut text) = (best(voices, language.code()), sentence.to_string());
        if voice.is_none() && language == Language::Azerbaijani {
            voice = best(voices, "tr");
            text = for_turkish(sentence);
        }
        // It writes only into files. This one is the user's alone, and gone in a moment.
        let file = std::env::temp_dir().join(format!("raya-{}-{}.wav", std::process::id(), COUNT.fetch_add(1, Relaxed)));
        let mut command = Command::new("say");
        command.args(["--file-format=WAVE", "--data-format=LEI16@22050", "-f", "-", "-o"]).arg(&file);
        if let Some(voice) = voice {
            command.args(["-v", &voice]);
        }
        let is_done = give(command.stdout(Stdio::null()), &text)?.wait().is_ok_and(|s| s.success());
        let bytes = std::fs::read(&file);
        let _ = std::fs::remove_file(&file);
        let (samples, rate) = wave::read(&bytes.ok().filter(|_| is_done)?)?;
        Some(Spoken::Sound(samples, rate))
    }
}

#[cfg(windows)]
mod voice {
    use super::*;
    use std::{io::Read, os::windows::process::CommandExt, process::ChildStdin, process::ChildStdout, sync::Mutex};

    /// Reads a line, and gives the length of a sound file and the file. Kept for the next sentence: it takes a second to start.
    const SCRIPT: &str = "Add-Type -AssemblyName System.Speech; $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; \
        $v = $s.GetInstalledVoices() | Where-Object { $_.Enabled -and $_.VoiceInfo.Culture.TwoLetterISOLanguageName -eq 'CULTURE' } | Select-Object -First 1; \
        if ($v) { $s.SelectVoice($v.VoiceInfo.Name) }; \
        $r = New-Object IO.StreamReader([Console]::OpenStandardInput(), [Text.Encoding]::UTF8); $o = [Console]::OpenStandardOutput(); \
        while ($null -ne ($t = $r.ReadLine())) { $m = New-Object IO.MemoryStream; $s.SetOutputToWaveStream($m); $s.Speak($t); \
        $s.SetOutputToNull(); $b = $m.ToArray(); $o.Write([BitConverter]::GetBytes([int]$b.Length), 0, 4); $o.Write($b, 0, $b.Length); $o.Flush() }";

    struct Speaker(&'static str, Child, ChildStdin, ChildStdout);

    impl Drop for Speaker {
        fn drop(&mut self) {
            let _ = self.1.kill();
            let _ = self.1.wait();
        }
    }

    pub fn speak(sentence: &str, language: Language) -> Option<Spoken> {
        static SPEAKER: Mutex<Option<Speaker>> = Mutex::new(None);
        let is_turkish = language == Language::Azerbaijani;
        let culture = if is_turkish { "tr" } else { language.code() };
        let text = if is_turkish { for_turkish(sentence) } else { sentence.to_string() };
        let mut speaker = SPEAKER.lock().ok()?;
        if speaker.as_ref().is_none_or(|s| s.0 != culture) {
            *speaker = start(culture);
        }
        let sound = speaker.as_mut().and_then(|s| ask(s, &text));
        if sound.is_none() {
            *speaker = None;
        }
        let (samples, rate) = wave::read(&sound?)?;
        Some(Spoken::Sound(samples, rate))
    }

    fn start(culture: &'static str) -> Option<Speaker> {
        let mut command = Command::new("powershell");
        command.args(["-NoProfile", "-NonInteractive", "-Command", &SCRIPT.replace("CULTURE", culture)]).creation_flags(0x0800_0000);
        let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
        let (input, output) = (child.stdin.take()?, child.stdout.take()?);
        Some(Speaker(culture, child, input, output))
    }

    fn ask(speaker: &mut Speaker, text: &str) -> Option<Vec<u8>> {
        writeln!(speaker.2, "{}", text.replace(['\r', '\n'], " ")).and_then(|()| speaker.2.flush()).ok()?;
        let mut length = [0; 4];
        speaker.3.read_exact(&mut length).ok()?;
        let mut bytes = vec![0; u32::from_le_bytes(length) as usize];
        speaker.3.read_exact(&mut bytes).ok()?;
        Some(bytes)
    }
}

#[cfg(target_os = "linux")]
mod voice {
    use super::*;
    use std::io::Read;

    pub fn speak(sentence: &str, language: Language) -> Option<Spoken> {
        // eSpeak, behind both of them, knows Azerbaijani.
        let language = language.code();
        let has = |program: &&str| std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|f| f.join(program).is_file()));
        if let Some(program) = ["espeak-ng", "espeak"].iter().find(|p| has(p)) {
            let mut command = Command::new(program);
            let mut child = give(command.args(["-v", language, "--stdin", "--stdout"]).stdout(Stdio::piped()), sentence)?;
            let mut bytes = vec![];
            child.stdout.take()?.read_to_end(&mut bytes).ok()?;
            let _ = child.wait();
            let (samples, rate) = wave::read(&bytes)?;
            return Some(Spoken::Sound(samples, rate));
        }
        let mut command = Command::new("spd-say");
        give(command.args(["--pipe-mode", "--wait", "--language", language]).stdout(Stdio::null()), sentence).map(Spoken::Itself)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_voice_for_each_language() {
        let list = "Bells               en_US    # Hello!\nEddy (English (US)) en_US    # Hello!\nSamantha (English (US)) en_US # Hello!\nMilena (Russian (Russia)) ru_RU    # Привет\nMilena (Enhanced) ru_RU # Привет";
        assert_eq!(best(list, "en").as_deref(), Some("Samantha (English (US))"));
        assert_eq!(best(list, "ru").as_deref(), Some("Milena (Enhanced)"));
        assert_eq!(best(list, "az"), None);
        assert_eq!(for_turkish("Xəbər qısa oldu"), "Heber gısa oldu");
    }
}
