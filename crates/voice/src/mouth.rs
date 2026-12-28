//! Speaking, with the voices that come with the system: they cost neither memory nor a download.

use std::{
    io::Write,
    process::{Child, Command, Stdio},
};

#[derive(Default)]
pub struct Mouth(Option<Child>);

impl Mouth {
    /// Begins to speak, instead of whatever was being said. Does nothing on a computer without a voice.
    pub fn say(&mut self, text: &str) {
        self.stop();
        let text = speakable(text);
        if text.is_empty() {
            return;
        }
        self.0 = command(raya_core::instant::is_russian(&text)).and_then(|mut command| {
            #[cfg(windows)]
            std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
            command.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok()
        });
        // The text goes in as input, never as part of a command.
        if let Some(mut input) = self.0.as_mut().and_then(|c| c.stdin.take()) {
            let _ = input.write_all(text.as_bytes());
        }
    }

    pub fn stop(&mut self) {
        let Some(mut speaking) = self.0.take() else { return };
        if matches!(speaking.try_wait(), Ok(None)) {
            let _ = speaking.kill();
            #[cfg(target_os = "linux")]
            let _ = Command::new("spd-say").arg("-S").stderr(Stdio::null()).status();
        }
        let _ = speaking.wait();
    }

    pub fn is_speaking(&mut self) -> bool {
        self.0.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None)))
    }
}

impl Drop for Mouth {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(target_os = "macos")]
fn command(is_russian: bool) -> Option<Command> {
    use std::sync::OnceLock;
    static VOICES: OnceLock<[Option<String>; 2]> = OnceLock::new();
    let voices = VOICES.get_or_init(|| {
        let list = Command::new("say").args(["-v", "?"]).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
        [voice(&list, "en"), voice(&list, "ru")]
    });
    let mut command = Command::new("say");
    if let Some(voice) = &voices[usize::from(is_russian)] {
        command.args(["-v", voice]);
    }
    command.args(["-f", "-"]);
    Some(command)
}

/// The best one the user has for a language. Among the rest are bells and bubbles.
#[cfg(any(target_os = "macos", test))]
fn voice(list: &str, language: &str) -> Option<String> {
    const KNOWN: &[&str] = &["(Premium)", "(Enhanced)", "Samantha", "Milena", "Daniel", "Yuri"];
    let voices = list.lines().filter_map(|line| {
        let (name, code) = line.split('#').next()?.trim_end().rsplit_once(' ')?;
        code.starts_with(language).then(|| name.trim().to_string())
    });
    voices.filter_map(|v| Some((KNOWN.iter().position(|k| v.contains(k))?, v))).min().map(|(_, v)| v)
}

#[cfg(windows)]
fn command(is_russian: bool) -> Option<Command> {
    let culture = if is_russian { "ru" } else { "en" };
    let script = format!(
        "Add-Type -AssemblyName System.Speech; $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; \
         $v = $s.GetInstalledVoices() | Where-Object {{ $_.Enabled -and $_.VoiceInfo.Culture.TwoLetterISOLanguageName -eq '{culture}' }} | Select-Object -First 1; \
         if ($v) {{ $s.SelectVoice($v.VoiceInfo.Name) }}; \
         $r = New-Object IO.StreamReader([Console]::OpenStandardInput(), [Text.Encoding]::UTF8); $s.Speak($r.ReadToEnd())"
    );
    let mut command = Command::new("powershell");
    command.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
    Some(command)
}

#[cfg(target_os = "linux")]
fn command(is_russian: bool) -> Option<Command> {
    let language = if is_russian { "ru" } else { "en" };
    let has = |program: &str| std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|f| f.join(program).is_file()));
    if has("spd-say") {
        let mut command = Command::new("spd-say");
        command.args(["--pipe-mode", "--wait", "--language", language]);
        return Some(command);
    }
    let program = ["espeak-ng", "espeak"].into_iter().find(|p| has(p))?;
    let mut command = Command::new(program);
    command.args(["-v", language, "--stdin"]);
    Some(command)
}

/// What sounds right aloud: no marks, no addresses, and only the beginning of something long, which is on the screen anyway.
fn speakable(text: &str) -> String {
    let words = text.split_whitespace().filter(|w| !w.contains("://") && !w.starts_with("```"));
    let text = words.map(|w| w.replace(['*', '`', '#', '_', '|', '•'], "")).filter(|w| !w.is_empty() && w != "-").collect::<Vec<_>>().join(" ");
    for (at, letter) in text.char_indices() {
        let is_end = matches!(letter, '.' | '!' | '?' | '…') && text[at + letter.len_utf8()..].chars().next().is_none_or(char::is_whitespace);
        if is_end && at > 400 {
            return text[..at + letter.len_utf8()].into();
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_sounds_right() {
        assert_eq!(speakable("**Готово.** Вот `файл`:\n- https://example.com/a\n- да"), "Готово. Вот файл: да");
        assert_eq!(speakable("# \n```"), "");
        let long = "Одно предложение номер 1.5. ".repeat(50);
        let short = speakable(&long);
        assert!(short.ends_with("1.5.") && short.len() < 600, "{short}");
    }

    #[test]
    fn a_voice_for_each_language() {
        let list = "Bells               en_US    # Hello!\nEddy (English (US)) en_US    # Hello!\nSamantha (English (US)) en_US # Hello!\nMilena (Russian (Russia)) ru_RU    # Привет\nMilena (Enhanced) ru_RU # Привет";
        assert_eq!(voice(list, "en").as_deref(), Some("Samantha (English (US))"));
        assert_eq!(voice(list, "ru").as_deref(), Some("Milena (Enhanced)"));
        assert_eq!(voice(list, "az"), None);
    }
}
