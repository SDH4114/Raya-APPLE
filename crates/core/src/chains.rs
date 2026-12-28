//! Chains Raya has learned: what a model did once for a phrase, she does the next time by herself.

use crate::{
    files,
    screen::{Item, Role, Screen},
    steps::{Click, Step},
    words::{as_written, request},
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Where the words of this request go that were different last time.
const SLOT: &str = "{}";
const MOST: usize = 300;

/// A step that doesn't depend on numbers in a list, which are others every time.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum Learned {
    Click {
        target: Target,
        how: Click,
    },
    Type {
        target: Option<Target>,
        app: String,
        text: String,
    },
    /// In the app that was in front then: in another one the same keys could do anything.
    Press {
        app: String,
        keys: String,
    },
    Scroll {
        is_down: bool,
    },
    Open {
        what: String,
    },
    Wait {
        ms: u64,
    },
}

/// A thing in a window, by what it is and what it's called. `nth` tells apart those that are called the same.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Target {
    pub app: String,
    pub role: Role,
    pub name: String,
    pub nth: usize,
}

impl Target {
    fn of(screen: &Screen, n: usize) -> Option<Self> {
        let item = screen.item(n)?;
        // Without a name it can't be told from its neighbours, unless it's the only field, as the page of an editor is.
        if item.name.trim().is_empty() && !Self::is_only_field(screen, item) {
            return None;
        }
        let nth = screen.items[..n - 1].iter().filter(|i| i.role == item.role && i.name == item.name).count();
        Some(Self { app: screen.app.clone(), role: item.role, name: item.name.clone(), nth })
    }

    fn is_only_field(screen: &Screen, item: &Item) -> bool {
        item.role == Role::Field && screen.items.iter().filter(|i| i.role == Role::Field && i.name.trim().is_empty()).count() == 1
    }

    /// Its number in the window as it is now.
    fn find(&self, screen: &Screen) -> Option<usize> {
        if screen.app != self.app {
            return None;
        }
        let mut same = screen.items.iter().enumerate().filter(|(_, i)| i.role == self.role && i.name == self.name);
        let (at, item) = same.nth(self.nth)?;
        (!item.name.trim().is_empty() || Self::is_only_field(screen, item)).then_some(at + 1)
    }
}

