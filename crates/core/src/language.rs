//! The languages Raya's window and her own words come in. Russian stands next to the English in the code; all others are in
//! `languages/`, one file each. A new one is a file there and a line in `Language`.

use serde::Deserialize;
use std::{collections::HashMap, sync::OnceLock};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    English,
    Russian,
    Ukrainian,
    Azerbaijani,
    Turkish,
    German,
    French,
    Spanish,
    Portuguese,
    Italian,
}

/// One of the files.
#[derive(Default, Deserialize)]
pub struct Book {
    /// The English, and what it is in this language. `{}` stands for something that is put in.
    pub texts: HashMap<String, String>,
    /// What people say, under the English words for the same thing.
    pub says: HashMap<String, Vec<String>>,
    /// Words that times are made of, under the English ones.
    pub times: HashMap<String, Vec<String>>,
    /// With one of these it's more than the name of an app or a button: "open youtube and play something".
    pub more: Vec<String>,
}

impl Language {
    pub const ALL: [Self; 10] = [
        Self::English,
        Self::Russian,
        Self::Ukrainian,
        Self::Azerbaijani,
        Self::Turkish,
        Self::German,
        Self::French,
        Self::Spanish,
        Self::Portuguese,
        Self::Italian,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Russian => "ru",
            Self::Ukrainian => "uk",
            Self::Azerbaijani => "az",
            Self::Turkish => "tr",
            Self::German => "de",
            Self::French => "fr",
            Self::Spanish => "es",
            Self::Portuguese => "pt",
            Self::Italian => "it",
        }
    }

    /// As its speakers call it: whoever looks for it may understand nothing else.
    pub fn name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Russian => "Русский",
            Self::Ukrainian => "Українська",
            Self::Azerbaijani => "Azərbaycanca",
            Self::Turkish => "Türkçe",
            Self::German => "Deutsch",
            Self::French => "Français",
            Self::Spanish => "Español",
            Self::Portuguese => "Português",
            Self::Italian => "Italiano",
        }
    }

    /// From `de`, `de-AT` or `de_AT.UTF-8`.
    pub fn from_code(code: &str) -> Option<Self> {
        let code = code.split(['-', '_', '.']).next()?.to_lowercase();
        Self::ALL.into_iter().find(|l| l.code() == code)
    }

    /// The one to answer in: that of what was said, as far as its letters tell, and otherwise the window's.
    pub fn of(said: &str, own: Self) -> Self {
        let has = |letters: &str| said.to_lowercase().chars().any(|c| letters.contains(c));
        let is_cyrillic = matches!(own, Self::Russian | Self::Ukrainian);
        if has("іїєґ") {
            Self::Ukrainian
        } else if has("ыэёъ") {
            Self::Russian
        } else if said.chars().any(|c| matches!(c, 'а'..='я' | 'А'..='Я')) {
            if is_cyrillic { own } else { Self::Russian }
        } else if is_cyrillic && said.chars().any(char::is_alphabetic) {
            Self::English
        } else {
            own
        }
    }

    /// What is written in the file; nothing for the two that are in the code.
    pub fn book(self) -> &'static Book {
        static BOOKS: OnceLock<[OnceLock<Book>; Language::ALL.len()]> = OnceLock::new();
        let text = match self {
            Self::English | Self::Russian => "{\"texts\":{},\"says\":{},\"times\":{},\"more\":[]}",
            Self::Ukrainian => include_str!("languages/uk.json"),
            Self::Azerbaijani => include_str!("languages/az.json"),
            Self::Turkish => include_str!("languages/tr.json"),
            Self::German => include_str!("languages/de.json"),
            Self::French => include_str!("languages/fr.json"),
            Self::Spanish => include_str!("languages/es.json"),
            Self::Portuguese => include_str!("languages/pt.json"),
            Self::Italian => include_str!("languages/it.json"),
        };
        // A file that can't be read is found by the tests. English is better than nothing.
        BOOKS.get_or_init(Default::default)[self as usize].get_or_init(|| serde_json::from_str(text).unwrap_or_default())
    }

    pub fn say<'a>(self, russian: &'a str, english: &'a str) -> &'a str {
        match self {
            Self::English => english,
            Self::Russian => russian,
            _ => self.book().texts.get(english).map_or(english, String::as_str),
        }
    }

    /// The English for a whole phrase: "open rechner" for "öffne den rechner".
    pub fn in_english(self, text: &str) -> Option<String> {
        // These are answers. "Send it" is both a yes and a command.
        let commands = self.book().says.iter().filter(|(english, _)| !["yes", "no", "enough", "wrong"].contains(&english.as_str()));
        let fits = commands.flat_map(|(english, phrases)| phrases.iter().map(move |p| (p, english)));
        let fits = fits.filter_map(|(phrase, english)| {
            let (before, after) = phrase.split_once("{}").unwrap_or((phrase, ""));
            let what = text.strip_prefix(before)?.strip_suffix(after)?.trim();
            (phrase.contains("{}") != what.is_empty()).then_some((phrase.len(), english, what))
        });
        // The longest one says the most: "remind me to {}" before "remind me {}".
        let (_, english, mut what) = fits.max()?;
        if ["open {}", "close {}", "click {}", "play {} on youtube", "find {} on youtube"].contains(&english.as_str()) {
            if what.split(' ').any(|word| self.book().more.iter().any(|m| m == word)) {
                return None;
            }
            what = without_ending(self, what);
        }
        Some(english.replace("{}", what))
    }

    /// Whether this is one of the ways to say something, such as "yes".
    pub fn is(self, english: &str, text: &str) -> bool {
        self.book().says.get(english).is_some_and(|all| all.iter().any(|p| p == text))
    }

    /// The words, with those that times are made of in English. Next to each is what was there before.
    pub fn times<'a>(self, words: &[&'a str]) -> Vec<(String, Vec<&'a str>)> {
        let mut all: Vec<(String, Vec<&str>)> = vec![];
        let mut at = 0;
        while at < words.len() {
            let known = (1..=3.min(words.len() - at)).rev().find_map(|many| {
                let phrase = words[at..at + many].join(" ");
                let (english, _) = self.book().times.iter().find(|(_, own)| own.contains(&phrase))?;
                Some((english.clone(), many))
            });
            let (word, many) = known.unwrap_or_else(|| {
                let (word, is_at) = clock(self, words[at]);
                if is_at {
                    // "Saat 7'de" says it twice.
                    let hour = all.pop_if(|(before, _)| before == "hour").map(|(_, own)| own);
                    all.push(("at".into(), hour.unwrap_or_default()));
                }
                (word, 1)
            });
            all.push((word, words[at..at + many].to_vec()));
            at += many;
        }
        all
    }
}

