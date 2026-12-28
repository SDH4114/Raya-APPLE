//! What can be set, all of it with a default that works.

use crate::files;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    /// Of the window and of Raya's own words, as "de"; empty means the system's.
    pub language: String,
    pub shortcut: String,
    pub brain: Brain,
    pub voice: Voice,
    pub ball: Ball,
    pub window: Window,
    /// Seconds of quiet after which a model leaves memory.
    pub rest_after: u64,
    /// Go by battery and load when choosing a model.
    pub saves_power: bool,
    /// Show all steps and ask once before driving an app.
    pub rehearses: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: String::new(),
            shortcut: "ctrl+shift+space".into(),
            brain: Brain::default(),
            voice: Voice::default(),
            ball: Ball::default(),
            window: Window::default(),
            rest_after: 300,
            saves_power: true,
            rehearses: false,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Brain {
    pub prefers: Prefers,
    /// One of the known services, or "custom".
    pub service: String,
    pub model: String,
    /// For "custom": where its OpenAI-style API is.
    pub url: String,
    /// The model on this computer; empty lets Raya choose by memory.
    pub local: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Prefers {
    /// The connected service if there is one, and the computer itself otherwise.
    #[default]
    Auto,
    /// Nothing leaves the computer.
    Local,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Voice {
    pub answers_aloud: bool,
    /// Listens for "hey Raya" all the time.
    pub wakes: bool,
    pub model: String,
    /// Languages spoken to her, as "ru" and "en"; empty means any.
    pub languages: Vec<String>,
    /// Which of the lively voices she has, as "F1". Empty: the system's.
    pub speaker: String,
}

impl Default for Voice {
    fn default() -> Self {
        Self { answers_aloud: true, wakes: false, model: String::new(), languages: vec![], speaker: String::new() }
    }
}

/// Raya as a small ball on the desktop.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Ball {
    pub shows: bool,
    /// Now and then it rolls a little to the side, and back.
    pub walks: bool,
    /// Where the user left it.
    pub place: Option<(f64, f64)>,
}

impl Default for Ball {
    fn default() -> Self {
        Self { shows: true, walks: true, place: None }
    }
}

/// Where the user put the window. Nothing: where Raya puts it herself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Window {
    pub large: Option<(f64, f64)>,
    /// The small one, in which she shows what she does in other apps.
    pub small: Option<(f64, f64)>,
}

impl Settings {
    pub fn load(home: &Path) -> Result<Self> {
        files::read(&home.join("settings.json"))
    }
    pub fn save(&self, home: &Path) -> Result<()> {
        Ok(files::write(&home.join("settings.json"), &serde_json::to_string_pretty(self)?)?)
    }
}

/// Keys to services, in a file only the user can read. One in the environment comes first.
#[derive(Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Keys(std::collections::BTreeMap<String, String>);

impl Keys {
    pub fn load(home: &Path) -> Result<Self> {
        files::read(&home.join("keys.json"))
    }
    pub fn get(&self, service: &str, variable: &str) -> Option<String> {
        std::env::var(variable).ok().filter(|k| !k.trim().is_empty()).or_else(|| self.0.get(service).cloned())
    }
    /// An empty key takes the service's away.
    pub fn set(&mut self, home: &Path, service: &str, key: &str) -> Result<()> {
        match key.trim() {
            "" => self.0.remove(service),
            key => self.0.insert(service.into(), key.into()),
        };
        Ok(files::write(&home.join("keys.json"), &serde_json::to_string_pretty(self)?)?)
    }
}

/// Keys stay out of logs.
impl std::fmt::Debug for Keys {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Keys({:?})", self.0.keys())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_missing_has_a_default() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(Settings::load(folder.path()).unwrap(), Settings::default());
        std::fs::write(folder.path().join("settings.json"), r#"{"restAfter": 60, "voice": {"answersAloud": false}, "future": 1}"#).unwrap();
        let settings = Settings::load(folder.path()).unwrap();
        assert_eq!((settings.rest_after, settings.voice.answers_aloud, settings.shortcut.as_str()), (60, false, "ctrl+shift+space"));
        settings.save(folder.path()).unwrap();
        assert_eq!(Settings::load(folder.path()).unwrap(), settings);
        // Written before the window could be moved.
        assert_eq!(settings.window, Window::default());
        let moved = Settings { window: Window { large: Some((12.5, -300.0)), small: None }, ..settings };
        moved.save(folder.path()).unwrap();
        assert_eq!(Settings::load(folder.path()).unwrap(), moved);
    }

    #[test]
    fn keys_do_not_show() {
        let folder = tempfile::tempdir().unwrap();
        let mut keys = Keys::default();
        keys.set(folder.path(), "openai", " abc123 ").unwrap();
        let keys = Keys::load(folder.path()).unwrap();
        assert_eq!(keys.get("openai", "RAYA_TEST_NO_SUCH_KEY").as_deref(), Some("abc123"));
        assert!(!format!("{keys:?}").contains("abc123"));
    }
}