impl Learned {
    /// The step for the window as it is now; `None` when what it needs isn't there.
    pub fn step(&self, screen: &Screen) -> Option<Step> {
        let own = |app: &str| (app == screen.app).then_some(());
        Some(match self {
            Learned::Click { target, how } => Step::Click { item: target.find(screen)?, how: *how },
            Learned::Type { target: Some(target), text, .. } => Step::Type { item: Some(target.find(screen)?), text: text.clone() },
            Learned::Type { target: None, app, text } => own(app).map(|()| Step::Type { item: None, text: text.clone() })?,
            Learned::Press { app, keys } => own(app).map(|()| Step::Press { keys: keys.clone() })?,
            Learned::Scroll { is_down } => Step::Scroll { is_down: *is_down },
            Learned::Open { what } => Step::Open { what: what.clone() },
            Learned::Wait { ms } => Step::Wait { ms: *ms },
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Chain {
    /// "запиши в заметки {}"
    pub phrase: String,
    pub steps: Vec<Learned>,
    pub done: String,
    pub used: u32,
}

/// Collects the steps of one run while a model drives.
#[derive(Default)]
pub struct Recorder {
    steps: Vec<Learned>,
    is_lost: bool,
}

impl Recorder {
    /// To be called for each step that worked, with the window it was chosen from.
    pub fn add(&mut self, step: &Step, screen: &Screen) {
        let app = screen.app.clone();
        let learned = match step {
            // Windows move, and what was there is another thing next time.
            Step::Point { .. } => None,
            Step::Click { item, how } => Target::of(screen, *item).map(|target| Learned::Click { target, how: *how }),
            Step::Type { item: Some(n), text } => {
                Target::of(screen, *n).map(|target| Learned::Type { target: Some(target), app, text: text.clone() })
            }
            Step::Type { item: None, text } => Some(Learned::Type { target: None, app, text: text.clone() }),
            Step::Press { keys } => Some(Learned::Press { app, keys: keys.clone() }),
            Step::Scroll { is_down } => Some(Learned::Scroll { is_down: *is_down }),
            Step::Open { what } => Some(Learned::Open { what: what.clone() }),
            Step::Wait { ms } => Some(Learned::Wait { ms: *ms }),
            Step::Look | Step::Say { .. } | Step::Done { .. } | Step::Fail { .. } => return,
        };
        match learned {
            Some(learned) => self.steps.push(learned),
            None => self.is_lost = true,
        }
    }

    /// The chain for what was said, if all of it can be repeated.
    pub fn finish(mut self, said: &str, done: &str) -> Option<Chain> {
        let mut phrase = request(said);
        if self.is_lost || self.steps.is_empty() || phrase.is_empty() || phrase.contains(SLOT) {
            return None;
        }
        // What was typed and is also in the request is what will differ next time.
        let typed = self.steps.iter().filter_map(|s| match s {
            Learned::Type { text, .. } => Some(request(text)),
            _ => None,
        });
        // The request typed out as a whole would leave a phrase that fits anything.
        let slot = typed.filter(|t| t.chars().count() > 1 && t.len() < phrase.len()).max_by_key(String::len);
        if let Some(slot) = slot
            && let Some(at) = whole(&phrase, &slot)
        {
            phrase.replace_range(at..at + slot.len(), SLOT);
            for step in &mut self.steps {
                if let Learned::Type { text, .. } = step
                    && request(text) == slot
                {
                    *text = SLOT.into();
                }
            }
        }
        // The answer may be about this one time: "Wrote down milk".
        let done = if phrase.contains(SLOT) { String::new() } else { done.to_string() };
        Some(Chain { phrase, steps: self.steps, done, used: 0 })
    }
}

/// Where `part` stands in `text` as whole words.
fn whole(text: &str, part: &str) -> Option<usize> {
    text.match_indices(part).map(|(at, _)| at).find(|at| {
        let is_edge = |c: Option<char>| c.is_none_or(|c| c == ' ');
        is_edge(text[..*at].chars().last()) && is_edge(text[at + part.len()..].chars().next())
    })
}

impl Chain {
    /// The steps for this request, when it's the same phrase, with its own words where they go.
    fn fit(&self, said: &str) -> Option<Vec<Learned>> {
        let phrase = request(said);
        let Some((before, after)) = self.phrase.split_once(SLOT) else {
            return (phrase == self.phrase).then(|| self.steps.clone());
        };
        let own = phrase.strip_prefix(before)?.strip_suffix(after)?;
        if own.trim().is_empty() {
            return None;
        }
        let own = as_written(said, own);
        let mut steps = self.steps.clone();
        for step in &mut steps {
            if let Learned::Type { text, .. } = step
                && text == SLOT
            {
                *text = own.clone();
            }
        }
        Some(steps)
    }
}

pub struct Chains {
    path: PathBuf,
    all: Vec<Chain>,
}

impl Chains {
    pub fn load(home: &Path) -> anyhow::Result<Self> {
        let path = home.join("learned.json");
        Ok(Self { all: files::read(&path)?, path })
    }

    /// An exact phrase before one with a slot, and of those the most specific.
    pub fn find(&self, said: &str) -> Option<(Chain, Vec<Learned>)> {
        let fitting = self.all.iter().filter_map(|c| Some((c, c.fit(said)?)));
        fitting.max_by_key(|(c, _)| (!c.phrase.contains(SLOT), c.phrase.len())).map(|(c, steps)| (c.clone(), steps))
    }

    pub fn learn(&mut self, chain: Chain) -> anyhow::Result<()> {
        self.all.retain(|c| c.phrase != chain.phrase);
        self.all.push(chain);
        if self.all.len() > MOST {
            // The one used least, and of those the oldest.
            let least = self.all[..MOST].iter().enumerate().min_by_key(|(at, c)| (c.used, *at)).map(|(at, _)| at);
            self.all.swap_remove(least.unwrap_or(0));
        }
        self.save()
    }

    pub fn worked(&mut self, phrase: &str) -> anyhow::Result<()> {
        if let Some(chain) = self.all.iter_mut().find(|c| c.phrase == phrase) {
            chain.used += 1;
        }
        self.save()
    }

    pub fn forget(&mut self, phrase: &str) -> anyhow::Result<()> {
        self.all.retain(|c| c.phrase != phrase);
        self.save()
    }

    pub fn all(&self) -> &[Chain] {
        &self.all
    }

    fn save(&self) -> anyhow::Result<()> {
        Ok(files::write(&self.path, &serde_json::to_string_pretty(&self.all)?)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::Rect;

    fn screen(app: &str, names: &[&str]) -> Screen {
        let item = |name: &&str| Item {
            role: Role::Button,
            name: name.to_string(),
            value: String::new(),
            rect: Rect::default(),
            is_secret: false,
            is_focused: false,
        };
        Screen { app: app.into(), title: String::new(), items: names.iter().map(item).collect() }
    }
    fn typed(text: &str) -> Step {
        Step::Type { item: None, text: text.into() }
    }

    #[test]
    fn a_thing_is_found_again_when_its_number_changed() {
        let mut recorder = Recorder::default();
        recorder.add(&Step::Click { item: 3, how: Click::Once }, &screen("Shop", &["Open", "Other", "Open"]));
        let chain = recorder.finish("открой второй", "").unwrap();
        let now = screen("Shop", &["New", "Open", "Open"]);
        assert_eq!(chain.steps[0].step(&now), Some(Step::Click { item: 3, how: Click::Once }));
        assert_eq!(chain.steps[0].step(&screen("Shop", &["Open"])), None);
        assert_eq!(chain.steps[0].step(&screen("Bank", &["Open", "Open"])), None, "another app is in front");
    }

    #[test]
    fn what_differs_next_time_becomes_a_slot() {
        let folder = tempfile::tempdir().unwrap();
        let mut chains = Chains::load(folder.path()).unwrap();
        let mut recorder = Recorder::default();
        recorder.add(&Step::Open { what: "Notes".into() }, &screen("", &[]));
        recorder.add(&typed("Купить молоко"), &screen("Notes", &[]));
        chains.learn(recorder.finish("Рая, запиши в заметки купить молоко", "Записала молоко.").unwrap()).unwrap();

        let chains = Chains::load(folder.path()).unwrap();
        let (chain, steps) = chains.find("Запиши в заметки позвонить Анне!").unwrap();
        assert_eq!(chain.phrase, "запиши в заметки {}");
        assert_eq!(steps[1], Learned::Type { target: None, app: "Notes".into(), text: "позвонить Анне".into() });
        assert_eq!(chain.done, "", "the old answer was about milk");
        assert!(chains.find("запиши в заметки").is_none());
        assert!(chains.find("запиши в календарь встречу").is_none());
    }

    #[test]
    fn what_cannot_be_repeated_is_not_learned() {
        let mut unnamed = Recorder::default();
        unnamed.add(&Step::Click { item: 1, how: Click::Once }, &screen("App", &[" "]));
        assert_eq!(unnamed.finish("сделай", ""), None);
        assert_eq!(Recorder::default().finish("сделай", ""), None);
        let mut whole = Recorder::default();
        whole.add(&typed("привет"), &screen("App", &[]));
        assert_eq!(whole.finish("привет", "").unwrap().phrase, "привет", "not one that fits anything");
    }

    #[test]
    fn the_exact_phrase_wins_and_the_unused_go_first() {
        let folder = tempfile::tempdir().unwrap();
        let mut chains = Chains::load(folder.path()).unwrap();
        let chain = |phrase: &str| Chain {
            phrase: phrase.into(),
            steps: vec![Learned::Press { app: String::new(), keys: phrase.into() }],
            done: String::new(),
            used: 0,
        };
        chains.learn(chain("найди {}")).unwrap();
        chains.learn(chain("найди музыку")).unwrap();
        assert_eq!(chains.find("найди музыку").unwrap().0.phrase, "найди музыку");
        chains.worked("найди {}").unwrap();
        chains.all.extend((2..MOST).map(|n| chain(&format!("фраза {n}"))));
        chains.learn(chain("последняя")).unwrap();
        assert_eq!(chains.all().len(), MOST);
        assert_eq!(chains.find("найди музыку").unwrap().0.phrase, "найди {}");
    }

    #[test]
    fn a_page_to_write_on_needs_no_name() {
        let field = Item { role: Role::Field, name: String::new(), ..screen("Editor", &["x"]).items[0].clone() };
        let mut window = screen("Editor", &["File", "Edit"]);
        window.items.push(field.clone());
        let step = Step::Type { item: Some(3), text: "hello".into() };
        let mut recorder = Recorder::default();
        recorder.add(&step, &window);
        let chain = recorder.finish("write hello", "").unwrap();
        window.items.remove(0);
        assert_eq!(chain.steps[0].step(&window), Some(Step::Type { item: Some(2), text: "{}".into() }));
        // With two of them nobody knows which.
        window.items.push(field);
        assert_eq!(chain.steps[0].step(&window), None);
        let mut recorder = Recorder::default();
        recorder.add(&Step::Type { item: Some(2), text: "hello".into() }, &window);
        assert!(recorder.finish("write hello", "").is_none());
    }

    #[test]
    fn keys_go_only_to_the_app_they_were_learned_in() {
        let notes = screen("Notes", &["x"]);
        let mut recorder = Recorder::default();
        recorder.add(&Step::Press { keys: "cmd+n".into() }, &notes);
        recorder.add(&Step::Type { item: None, text: "hello".into() }, &notes);
        let chain = recorder.finish("new note", "").unwrap();
        for learned in &chain.steps {
            assert!(learned.step(&notes).is_some());
            assert_eq!(learned.step(&screen("Bank", &["x"])), None);
        }
    }
}
