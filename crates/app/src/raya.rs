//! Raya herself: takes what was said, does it, and answers. Who shows it, a window or a terminal, is a `Face`.

use crate::{driver::Driver, minds::Minds, office::Office};
use anyhow::Result;
use chrono::Local;
use raya_brain::{assistant::Conversation, drive::End};
use raya_core::{instant, settings::Settings, words::plain};
use std::path::Path;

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
    /// Whether the user has had enough of the current answer.
    fn is_stopped(&self) -> bool;
}

pub struct Raya {
    pub office: Office,
    pub minds: Minds,
    conversation: Conversation,
    /// The chain learned or used last, in case it was wrong.
    last_chain: Option<String>,
}

/// One of two languages.
pub fn choose<'a>(is_russian: bool, russian: &'a str, english: &'a str) -> &'a str {
    if is_russian { russian } else { english }
}

impl Raya {
    pub fn new(home: &Path) -> Result<Self> {
        let settings = Settings::load(home)?;
        Ok(Self { office: Office::new(home, settings)?, minds: Minds::new(home), conversation: Conversation::default(), last_chain: None })
    }

    /// Does what was said and gives the answer. The quickest way that knows how goes first: a command, then something
    /// learned, and only then a model.
    pub fn reply(&mut self, said: &str, face: &mut dyn Face) -> Result<String> {
        let said = said.trim();
        let is_russian = instant::is_russian(said);
        if said.is_empty() {
            return Ok(String::new());
        }
        if let Some(phrase) = self.last_chain.take_if(|_| is_complaint(said)) {
            self.office.chains.forget(&phrase)?;
            return Ok(choose(is_russian, "Поняла, забыла этот способ. Скажи ещё раз, сделаю заново.", "Got it, I forgot that way. Say it again and I'll start over.").into());
        }
        if let Some(action) = instant::find(said, Local::now())
            && let Some(answer) = self.office.act(&action, is_russian)?
        {
            return Ok(answer);
        }
        if let Some((chain, steps)) = self.office.chains.find(said) {
            match self.office.repeat(&chain, &steps, is_russian, face)? {
                Ok(end) => {
                    if matches!(end, End::Done(_)) {
                        self.office.chains.worked(&chain.phrase)?;
                        self.last_chain = Some(chain.phrase);
                    }
                    return Ok(told(end, is_russian));
                }
                // The window isn't what it was. A model goes on from where the chain got lost, if there is one.
                Err(done) => {
                    let mut mind = self.minds.get(&self.office.settings, face)?;
                    let (end, _) = self.office.drive(&mut mind, said, done, is_russian, face)?;
                    return Ok(told(end, is_russian));
                }
            }
        }
        let answer = self.think(said, is_russian, face);
        self.minds.touch();
        answer
    }

    fn think(&mut self, said: &str, is_russian: bool, face: &mut dyn Face) -> Result<String> {
        let mut mind = self.minds.get(&self.office.settings, face)?;
        face.status(Status::Thinking);
        let about = self.office.about();
        let mut driver = Driver::new(&mut self.office, said, is_russian, face);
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
        let answer = result?;
        if let Some(chain) = learned {
            self.last_chain = Some(chain.phrase.clone());
            self.office.chains.learn(chain)?;
        }
        Ok(answer)
    }

    /// Starts a new conversation.
    pub fn forget_conversation(&mut self) {
        self.conversation.clear();
    }
}

/// How driving an app ended, for the user.
pub fn told(end: End, is_russian: bool) -> String {
    match end {
        End::Done(text) if text.is_empty() => choose(is_russian, "Готово.", "Done.").into(),
        End::Done(text) => text,
        End::Stopped => choose(is_russian, "Остановилась, компьютер твой.", "Stopped, the computer is yours.").into(),
        End::Refused => choose(is_russian, "Хорошо, не буду.", "All right, I won't.").into(),
        End::Lost(why) => format!("{} {why}", choose(is_russian, "Не получилось.", "That didn't work.")),
    }
}

fn is_complaint(said: &str) -> bool {
    const WORDS: &[&str] = &["не так", "неправильно", "не то", "это не то", "wrong", "that's wrong", "thats wrong", "not that", "that is wrong"];
    WORDS.contains(&plain(said).as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complaints() {
        assert!(is_complaint("Не так!") && is_complaint("Неправильно.") && is_complaint("That's wrong"));
        assert!(!is_complaint("не так давно") && !is_complaint(""));
    }
}
