//! What to make of something overheard: whether Raya was called, asked something, answered, or none of it was meant for her.

use crate::{language::Language, words::plain};

/// The name, as speech models write it. English ones hear "Ria" and "Rayah" too.
const NAMES: &[&str] = &["рая", "райя", "райа", "раия", "raya", "rayah", "raia", "raiya", "ria", "riah"];
/// These are words of their own, and count only after a "hey".
const UNSURE: &[&str] = &["рай", "раю", "рае", "рає", "раи", "края", "ray", "rae", "rea", "rhea", "reya", "raja", "aria"];
const HEYS: &[&str] = &[
    "эй",
    "хей",
    "хэй",
    "ей",
    "окей",
    "привет",
    "hey",
    "hay",
    "hi",
    "okay",
    "ok",
    "hello",
    "гей",
    "агов",
    "hallo",
    "hei",
    "hé",
    "oye",
    "hola",
    "ei",
    "ehi",
    "ay",
];
const FILLERS: &[&str] = &["ну", "а", "слушай", "so", "well"];
/// "Hey Raya" heard as one word.
const JOINED: &[&str] = &["эйрая", "эйрайя", "эрая", "хейрая", "haria", "hariah", "heyraya", "heyria", "hiraya", "herea", "hayah"];

/// What was said besides the name, as it was written; empty when it was only the name. `None`: nobody called her.
pub fn called(heard: &str) -> Option<String> {
    // Marks on their own, such as a dash, are no words.
    let words: Vec<(&str, String)> = heard.split_whitespace().map(|w| (w, plain(w))).filter(|(_, p)| !p.is_empty()).collect();
    let is_in = |at: usize, list: &[&str]| words.get(at).is_some_and(|(_, w)| list.contains(&w.as_str()));
    let mut at = 0;
    while is_in(at, FILLERS) {
        at += 1;
    }
    let is_hey = is_in(at, HEYS);
    at += usize::from(is_hey);
    if is_in(at, NAMES) || is_hey && is_in(at, UNSURE) || !is_hey && is_in(at, JOINED) {
        at += 1;
        while is_in(at, NAMES) || is_in(at, HEYS) && is_in(at + 1, NAMES) {
            at += 1;
        }
        return Some(words[at..].iter().map(|(w, _)| *w).collect::<Vec<_>>().join(" "));
    }
    // Somebody spoke just before: "…and then they left. Hey Raya, open the browser."
    let is_start = |at: usize| words[at - 1].0.ends_with(['.', '!', '?', '…']) && is_in(at, HEYS) && is_in(at + 1, NAMES);
    if let Some(at) = (1..words.len()).rev().find(|at| is_start(*at)) {
        return Some(words[at + 2..].iter().map(|(w, _)| *w).collect::<Vec<_>>().join(" "));
    }
    // "Open the browser, Raya."
    let ((_, last), before) = words.split_last()?;
    let is_apart = before.last().is_some_and(|(w, _)| w.ends_with(','));
    (is_apart && NAMES.contains(&last.as_str()))
        .then(|| before.iter().map(|(w, _)| *w).collect::<Vec<_>>().join(" ").trim_end_matches(',').to_string())
}

/// A short answer to a question. Anything less clear than that is none.
pub fn yes_or_no(text: &str, language: Language) -> Option<bool> {
    const YES: &[&str] = &[
        "да",
        "ага",
        "угу",
        "конечно",
        "давай",
        "можно",
        "отправляй",
        "отправь",
        "подтверждаю",
        "yes",
        "yeah",
        "yep",
        "sure",
        "ok",
        "okay",
        "go ahead",
        "do it",
        "send it",
        "да да",
        "да давай",
        "да можно",
        "да конечно",
        "да отправляй",
        "да отправь",
        "yes please",
        "yes send it",
    ];
    const NO: &[&str] = &[
        "нет",
        "не",
        "не надо",
        "не нужно",
        "нельзя",
        "отмена",
        "стоп",
        "не отправляй",
        "no",
        "nope",
        "cancel",
        "stop",
        "dont",
        "don't",
        "нет не надо",
        "нет не отправляй",
        "no dont",
        "no don't",
    ];
    // "Да, да."
    let text = plain(text).replace(',', "");
    let is = |own: &[&str], meaning| own.contains(&text.as_str()) || language.is(meaning, &text);
    if is(NO, "no") { Some(false) } else { is(YES, "yes").then_some(true) }
}

