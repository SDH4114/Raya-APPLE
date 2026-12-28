//! The thread that listens and speaks.

use crate::{
    news::{News, Place, Shared, Sound, Work},
    words,
};
use anyhow::{Result, bail};
use raya_brain::local;
use raya_core::{
    language::Language,
    settings::Settings,
    wake::{Meant, Moment, after_hers, called, cuts_in, meant, yes_or_no},
};
use raya_voice::{Ears, Mouth, Phrase, RATE, Recorder, Speaker, Standby, chime, ears, has_speech, lively};
use serde_json::json;
use std::{
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, RecvTimeoutError},
    time::{Duration, Instant},
};

/// A shorter press opens the window instead.
const TAP: Duration = Duration::from_millis(350);
/// Nobody speaks to a computer for longer.
const LONGEST: f64 = 120.0;
/// So long after an answer she can be spoken to without her name.
const AWAKE: Duration = Duration::from_secs(8);
/// A question is read first, and thought about.
const AWAKE_FOR_ANSWER: Duration = Duration::from_secs(20);
/// Then the name is needed again: a television would talk with her for hours.
const MOST_WITHOUT_NAME: u32 = 4;
/// So often in a row she speaks lower because of a noise. After that it's the noise that has to be lived with.
const MOST_NOISES: u32 = 3;
/// In samples: where a name is said, if one is.
const BEGINNING: usize = RATE * 8 / 5;
/// While she talks or works, whatever is said to her can't wait.
const SOON: Duration = Duration::from_millis(100);
/// How often to try again to get the microphone, or to see whether the speech model may go.
const NOW_AND_THEN: Duration = Duration::from_secs(15);

const SILENCE: &str = "The microphone gives nothing but silence. Is Raya allowed to use it in the system's settings?";

struct Listening {
    recorder: Recorder,
    since: Instant,
    /// The key is held; otherwise a pause ends it.
    is_held: bool,
}

struct Hearing {
    home: PathBuf,
    shared: Shared,
    settings: Settings,
    ears: Option<(PathBuf, Ears)>,
    mouth: Mouth,
    listening: Option<Listening>,
    standby: Option<(Standby, Instant)>,
    /// The microphone gave nothing, and the user was told.
    is_deaf: bool,
    /// What is said until then needs no name.
    awake: Option<Instant>,
    /// Once she has finished talking, she's awake for so long.
    awake_next: Option<Duration>,
    /// Her name was in the phrase that is still going on.
    is_called: bool,
    /// How many things in a row were said without it.
    without_name: u32,
    /// What she was saying herself when the phrase began.
    hers: String,
    noises: u32,
}

pub fn run(home: PathBuf, settings: Settings, shared: Shared, sounds: &Receiver<Sound>) {
    let mut hearing = Hearing {
        home,
        shared,
        settings,
        ears: None,
        mouth: Mouth::default(),
        listening: None,
        standby: None,
        is_deaf: false,
        awake: None,
        awake_next: None,
        is_called: false,
        without_name: 0,
        hers: String::new(),
        noises: 0,
    };
    hearing.mouth.set_speaker(speaker(&hearing.home, &hearing.settings), Duration::from_secs(hearing.settings.rest_after));
    let mut result = hearing.tick();
    loop {
        if let Err(error) = result {
            hearing.listening = None;
            hearing.shared.page(json!({ "listening": false, "error": error.to_string() }));
        }
        result = match sounds.recv_timeout(hearing.wait()) {
            Ok(sound) => hearing.take(sound).and_then(|()| hearing.tick()),
            Err(RecvTimeoutError::Timeout) => hearing.tick(),
            Err(RecvTimeoutError::Disconnected) => return,
        };
    }
}

/// The languages spoken here: those that were set, or that of the window with those of the system.
pub fn languages(settings: &Settings) -> Vec<String> {
    if !settings.voice.languages.is_empty() {
        return settings.voice.languages.clone();
    }
    let mut all: Vec<String> =
        sys_locale::get_locales().filter_map(|l| Some(l.split(['-', '_']).next()?.to_lowercase())).filter(|l| l.len() == 2).collect();
    all.push(words::own(settings).code().into());
    all.sort();
    all.dedup();
    all
}

/// The model that understands speech, and where it is or will be.
pub struct Speech {
    pub name: String,
    pub file: PathBuf,
    /// None: a file of the user's own.
    pub known: Option<&'static ears::Model>,
}

pub fn speech(home: &Path, settings: &Settings) -> Speech {
    let own = Path::new(&settings.voice.model);
    if own.is_absolute() {
        let name = own.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        return Speech { name, file: own.into(), known: None };
    }
    let model = ears::model(&settings.voice.model, &languages(settings));
    Speech { name: model.name.into(), file: local::folder(home).join(model.file), known: Some(model) }
}

