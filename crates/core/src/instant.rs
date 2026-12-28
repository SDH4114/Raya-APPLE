//! Requests that need no model. Only a phrase that matches as a whole counts: anything more is for a model to understand.

use crate::{
    language::Language,
    when,
    words::{as_written, number, request},
};
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Action {
    Open {
        what: String,
    },
    Close {
        what: String,
    },
    Volume {
        change: Change,
    },
    Media {
        key: MediaKey,
    },
    /// A key or several, in the window in use.
    Press {
        keys: String,
    },
    Scroll {
        is_down: bool,
    },
    /// Something in the window, by what's written on it.
    Click {
        what: String,
    },
    /// Into whatever has the cursor.
    Type {
        text: String,
    },
    /// What has been written there.
    Send,
    Lock,
    Time,
    Date,
    Battery,
    Remind {
        text: String,
        at: DateTime<Local>,
    },
    Reminders,
    Remember {
        text: String,
    },
    Memories,
    Search {
        query: String,
    },
    /// On YouTube. Without `what`: just the site. `plays`: the first one found, at once.
    Watch {
        what: String,
        plays: bool,
    },
    Undo,
    Stop,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Change {
    To(u8),
    By(i8),
    Mute,
    Unmute,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKey {
    PlayPause,
    Next,
    Previous,
}

/// How much louder or quieter one "louder" is.
const NOTCH: i8 = 12;

/// Russian and English are always understood, but the language of the window comes first.
pub fn find(said: &str, now: DateTime<Local>, language: Language) -> Option<Action> {
    let text = request(said);
    let own = language.in_english(&text).and_then(|english| in_words(said, &english, now, language));
    own.or_else(|| in_words(said, &text, now, language))
}

fn in_words(said: &str, text: &str, now: DateTime<Local>, language: Language) -> Option<Action> {
    fixed(text)
        .or_else(|| window(said, text))
        .or_else(|| volume(text))
        .or_else(|| remind(said, text, now, language))
        .or_else(|| watch(said, text))
        .or_else(|| with_object(said, text))
}

fn fixed(text: &str) -> Option<Action> {
    use Action::*;
    Some(match text {
        "стоп" | "хватит" | "остановись" | "отмена" | "замолчи" | "stop" | "cancel" | "shut up" | "be quiet" => {
            Stop
        }
        "верни как было"
        | "верни все как было"
        | "верни обратно"
        | "отмени"
        | "отмени это"
        | "отмени последнее"
        | "верни назад"
        | "undo"
        | "undo that"
        | "undo it"
        | "put it back"
        | "take it back" => Undo,
        "сколько времени" | "который час" | "время" | "сколько сейчас времени" | "what time is it" | "what's the time" | "time" => {
            Time
        }
        "какое сегодня число"
        | "какой сегодня день"
        | "какая сегодня дата"
        | "какое число"
        | "дата"
        | "what day is it"
        | "what's the date"
        | "what is the date"
        | "what's today's date"
        | "date" => Date,
        "сколько заряда"
        | "какой заряд"
        | "заряд"
        | "батарея"
        | "сколько батареи"
        | "заряд батареи"
        | "battery"
        | "battery level"
        | "how much battery is left"
        | "how much battery do i have" => Battery,
        "заблокируй экран"
        | "заблокируй компьютер"
        | "заблокируй"
        | "lock"
        | "lock the screen"
        | "lock screen"
        | "lock the computer"
        | "lock my computer" => Lock,
        "пауза"
        | "поставь на паузу"
        | "останови музыку"
        | "выключи музыку"
        | "продолжи"
        | "продолжи музыку"
        | "включи музыку"
        | "играй"
        | "pause"
        | "play"
        | "resume"
        | "pause the music"
        | "pause music"
        | "play music"
        | "resume the music"
        | "stop the music" => Media { key: MediaKey::PlayPause },
        "следующий трек"
        | "следующая песня"
        | "следующую песню"
        | "дальше"
        | "переключи песню"
        | "переключи трек"
        | "next"
        | "next song"
        | "next track"
        | "skip"
        | "skip this song" => Media { key: MediaKey::Next },
        "предыдущий трек" | "предыдущая песня" | "предыдущую песню" | "прошлая песня" | "previous" | "previous song" | "previous track" => {
            Media { key: MediaKey::Previous }
        }
        "какие напоминания"
        | "мои напоминания"
        | "напоминания"
        | "покажи напоминания"
        | "my reminders"
        | "reminders"
        | "show my reminders"
        | "what are my reminders" => Reminders,
        "что ты помнишь" | "что ты обо мне знаешь" | "что ты запомнила" | "what do you remember" | "what do you know about me" => {
            Memories
        }
        _ => return None,
    })
}

/// What to say, and the keys for it on a Mac and elsewhere.
const KEYS: &[(&[&str], &str, &str)] = &[
    (&["новая вкладка", "открой новую вкладку", "new tab", "open a new tab"], "cmd+t", "ctrl+t"),
    (&["закрой вкладку", "закрой эту вкладку", "close tab", "close the tab", "close this tab"], "cmd+w", "ctrl+w"),
    (&["верни вкладку", "верни закрытую вкладку", "reopen the tab", "reopen tab"], "cmd+shift+t", "ctrl+shift+t"),
    (&["следующая вкладка", "next tab"], "ctrl+tab", "ctrl+tab"),
    (&["предыдущая вкладка", "previous tab"], "ctrl+shift+tab", "ctrl+shift+tab"),
    (&["назад", "вернись назад", "back", "go back"], "cmd+[", "alt+left"),
    (&["вперед", "go forward"], "cmd+]", "alt+right"),
    (&["обнови", "обнови страницу", "перезагрузи страницу", "refresh", "reload", "refresh the page", "reload the page"], "cmd+r", "ctrl+r"),
    (&["на весь экран", "полный экран", "разверни на весь экран", "full screen"], "ctrl+cmd+f", "f11"),
    (&["скопируй", "copy"], "cmd+c", "ctrl+c"),
    (&["вставь", "paste"], "cmd+v", "ctrl+v"),
    (&["выдели все", "select all"], "cmd+a", "ctrl+a"),
    (&["сохрани", "save"], "cmd+s", "ctrl+s"),
    (&["в самое начало", "в самый верх", "to the top", "scroll to the top"], "cmd+up", "ctrl+home"),
    (&["в самый конец", "в самый низ", "to the bottom", "scroll to the bottom"], "cmd+down", "ctrl+end"),
    (&["нажми энтер", "нажми enter", "нажми ввод", "press enter"], "enter", "enter"),
    (&["нажми эскейп", "нажми escape", "нажми esc", "press escape", "press esc"], "escape", "escape"),
    (&["нажми пробел", "press space"], "space", "space"),
    (&["нажми таб", "нажми tab", "press tab"], "tab", "tab"),
];

/// What one says about the window in front of one, with one's hands full.
fn window(said: &str, text: &str) -> Option<Action> {
    if let Some((_, mac, other)) = KEYS.iter().find(|(phrases, ..)| phrases.contains(&text)) {
        return Some(Action::Press { keys: if cfg!(target_os = "macos") { mac } else { other }.to_string() });
    }
    match text {
        "вниз" | "ниже" | "прокрути вниз" | "листай вниз" | "пролистай вниз" | "листай" | "прокрути" | "scroll" | "scroll down" =>
        {
            return Some(Action::Scroll { is_down: true });
        }
        "вверх" | "выше" | "прокрути вверх" | "листай вверх" | "пролистай вверх" | "scroll up" =>
        {
            return Some(Action::Scroll { is_down: false });
        }
        "отправь" | "отправляй" | "отправь сообщение" | "send" | "send it" | "send the message" => {
            return Some(Action::Send);
        }
        _ => (),
    }
    let after = |starts: &[&str]| starts.iter().find_map(|s| text.strip_prefix(s));
    if let Some(written) = after(&["напечатай ", "впечатай ", "type "]) {
        return Some(Action::Type { text: ending(said, written) });
    }
    let what = after(&["нажми ", "кликни ", "выбери ", "click ", "press ", "choose "])?;
    let what = after_any(what, &["на ", "по ", "on "]);
    let what = after_any(what, &["кнопку ", "ссылку ", "пункт ", "вкладку ", "the button ", "the link ", "the ", "button "]);
    // Longer is a description, and a second verb another thing to do.
    let is_more = what.split(' ').any(|w| ["открой", "напиши", "потом", "затем", "open", "write", "then", "type"].contains(&w));
    (!what.is_empty() && what.split(' ').count() <= 5 && !is_more).then(|| Action::Click { what: what.into() })
}

fn after_any<'a>(text: &'a str, starts: &[&str]) -> &'a str {
    starts.iter().find_map(|s| text.strip_prefix(s)).unwrap_or(text)
}

