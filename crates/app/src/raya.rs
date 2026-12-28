//! Raya herself: takes what was said, does it, and answers. Who shows it, a window or a terminal, is a `Face`.

use crate::{driver::Driver, minds::Minds, office::Office, words};
use anyhow::Result;
use chrono::Local;
use raya_brain::{assistant::Conversation, drive::End};
use raya_core::{
    instant::{self, Action},
    language::{Language, fill},
    settings::Settings,
    words::plain,
};
use std::{
    path::Path,
    time::{Duration, Instant},
};

/// What is happening, for showing.
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// A model is being loaded into memory.
    Waking,
    Thinking,
    /// She is using the mouse and keyboard.
    Driving,
}

pub trait Face {
    fn status(&mut self, status: Status);
    /// A piece of the answer, as it's being written.
    fn text(&mut self, piece: &str);
    /// One thing that was just done, or something said along the way.
    fn step(&mut self, what: &str);
    /// Waits for a yes or a no.
    fn ask(&mut self, what: &str) -> bool;
    /// Something at this place on the screen is about to be clicked: whatever shows Raya there goes aside.
    fn make_room(&mut self, _: (f64, f64)) {}
    /// A picture of the screen is about to be taken.
    fn hide(&mut self) {}
    /// Whether the user has had enough of the current answer.
    fn is_stopped(&self) -> bool;
}

pub struct Raya {
    pub office: Office,
    pub minds: Minds,
    conversation: Conversation,
    /// There is text from outside in the conversation.
    has_read: bool,
    spoke: Instant,
    /// The chain learned or used last, in case it was wrong.
    last_chain: Option<String>,
}

/// After such a pause a new conversation begins: the old one would only cost time.
const PAUSE: Duration = Duration::from_secs(30 * 60);

impl Raya {
    pub fn new(home: &Path) -> Result<Self> {
        let settings = Settings::load(home)?;
        Ok(Self {
            office: Office::new(home, settings)?,
            minds: Minds::new(home),
            conversation: Conversation::default(),
            has_read: false,
            spoke: Instant::now(),
            last_chain: None,
        })
    }

    /// Does what was said and gives the answer. The quickest way that knows how goes first: a command, then something
    /// learned, and only then a model.
    pub fn reply(&mut self, said: &str, face: &mut dyn Face) -> Result<String> {
        let said = said.trim();
        let language = Language::of(said, words::own(&self.office.settings));
        if said.is_empty() {
            return Ok(String::new());
        }
        if let Some(phrase) = self.last_chain.take_if(|_| is_complaint(said, language)) {
            self.office.chains.forget(&phrase)?;
            return Ok(language
                .say(
                    "Поняла, забыла этот способ. Скажи ещё раз, сделаю заново.",
                    "Got it, I forgot that way. Say it again and I'll start over.",
                )
                .into());
        }
        if let Some(action) = instant::find(said, Local::now(), language)
            && let Some(answer) = match self.office.act(&action, language)? {
                None => Driver::new(&mut self.office, said, language, face).by_hand(&action)?,
                answer => answer,
            }
        {
            let opened = match &action {
                Action::Open { what } => Some(what.as_str()),
                Action::Watch { .. } => Some("YouTube"),
                _ => None,
            };
            if let Some(what) = opened {
                self.begin();
                self.conversation.opened(said, what, &answer);
            }
            return Ok(answer);
        }
        if let Some((chain, steps)) = self.office.chains.find(said) {
            match self.office.repeat(&chain, &steps, language, face)? {
                Ok(end) => {
                    if matches!(end, End::Done(_)) {
                        self.office.chains.worked(&chain.phrase)?;
                        self.last_chain = Some(chain.phrase);
                    }
                    return Ok(told(end, language));
                }
                // The window isn't what it was. A model goes on from where the chain got lost, if there is one.
                Err(done) => {
                    let mut mind = self.minds.get(&self.office.settings, face)?;
                    let (end, _) = self.office.drive(&mut mind, said, done, language, face)?;
                    return Ok(told(end, language));
                }
            }
        }
        let answer = self.think(said, language, face);
        self.minds.touch();
        answer
    }

    /// Goes on with the conversation, or begins a new one.
    fn begin(&mut self) {
        if self.spoke.elapsed() > PAUSE {
            self.conversation.clear();
            self.has_read = false;
        }
        self.spoke = Instant::now();
    }

    fn think(&mut self, said: &str, language: Language, face: &mut dyn Face) -> Result<String> {
        self.begin();
        let mut mind = self.minds.get(&self.office.settings, face)?;
        face.status(Status::Thinking);
        let about = self.office.about(language);
        let mut driver = Driver::new(&mut self.office, said, language, face);
        driver.has_read = self.has_read;
        let mut result = driver.converse(&mut self.conversation, &about, &mut mind);
        // Without the internet there is still the computer's own model, as long as nothing was done yet.
        if let Err(error) = &result
            && !driver.has_acted
            && !driver.has_told
            && !mind.endpoint.is_local
            && let Some(mut own) = driver.minds_own(&mut self.minds)
        {
            driver.face.step(&error.to_string());
            result = driver.converse(&mut self.conversation, &about, &mut own);
        }
        let learned = driver.learned.take();
        self.has_read = driver.has_read;
        self.spoke = Instant::now();
        let answer = result?;
        if let Some(chain) = learned {
            self.last_chain = Some(chain.phrase.clone());
            self.office.chains.learn(chain)?;
        }
        Ok(answer)
    }
}

/// How driving an app ended, for the user.
pub fn told(end: End, language: Language) -> String {
    match end {
        End::Done(text) if text.is_empty() => language.say("Готово.", "Done.").into(),
        End::Done(text) => text,
        End::Stopped => language.say("Остановилась, компьютер твой.", "Stopped, the computer is yours.").into(),
        End::Refused => language.say("Хорошо, не буду.", "All right, I won't.").into(),
        End::Lost(why) => fill(language.say("Не получилось. {}", "That didn't work. {}"), &[&words::translate(&why, language)]),
    }
}

fn is_complaint(said: &str, language: Language) -> bool {
    const WORDS: &[&str] =
        &["не так", "неправильно", "не то", "это не то", "wrong", "that's wrong", "thats wrong", "not that", "that is wrong"];
    let said = plain(said);
    WORDS.contains(&said.as_str()) || language.is("wrong", &said)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complaints() {
        assert!(
            is_complaint("Не так!", Language::English)
                && is_complaint("Неправильно.", Language::English)
                && is_complaint("That's wrong", Language::English)
        );
        assert!(!is_complaint("не так давно", Language::English) && !is_complaint("", Language::English));
    }
}