/// The lively voice, if one was chosen and it's there. Else she speaks with the system's.
pub fn speaker(home: &Path, settings: &Settings) -> Option<Speaker> {
    let voice = lively::VOICES.iter().find(|v| **v == settings.voice.speaker)?;
    let (library, model) = raya_brain::lively::files(home)?;
    Some(Speaker { files: lively::Files { library, model }, voice: (*voice).into() })
}

/// The one for the languages spoken here, whatever is chosen.
pub fn suited(settings: &Settings) -> &'static ears::Model {
    ears::model("", &languages(settings))
}

/// For the speech model. Someone with an English system may still speak another language to it.
fn expected(settings: &Settings) -> Vec<String> {
    let all = languages(settings);
    if settings.voice.languages.is_empty() && all == ["en"] { vec![] } else { all }
}

impl Hearing {
    fn language(&self, text: &str) -> Language {
        Language::of(text, words::own(&self.settings))
    }

    /// Until the next look: often only while there's something to show.
    fn wait(&mut self) -> Duration {
        if self.listening.is_some() || self.is_called {
            Duration::from_millis(50)
        } else if self.awake_next.is_some() || self.mouth.is_speaking() {
            SOON
        } else if let Some(until) = self.awake {
            // A phrase that began in time may still go on after it.
            until.saturating_duration_since(Instant::now()).clamp(Duration::from_millis(200), NOW_AND_THEN)
        } else if self.ears.is_some() || self.settings.voice.wakes {
            NOW_AND_THEN
        } else {
            Duration::from_secs(86_400)
        }
    }

    fn take(&mut self, sound: Sound) -> Result<()> {
        match sound {
            Sound::Down => self.start(true)?,
            Sound::Up => {
                if let Some(listening) = self.listening.take_if(|l| l.is_held) {
                    if listening.since.elapsed() < TAP {
                        self.shared.page(json!({ "listening": false }));
                    } else {
                        self.understand(listening.recorder)?;
                    }
                }
            }
            Sound::Click => match self.listening.take() {
                Some(listening) => self.understand(listening.recorder)?,
                None => self.start(false)?,
            },
            Sound::Cancel => {
                self.mouth.stop();
                self.sleep();
                if self.listening.take().is_some() {
                    self.shared.page(json!({ "listening": false }));
                }
            }
            Sound::Speak(text) => self.say(&text)?,
            Sound::Answer { text, begins, ends } => {
                if self.settings.voice.answers_aloud {
                    if begins { self.say(&text)? } else { self.mouth.add(&text) }
                }
                let goes_on = ends && self.standby.is_some() && self.without_name < MOST_WITHOUT_NAME;
                self.awake_next = goes_on.then_some(AWAKE);
            }
            Sound::Ask(text) => {
                if self.settings.voice.answers_aloud {
                    self.say(&format!("{text}. {}", self.language(&text).say("Да или нет?", "Yes or no?")))?;
                }
                self.awake_next = self.standby.is_some().then_some(AWAKE_FOR_ANSWER);
            }
            Sound::Overheard => {
                if self.mouth.is_speaking() {
                    self.hers = self.mouth.said().into();
                    if self.noises < MOST_NOISES && self.standby.as_ref().is_some_and(|(standby, _)| standby.is_in_phrase()) {
                        self.mouth.lower(true);
                    }
                }
                if let Some(phrase) = self.standby.as_ref().and_then(|(standby, _)| standby.take()) {
                    self.overheard(&phrase)?;
                }
                // Not all in one go: on a slow computer there is always another by then, and what she's to say next would wait.
                if self.standby.as_ref().is_some_and(|(standby, _)| standby.has_more()) {
                    self.shared.sound(Sound::Overheard);
                }
                // Somebody speaks: the model gets ready meanwhile.
                if self.standby.is_some() {
                    let file = speech(&self.home, &self.settings).file;
                    self.wake(&file)?;
                }
            }
            Sound::Settings(settings) => {
                self.settings = *settings;
                self.is_deaf = false;
                self.mouth.set_speaker(speaker(&self.home, &self.settings), Duration::from_secs(self.settings.rest_after));
                // Another model was chosen: this one gives its memory back.
                let file = speech(&self.home, &self.settings).file;
                self.ears.take_if(|(of, _)| *of != file);
            }
        }
        Ok(())
    }

    fn say(&mut self, text: &str) -> Result<()> {
        self.mouth.say(text, self.language(text));
        // Somebody may want to interrupt her: then it's too late to begin loading the model.
        if self.standby.is_some() {
            let file = speech(&self.home, &self.settings).file;
            self.wake(&file)?;
        }
        Ok(())
    }

