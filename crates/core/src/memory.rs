//! What Raya was asked to remember. The file is the one the first version kept: facts with `§` between them.

use crate::{files, redact};
use anyhow::{Result, bail};
use std::{
    fs,
    path::{Path, PathBuf},
};

const BETWEEN: &str = "\n§\n";
/// All of it goes to the model with every request.
const MOST: usize = 4_000;

pub struct Memory(PathBuf);

impl Memory {
    pub fn new(home: &Path) -> Self {
        Self(home.join("USER.md"))
    }

    pub fn facts(&self) -> Vec<String> {
        let text = fs::read_to_string(&self.0).unwrap_or_default();
        text.trim().split(BETWEEN).map(str::trim).filter(|f| !f.is_empty()).map(String::from).collect()
    }

    pub fn add(&self, fact: &str) -> Result<()> {
        let fact = fact.trim().replace('§', "");
        if fact.is_empty() {
            bail!("There is nothing to remember.");
        }
        if redact::redact(&fact) != fact {
            bail!("Raya doesn't keep passwords, codes or card numbers.");
        }
        let mut facts = self.facts();
        if facts.iter().any(|f| f.to_lowercase() == fact.to_lowercase()) {
            return Ok(());
        }
        facts.push(fact);
        if facts.iter().map(|f| f.chars().count()).sum::<usize>() > MOST {
            bail!("Raya's memory is full. Something has to be forgotten first.");
        }
        self.save(&facts)
    }

    /// Everything that mentions it, and how much that was.
    pub fn forget(&self, about: &str) -> Result<usize> {
        let about = about.trim().to_lowercase();
        let mut facts = self.facts();
        let before = facts.len();
        facts.retain(|f| about.is_empty() || !f.to_lowercase().contains(&about));
        self.save(&facts)?;
        Ok(before - facts.len())
    }

    fn save(&self, facts: &[String]) -> Result<()> {
        Ok(files::write(&self.0, &(facts.join(BETWEEN) + "\n"))?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facts_are_kept_once_and_forgotten_by_a_word() {
        let folder = tempfile::tempdir().unwrap();
        let memory = Memory::new(folder.path());
        memory.add("Паркуюсь на уровне 3").unwrap();
        memory.add("паркуюсь на Уровне 3").unwrap();
        memory.add("Люблю чай").unwrap();
        assert_eq!(memory.facts(), ["Паркуюсь на уровне 3", "Люблю чай"]);
        assert_eq!(memory.forget("").unwrap(), 0, "an empty word is in everything");
        assert_eq!(memory.forget("ЧАЙ").unwrap(), 1);
        assert_eq!(memory.facts(), ["Паркуюсь на уровне 3"]);
    }

    #[test]
    fn secrets_and_too_much_are_refused() {
        let folder = tempfile::tempdir().unwrap();
        let memory = Memory::new(folder.path());
        assert!(memory.add("пароль: qwerty").is_err());
        assert!(memory.add("  ").is_err());
        assert!(memory.add(&"а".repeat(MOST + 1)).is_err());
        assert!(memory.facts().is_empty());
    }
}
