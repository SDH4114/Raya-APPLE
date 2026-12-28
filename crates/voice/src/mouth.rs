//! Speaking, sentence by sentence, on a thread of its own.

use crate::{
    lively::{self, Lively},
    player::{Loudspeaker, Played, Sound},
    system::{self, Spoken},
};
use raya_core::language::Language;
use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering::SeqCst},
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    thread,
    time::Duration,
};

/// The next sentence is made while this much of the last one is still to be heard, in seconds. A slow computer needs it.
const EARLY: f64 = 3.0;
/// The sound card still plays what it was given last.
const TAIL: Duration = Duration::from_millis(200);
/// The loudspeaker stays open for so long: opening it takes a moment.
const STAYS: Duration = Duration::from_secs(5);
/// In bytes. As long as one speaks without breathing in.
const BREATH: usize = 160;
/// In bytes. Nobody wants to have more than that read out.
const LONG: usize = 400;
const LOOK: Duration = Duration::from_millis(15);

/// One of the voices that have to be downloaded.
#[derive(Clone, Debug, PartialEq)]
pub struct Speaker {
    pub files: lively::Files,
    /// As "F1".
    pub voice: String,
}

enum Order {
    Say(Text),
    /// Whose voice it is from now on, the system's without one; and after how long without a word it gives its memory back.
    Speaker(Option<Speaker>, Duration),
    /// Somebody talks to her: she'll soon have something to say.
    GetReady,
}

struct Text {
    number: u64,
    /// Which of all the orders to say something.
    nth: u64,
    sentences: Vec<String>,
    language: Language,
}

#[derive(Default)]
struct State {
    /// The number of what is to be spoken. Any other number means silence.
    wanted: AtomicU64,
    /// Up to which order everything was said, or let go.
    finished: AtomicU64,
}

pub struct Mouth {
    orders: Sender<Order>,
    speaker: Option<Speaker>,
    state: Arc<State>,
    sound: Sound,
    played: Played,
    said: String,
    language: Language,
    sent: u64,
    /// Whether anybody still wants to hear the rest of it.
    is_open: bool,
}

impl Default for Mouth {
    fn default() -> Self {
        let (orders, coming) = channel();
        let mouth = Self::new(orders);
        let own = (mouth.state.clone(), mouth.sound.clone(), mouth.played.clone());
        thread::spawn(move || run(&coming, &own.0, &own.1, &own.2));
        mouth
    }
}

impl Mouth {
    fn new(orders: Sender<Order>) -> Self {
        Self {
            orders,
            speaker: None,
            state: Arc::default(),
            sound: Sound::default(),
            played: Played::default(),
            said: String::new(),
            language: Language::English,
            sent: 0,
            is_open: false,
        }
    }

    /// Begins to speak, instead of whatever was being said. Does nothing on a computer without a voice.
    pub fn say(&mut self, text: &str, language: Language) {
        self.stop();
        (self.is_open, self.language) = (true, language);
        self.add(text);
    }

    /// Goes on with what is being said: an answer is spoken while it's still being written. Once she was stopped, the rest of
    /// it is of no use to anybody.
    pub fn add(&mut self, text: &str) {
        if !self.is_open || self.said.len() > LONG {
            return;
        }
        let more = speakable(text);
        if more.is_empty() {
            return;
        }
        if !self.said.is_empty() {
            self.said.push(' ');
        }
        self.said += &more;
        self.sent += 1;
        let number = self.state.wanted.load(SeqCst);
        let _ = self.orders.send(Order::Say(Text { number, nth: self.sent, sentences: sentences(&more), language: self.language }));
    }

    pub fn set_speaker(&mut self, speaker: Option<Speaker>, rest: Duration) {
        self.speaker = speaker.clone();
        let _ = self.orders.send(Order::Speaker(speaker, rest));
    }

    /// So that the first word comes sooner.
    pub fn get_ready(&self) {
        if self.speaker.is_some() {
            let _ = self.orders.send(Order::GetReady);
        }
    }

    /// Falls silent at once.
    pub fn stop(&mut self) {
        self.state.wanted.fetch_add(1, SeqCst);
        self.sound.off();
        self.said.clear();
        self.is_open = false;
    }

    pub fn is_speaking(&self) -> bool {
        !self.said.is_empty() && self.state.finished.load(SeqCst) < self.sent
    }

    /// Speaks lower while somebody talks, to hear whether it's for her.
    pub fn lower(&self, is_low: bool) {
        self.sound.lower(is_low);
    }

    /// What she's saying.
    pub fn said(&self) -> &str {
        &self.said
    }