    fn start(&mut self, is_held: bool) -> Result<()> {
        // She doesn't talk over the user, nor listen to herself.
        self.mouth.stop();
        self.sleep();
        let file = speech(&self.home, &self.settings).file;
        if !file.is_file() {
            self.shared.page(json!({ "needs": "speech" }));
            return Ok(());
        }
        self.listening = Some(Listening { recorder: Recorder::start()?, since: Instant::now(), is_held });
        self.shared.page(json!({ "listening": true }));
        // It gets ready while one speaks.
        self.wake(&file)?;
        self.clear_throat();
        Ok(())
    }

    /// Her voice gets ready while the user speaks.
    fn clear_throat(&self) {
        if self.settings.voice.answers_aloud {
            self.mouth.get_ready();
        }
    }

    fn wake(&mut self, file: &Path) -> Result<&mut Ears> {
        if self.ears.as_mut().is_none_or(|(of, ears)| of != file || !ears.is_alive()) {
            self.ears = None;
            self.ears = Some((file.into(), Ears::start(file)?));
        }
        self.ears.as_mut().map(|(_, ears)| ears).ok_or_else(|| anyhow::anyhow!("no ears"))
    }

    fn tick(&mut self) -> Result<()> {
        let rest = Duration::from_secs(self.settings.rest_after);
        self.ears.take_if(|(_, ears)| self.listening.is_none() && ears.is_idle(rest));
        self.stand_by()?;
        if let Some((standby, _)) = &self.standby {
            standby.look_often(self.mouth.is_speaking() || self.shared.is_busy());
        }
        if let Some(length) = self.awake_next.take_if(|_| !self.mouth.is_speaking())
            && let Some((standby, _)) = &self.standby
        {
            // What is left of her own voice, unless somebody is just calling her.
            if !self.is_called {
                standby.forget();
                self.hers.clear();
            }
            self.awake = Some(Instant::now() + length);
            self.shared.page(json!({ "awake": true }));
        }
        let is_talked_to = self.standby.as_ref().is_some_and(|(standby, _)| standby.is_in_phrase());
        if self.awake.is_some_and(|until| Instant::now() > until) && !is_talked_to {
            self.sleep();
        }
        if self.is_called
            && let Some((standby, _)) = &self.standby
        {
            self.shared.page(json!({ "level": standby.level() }));
        }
        let Some(listening) = &self.listening else { return Ok(()) };
        let recorder = &listening.recorder;
        self.shared.page(json!({ "level": recorder.level() }));
        let seconds = recorder.seconds();
        let is_over = !listening.is_held && (recorder.is_over(1.3) || seconds > 10.0 && !recorder.is_over(0.0));
        if (is_over || seconds > LONGEST || recorder.is_broken())
            && let Some(listening) = self.listening.take()
        {
            self.understand(listening.recorder)?;
        }
        Ok(())
    }

    /// Opens the microphone for her name, or closes it, as the settings say.
    fn stand_by(&mut self) -> Result<()> {
        let is_wanted = self.settings.voice.wakes && speech(&self.home, &self.settings).file.is_file();
        self.standby.take_if(|(standby, _)| !is_wanted || standby.is_broken());
        // Opened anew each time: the permission may have come meanwhile, and an old stream stays silent. Said only once.
        let is_silent = |(standby, since): &mut (Standby, Instant)| !standby.has_sound() && since.elapsed() > NOW_AND_THEN / 3;
        if self.standby.take_if(is_silent).is_some() && !std::mem::replace(&mut self.is_deaf, true) {
            bail!(SILENCE);
        }
        if self.standby.is_none() {
            self.is_called = false;
        }
        if is_wanted && self.standby.is_none() {
            let shared = self.shared.clone();
            match Standby::start(self.mouth.played(), move || shared.sound(Sound::Overheard)) {
                Ok(standby) => self.standby = Some((standby, Instant::now())),
                Err(_) if self.is_deaf => (),
                Err(error) => {
                    self.is_deaf = true;
                    return Err(error);
                }
            }
        }
        Ok(())
    }

    fn sleep(&mut self) {
        self.awake_next = None;
        if self.awake.take().is_some() {
            self.shared.page(json!({ "awake": false }));
        }
    }

    /// "Raya, stop": she's silent, and lets go of what she was doing.
    fn hush(&mut self) {
        self.mouth.stop();
        self.sleep();
        self.noises = 0;
        if self.shared.is_busy() {
            self.shared.stop();
        }
    }

    /// Whether her name was in it.
    fn phrase_is_over(&mut self) -> bool {
        self.hers.clear();
        let was_called = std::mem::take(&mut self.is_called);
        if was_called {
            self.shared.page(json!({ "listening": false }));
        }
        was_called
    }

