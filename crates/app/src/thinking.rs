//! The thread that thinks: it owns Raya, answers, reminds, and changes settings.

use crate::{
    autostart,
    hearing::{Speech, speaker, speech, suited},
    news::{News, Place, Shared, Sound, Work},
    raya::{Face, Raya, Status},
    words,
};
use anyhow::{Context, Result, bail};
use chrono::Local;
use raya_brain::{
    download,
    local::{self, Which},
    own, services,
};
use raya_core::{
    budget::Size,
    language::{Language, fill},
    settings::{Keys, Prefers, Settings},
    when,
};
use raya_hands as hands;
use raya_voice::{
    Ears, RATE, ears,
    lively::{self, Lively},
};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{Receiver, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};

/// Raya's face in the window.
struct Shown<'a> {
    shared: &'a Shared,
    is_driving: bool,
    /// It was said, not written. Then a question is asked aloud too: there may be no hand free for the mouse.
    is_aloud: bool,
    /// What is written of the answer, but not spoken yet.
    unsaid: String,
    has_begun: bool,
}

impl Shown<'_> {
    /// Nobody who said "stop" wants to hear any more of it.
    fn speak(&mut self, text: String, ends: bool) {
        if self.is_aloud && !self.shared.is_stopped() {
            let begins = !std::mem::replace(&mut self.has_begun, true);
            self.shared.sound(Sound::Answer { text, begins, ends });
        }
    }
}

impl Face for Shown<'_> {
    fn status(&mut self, status: Status) {
        let name = match status {
            Status::Waking => "waking",
            Status::Thinking => "thinking",
            Status::Driving => {
                // The app she's going to use needs the keyboard.
                self.is_driving = true;
                self.shared.tell(News::Place(Place::Corner));
                thread::sleep(Duration::from_millis(250));
                if hands::has_mouse_and_keys() { "driving" } else { "asking" }
            }
        };
        self.shared.page(json!({ "status": name }));
    }
    fn text(&mut self, piece: &str) {
        self.shared.page(json!({ "text": piece }));
        // She doesn't wait with speaking until all of it is written.
        self.unsaid += piece;
        let whole = raya_voice::whole(&self.unsaid);
        if whole > 0 {
            let rest = self.unsaid.split_off(whole);
            let text = std::mem::replace(&mut self.unsaid, rest);
            self.speak(text, false);
        }
    }
    fn step(&mut self, what: &str) {
        self.shared.page(json!({ "step": what }));
    }
    fn ask(&mut self, what: &str) -> bool {
        let answer = self.shared.ask();
        self.shared.page(json!({ "ask": what }));
        if self.is_aloud {
            self.shared.tell(News::Called);
            self.shared.sound(Sound::Ask(what.into()));
        } else if !self.is_driving {
            self.shared.tell(News::Place(Place::Center));
        }
        // Nobody there means no.
        let yes = answer.recv_timeout(Duration::from_secs(120)).unwrap_or(false);
        self.shared.answer(false);
        self.shared.page(json!({ "ask": null }));
        if self.is_driving {
            // A click on the answer may have taken the keyboard from the app.
            self.shared.tell(News::Place(Place::Corner));
            thread::sleep(Duration::from_millis(250));
        }
        yes
    }
    fn make_room(&mut self, place: (f64, f64)) {
        let is_in_the_way = self.shared.covers(place);
        self.shared.tell(News::Near(place));
        if is_in_the_way {
            thread::sleep(Duration::from_millis(200));
        }
    }
    fn hide(&mut self) {
        // A Mac leaves out whatever is Raya's by itself.
        if self.shared.has_ball && !cfg!(target_os = "macos") {
            self.shared.tell(News::Unseen);
            thread::sleep(Duration::from_millis(120));
        }
    }
    fn is_stopped(&self) -> bool {
        self.shared.is_stopped()
    }
}

struct Thinking {
    home: PathBuf,
    raya: Raya,
    shared: Shared,
    /// What is being downloaded, and whether it's to stop.
    downloads: HashMap<String, Arc<AtomicBool>>,
}