    pub fn played(&self) -> Played {
        self.played.clone()
    }
}

impl Drop for Mouth {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Who speaks: the lively voice while it can, or else the system's.
#[derive(Default)]
struct Voice {
    speaker: Option<Speaker>,
    rest: Duration,
    lively: Option<Lively>,
}

impl Voice {
    fn get_ready(&mut self) -> Option<&mut Lively> {
        if self.lively.is_none() {
            self.lively = Lively::start(&self.speaker.as_ref()?.files).ok();
        }
        self.lively.as_mut()
    }

    fn speak(&mut self, sentence: &str, language: Language) -> Option<Spoken> {
        if let Some(voice) = self.speaker.as_ref().map(|s| s.voice.clone())
            && let Some((sentence, code)) = lively::as_it_speaks(sentence, language)
            && let Some(lively) = self.get_ready()
        {
            match lively.speak(&sentence, code, &voice) {
                Ok((samples, rate)) => return Some(Spoken::Sound(samples, rate)),
                // It's started anew for the next sentence. This one mustn't get lost.
                Err(_) => self.lively = None,
            }
        }
        system::speak(sentence, language)
    }
}

fn run(orders: &Receiver<Order>, state: &State, sound: &Sound, played: &Played) {
    let (mut loudspeaker, mut voice): (Option<Loudspeaker>, _) = (None, Voice::default());
    let (mut next, mut number) = (None, 0);
    loop {
        // Asleep for good unless there's something to give back.
        let wait = if loudspeaker.is_some() { Some(STAYS) } else { voice.lively.as_ref().map(|_| voice.rest) };
        let order = match (next.take(), wait) {
            (Some(order), _) => Ok(order),
            (None, Some(wait)) => orders.recv_timeout(wait),
            (None, None) => orders.recv().map_err(Into::into),
        };
        let text = match order {
            Ok(Order::Say(text)) => text,
            Ok(Order::Speaker(speaker, rest)) => {
                // Another of the voices is only another file for the same model.
                if speaker.as_ref().map(|s| &s.files) != voice.speaker.as_ref().map(|s| &s.files) {
                    voice.lively = None;
                }
                (voice.speaker, voice.rest) = (speaker, rest);
                continue;
            }
            Ok(Order::GetReady) => {
                voice.get_ready();
                continue;
            }
            Err(RecvTimeoutError::Timeout) => {
                if loudspeaker.take().is_none() {
                    voice.lively.take_if(|l| l.is_idle(voice.rest));
                }
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let is_wanted = || state.wanted.load(SeqCst) == text.number;
        // Until only so much is left, or nobody wants to hear it any more. `false`: there is no loudspeaker.
        let mut play = |until: f64, is_enough: &mut dyn FnMut() -> bool| {
            while is_wanted() && sound.left() > until && !is_enough() {
                if loudspeaker.as_ref().is_none_or(Loudspeaker::is_broken) {
                    loudspeaker = Loudspeaker::open(sound, played).ok();
                }
                if loudspeaker.is_none() {
                    return false;
                }
                thread::sleep(LOOK);
            }
            true
        };
        if std::mem::replace(&mut number, text.number) != text.number {
            sound.on();
        }
        for sentence in &text.sentences {
            if !play(EARLY, &mut || false) || !is_wanted() {
                break;
            }
            match voice.speak(sentence, text.language) {
                Some(Spoken::Sound(samples, rate)) => sound.add(&samples, rate),
                Some(Spoken::Itself(mut program)) => {
                    while is_wanted() && matches!(program.try_wait(), Ok(None)) {
                        thread::sleep(LOOK);
                    }
                    let _ = program.kill();
                    let _ = program.wait();
                }
                None => (),
            }
        }
        // The next piece is made while this one is still heard, or there would be a gap between them.
        let mut goes_on = || {
            next = next.take().or_else(|| orders.try_recv().ok());
            matches!(&next, Some(Order::Say(more)) if more.number == text.number)
        };
        if play(0.0, &mut goes_on) && is_wanted() && !goes_on() {
            thread::sleep(TAIL);
        }
        state.finished.store(text.nth, SeqCst);
    }
}

/// What sounds right aloud: no marks, no addresses, and only the beginning of something long, which is on the screen anyway.
fn speakable(text: &str) -> String {
    let words = text.split_whitespace().filter(|w| !w.contains("://") && !w.starts_with("```"));
    let text =
        words.map(|w| w.replace(['*', '`', '#', '_', '|', '•'], "")).filter(|w| !w.is_empty() && w != "-").collect::<Vec<_>>().join(" ");
    let end = ends(&text).into_iter().find(|end| *end > LONG);
    end.map_or(text.clone(), |end| text[..end].into())
}

/// One by one: the first is heard while the next is being made.
fn sentences(text: &str) -> Vec<String> {
    let (mut found, mut start) = (vec![], 0);
    for end in ends(text).into_iter().chain([text.len()]) {
        // "No." alone sounds torn off from what follows.
        if end - start > 12 || end == text.len() {
            // Nobody waits until all of a long one is made: it's cut where one would breathe.
            while let Some(breath) = text[start..end].match_indices([',', ';', ':']).map(|(at, _)| at + 1).find(|at| *at > BREATH)
                && end - start - breath > 40
            {
                found.push(text[start..start + breath].trim().to_string());
                start += breath;
            }
            found.push(text[start..end].trim().to_string());
            start = end;
        }
    }
    found.retain(|s| !s.is_empty());
    found
}

/// How much of a text that is still being written can be spoken already: its whole sentences.
pub fn whole(text: &str) -> usize {
    // "1." may still become "1.5".
    ends(text).into_iter().rev().find(|end| *end > 12 && *end < text.len()).unwrap_or(0)
}

/// Where sentences end.
fn ends(text: &str) -> Vec<usize> {
    let after = text.char_indices().map(|(at, letter)| (letter, at + letter.len_utf8()));
    let is_end = |(letter, end): &(char, usize)| {
        matches!(letter, '.' | '!' | '?' | '…') && text[*end..].chars().next().is_none_or(char::is_whitespace)
    };
    after.filter(is_end).map(|(_, end)| end).collect()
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
    fn sentence_by_sentence() {
        assert_eq!(
            sentences("Да. Открыла браузер, версия 1.5. Что дальше? Скажи"),
            ["Да. Открыла браузер, версия 1.5.", "Что дальше?", "Скажи"]
        );
        assert_eq!((sentences("Готово."), sentences("")), (vec!["Готово.".to_string()], vec![]));
        // A long one in pieces, with nothing lost, and no crumbs left over.
        let long =
            "Завтра в Баку обещают до двенадцати градусов тепла, утром возможен небольшой дождь, ".repeat(3) + "а к вечеру прояснится.";
        let pieces = sentences(&long);
        assert!(pieces.len() == 3 && pieces.iter().all(|p| p.len() < 320), "{pieces:?}");
        assert_eq!(pieces.join(" "), long);
        assert_eq!(sentences(&("Слово ".repeat(40) + "да, вот.")).len(), 1);
    }

    #[test]
    fn an_answer_is_spoken_while_its_written() {
        assert_eq!(whole("Завтра будет тепло. А потом"), "Завтра будет тепло.".len());
        assert_eq!((whole("Завтра будет тепло."), whole("Да. Сейчас"), whole("Версия новая, 1.5")), (0, 0, 0));
        let (orders, coming) = channel();
        let mut mouth = Mouth::new(orders);
        let said = |coming: &Receiver<Order>| -> Vec<(u64, String)> {
            let text = |order| if let Order::Say(text) = order { Some((text.number, text.sentences.join("|"))) } else { None };
            coming.try_iter().filter_map(text).collect()
        };
        // Nothing was begun.
        mouth.add("Сама по себе.");
        assert!(said(&coming).is_empty());
        mouth.say("Завтра будет тепло.", Language::Russian);
        mouth.add("А потом дождь.");
        let all = said(&coming);
        assert_eq!((all[0].0, all[0].1.as_str(), all[1].1.as_str()), (all[1].0, "Завтра будет тепло.", "А потом дождь."));
        assert_eq!(mouth.said(), "Завтра будет тепло. А потом дождь.");
        // The first of two is over: she still speaks.
        mouth.state.finished.store(1, SeqCst);
        assert!(mouth.is_speaking());
        mouth.state.finished.store(2, SeqCst);
        assert!(!mouth.is_speaking());
        // Told to be silent, she doesn't come back with the rest of it.
        mouth.stop();
        mouth.add("И ещё кое-что.");
        assert!(said(&coming).is_empty() && !mouth.is_speaking());
        // Nor does she read out a whole book.
        mouth.say("Начало книги.", Language::Russian);
        (0..50).for_each(|_| mouth.add("Ещё одна страница книги."));
        assert!(said(&coming).len() < 15);
    }

    #[test]
    fn nothing_to_say_is_silence() {
        let mut mouth = Mouth::default();
        mouth.say("```", Language::English);
        assert!(!mouth.is_speaking() && mouth.said().is_empty());
    }
}