/// The end of what was said, as it was said: with its capitals and commas.
fn ending(said: &str, plain_end: &str) -> String {
    let words: Vec<&str> = said.split_whitespace().collect();
    let many = plain_end.split(' ').count();
    // Counted from the end, without what is only a sign.
    let start = words.iter().enumerate().rev().filter(|(_, w)| !crate::words::plain(w).is_empty()).nth(many.saturating_sub(1));
    let written = start.map(|(at, _)| words[at..].join(" "));
    // "Please" at the end is said to Raya.
    written.filter(|w| crate::words::plain(w) == plain_end).unwrap_or_else(|| as_written(said, plain_end))
}

fn volume(text: &str) -> Option<Action> {
    let change = match text {
        "громче"
        | "сделай громче"
        | "погромче"
        | "сделай погромче"
        | "прибавь звук"
        | "прибавь"
        | "volume up"
        | "louder"
        | "turn it up"
        | "turn the volume up"
        | "turn up the volume" => Change::By(NOTCH),
        "тише"
        | "сделай тише"
        | "потише"
        | "сделай потише"
        | "убавь звук"
        | "убавь"
        | "volume down"
        | "quieter"
        | "turn it down"
        | "turn the volume down"
        | "turn down the volume" => Change::By(-NOTCH),
        "выключи звук" | "отключи звук" | "убери звук" | "без звука" | "mute" | "mute the sound" | "turn off the sound" | "sound off" => {
            Change::Mute
        }
        "включи звук" | "верни звук" | "unmute" | "turn on the sound" | "sound on" => Change::Unmute,
        "громкость на максимум" | "звук на максимум" | "максимальная громкость" | "max volume" | "full volume" => {
            Change::To(100)
        }
        _ => {
            let words: Vec<&str> = text.split(' ').collect();
            let start = words.iter().position(|w| matches!(*w, "громкость" | "звук" | "volume"))?;
            let is_opening = words[..start].iter().all(|w| matches!(*w, "сделай" | "поставь" | "установи" | "set" | "the" | "turn"));
            let rest: Vec<&str> = words[start + 1..].iter().copied().filter(|w| !matches!(*w, "на" | "to" | "at")).collect();
            let (level, taken) = number(&rest)?;
            let is_whole = matches!(rest[taken..], [] | ["%" | "процент" | "процента" | "процентов" | "percent"]);
            if !is_opening || !is_whole || level > 100 {
                return None;
            }
            Change::To(level as u8)
        }
    };
    Some(Action::Volume { change })
}

