//! Requests that need no model. Only a phrase that matches as a whole counts: anything more is for a model to understand.

use crate::{
    when,
    words::{as_written, number, request},
};
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Action {
    Open { what: String },
    Close { what: String },
    Volume { change: Change },
    Media { key: MediaKey },
    Lock,
    Time,
    Date,
    Battery,
    Remind { text: String, at: DateTime<Local> },
    Reminders,
    Remember { text: String },
    Memories,
    Search { query: String },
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

pub fn is_russian(text: &str) -> bool {
    text.chars().any(|c| matches!(c, 'а'..='я' | 'А'..='Я' | 'ё' | 'Ё'))
}

pub fn find(said: &str, now: DateTime<Local>) -> Option<Action> {
    let text = request(said);
    fixed(&text).or_else(|| volume(&text)).or_else(|| remind(said, &text, now)).or_else(|| with_object(said, &text))
}

fn fixed(text: &str) -> Option<Action> {
    use Action::*;
    Some(match text {
        "стоп" | "хватит" | "остановись" | "отмена" | "замолчи" | "stop" | "cancel" | "shut up" | "be quiet" => Stop,
        "верни как было" | "верни все как было" | "верни обратно" | "отмени" | "отмени это" | "отмени последнее" | "верни назад"
        | "undo" | "undo that" | "undo it" | "put it back" | "take it back" => Undo,
        "сколько времени" | "который час" | "время" | "сколько сейчас времени" | "what time is it" | "what's the time" | "time" => Time,
        "какое сегодня число" | "какой сегодня день" | "какая сегодня дата" | "какое число" | "дата" | "what day is it" | "what's the date"
        | "what is the date" | "what's today's date" | "date" => Date,
        "сколько заряда" | "какой заряд" | "заряд" | "батарея" | "сколько батареи" | "заряд батареи" | "battery" | "battery level"
        | "how much battery is left" | "how much battery do i have" => Battery,
        "заблокируй экран" | "заблокируй компьютер" | "заблокируй" | "lock" | "lock the screen" | "lock screen" | "lock the computer"
        | "lock my computer" => Lock,
        "пауза" | "поставь на паузу" | "останови музыку" | "выключи музыку" | "продолжи" | "продолжи музыку" | "включи музыку" | "играй"
        | "pause" | "play" | "resume" | "pause the music" | "pause music" | "play music" | "resume the music" | "stop the music" =>
            Media { key: MediaKey::PlayPause },
        "следующий трек" | "следующая песня" | "следующую песню" | "дальше" | "переключи песню" | "переключи трек" | "next" | "next song"
        | "next track" | "skip" | "skip this song" => Media { key: MediaKey::Next },
        "предыдущий трек" | "предыдущая песня" | "предыдущую песню" | "прошлая песня" | "previous" | "previous song" | "previous track" =>
            Media { key: MediaKey::Previous },
        "какие напоминания" | "мои напоминания" | "напоминания" | "покажи напоминания" | "my reminders" | "reminders" | "show my reminders"
        | "what are my reminders" => Reminders,
        "что ты помнишь" | "что ты обо мне знаешь" | "что ты запомнила" | "what do you remember" | "what do you know about me" => Memories,
        _ => return None,
    })
}

fn volume(text: &str) -> Option<Action> {
    let change = match text {
        "громче" | "сделай громче" | "погромче" | "сделай погромче" | "прибавь звук" | "прибавь" | "volume up" | "louder" | "turn it up"
        | "turn the volume up" | "turn up the volume" => Change::By(NOTCH),
        "тише" | "сделай тише" | "потише" | "сделай потише" | "убавь звук" | "убавь" | "volume down" | "quieter" | "turn it down"
        | "turn the volume down" | "turn down the volume" => Change::By(-NOTCH),
        "выключи звук" | "отключи звук" | "убери звук" | "без звука" | "mute" | "mute the sound" | "turn off the sound" | "sound off" => Change::Mute,
        "включи звук" | "верни звук" | "unmute" | "turn on the sound" | "sound on" => Change::Unmute,
        "громкость на максимум" | "звук на максимум" | "максимальная громкость" | "max volume" | "full volume" => Change::To(100),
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

fn remind(said: &str, text: &str, now: DateTime<Local>) -> Option<Action> {
    let is_russian = is_russian(text);
    for timer in ["поставь таймер на ", "заведи таймер на ", "засеки ", "таймер на ", "таймер ", "set a timer for ", "timer for ", "timer "] {
        let Some(rest) = text.strip_prefix(timer) else { continue };
        let words: Vec<&str> = rest.split(' ').collect();
        let (length, taken) = when::length(&words)?;
        let name = if is_russian { "Время вышло" } else { "Time is up" };
        return (taken == words.len()).then(|| Some(Action::Remind { text: name.into(), at: now.checked_add_signed(length)? }))?;
    }
    let rest = ["напомни мне ", "напомни ", "поставь напоминание ", "remind me to ", "remind me ", "set a reminder to ", "set a reminder "]
        .iter()
        .find_map(|p| text.strip_prefix(p))?;
    let words: Vec<&str> = rest.split(' ').collect();
    let (at, named) = when::find(&words, now)?;
    // The time stands before or after what to do, not in the middle of it.
    let what = match (&words[..named.start], &words[named.end..]) {
        (before, []) => before,
        ([], after) => after,
        _ => return None,
    };
    let what = what.strip_prefix(&["to"]).or(what.strip_prefix(&["что"])).or(what.strip_prefix(&["about"])).unwrap_or(what);
    if what.is_empty() {
        return None;
    }
    Some(Action::Remind { text: capital(&as_written(said, &what.join(" "))), at })
}

fn with_object(said: &str, text: &str) -> Option<Action> {
    let after = |starts: &[&str]| starts.iter().find_map(|s| text.strip_prefix(s)).map(str::to_string);
    if let Some(what) = after(&["запомни что ", "запомни ", "remember that ", "remember "]) {
        return Some(Action::Remember { text: capital(&as_written(said, &what)) });
    }
    if let Some(query) = after(&["загугли ", "погугли ", "найди в интернете ", "найди в гугле ", "google ", "search the web for ", "search for "]) {
        return Some(Action::Search { query: as_written(said, &query) });
    }
    let named = |what: String| {
        let what = ["приложение ", "программу ", "сайт ", "the ", "app "].iter().find_map(|a| what.strip_prefix(a)).unwrap_or(&what).to_string();
        let words: Vec<&str> = what.split(' ').collect();
        // "Open YouTube and play something", "open the last file I had": not a name.
        let is_more = words.iter().any(|w| {
            matches!(*w, "и" | "а" | "потом" | "затем" | "чтобы" | "в" | "на" | "где" | "мой" | "мою" | "последний" | "файл" | "папку" | "вкладку" | "окно"
                | "and" | "then" | "to" | "in" | "on" | "my" | "where" | "last" | "file" | "folder" | "tab" | "window" | "it" | "this" | "это" | "его")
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
        assert_eq!(find(said, noon()), Some(action), "{said}");
    }
    fn is_for_a_model(said: &str) {
        assert_eq!(find(said, noon()), None, "{said}");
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
        is_for_a_model("close this tab");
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
        for other in ["", "рая", "почему небо синее", "напиши маме что я опоздаю", "what is the time in Tokyo"] {
            is_for_a_model(other);
        }
    }
}