/// How things stand when something is overheard.
#[derive(Clone, Copy, Debug, Default)]
pub struct Moment {
    /// She has just answered or been called, so what comes next needs no name.
    pub is_awake: bool,
    /// She waits for a yes or a no.
    pub is_asking: bool,
    /// She is doing something.
    pub is_busy: bool,
    /// She is talking herself, and the microphone hears that too.
    pub is_speaking: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Meant {
    /// Not for her.
    Nothing,
    /// Only the name: what she should do comes next.
    Called,
    Do(String),
    Answer(bool),
    Stop,
    /// "Thanks, that's all."
    Enough,
}

fn is_stop(text: &str, language: Language) -> bool {
    const STOP: &[&str] = &[
        "стоп",
        "хватит",
        "замолчи",
        "помолчи",
        "молчи",
        "остановись",
        "перестань",
        "прекрати",
        "стой",
        "тихо",
        "достаточно",
        "stop",
        "stop it",
        "stop talking",
        "be quiet",
        "quiet",
        "shut up",
        "enough",
    ];
    // "Стоп, стоп!"
    let words: Vec<&str> = text.split(' ').collect();
    let once = if words.windows(2).all(|w| w[0] == w[1]) { words[0] } else { text };
    STOP.contains(&once) || language.is("stop", once)
}

/// What somebody says into her own words, while they are still being said. `hers` is what she's saying: some of it may come back through
/// the microphone. She falls silent for `Called`, and listens to the rest.
pub fn cuts_in(heard: &str, hers: &str, language: Language) -> Meant {
    let own: Vec<String> = hers.split_whitespace().map(plain).collect();
    let others: Vec<String> = heard.split_whitespace().map(plain).filter(|w| !w.is_empty() && !own.contains(w)).collect();
    let is_called = called(&others.join(" ")).is_some();
    let rest: Vec<&str> = others.iter().map(String::as_str).filter(|w| !NAMES.contains(w) && !HEYS.contains(w)).collect();
    // Her name, said over her, may be heard as something else: "вторая, стоп".
    let is_short = rest.len() <= 3 && rest.last().is_some_and(|w| is_stop(w, language));
    if is_short || is_stop(&rest.join(" "), language) {
        Meant::Stop
    } else if is_called {
        Meant::Called
    } else {
        Meant::Nothing
    }
}

/// What was heard without the beginning that was hers.
pub fn after_hers<'a>(heard: &'a str, hers: &str) -> &'a str {
    let own: Vec<String> = hers.split_whitespace().map(plain).collect();
    let mut rest = heard.trim_start();
    while let Some(word) = rest.split_whitespace().next()
        && (own.contains(&plain(word)) || plain(word).is_empty())
    {
        rest = rest[word.len()..].trim_start();
    }
    rest
}