fn remind(said: &str, text: &str, now: DateTime<Local>, language: Language) -> Option<Action> {
    for timer in ["поставь таймер на ", "заведи таймер на ", "засеки ", "таймер на ", "таймер ", "set a timer for ", "timer for ", "timer "]
    {
        let Some(rest) = text.strip_prefix(timer) else { continue };
        let all = language.times(&rest.split(' ').collect::<Vec<_>>());
        let words: Vec<&str> = all.iter().map(|(w, _)| w.as_str()).collect();
        let (length, taken) = when::length(&words)?;
        let name = language.say("Время вышло", "Time is up");
        return (taken == words.len()).then(|| Some(Action::Remind { text: name.into(), at: now.checked_add_signed(length)? }))?;
    }
    let rest = ["напомни мне ", "напомни ", "поставь напоминание ", "remind me to ", "remind me ", "set a reminder to ", "set a reminder "]
        .iter()
        .find_map(|p| text.strip_prefix(p))?;
    let all = language.times(&rest.split(' ').collect::<Vec<_>>());
    let words: Vec<&str> = all.iter().map(|(w, _)| w.as_str()).collect();
    let (at, named) = when::find(&words, now)?;
    // The time stands before or after what to do, not in the middle of it.
    let what = match (&all[..named.start], &all[named.end..]) {
        (before, []) => before,
        ([], after) => after,
        _ => return None,
    };
    let what = what.split_first().filter(|((w, _), _)| ["to", "что", "about"].contains(&w.as_str())).map_or(what, |(_, rest)| rest);
    // A second time, or a piece of one, means the first was understood by half. A model reads it better.
    const PIECES: &[&str] = &["am", "pm", "and a half", "and a quarter", "tonight"];
    let is_half = what.iter().any(|(w, own)| PIECES.contains(&w.as_str()) && own.join(" ") != *w);
    let left: Vec<&str> = what.iter().map(|(w, _)| w.as_str()).collect();
    if what.is_empty() || is_half || when::find(&left, now).is_some() {
        return None;
    }
    let what: Vec<&str> = what.iter().flat_map(|(_, own)| own.iter().copied()).collect();
    let text = as_written(said, &what.join(" "));
    let text = if language == Language::French { text.strip_prefix("d'").unwrap_or(&text) } else { &text };
    Some(Action::Remind { text: capital(text), at })
}

