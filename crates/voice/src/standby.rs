//! Listening all the time, for her name. Loudness alone decides when somebody speaks, which costs next to nothing; only what was
//! said then goes to the speech model. No sound is kept: a phrase lives in memory until it's understood.

use crate::{RATE, echo::Echo, microphone::Microphone, player::Played};
use anyhow::Result;
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

/// 20 ms.
const FRAME: usize = RATE / 50;
/// What comes just before the first loud moment belongs to the word: many begin softly.
const BEFORE: usize = RATE * 2 / 5;
/// A knock or a key on the keyboard is shorter than this, in frames.
const SHORTEST: usize = 5;
/// So long a pause ends a phrase, in frames.
const PAUSE: usize = 45;
/// By then the name has been said, if it was. A look at that time lets her show that she listens.
const EARLY: usize = RATE * 8 / 5;
/// While she talks or works a "stop" can't wait: a look so often, in frames, at the last few seconds.
const OFTEN: usize = 20;
const LAST: usize = RATE * 2;
/// A television never pauses. Such phrases are cut, and a bit of the end stays, in case the name was just being said.
const LONGEST: usize = RATE * 12;
/// What's meant for her may be long, such as a letter.
const LONGEST_HELD: usize = RATE * 120;
const OVERLAP: usize = RATE * 3 / 2;
/// Below this it's quiet in any room.
const LEAST: f32 = 0.003;

#[derive(Debug, PartialEq)]
pub struct Phrase {
    pub samples: Vec<f32>,
    /// `false`: more is being said.
    pub is_over: bool,
}

/// Cuts sound into phrases as it comes in.
pub struct Phrases {
    noise: f32,
    /// How loud it is right now, and was in this phrase.
    level: f32,
    loudest: f32,
    /// Less than a frame, for next time.
    rest: Vec<f32>,
    /// The phrase so far, or the last moment before one.
    kept: Vec<f32>,
    is_phrase: bool,
    is_shown: bool,
    is_often: bool,
    /// Frames since the phrase began.
    length: usize,
    /// It's for her, so it's kept whole.
    is_held: bool,
    /// Loud frames in a row before a phrase, quiet ones in it.
    count: usize,
    ready: VecDeque<Phrase>,
    has_sound: bool,
}

impl Default for Phrases {
    fn default() -> Self {
        Self {
            noise: LEAST,
            level: 0.0,
            loudest: 0.0,
            rest: vec![],
            kept: vec![],
            is_phrase: false,
            is_shown: false,
            is_often: false,
            length: 0,
            is_held: false,
            count: 0,
            ready: VecDeque::new(),
            has_sound: false,
        }
    }
}

impl Phrases {
    /// `true`: somebody began to speak, or there is something to take.
    pub fn add(&mut self, samples: &[f32]) -> bool {
        let before = self.ready.len();
        self.rest.extend_from_slice(samples);
        let all = std::mem::take(&mut self.rest);
        let (frames, rest) = all.as_chunks::<FRAME>();
        let was_phrase = self.is_phrase;
        frames.iter().for_each(|f| self.frame(f));
        self.rest.extend_from_slice(rest);
        // Nobody takes them any more, or not fast enough: the newest matter.
        while self.ready.len() > 4 {
            self.ready.pop_front();
        }
        self.ready.len() > before || self.is_phrase && !was_phrase
    }

    pub fn take(&mut self) -> Option<Phrase> {
        self.ready.pop_front()
    }

    /// Whether a phrase is to be looked at again and again while it's being said.
    pub fn look_often(&mut self, is_often: bool) {
        self.is_often = is_often;
    }