/// "YouTube'u aç", "YouTube-u aç": Turkish and Azerbaijani put endings on names, and set them apart.
fn without_ending(language: Language, name: &str) -> &str {
    if !matches!(language, Language::Turkish | Language::Azerbaijani) {
        return name;
    }
    let start = name.rfind(' ').map_or(0, |at| at + 1);
    match name[start..].rfind(['\'', '-']) {
        Some(cut) if cut > 0 && name[start + cut..].chars().count() <= 5 => &name[..start + cut],
        _ => name,
    }
}

/// "19h30" as "19:30". In Turkish and Azerbaijani the word for "at" is an ending: "7'de", "7-də".
fn clock(language: Language, word: &str) -> (String, bool) {
    let digits = word.chars().take_while(|c| c.is_ascii_digit() || *c == ':').count();
    let (time, rest) = word.split_at(digits);
    let is_apart = matches!(language, Language::Turkish | Language::Azerbaijani);
    match rest.strip_prefix('h') {
        _ if time.is_empty() => (word.into(), false),
        Some("") => (format!("{time}:00"), false),
        Some(minutes) if minutes.len() == 2 && minutes.bytes().all(|b| b.is_ascii_digit()) => (format!("{time}:{minutes}"), false),
        _ if is_apart && ["da", "de", "ta", "te", "də"].contains(&rest.trim_start_matches(['\'', '-'])) => (time.into(), true),
        _ => (word.into(), false),
    }
}

/// Puts what belongs there in place of each `{}`.
pub fn fill(text: &str, with: &[&str]) -> String {
    let mut pieces = text.split("{}");
    let mut result = pieces.next().unwrap_or_default().to_string();
    for (n, piece) in pieces.enumerate() {
        result.push_str(with.get(n).copied().unwrap_or_default());
        result.push_str(piece);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::words::plain;

    #[test]
    fn the_language_to_answer_in() {
        use Language::*;
        for (said, own, is) in [
            ("открой ютуб", English, Russian),
            ("открой ютуб", Ukrainian, Ukrainian),
            ("открой ещё вкладку", Ukrainian, Russian),
            ("відкрий ютуб", Russian, Ukrainian),
            ("open youtube", Russian, English),
            ("öffne youtube", German, German),
            ("youtube", Turkish, Turkish),
            ("19:30", Russian, Russian),
        ] {
            assert_eq!(Language::of(said, own), is, "{said}");
        }
        assert_eq!((Language::from_code("pt-BR"), Language::from_code("DE_at.UTF-8")), (Some(Portuguese), Some(German)));
        assert_eq!((Language::from_code("ja"), Language::from_code("")), (None, None));
    }

    #[test]
    fn every_file_can_be_read_and_says_the_same_things() {
        let of = |l: Language| {
            let mut all: Vec<_> = l.book().says.keys().chain(l.book().times.keys()).cloned().collect();
            all.sort();
            all
        };
        let first = of(Language::German);
        assert!(first.len() > 40, "{first:?}");
        for language in Language::ALL.into_iter().skip(2) {
            assert_eq!(of(language), first, "{language:?}");
            for phrase in language.book().says.values().chain(language.book().times.values()).flatten() {
                let bare = phrase.replace("{}", "x");
                // As it is compared, or it would never be found.
                assert_eq!(plain(&bare), bare, "{language:?}");
            }
        }
    }

    #[test]
    fn a_yes_is_never_a_no() {
        for language in Language::ALL {
            let says = &language.book().says;
            for yes in says.get("yes").into_iter().flatten() {
                assert!(["no", "stop", "enough"].iter().all(|n| !language.is(n, yes)), "{language:?}: {yes}");
                assert_ne!(crate::wake::yes_or_no(yes, Language::English), Some(false), "{language:?}: {yes}");
            }
            for no in says.get("no").into_iter().flatten() {
                assert_ne!(crate::wake::yes_or_no(no, Language::English), Some(true), "{language:?}: {no}");
            }
        }
    }

    #[test]
    fn what_is_put_in() {
        assert_eq!(fill("{} at {}", &["12.06", "19:30"]), "12.06 at 19:30");
        // What is put in may look like a place itself.
        assert_eq!(fill("click “{}”, {}", &["{}", "b"]), "click “{}”, b");
    }
}