/// "Play some jazz on YouTube", "найди на ютубе рецепт плова и включи".
fn watch(said: &str, text: &str) -> Option<Action> {
    const PLAY: &[&str] = &["включи ", "поставь ", "запусти ", "play ", "put on ", "watch "];
    const FIND: &[&str] = &["найди ", "поищи ", "покажи ", "find ", "show me ", "search for "];
    const ON: &[&str] = &["на ютубе", "на ютуб", "на ютюбе", "в ютубе", "на youtube", "в youtube", "on youtube"];
    const AND_PLAY: &[&str] = &[" и включи", " и поставь", " и запусти", " and play", " and play it", " and play one"];
    const ANY: &[&str] = &[
        "видео",
        "ролик",
        "видос",
        "какое-нибудь видео",
        "какой-нибудь ролик",
        "что-нибудь",
        "a video",
        "video",
        "some video",
        "something",
    ];
    // What the page itself has, one's own things, and a second thing to do are for a model.
    const MORE: &[&str] = &[
        "лайк",
        "дизлайк",
        "субтитры",
        "звук",
        "паузу",
        "экран",
        "режим",
        "тему",
        "скорость",
        "качество",
        "следующее",
        "предыдущее",
        "первое",
        "последнее",
        "это",
        "мой",
        "мою",
        "мое",
        "мои",
        "сделай",
        "открой",
        "напиши",
        "включи",
        "поставь",
        "выключи",
        "закрой",
        "потом",
        "затем",
        "like",
        "subtitles",
        "captions",
        "sound",
        "screen",
        "mode",
        "speed",
        "quality",
        "next",
        "previous",
        "last",
        "this",
        "my",
        "then",
        "open",
        "turn",
        "write",
        "close",
    ];
    let (rest, plays) = [(PLAY, true), (FIND, false)].iter().find_map(|(starts, plays)| {
        let rest = starts.iter().find_map(|s| text.strip_prefix(s))?;
        Some((rest, *plays))
    })?;
    let (rest, plays) = AND_PLAY.iter().find_map(|end| rest.strip_suffix(end)).map_or((rest, plays), |rest| (rest, true));
    let before = ON.iter().find_map(|on| rest.strip_suffix(on)?.strip_suffix(' '));
    let what = before.or_else(|| ON.iter().find_map(|on| rest.strip_prefix(on)?.strip_prefix(' ')))?;
    if what.split(' ').any(|w| MORE.contains(&w)) {
        return None;
    }
    let what = if ANY.contains(&what) { String::new() } else { as_written(said, what) };
    Some(Action::Watch { what, plays })
}