pub fn run(home: PathBuf, raya: Raya, shared: Shared, works: &Receiver<Work>) {
    let mut thinking = Thinking { home, raya, shared, downloads: HashMap::new() };
    loop {
        match works.recv_timeout(thinking.wait()) {
            Ok(work) => {
                if let Err(error) = thinking.take(work) {
                    thinking.shared.page(json!({ "error": error.to_string() }));
                }
            }
            Err(RecvTimeoutError::Timeout) => (),
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let rest = Duration::from_secs(thinking.raya.office.settings.rest_after);
        thinking.raya.minds.rest(rest);
        thinking.remind();
    }
}

impl Thinking {
    /// Until the next reminder, but not for long: one can be set from the command line meanwhile.
    fn wait(&self) -> Duration {
        let next = self.raya.office.reminders.coming().ok().and_then(|c| c.first().map(|r| r.next_run));
        let until = next.and_then(|n| (n - chrono::Utc::now()).to_std().ok().or(Some(Duration::ZERO))).unwrap_or(Duration::MAX);
        until.saturating_add(Duration::from_millis(50)).min(Duration::from_secs(60))
    }

    fn remind(&mut self) {
        for reminder in self.raya.office.reminders.due(Local::now()).unwrap_or_default() {
            self.shared.page(json!({ "reminder": reminder.message }));
            self.shared.tell(News::Place(Place::Corner));
            let language = Language::of(&reminder.message, words::own(&self.raya.office.settings));
            let text = fill(language.say("Напоминаю: {}", "Reminder: {}"), &[&reminder.message]);
            self.shared.sound(Sound::Speak(text));
        }
    }

    fn take(&mut self, work: Work) -> Result<()> {
        match work {
            Work::Say { text, aloud } => {
                self.shared.begin();
                self.shared.page(json!({ "busy": true }));
                let mut face = Shown { shared: &self.shared, is_driving: false, is_aloud: aloud, unsaid: String::new(), has_begun: false };
                let answer = self.raya.reply(&text, &mut face);
                self.shared.end();
                let language = Language::of(&text, words::own(&self.raya.office.settings));
                let (key, answer) = match answer {
                    Ok(answer) => ("done", answer),
                    Err(error) => ("error", error.to_string()),
                };
                self.shared.page(json!({ "busy": false, key: &answer }));
                let text = match key {
                    "error" => words::translate(&answer, language),
                    // The rest of what she's saying already.
                    _ if face.has_begun => std::mem::take(&mut face.unsaid),
                    _ => answer,
                };
                face.speak(text, true);
            }
            Work::Refresh => {
                self.raya.office.settings = Settings::load(&self.home)?;
                self.show()?;
            }
            Work::Page(message) => self.change(&message)?,
        }
        Ok(())
    }

    fn save(&mut self, change: impl FnOnce(&mut Settings)) -> Result<()> {
        change(&mut self.raya.office.settings);
        self.raya.office.settings.save(&self.home)?;
        self.shared.sound(Sound::Settings(Box::new(self.raya.office.settings.clone())));
        Ok(())
    }

    fn change(&mut self, message: &Value) -> Result<()> {
        let text = |name: &str| message[name].as_str().unwrap_or_default().trim();
        match text("do") {
            "settings" => self.show()?,
            "prefers" => {
                let local = text("value") == "local";
                self.save(|s| s.brain.prefers = if local { Prefers::Local } else { Prefers::Auto })?;
                self.show()?;
            }
            "local" => {
                let size = text("value").to_string();
                self.save(|s| s.brain.local = size)?;
                self.raya.minds.rest(Duration::ZERO);
                self.show()?;
            }
            "speech" => {
                let chosen = text("value").to_string();
                self.save(|s| s.voice.model = chosen)?;
                self.show()?;
            }
            "speaker" => {
                let chosen = text("value").to_string();
                self.save(|s| s.voice.speaker = chosen)?;
                self.show()?;
                // How it sounds is what one wants to know.
                let language = words::own(&self.raya.office.settings);
                self.shared.sound(Sound::Speak(
                    language.say("Привет, я Рая. Теперь говорю так.", "Hi, I'm Raya. This is how I sound now.").into(),
                ));
            }
            "switch" => {
                let on = message["value"].as_bool().unwrap_or_default();
                match text("name") {
                    "aloud" => self.save(|s| s.voice.answers_aloud = on)?,
                    "wakes" => self.save(|s| s.voice.wakes = on)?,
                    "rehearses" => self.save(|s| s.rehearses = on)?,
                    "savesPower" => self.save(|s| s.saves_power = on)?,
                    "ball" => self.save(|s| s.ball.shows = on)?,
                    "walks" => self.save(|s| s.ball.walks = on)?,
                    "autostart" => autostart::set(on)?,
                    _ => (),
                }
                if matches!(text("name"), "ball" | "walks") {
                    self.shared.tell(News::Ball(self.raya.office.settings.ball));
                }
                self.show()?;
            }
            "place" => {
                let place = (message["x"].as_f64().context("no place")?, message["y"].as_f64().context("no place")?);
                self.save(|s| s.ball.place = Some(place))?;
            }
            "window" => {
                let window = serde_json::from_value(message["value"].clone())?;
                self.save(|s| s.window = window)?;
            }
            "language" => {
                let code = text("value").to_string();
                self.save(|s| s.language = code)?;
                self.shared.tell(News::Language(words::own(&self.raya.office.settings), text("view").into()));
            }
            "shortcut" => {
                let shortcut = text("value").to_string();
                self.save(|s| s.shortcut = shortcut.clone())?;
                self.shared.tell(News::Shortcut(shortcut));
            }
            "connect" => self.connect(text("service"), text("key"), text("url"))?,
            "model" => {
                let (service, model, url) = (text("service").to_string(), text("value").to_string(), text("url").to_string());
                self.save(|s| {
                    s.brain.prefers = Prefers::Auto;
                    s.brain.service = service;
                    s.brain.model = model;
                    if !url.is_empty() {
                        s.brain.url = url;
                    }
                })?;
                self.show()?;
            }
            "forget" => {
                self.raya.office.chains.forget(text("value"))?;
                self.show()?;
            }
            "cancel" => {
                self.raya.office.reminders.cancel(text("value"))?;
                self.show()?;
            }
            "download" => self.download(text("value"))?,
            "halt" => {
                if let Some(halt) = self.downloads.get(text("value")) {
                    halt.store(true, Relaxed);
                }
            }
            "search" => {
                let (shared, words) = (self.shared.clone(), text("value").to_string());
                thread::spawn(move || {
                    let (found, wrong) = own::search(&words).map_or_else(|e| (vec![], Some(e.to_string())), |found| (found, None));
                    shared.page(json!({ "found": found, "wrong": wrong }));
                });
            }
            "allow" => {
                if text("value") == "see" {
                    hands::ask_to_see()
                } else {
                    hands::ask_to_drive()
                }
                self.watch();
            }
            other => bail!("unknown: {other}"),
        }
        Ok(())
    }

    /// Checks the key by asking for the models, and only then keeps it.
    fn connect(&mut self, id: &str, key: &str, url: &str) -> Result<()> {
        let service = services::find(id).context("There is no such service.")?;
        let mut keys = Keys::load(&self.home)?;
        let known = keys.get(service.id, service.variable);
        let used = if key.is_empty() { known.as_deref() } else { Some(key) };
        let models = services::offered(service, url, used)?;
        if !key.is_empty() {
            keys.set(&self.home, service.id, key)?;
        }
        self.shared.page(json!({ "models": models, "service": id }));
        Ok(())
    }

    /// The user is in the system's settings now. Once a permission is given there, the page shows it by itself.
    fn watch(&self) {
        let (shared, before) = (self.shared.clone(), (hands::can_drive(), hands::can_see()));
        thread::spawn(move || {
            for _ in 0..300 {
                thread::sleep(Duration::from_secs(1));
                if (hands::can_drive(), hands::can_see()) != before {
                    return shared.work(Work::Refresh);
                }
            }
        });
    }

    /// In a thread of its own: it takes minutes, and Raya can do a lot without it.
    fn download(&mut self, what: &str) -> Result<()> {
        // Two at once would write into the same file.
        if self.downloads.get(what).is_some_and(|halt| Arc::strong_count(halt) > 1) {
            return Ok(());
        }
        let halt = Arc::new(AtomicBool::new(false));
        self.downloads.insert(what.into(), halt.clone());
        let (home, shared, settings, what) = (self.home.clone(), self.shared.clone(), self.raya.office.settings.clone(), what.to_string());
        thread::spawn(move || {
            let mut last = Instant::now();
            let mut tell = |done: u64, all: u64| {
                if last.elapsed() > Duration::from_millis(200) {
                    last = Instant::now();
                    shared.page(json!({ "download": what, "share": done as f64 / all.max(1) as f64 }));
                }
                !halt.load(Relaxed)
            };
            let result = fetch(&home, &settings, &what, &mut tell);
            // Nobody brings a model along to leave it lying.
            if let Some(chosen) = what.strip_prefix("speech:").filter(|_| result.is_ok()) {
                shared.work(Work::Page(json!({ "do": "speech", "value": chosen })));
            }
            if what == "voice" && result.is_ok() {
                shared.work(Work::Page(json!({ "do": "speaker", "value": lively::VOICES[0] })));
            }
            if let Some(own) = what.strip_prefix("own:").filter(|_| result.is_ok()) {
                shared.work(Work::Page(json!({ "do": "prefers", "value": "local" })));
                shared.work(Work::Page(json!({ "do": "local", "value": own })));
            }
            let error = result.err().filter(|_| !halt.load(Relaxed)).map(|e| e.to_string());
            drop(halt);
            shared.page(json!({ "download": what, "share": null, "failed": error }));
            shared.work(Work::Refresh);
        });
        Ok(())
    }

    fn show(&self) -> Result<()> {
        let mut state = state(&self.home, &self.raya.office.settings)?;
        let (now, language) = (Local::now(), words::own(&self.raya.office.settings));
        state["hasBall"] = self.shared.has_ball.into();
        let reminders = self.raya.office.reminders.coming()?;
        state["reminders"] = reminders
            .iter()
            .map(|r| json!({ "id": r.id, "when": when::say(r.next_run.into(), now, language), "message": r.message }))
            .collect();
        state["learned"] =
            self.raya.office.chains.all().iter().map(|c| json!({ "phrase": c.phrase, "used": c.used, "steps": c.steps.len() })).collect();
        self.shared.page(json!({ "state": state }));
        Ok(())
    }
}

fn fetch(home: &Path, settings: &Settings, what: &str, tell: &mut dyn FnMut(u64, u64) -> bool) -> Result<()> {
    let which = match what {
        "small" => Which::Known(Size::Small),
        "middle" => Which::Known(Size::Middle),
        "speech" => return fetch_speech(&speech(home, settings), tell),
        "voice" => return fetch_voice(home, tell),
        other if other.starts_with("speech:") => {
            let mut settings = settings.clone();
            settings.voice.model = other["speech:".len()..].into();
            return fetch_speech(&speech(home, &settings), tell);
        }
        own => Which::Own(own.strip_prefix("own:").with_context(|| format!("unknown: {what}"))?.into()),
    };
    local::prepare(home, &which, tell)?;
    local::Local::start(home, &which).map(|_| ())
}

fn fetch_speech(speech: &Speech, tell: &mut dyn FnMut(u64, u64) -> bool) -> Result<()> {
    if let Some(model) = speech.known {
        let wanted = download::Wanted { url: model.url, sha256: model.sha256, bytes: model.bytes };
        download::fetch(&wanted, &speech.file, &mut |done| tell(done, model.bytes))?;
    }
    // The first start of all takes seconds, while the graphics card's programs are made. Better now than when someone waits.
    let hum: Vec<f32> = (0..RATE).map(|n| (n as f32 * 0.09).sin() * if n > RATE / 2 { 0.2 } else { 0.0 }).collect();
    let heard = Ears::start(&speech.file).and_then(|mut ears| ears.hear(&hum, &[]));
    match speech.known {
        Some(_) => heard.map(|_| ()),
        None => heard
            .map(|_| ())
            .context("I can't understand speech with this file. It has to be a GGUF speech model, such as Whisper or Parakeet."),
    }
}

fn fetch_voice(home: &Path, tell: &mut dyn FnMut(u64, u64) -> bool) -> Result<()> {
    raya_brain::lively::prepare(home, tell)?;
    let (library, model) = raya_brain::lively::files(home).context("The voice isn't there.")?;
    // Better to know now whether it works here than when she's asked something.
    let spoken = Lively::start(&lively::Files { library, model }).and_then(|mut l| l.speak("Hi.", "en", lively::VOICES[0]));
    spoken.map(|_| ()).context("The lively voice doesn't work on this computer. On Windows it needs the Visual C++ runtime.")
}

/// Everything the settings show.
fn state(home: &Path, settings: &Settings) -> Result<Value> {
    let keys = Keys::load(home)?;
    let size = |size: Size| {
        let (model, which) = (local::model(size), Which::Known(size));
        json!({ "name": model.name, "bytes": model.bytes(), "ready": local::is_ready(home, &which), "sees": local::has_eyes(home, &which) })
    };
    let own = crate::minds::chosen(settings).filter(|w| matches!(w, Which::Own(_)));
    let own = own.map(|which| json!({ "name": which.name(), "ready": local::is_ready(home, &which) }));
    let speech = speech(home, settings);
    let heard =
        |m: &ears::Model| json!({ "id": m.id, "name": m.name, "bytes": m.bytes, "ready": local::folder(home).join(m.file).is_file() });
    let means = hands::means();
    Ok(json!({
        "settings": settings,
        "languages": Language::ALL.map(|l| json!({ "code": l.code(), "name": l.name() })),
        "services": services::ALL.iter().map(|s| json!({ "id": s.id, "name": s.name, "page": s.page, "hasKey": keys.get(s.id, s.variable).is_some() })).collect::<Vec<_>>(),
        "local": { "supported": local::is_supported(), "small": size(Size::Small), "middle": size(Size::Middle), "own": own, "downloaded": own::downloaded(&local::folder(home)), "suits": if means.memory >= 15.5 { "middle" } else { "small" } },
        "speech": { "name": speech.name, "bytes": speech.known.map(|m| m.bytes), "ready": speech.file.is_file(), "id": speech.known.map_or("own", |m| m.id), "suits": suited(settings).id, "models": ears::MODELS.iter().map(heard).collect::<Vec<_>>() },
        // Without a size there is none for this kind of computer.
        "voice": { "bytes": raya_brain::lively::bytes(), "ready": raya_brain::lively::files(home).is_some(), "chosen": speaker(home, settings).map_or(String::new(), |s| s.voice), "all": lively::VOICES },
        "canDrive": hands::can_drive(),
        "canSee": hands::can_see(),
        "autostart": autostart::is_on(),
        "isMac": cfg!(target_os = "macos"),
        "hasMlx": own::HAS_MLX,
        "memory": means.memory,
        // What to give a shortcut to by hand, where a desktop gives programs none.
        "listens": (!hands::has_mouse_and_keys()).then(|| format!("{} --listen", std::env::current_exe().unwrap_or_default().display())),
        "version": env!("CARGO_PKG_VERSION"),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_never_gets_a_key() {
        let folder = tempfile::tempdir().unwrap();
        let mut keys = Keys::default();
        keys.set(folder.path(), "groq", "secret-value-123").unwrap();
        let state = state(folder.path(), &Settings::default()).unwrap();
        assert!(!state.to_string().contains("secret-value-123"));
        let groq = state["services"].as_array().unwrap().iter().find(|s| s["id"] == "groq").unwrap();
        assert_eq!(groq["hasKey"], true);
        assert_eq!((&state["local"]["small"]["ready"], &state["speech"]["ready"]), (&json!(false), &json!(false)));
    }

    #[test]
    fn any_speech_model_can_be_chosen() {
        let folder = tempfile::tempdir().unwrap();
        let mut settings = Settings::default();
        settings.voice.languages = vec!["ru".into()];
        let of = |settings: &Settings| state(folder.path(), settings).unwrap()["speech"].clone();
        assert_eq!((&of(&settings)["id"], &of(&settings)["suits"]), (&json!("gigaam"), &json!("gigaam")));
        settings.voice.model = "parakeet".into();
        let chosen = of(&settings);
        assert_eq!((&chosen["id"], &chosen["suits"], &chosen["ready"]), (&json!("parakeet"), &json!("gigaam"), &json!(false)));
        assert_eq!(chosen["models"].as_array().unwrap().len(), ears::MODELS.len());
        // A file of one's own stays where it is.
        let file = folder.path().join("My Whisper.gguf");
        std::fs::write(&file, "x").unwrap();
        settings.voice.model = file.to_string_lossy().into();
        let own = of(&settings);
        assert_eq!((&own["id"], &own["name"], &own["ready"]), (&json!("own"), &json!("My Whisper"), &json!(true)));
        // A name nobody knows any more: the one that suits.
        settings.voice.model = "gone".into();
        assert_eq!(of(&settings)["id"], "gigaam");
    }
}