    fn overheard(&mut self, phrase: &Phrase) -> Result<()> {
        // The key is held: that goes another way.
        if self.listening.is_some() {
            return Ok(());
        }
        let file = speech(&self.home, &self.settings).file;
        let languages = expected(&self.settings);
        let text = self.wake(&file)?.hear(&phrase.samples, &languages)?;
        let own = words::own(&self.settings);
        if !phrase.is_over {
            let mut is_for_her = called(&text).is_some();
            let is_speaking = self.mouth.is_speaking();
            if is_speaking || self.shared.is_busy() {
                match cuts_in(&text, &self.hers, own) {
                    Meant::Stop => {
                        self.hush();
                        self.phrase_is_over();
                        if let Some((standby, _)) = &self.standby {
                            standby.forget();
                        }
                        return Ok(());
                    }
                    meant => is_for_her = meant == Meant::Called,
                }
                if is_for_her {
                    self.mouth.stop();
                } else if !text.is_empty() {
                    self.mouth.lower(false);
                }
            }
            if let Some((standby, _)) = self.standby.as_ref().filter(|_| is_for_her || self.awake.is_some()) {
                standby.hold();
            }
            if is_for_her && !std::mem::replace(&mut self.is_called, true) {
                self.shared.tell(News::Called);
                self.shared.page(json!({ "listening": true }));
                self.clear_throat();
            }
            return Ok(());
        }
        let mut text = after_hers(&text, &self.hers).to_string();
        // In a whole phrase her own voice may cover the name, and a slow computer has no time for each look. So the beginning
        // is listened to by itself.
        if self.mouth.is_speaking()
            && !self.is_called
            && !text.is_empty()
            && called(&text).is_none()
            && called(&self.hers).is_none()
            && let Some(beginning) = phrase.samples.get(..BEGINNING)
            && called(&self.wake(&file)?.hear(beginning, &languages)?).is_some()
        {
            text = format!("Рая, {text}");
        }
        let was_called = self.phrase_is_over();
        let now = Moment {
            is_awake: was_called || self.awake.is_some(),
            is_asking: self.shared.is_asking(),
            is_busy: self.shared.is_busy(),
            is_speaking: self.mouth.is_speaking(),
        };
        let has_name = called(&text).is_some();
        let meant = meant(&text, now, own);
        if meant != Meant::Nothing {
            self.mouth.stop();
            self.noises = 0;
        }
        match meant {
            Meant::Nothing => {
                self.noises += u32::from(now.is_speaking);
                self.mouth.lower(false);
            }
            Meant::Called => {
                self.without_name = 0;
                self.shared.tell(News::Called);
                chime();
                self.awake_next = Some(if now.is_asking { AWAKE_FOR_ANSWER } else { AWAKE });
            }
            Meant::Do(text) => {
                self.without_name = if was_called || has_name { 0 } else { self.without_name + 1 };
                self.sleep();
                self.shared.tell(News::Called);
                self.shared.page(json!({ "heard": text }));
                self.shared.work(Work::Say { text, aloud: true });
            }
            Meant::Answer(yes) => {
                self.sleep();
                self.shared.answer(yes);
            }
            Meant::Stop => self.hush(),
            Meant::Enough => {
                self.sleep();
                self.shared.tell(News::Place(Place::Hidden));
            }
        }
        Ok(())
    }

    fn understand(&mut self, recorder: Recorder) -> Result<()> {
        let samples = recorder.finish();
        self.shared.page(json!({ "listening": false, "understanding": true }));
        // Without the permission macOS gives exact zeros, not an error. A real microphone always has some noise.
        if !samples.is_empty() && samples.iter().all(|s| *s == 0.0) {
            self.shared.page(json!({ "understanding": false }));
            bail!(SILENCE);
        }
        if !has_speech(&samples) {
            self.shared.page(json!({ "understanding": false, "silence": true }));
            return Ok(());
        }
        let file = speech(&self.home, &self.settings).file;
        let languages = expected(&self.settings);
        let text = self.wake(&file)?.hear(&samples, &languages)?;
        self.shared.page(json!({ "understanding": false }));
        if text.is_empty() {
            self.shared.page(json!({ "silence": true }));
        } else if self.shared.is_asking() {
            // Anything but a clear yes or no leaves the question open.
            match yes_or_no(&text, words::own(&self.settings)) {
                Some(yes) => drop(self.shared.answer(yes)),
                None => self.shared.page(json!({ "note": text })),
            }
        } else {
            self.shared.page(json!({ "heard": text }));
            self.shared.work(Work::Say { text, aloud: true });
        }
        Ok(())
    }
}