fn with_object(said: &str, text: &str) -> Option<Action> {
    let after = |starts: &[&str]| starts.iter().find_map(|s| text.strip_prefix(s)).map(str::to_string);
    if let Some(what) = after(&["запомни что ", "запомни ", "remember that ", "remember "]) {
        return Some(Action::Remember { text: capital(&as_written(said, &what)) });
    }
    if let Some(query) =
        after(&["загугли ", "погугли ", "найди в интернете ", "найди в гугле ", "google ", "search the web for ", "search for "])
    {
        return Some(Action::Search { query: as_written(said, &query) });
    }
    let named = |what: String| {
        let what =
            ["приложение ", "программу ", "сайт ", "the ", "app "].iter().find_map(|a| what.strip_prefix(a)).unwrap_or(&what).to_string();
        let words: Vec<&str> = what.split(' ').collect();
        // "Open YouTube and play something", "open the last file I had": not a name.
        let is_more = words.iter().any(|w| {
            matches!(
                *w,
                "и" | "а"
                    | "потом"
                    | "затем"
                    | "чтобы"
                    | "в"
                    | "на"
                    | "где"
                    | "мой"
                    | "мою"
                    | "последний"
                    | "файл"
                    | "папку"
                    | "вкладку"
                    | "окно"
                    | "and"
                    | "then"
                    | "to"
                    | "in"
                    | "on"
                    | "my"
                    | "where"
                    | "last"
                    | "file"
                    | "folder"
                    | "tab"
                    | "window"
                    | "it"
                    | "this"
                    | "это"
                    | "его"
            )
        });
        (words.len() <= 3 && !is_more).then_some(what)
    };
    if let Some(what) = after(&["открой ", "запусти ", "включи ", "open ", "launch ", "start "]) {
        // Lights and Bluetooth are switched on too.
        let is_open = !text.starts_with("включи ") || crate::names::site(&what).is_some() || crate::names::alias(&what).is_some();
        return named(what).filter(|_| is_open).map(|what| Action::Open { what });
    }
    after(&["закрой ", "close ", "quit "]).and_then(named).map(|what| Action::Close { what })
}