    fn frame(&mut self, frame: &[f32]) {
        let level = (frame.iter().map(|s| s * s).sum::<f32>() / frame.len() as f32).sqrt();
        self.level = level;
        self.has_sound |= level > 0.0;
        // Once it's a phrase, softer endings of words belong to it, but not the music behind them.
        self.loudest = if self.is_phrase { level.max(self.loudest * 0.998) } else { 0.0 };
        let is_loud = level > (self.noise * if self.is_phrase { 1.8 } else { 2.5 }).max(LEAST).max(self.loudest * 0.25);
        // Quiet is believed at once. A steady hum, or music, takes seconds to count as quiet.
        self.noise += (level - self.noise) * if level < self.noise { 0.2 } else { 0.004 };
        self.kept.extend_from_slice(frame);
        if !self.is_phrase {
            self.count = if is_loud { self.count + 1 } else { 0 };
            self.is_phrase = self.count >= SHORTEST;
            if self.is_phrase {
                (self.count, self.length, self.is_shown, self.is_held) = (0, 0, false, false);
            } else {
                let most = self.kept.len().saturating_sub(BEFORE + self.count * FRAME);
                self.kept.drain(..most);
            }
            return;
        }
        self.count = if is_loud { 0 } else { self.count + 1 };
        self.length += 1;
        if self.count >= PAUSE {
            self.ready.push_back(Phrase { samples: std::mem::take(&mut self.kept), is_over: true });
            (self.is_phrase, self.count) = (false, 0);
        } else if self.kept.len() >= if self.is_held { LONGEST_HELD } else { LONGEST } {
            let end = self.kept.split_off(self.kept.len() - OVERLAP);
            self.ready.push_back(Phrase { samples: std::mem::replace(&mut self.kept, end), is_over: false });
        } else if self.is_often && self.length.is_multiple_of(OFTEN) {
            let from = self.kept.len().saturating_sub(LAST);
            // A slow computer hasn't come to the last look yet: this one shows the same, and more.
            self.ready.retain(|p| p.is_over);
            self.is_shown = true;
            self.ready.push_back(Phrase { samples: self.kept[from..].to_vec(), is_over: false });
        } else if self.kept.len() >= EARLY && !self.is_shown && is_loud {
            self.is_shown = true;
            self.ready.push_back(Phrase { samples: self.kept.clone(), is_over: false });
        }
    }

    fn forget(&mut self) {
        // What the room sounds like stays true.
        *self = Self { noise: self.noise, has_sound: self.has_sound, is_often: self.is_often, ..Default::default() };
    }
}

/// The microphone, on for as long as this value lives.
pub struct Standby {
    phrases: Arc<Mutex<Phrases>>,
    microphone: Microphone,
}

impl Standby {
    /// `on_phrase` is called, on the microphone's thread, when somebody begins to speak and when there is something to `take`.
    /// What she plays herself is taken out of what's heard.
    pub fn start(played: Played, on_phrase: impl Fn() + Send + 'static) -> Result<Self> {
        let phrases = Arc::new(Mutex::new(Phrases::default()));
        let own = phrases.clone();
        let (mut echo, mut clean) = (Echo::default(), vec![]);
        let microphone = Microphone::open(move |samples| {
            played.give(&mut echo);
            clean.clear();
            echo.clean(samples, &mut clean);
            if lock(&own).add(&clean) {
                on_phrase();
            }
        })?;
        Ok(Self { phrases, microphone })
    }

    pub fn take(&self) -> Option<Phrase> {
        lock(&self.phrases).take()
    }
    pub fn has_more(&self) -> bool {
        !lock(&self.phrases).ready.is_empty()
    }
    /// Keeps the phrase that is being said whole, however long it gets.
    pub fn hold(&self) {
        lock(&self.phrases).is_held = true;
    }
    pub fn look_often(&self, is_often: bool) {
        lock(&self.phrases).look_often(is_often);
    }
    /// Lets go of what was heard so far: her own voice, say.
    pub fn forget(&self) {
        lock(&self.phrases).forget();
    }
    /// Somebody is speaking right now.
    pub fn is_in_phrase(&self) -> bool {
        lock(&self.phrases).is_phrase
    }
    /// How loud it is, from 0 to 1, for showing.
    pub fn level(&self) -> f32 {
        crate::microphone::shown(20.0 * lock(&self.phrases).level.max(1e-6).log10())
    }
    /// Without the permission macOS gives exact zeros, not an error. A real microphone always has some noise.
    pub fn has_sound(&self) -> bool {
        lock(&self.phrases).has_sound
    }
    pub fn is_broken(&self) -> bool {
        self.microphone.is_broken()
    }
}

