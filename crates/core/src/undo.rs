//! A journal of opposites: every change Raya makes writes down what would reverse it.

use crate::files;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const MOST: usize = 50;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "undo", rename_all = "snake_case")]
pub enum Opposite {
    Volume {
        level: u8,
        is_muted: bool,
    },
    /// It wasn't running before.
    CloseApp {
        name: String,
    },
    OpenApp {
        name: String,
    },
    /// What the file held before; `None` when there was no such file.
    Restore {
        path: PathBuf,
        before: Option<String>,
    },
    CancelReminder {
        id: String,
    },
    Forget {
        fact: String,
    },
    /// Nothing can reverse it, and she says so rather than skip to something older.
    Nothing {
        why: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// What was done, in the words she used for it.
    pub what: String,
    pub undo: Vec<Opposite>,
}

pub struct Journal {
    path: PathBuf,
    entries: Vec<Entry>,
}

impl Journal {
    pub fn load(home: &Path) -> anyhow::Result<Self> {
        let path = home.join("undo.json");
        Ok(Self { entries: files::read(&path)?, path })
    }

    pub fn add(&mut self, what: &str, undo: Vec<Opposite>) -> anyhow::Result<()> {
        if undo.is_empty() {
            return Ok(());
        }
        self.entries.push(Entry { what: what.into(), undo });
        let extra = self.entries.len().saturating_sub(MOST);
        self.entries.drain(..extra);
        self.save()
    }

    /// The last change, with its opposites in the order to carry them out. It's gone from the journal afterwards.
    pub fn take(&mut self) -> anyhow::Result<Option<Entry>> {
        let Some(mut entry) = self.entries.pop() else { return Ok(None) };
        entry.undo.reverse();
        self.save()?;
        Ok(Some(entry))
    }

    fn save(&self) -> anyhow::Result<()> {
        Ok(files::write(&self.path, &serde_json::to_string_pretty(&self.entries)?)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_change_comes_back_first_and_backwards() {
        let folder = tempfile::tempdir().unwrap();
        let mut journal = Journal::load(folder.path()).unwrap();
        let (quiet, close) = (Opposite::Volume { level: 20, is_muted: false }, Opposite::CloseApp { name: "Notes".into() });
        journal.add("звук", vec![quiet.clone()]).unwrap();
        journal.add("две вещи", vec![quiet.clone(), close.clone()]).unwrap();
        journal.add("ничего", vec![]).unwrap();

        let mut journal = Journal::load(folder.path()).unwrap();
        assert_eq!(journal.take().unwrap().unwrap().undo, [close, quiet]);
        assert_eq!(journal.take().unwrap().unwrap().what, "звук");
        assert_eq!(journal.take().unwrap(), None);
    }

    #[test]
    fn it_does_not_grow_forever() {
        let folder = tempfile::tempdir().unwrap();
        let mut journal = Journal::load(folder.path()).unwrap();
        for n in 0..MOST + 5 {
            journal.add(&n.to_string(), vec![Opposite::Nothing { why: String::new() }]).unwrap();
        }
        assert_eq!(journal.entries.len(), MOST);
        assert_eq!(journal.entries[0].what, "5");
    }
}