fn capital(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map(|c| c.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn noon() -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 6, 10, 12, 0, 0).unwrap()
    }
    fn at(hour: u32, minute: u32) -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 6, 10, hour, minute, 0).unwrap()
    }
    fn is(said: &str, action: Action) {
        assert_eq!(find(said, noon(), Language::of(said, Language::English)), Some(action), "{said}");
    }
    fn is_for_a_model(said: &str) {
        assert_eq!(find(said, noon(), Language::of(said, Language::English)), None, "{said}");
    }

    #[test]
    fn sound() {
        is("Рая, сделай громче!", Action::Volume { change: Change::By(12) });
        is("громкость 40", Action::Volume { change: Change::To(40) });
        is("Поставь громкость на сорок пять процентов", Action::Volume { change: Change::To(45) });
        is("set the volume to 30%", Action::Volume { change: Change::To(30) });
        is("mute", Action::Volume { change: Change::Mute });
        is("next song please", Action::Media { key: MediaKey::Next });
        is_for_a_model("громкость 400");
        is_for_a_model("volume 40 and open spotify");
    }

    #[test]
    fn apps() {
        is("Открой Телеграм", Action::Open { what: "телеграм".into() });
        is("Hey Raya, open the Visual Studio Code", Action::Open { what: "visual studio code".into() });
        is("включи ютуб", Action::Open { what: "ютуб".into() });
        is("закрой сафари пожалуйста", Action::Close { what: "сафари".into() });
        is_for_a_model("открой ютуб и включи музыку");
        is_for_a_model("открой мой последний файл");
        is_for_a_model("включи свет");
    }

    #[test]
    fn videos() {
        let play = |what: &str| Action::Watch { what: what.into(), plays: true };
        let find = |what: &str| Action::Watch { what: what.into(), plays: false };
        is("Включи видео на YouTube.", play(""));
        is("Рая, включи какое-нибудь видео на ютубе", play(""));
        is("Включи Lofi Girl на ютубе", play("Lofi Girl"));
        is("поставь на ютубе песню Кино Группа крови", play("песню Кино Группа крови"));
        is("Play some jazz on YouTube, please", play("some jazz"));
        is("Найди на ютубе рецепт плова", find("рецепт плова"));
        is("Найди на ютубе рецепт плова и включи", play("рецепт плова"));
        is("Find funny cats on YouTube and play one", play("funny cats"));
        is("find funny cats on youtube", find("funny cats"));
        is("покажи видео на ютубе", find(""));
        // These are about the page that's open, or say more than one thing.
        is_for_a_model("поставь лайк на ютубе");
        is_for_a_model("включи субтитры на ютубе");
        is_for_a_model("включи следующее видео на ютубе");
        is_for_a_model("включи на ютубе джаз и сделай громче");
        is_for_a_model("включи lofi на ютубе и напиши маме");
        is_for_a_model("turn on subtitles on youtube");
        is_for_a_model("play my last video on youtube");
        is_for_a_model("включи на ютубе");
        is_for_a_model("удали видео на ютубе");
    }

    #[test]
    fn hands_free() {
        let own = |mac: &str, other: &str| Action::Press { keys: if cfg!(target_os = "macos") { mac } else { other }.into() };
        is("новая вкладка", own("cmd+t", "ctrl+t"));
        is("Рая, закрой вкладку", own("cmd+w", "ctrl+w"));
        is("Закрой эту вкладку", own("cmd+w", "ctrl+w"));
        is("close this tab", own("cmd+w", "ctrl+w"));
        is("Вернись назад", own("cmd+[", "alt+left"));
        is("на весь экран", own("ctrl+cmd+f", "f11"));
        is("нажми энтер", Action::Press { keys: "enter".into() });
        is("press escape", Action::Press { keys: "escape".into() });
        is("Прокрути вниз", Action::Scroll { is_down: true });
        is("scroll up please", Action::Scroll { is_down: false });
        is("Нажми на кнопку «Найти»", Action::Click { what: "найти".into() });
        is("click Sign in", Action::Click { what: "sign in".into() });
        is("выбери Али и Нино", Action::Click { what: "али и нино".into() });
        is("Напечатай Привет, буду в 7!", Action::Type { text: "Привет, буду в 7!".into() });
        is("отправь", Action::Send);
        // These say more than where to click or what to type.
        is_for_a_model("нажми найти и открой первую книгу");
        is_for_a_model("напиши маме привет");
        is_for_a_model("отправь маме привет");
        is_for_a_model("выбери самый дешёвый билет до Баку на завтра");
        is_for_a_model("нажми");
    }

    #[test]
    fn reminders() {
        is("Напомни через 20 минут проверить Духовку", Action::Remind { text: "Проверить Духовку".into(), at: at(12, 20) });
        is("напомни мне позвонить маме в 7 вечера", Action::Remind { text: "Позвонить маме".into(), at: at(19, 0) });
        is("remind me to call Mom at 7", Action::Remind { text: "Call Mom".into(), at: at(19, 0) });
        is("поставь таймер на пять минут", Action::Remind { text: "Время вышло".into(), at: at(12, 5) });
        is("set a timer for an hour", Action::Remind { text: "Time is up".into(), at: at(13, 0) });
        is_for_a_model("напомни позвонить маме");
        is_for_a_model("напомни через час");
        is_for_a_model("таймер на пять минут и открой музыку");
    }

    #[test]
    fn the_rest() {
        is("Верни как было", Action::Undo);
        is("Который час?", Action::Time);
        is("Запомни, что я паркуюсь на Уровне 3", Action::Remember { text: "Я паркуюсь на Уровне 3".into() });
        is("загугли погоду в Баку", Action::Search { query: "погоду в Баку".into() });
        is("стоп", Action::Stop);
        for other in ["", "рая", "почему небо синее", "напиши маме что я опоздаю", "what is the time in Tokyo"]
        {
            is_for_a_model(other);
        }
    }

    #[test]
    fn in_every_language() {
        use Language::*;
        let open = |what: &str| Action::Open { what: what.into() };
        let volume = |change| Action::Volume { change };
        let remind = |text: &str, at| Action::Remind { text: text.into(), at };
        let tomorrow = |hour, minute| at(hour, minute) + chrono::Duration::days(1);
        let new_tab = Action::Press { keys: if cfg!(target_os = "macos") { "cmd+t" } else { "ctrl+t" }.into() };
        for (language, said, action) in [
            (Ukrainian, "Відкрий ютуб", open("ютуб")),
            (Ukrainian, "Увімкни Океан Ельзи на ютубі", Action::Watch { what: "Океан Ельзи".into(), plays: true }),
            (German, "Spiel ein Video auf YouTube", Action::Watch { what: "".into(), plays: true }),
            (French, "Cherche une recette de crêpes sur YouTube", Action::Watch { what: "une recette de crêpes".into(), plays: false }),
            (Spanish, "Pon Bohemian Rhapsody en YouTube", Action::Watch { what: "Bohemian Rhapsody".into(), plays: true }),
            (Turkish, "YouTube'da Tarkan aç", Action::Watch { what: "Tarkan".into(), plays: true }),
            (Azerbaijani, "YouTube-da Rəşid Behbudov qoş", Action::Watch { what: "Rəşid Behbudov".into(), plays: true }),
            (Ukrainian, "Рая, зроби тихіше, будь ласка", volume(Change::By(-12))),
            (Ukrainian, "нагадай через 20 хвилин перевірити Духовку", remind("Перевірити Духовку", at(12, 20))),
            (Ukrainian, "Нагадай мені завтра о 9 подзвонити мамі", remind("Подзвонити мамі", tomorrow(9, 0))),
            (German, "Öffne den Rechner", open("rechner")),
            (German, "Hey Raya, mach YouTube auf!", open("youtube")),
            (German, "stell die Lautstärke auf 40 Prozent", volume(Change::To(40))),
            (German, "Erinnere mich in 20 Minuten an den Tee", remind("Den Tee", at(12, 20))),
            (German, "erinnere mich morgen Abend um 8 Mama anrufen", remind("Mama anrufen", tomorrow(20, 0))),
            (German, "erinnere mich heute Abend um 7 Uhr an die Pizza", remind("Die Pizza", at(19, 0))),
            (French, "Ouvre l'application Spotify s'il te plaît", open("spotify")),
            (French, "Rappelle-moi à 19h30 d'appeler Maman", remind("Appeler Maman", at(19, 30))),
            (French, "rappelle-moi dans une heure et demie de sortir le pain", remind("Sortir le pain", at(13, 30))),
            (French, "baisse le son", volume(Change::By(-12))),
            (Spanish, "Abre la calculadora, por favor", open("calculadora")),
            (Spanish, "recuérdame a las 7 y media de la tarde regar las plantas", remind("Regar las plantas", at(19, 30))),
            (Spanish, "nueva pestaña", new_tab.clone()),
            (Portuguese, "Abra o YouTube", open("youtube")),
            (Portuguese, "me lembre amanhã às 9 de pagar a conta", remind("Pagar a conta", tomorrow(9, 0))),
            (Portuguese, "volume em 30", volume(Change::To(30))),
            (Italian, "Apri la calcolatrice", open("calcolatrice")),
            (Italian, "ricordami tra mezz'ora di spegnere il forno", remind("Spegnere il forno", at(12, 30))),
            (Italian, "Ricordami di chiamare Anna domani alle 10", remind("Chiamare Anna", tomorrow(10, 0))),
            (Turkish, "YouTube'u aç", open("youtube")),
            (Turkish, "sesi kıs lütfen", volume(Change::By(-12))),
            (Turkish, "20 dakika sonra çayı hatırlat", remind("Çayı", at(12, 20))),
            (Turkish, "yarın saat 9'da toplantıyı hatırlat", remind("Toplantıyı", tomorrow(9, 0))),
            (Turkish, "bana akşam 8'de İlacımı hatırlat", remind("İlacımı", at(20, 0))),
            (Turkish, "Saat kaç?", Action::Time),
            (Azerbaijani, "Kalkulyatoru aç", open("kalkulyatoru")),
            (Azerbaijani, "YouTube-u aç, zəhmət olmasa", open("youtube")),
            (Azerbaijani, "20 dəqiqədən sonra çayı xatırlat", remind("Çayı", at(12, 20))),
            (Azerbaijani, "sabah saat 9-da anama zəng etməyi xatırlat", remind("Anama zəng etməyi", tomorrow(9, 0))),
            (Azerbaijani, "səsi 40 faiz et", volume(Change::To(40))),
            (Azerbaijani, "göndər", Action::Send),
        ] {
            assert_eq!(find(said, noon(), language), Some(action), "{language:?}: {said}");
        }
        for (language, said) in [
            (German, "öffne YouTube und spiel Musik"),
            (German, "öffne meine letzte Datei"),
            (German, "spiel mein letztes Video auf YouTube"),
            (French, "ouvre YouTube et mets de la musique"),
            (Turkish, "YouTube'u aç ve müzik çal"),
            (Azerbaijani, "mənim son faylı aç"),
            (Spanish, "recuérdame mañana a las 9 y pico llamar a las 10"),
            // Another language than the window's.
            (German, "abre la calculadora"),
        ] {
            assert_eq!(find(said, noon(), language), None, "{language:?}: {said}");
        }
    }

    /// What the window offers to somebody who sees it for the first time.
    #[test]
    fn the_examples_in_the_window_work() {
        for language in Language::ALL {
            let find = |russian, english| find(language.say(russian, english), noon(), language);
            assert!(matches!(find("Открой калькулятор", "Open the calculator"), Some(Action::Open { .. })), "{language:?}");
            assert_eq!(find("Сделай потише", "Turn it down"), Some(Action::Volume { change: Change::By(-12) }), "{language:?}");
            assert_eq!(find("Верни как было", "Undo that"), Some(Action::Undo), "{language:?}");
            let reminder = language.say("Напомни через 20 минут…", "Remind me in 20 minutes…").replace('…', " tea");
            let found = super::find(&reminder, noon(), language);
            assert_eq!(found, Some(Action::Remind { text: "Tea".into(), at: at(12, 20) }), "{language:?}");
        }
    }

    #[test]
    fn every_phrase_in_the_files_is_understood() {
        for language in Language::ALL {
            for (english, phrases) in &language.book().says {
                for phrase in phrases {
                    let what = match english.as_str() {
                        // Said in an answer, not as a command.
                        "yes" | "no" | "enough" | "wrong" => continue,
                        "volume {}" => "40",
                        _ => "x",
                    };
                    // How long, in its own words.
                    let minutes = language.book().times["minute"].first().map(|m| format!("20 {m}")).unwrap_or_default();
                    let hours = language.book().times["day after tomorrow"].first().map(|d| format!("{d} x")).unwrap_or_default();
                    let own = match english.as_str() {
                        "timer {}" => phrase.replace("{}", &minutes),
                        "remind me {}" => phrase.replace("{}", &hours),
                        _ => phrase.replace("{}", what),
                    };
                    let expected = match english.as_str() {
                        "timer {}" => find("timer 20 minutes", noon(), Language::English),
                        "remind me {}" => Some(Action::Remind { text: "X".into(), at: at(9, 0) + chrono::Duration::days(2) }),
                        _ => find(&english.replace("{}", what), noon(), Language::English),
                    };
                    let found = find(&own, noon(), language);
                    if let (Some(Action::Remind { at: a, .. }), Some(Action::Remind { at: b, .. })) = (&found, &expected) {
                        assert_eq!(a, b, "{language:?}: {own}");
                    } else {
                        assert_eq!(found, expected, "{language:?}: {own}");
                    }
                    assert!(found.is_some(), "{language:?}: {own}");
                }
            }
        }
    }
}