fn lock(phrases: &Mutex<Phrases>) -> MutexGuard<'_, Phrases> {
    phrases.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tone as loud as asked for each part, in seconds, given in uneven pieces, as microphones do.
    fn hear(phrases: &mut Phrases, parts: &[(f64, f32)]) -> Vec<Phrase> {
        let sound: Vec<f32> = parts
            .iter()
            .flat_map(|(seconds, loud)| (0..(seconds * RATE as f64) as usize).map(move |i| (i as f32 * 0.3).sin() * loud))
            .collect();
        let mut found = vec![];
        for piece in sound.chunks(471) {
            phrases.add(piece);
            found.extend(phrases.ready.drain(..));
        }
        found
    }
    fn seconds(phrase: &Phrase) -> f64 {
        phrase.samples.len() as f64 / RATE as f64
    }

    #[test]
    fn a_phrase_with_its_first_sound() {
        let mut phrases = Phrases::default();
        let found = hear(&mut phrases, &[(3.0, 0.001), (1.0, 0.1), (2.0, 0.001)]);
        assert_eq!(found.len(), 1, "{}", found.len());
        // The moment before, the word, and the pause.
        assert!(found[0].is_over && (2.2..2.5).contains(&seconds(&found[0])), "{}", seconds(&found[0]));
        // In a quiet room nothing is kept but that moment.
        assert!(phrases.kept.len() <= BEFORE + FRAME);
    }

    #[test]
    fn a_long_one_is_shown_early() {
        let found = hear(&mut Phrases::default(), &[(1.0, 0.001), (4.0, 0.1), (1.5, 0.001)]);
        assert_eq!(found.iter().map(|p| p.is_over).collect::<Vec<_>>(), [false, true]);
        assert!(seconds(&found[0]) < 1.7 && seconds(&found[1]) > 4.8);
    }

    #[test]
    fn while_she_talks_each_moment_is_looked_at() {
        let mut phrases = Phrases { is_often: true, ..Default::default() };
        let found = hear(&mut phrases, &[(1.0, 0.001), (0.4, 0.1), (0.2, 0.001)]);
        // "Stop" is known before the pause after it is over.
        assert!(found.len() == 1 && !found[0].is_over && seconds(&found[0]) > 0.8, "{}", found.len());
        let long = hear(&mut phrases, &[(6.0, 0.1), (1.5, 0.001)]);
        assert!(long.len() > 12 && long.last().unwrap().is_over);
        assert!(long.iter().filter(|p| !p.is_over).all(|p| seconds(p) <= 3.0));
        // Where nobody has time to look, only the newest waits.
        phrases.add(&[0.001; RATE]);
        phrases.add(&(0..RATE * 2).map(|n| (n as f32 * 0.3).sin() * 0.1).collect::<Vec<_>>());
        assert_eq!(phrases.ready.len(), 1);
    }

    #[test]
    fn noises_are_no_phrases() {
        let mut phrases = Phrases::default();
        // Typing, then a fan that starts and stays.
        let typing: Vec<(f64, f32)> = (0..40).flat_map(|_| [(0.04, 0.1), (0.15, 0.001)]).collect();
        assert_eq!(hear(&mut phrases, &typing), []);
        assert_eq!(hear(&mut phrases, &[(20.0, 0.0025)]), []);
        assert!(phrases.has_sound);
    }

    #[test]
    fn a_television_is_cut_and_gets_used_to() {
        let mut phrases = Phrases::default();
        let found = hear(&mut phrases, &[(1.0, 0.001), (60.0, 0.05)]);
        assert!((2..=5).contains(&found.len()) && found.iter().all(|p| seconds(p) <= 12.1), "{}", found.len());
        // A letter to her is as long, and kept whole.
        let mut held = Phrases::default();
        hear(&mut held, &[(1.0, 0.001), (2.0, 0.1)]);
        held.is_held = true;
        let sentences: Vec<(f64, f32)> = (0..8).flat_map(|_| [(2.0, 0.1), (0.3, 0.001)]).chain([(1.0, 0.001)]).collect();
        let whole = hear(&mut held, &sentences);
        assert!(whole.len() == 1 && whole[0].is_over && seconds(&whole[0]) > 18.0);
        // Someone louder is still heard over it.
        let over = hear(&mut phrases, &[(1.0, 0.4), (1.5, 0.05)]);
        assert!(over.last().is_some_and(|p| p.is_over), "{}", over.len());
    }

    #[test]
    fn what_was_forgotten_does_not_come() {
        let mut phrases = Phrases::default();
        hear(&mut phrases, &[(1.0, 0.001), (1.0, 0.1)]);
        phrases.forget();
        assert_eq!(hear(&mut phrases, &[(3.0, 0.001)]), []);
        assert!(
            !Phrases::default().has_sound && {
                phrases.add(&[0.0; 640]);
                phrases.has_sound
            }
        );
    }
}