/// What somebody meant with a phrase, once it's over.
pub fn meant(heard: &str, now: Moment, language: Language) -> Meant {
    const ENOUGH: &[&str] = &[
        "спасибо",
        "все",
        "это все",
        "все спасибо",
        "спасибо все",
        "ничего",
        "не надо",
        "пока",
        "отбой",
        "thanks",
        "thank you",
        "that's all",
        "thats all",
        "never mind",
        "nothing",
        "bye",
    ];
    let own = called(heard);
    let is_called = own.is_some();
    // Her own voice says neither her name first nor a lone "stop".
    let may_be_her = now.is_speaking && !is_called;
    let is_heeded = is_called || now.is_awake && !now.is_speaking;
    let said = own.unwrap_or_else(|| heard.trim().to_string());
    let text = plain(&said).replace(',', "");
    if now.is_asking {
        return match yes_or_no(&said, language) {
            // Stray words in a room must not send anything, but "no" is always heard.
            Some(false) if !may_be_her => Meant::Answer(false),
            Some(yes) if is_heeded => Meant::Answer(yes),
            _ if is_called && text.is_empty() => Meant::Called,
            _ => Meant::Nothing,
        };
    }
    if is_stop(&text, language) && (is_heeded || now.is_busy || now.is_speaking) {
        return Meant::Stop;
    }
    if !is_heeded || now.is_busy && !is_called {
        return Meant::Nothing;
    }
    if text.is_empty() {
        return if is_called { Meant::Called } else { Meant::Nothing };
    }
    if ENOUGH.contains(&text.as_str()) || language.is("enough", &text) { Meant::Enough } else { Meant::Do(said) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::language::Language::English;

    fn yes_or_no(text: &str) -> Option<bool> {
        super::yes_or_no(text, English)
    }
    fn meant(heard: &str, now: Moment) -> Meant {
        super::meant(heard, now, English)
    }

    #[test]
    fn her_name_and_what_follows() {
        // As the speech model wrote what several voices said.
        for (heard, rest) in [
            ("Эй, рая.", ""),
            ("Рая.", ""),
            ("Эй, Рая, открой Ватсап.", "открой Ватсап."),
            ("Рая, открой Ватсап.", "открой Ватсап."),
            ("Эй, Рая, напиши там, буду через 10 минут.", "напиши там, буду через 10 минут."),
            ("Haria.", ""),
            ("Hey Ria, open WhatsApp.", "open WhatsApp."),
            ("Ria, what time is it?", "what time is it?"),
            ("Hariah, turn it down.", "turn it down."),
            ("Rayah, otroy telegram.", "otroy telegram."),
            ("Hey Raya — open YouTube", "open YouTube"),
            ("Эй, рай, включи музыку", "включи музыку"),
            ("Рая, Рая, стоп", "стоп"),
            ("Эй, райя, хей райя, open WhatsApp.", "open WhatsApp."),
            ("Ну, Рая, открой браузер", "открой браузер"),
            ("Открой браузер, Рая.", "Открой браузер"),
            ("Все разъехались по домам. Эй, Рая, открой WhatsApp.", "открой WhatsApp."),
        ] {
            assert_eq!(called(heard).as_deref(), Some(rest), "{heard}");
        }
    }

    #[test]
    fn other_words_are_not_her_name() {
        for heard in [
            "",
            "—",
            "Мы вчера купили новый диван, и он не влез в дверь.",
            "Рай, а непогода сегодня.",
            "Раиса Петровна звонила утром.",
            "В нашем районе красивые закаты.",
            "The weather in Malaya is great.",
            "Эй, иди сюда",
            "Hey Siri, open the calendar",
            "Он изгнан из рая",
            "Я говорил с Раей",
            "Он сказал ей: эй, Рая, иди сюда",
        ] {
            assert_eq!(called(heard), None, "{heard}");
        }
    }

    #[test]
    fn only_a_clear_yes_is_a_yes() {
        assert_eq!((yes_or_no("Да."), yes_or_no("Yes, please!"), yes_or_no("Нет, не надо.")), (Some(true), Some(true), Some(false)));
        for unclear in ["да нет", "да, но не сейчас", "давай потом", "", "open the calculator"] {
            assert_ne!(yes_or_no(unclear), Some(true), "{unclear}");
        }
    }

    #[test]
    fn a_name_is_needed_until_she_is_awake() {
        let (asleep, awake) = (Moment::default(), Moment { is_awake: true, ..Default::default() });
        assert_eq!(meant("Напиши там привет", asleep), Meant::Nothing);
        assert_eq!(meant("Напиши там привет", awake), Meant::Do("Напиши там привет".into()));
        assert_eq!(meant("Эй, Рая", asleep), Meant::Called);
        assert_eq!(meant("Эй, Рая, открой Ватсап.", asleep), Meant::Do("открой Ватсап.".into()));
        assert_eq!((meant("Всё, спасибо", awake), meant("Спасибо!", asleep)), (Meant::Enough, Meant::Nothing));
    }

    #[test]
    fn a_stray_yes_sends_nothing() {
        let asking = Moment { is_asking: true, is_busy: true, ..Default::default() };
        assert_eq!(meant("Да", asking), Meant::Nothing);
        assert_eq!(meant("Рая, да", asking), Meant::Answer(true));
        assert_eq!(meant("Нет", asking), Meant::Answer(false));
        let awake = Moment { is_awake: true, ..asking };
        assert_eq!((meant("Да, отправляй.", awake), meant("Да ладно тебе", awake)), (Meant::Answer(true), Meant::Nothing));
        // The question itself, heard from the loudspeaker.
        assert_eq!(meant("Да", Moment { is_speaking: true, ..awake }), Meant::Nothing);
        assert_eq!(meant("Нет", Moment { is_speaking: true, ..awake }), Meant::Nothing);
    }

    #[test]
    fn stop_needs_no_name_while_she_works_or_talks() {
        let busy = Moment { is_busy: true, ..Default::default() };
        let speaking = Moment { is_speaking: true, ..Default::default() };
        assert_eq!((meant("Стоп!", busy), meant("Хватит", speaking), meant("Рая, стоп", busy)), (Meant::Stop, Meant::Stop, Meant::Stop));
        assert_eq!(meant("Стоп", Moment::default()), Meant::Nothing);
        // What she says herself, and what others say while she works.
        assert_eq!(meant("Открываю Ватсап", Moment { is_awake: true, ..speaking }), Meant::Nothing);
        assert_eq!(meant("Сделай потише", Moment { is_awake: true, ..busy }), Meant::Nothing);
    }

    #[test]
    fn she_can_be_interrupted() {
        let hers = "Завтра в Баку тепло, но возможен дождь. Меня зовут Рая.";
        let cut = |heard: &str| cuts_in(heard, hers, English);
        for heard in [
            "Рая, стоп.",
            "Стоп!",
            "Стоп, стоп!",
            "дождь Рая хватит",
            "Возможен дождь. Эй, Рая, замолчи",
            "Raya, stop",
            "Рая, помолчи",
            "Вторая, стоп.",
        ] {
            assert_eq!(cut(heard), Meant::Stop, "{heard}");
        }
        assert_eq!(cuts_in("Рая", "Завтра в Баку тепло.", English), Meant::Called);
        assert_eq!(cuts_in("тепло. Эй, Рая, открой", "Завтра в Баку тепло.", English), Meant::Called);
        // Her own words, and what others say to each other.
        for heard in
            ["", "Завтра в Баку", "зовут Рая.", "Где моя синяя рубашка?", "Она стоит на остановке", "да", "мы вчера сказали ему что хватит"]
        {
            assert_eq!(cut(heard), Meant::Nothing, "{heard}");
        }
        // Said by herself, "stop" is none.
        assert_eq!(cuts_in("Скажи стоп", "Скажи стоп, и я замолчу.", English), Meant::Nothing);
    }

    #[test]
    fn what_comes_after_her_own_words() {
        assert_eq!(after_hers("возможен дождь. Рая, открой браузер", "Завтра возможен дождь."), "Рая, открой браузер");
        assert_eq!((after_hers("Возможен дождь", "Завтра возможен дождь."), after_hers("Рая, стоп", "")), ("", "Рая, стоп"));
    }
}
