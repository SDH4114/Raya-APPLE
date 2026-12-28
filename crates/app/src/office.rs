//! What Raya can do without a model, and everything she keeps: settings, memory, reminders, learned chains, the undo journal.

use crate::{
    driver::Driver,
    raya::{Face, choose},
};
use anyhow::{Result, anyhow, bail};
use chrono::Local;
use raya_brain::{
    chat::Chat,
    drive::End,
    web,
};
use raya_core::{
    chains::{Chain, Chains, Learned},
    instant::{Action, Change},
    memory::Memory,
    names,
    reminders::{Reminders, Repeat},
    settings::Settings,
    undo::{Journal, Opposite},
    when,
};
use raya_hands as hands;
use std::{
    fs,
    path::{Path, PathBuf},
};

pub struct Office {
    pub home: PathBuf,
    pub settings: Settings,
    pub chains: Chains,
    pub reminders: Reminders,
    pub memory: Memory,
    pub journal: Journal,
}

/// What a name led to.
#[derive(Debug, PartialEq)]
pub enum Place {
    App(String),
    Site(String),
}

/// An app if there is one of that name, then a website.
pub fn place(said: &str, installed: &[String]) -> Option<Place> {
    // "google.com" is an address even with an app called Google.
    let address = names::address(said).map(Place::Site);
    let app = || names::app(said, installed).map(|a| Place::App(a.into()));
    address.or_else(app).or_else(|| names::site(said).map(|s| Place::Site(s.into())))
}

impl Office {
    pub fn new(home: &Path, settings: Settings) -> Result<Self> {
        Ok(Self {
            home: home.into(),
            settings,
            chains: Chains::load(home)?,
            reminders: Reminders::new(home),
            memory: Memory::new(home),
            journal: Journal::load(home)?,
        })
    }

    /// Carries out a command. `None`: what was meant isn't here, so a model should have a look.
    pub fn act(&mut self, action: &Action, is_russian: bool) -> Result<Option<String>> {
        let say = |russian: &str, english: &str| choose(is_russian, russian, english).to_string();
        let now = Local::now();
        Ok(Some(match action {
            Action::Open { what } => return self.open(what, is_russian),
            Action::Close { what } => {
                let installed = hands::installed();
                let Some(name) = names::app(what, &installed) else { return Ok(None) };
                if !hands::is_open(name) {
                    return Ok(Some(format!("{name} {}", say("и так закрыто.", "isn't open."))));
                }
                hands::close(name)?;
                self.journal.add(&format!("{} {name}", say("закрыла", "closed")), vec![Opposite::OpenApp { name: name.into() }])?;
                format!("{} {name}.", say("Закрыла", "Closed"))
            }
            Action::Volume { change } => {
                let (level, is_muted) = hands::volume()?;
                let before = Opposite::Volume { level, is_muted };
                let text = match change {
                    Change::Mute | Change::Unmute => {
                        let mutes = matches!(change, Change::Mute);
                        hands::set_muted(mutes)?;
                        if mutes { say("Звук выключен.", "Muted.") } else { say("Звук включён.", "Sound is on.") }
                    }
                    Change::To(new) => self.louder(*new, is_muted, is_russian)?,
                    Change::By(step) => self.louder((i16::from(level) + i16::from(*step)).clamp(0, 100) as u8, is_muted, is_russian)?,
                };
                self.journal.add(&say("изменила громкость", "changed the volume"), vec![before])?;
                text
            }
            Action::Media { key } => {
                hands::Hands::new()?.media(*key)?;
                say("Есть.", "Done.")
            }
            Action::Lock => {
                hands::lock()?;
                say("Блокирую.", "Locking.")
            }
            Action::Time => format!("{} {}.", say("Сейчас", "It's"), now.format("%H:%M")),
            Action::Date => day(is_russian),
            Action::Battery => {
                let means = hands::means();
                let state = if means.is_on_battery { say("от батареи", "on battery") } else { say("от сети", "plugged in") };
                format!("{}%, {state}.", means.battery)
            }
            Action::Remind { text, at } => {
                let id = self.reminders.add(text, *at, Repeat::None)?;
                self.journal.add(&say("поставила напоминание", "set a reminder"), vec![Opposite::CancelReminder { id }])?;
                let when = when::say(*at, now, is_russian);
                let is_today = when.starts_with(|c: char| c.is_ascii_digit()) && !when.contains(' ');
                let when = if is_today { format!("{} {when}", say("в", "at")) } else { when };
                format!("{} {when}: {text}.", say("Напомню", "I'll remind you"))
            }
            Action::Reminders => {
                let coming = self.reminders.coming()?;
                if coming.is_empty() {
                    say("Напоминаний нет.", "There are no reminders.")
                } else {
                    coming.iter().take(5).map(|r| format!("{} — {}.", when::say(r.next_run.into(), now, is_russian), r.message)).collect::<Vec<_>>().join("\n")
                }
            }
            Action::Remember { text } => self.remember(text, is_russian)?,
            Action::Memories => {
                let facts = self.memory.facts();
                if facts.is_empty() { say("Пока ничего не помню.", "Nothing so far.") } else { facts.join("\n") }
            }
            Action::Search { query } => {
                hands::open_address(&format!("https://www.google.com/search?q={}", web::encode(query)))?;
                format!("{} “{query}”.", say("Ищу", "Searching for"))
            }
            Action::Undo => self.undo(is_russian)?,
            Action::Stop => say("Остановилась.", "Stopped."),
        }))
    }

    fn louder(&self, level: u8, was_muted: bool, is_russian: bool) -> Result<String> {
        hands::set_volume(level)?;
        if was_muted && level > 0 {
            hands::set_muted(false)?;
        }
        Ok(format!("{} {level}%.", choose(is_russian, "Громкость", "Volume")))
    }

    pub fn open(&mut self, what: &str, is_russian: bool) -> Result<Option<String>> {
        Ok(match place(what, &hands::installed()) {
            Some(Place::App(name)) => {
                let was_open = hands::is_open(&name);
                hands::open(&name)?;
                if !was_open {
                    self.journal.add(&format!("{} {name}", choose(is_russian, "открыла", "opened")), vec![Opposite::CloseApp { name: name.clone() }])?;
                }
                Some(format!("{} {name}.", choose(is_russian, "Открываю", "Opening")))
            }
            Some(Place::Site(address)) => {
                hands::open_address(&address)?;
                let short = address.split("://").nth(1).unwrap_or(&address).trim_start_matches("www.").trim_end_matches('/');
                Some(format!("{} {short}.", choose(is_russian, "Открываю", "Opening")))
            }
            None => None,
        })
    }

    pub fn remember(&mut self, fact: &str, is_russian: bool) -> Result<String> {
        self.memory.add(fact)?;
        self.journal.add(choose(is_russian, "запомнила", "remembered something"), vec![Opposite::Forget { fact: fact.trim().into() }])?;
        Ok(choose(is_russian, "Запомнила.", "I'll remember that.").into())
    }

    /// Writes a file and notes how to get the old one back.
    pub fn write(&mut self, path: &Path, text: &str, is_russian: bool) -> Result<String> {
        let before = match fs::read_to_string(path) {
            Ok(before) => Some(before),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            // Something that isn't text couldn't be brought back.
            Err(error) => bail!("{}: {error}", path.display()),
        };
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(path, text)?;
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        self.journal.add(&format!("{} {name}", choose(is_russian, "записала", "wrote")), vec![Opposite::Restore { path: path.into(), before }])?;
        Ok(format!("{} {}.", choose(is_russian, "Записала в", "Wrote it to"), path.display()))
    }

    /// Takes the last change back.
    fn undo(&mut self, is_russian: bool) -> Result<String> {
        let Some(entry) = self.journal.take()? else {
            return Ok(choose(is_russian, "Возвращать нечего.", "There is nothing to take back.").into());
        };
        for opposite in &entry.undo {
            match opposite {
                Opposite::Volume { level, is_muted } => {
                    hands::set_volume(*level)?;
                    hands::set_muted(*is_muted)?;
                }
                Opposite::CloseApp { name } => {
                    // It may have been closed by hand since.
                    if hands::is_open(name) {
                        hands::close(name)?;
                    }
                }
                Opposite::OpenApp { name } => hands::open(name)?,
                Opposite::Restore { path, before: Some(before) } => fs::write(path, before)?,
                Opposite::Restore { path, before: None } => self.put_away(path)?,
                Opposite::CancelReminder { id } => drop(self.reminders.cancel(id)?),
                Opposite::Forget { fact } => drop(self.memory.forget(fact)?),
                Opposite::Nothing { why } => return Ok(format!("{} {why}", choose(is_russian, "Это назад не вернуть:", "That can't be taken back:"))),
            }
        }
        Ok(format!("{} {}.", choose(is_russian, "Вернула как было:", "Taken back:"), entry.what))
    }

    /// A file that wasn't there before goes out of the way, but isn't lost: something may have been added to it since.
    fn put_away(&self, path: &Path) -> Result<()> {
        if !path.exists() {
            return Ok(());
        }
        let folder = self.home.join("undone");
        fs::create_dir_all(&folder)?;
        let name = path.file_name().ok_or_else(|| anyhow!("no name"))?.to_string_lossy();
        let to = folder.join(format!("{} {name}", Local::now().format("%Y-%m-%d %H.%M.%S")));
        if fs::rename(path, &to).is_err() {
            // Another disk.
            fs::copy(path, &to)?;
            fs::remove_file(path)?;
        }
        Ok(())
    }

    /// What a model is told of the user and the computer.
    pub fn about(&self) -> String {
        let system = if cfg!(target_os = "macos") { "macOS" } else if cfg!(windows) { "Windows" } else { "Linux" };
        let facts = self.memory.facts();
        let known = if facts.is_empty() { String::new() } else { format!("\nWhat you know about the user:\n- {}", facts.join("\n- ")) };
        format!("The computer runs {system}. Now: {}.{known}", Local::now().format("%A, %-d %B %Y, %H:%M"))
    }

    /// Lets a model drive towards `goal`.
    pub fn drive(&mut self, mind: &mut Chat, goal: &str, done: Vec<String>, is_russian: bool, face: &mut dyn Face) -> Result<(End, Option<Chain>)> {
        Driver::new(self, goal, is_russian, face).drive(mind, goal, done)
    }

    /// Repeats a learned chain. The inner error is what was done until it got lost.
    pub fn repeat(&mut self, chain: &Chain, steps: &[Learned], is_russian: bool, face: &mut dyn Face) -> Result<std::result::Result<End, Vec<String>>> {
        Driver::new(self, &chain.phrase, is_russian, face).repeat(chain, steps)
    }
}

fn day(is_russian: bool) -> String {
    use chrono::Datelike;
    const DAYS: [&str; 7] = ["понедельник", "вторник", "среда", "четверг", "пятница", "суббота", "воскресенье"];
    const MONTHS: [&str; 12] = ["января", "февраля", "марта", "апреля", "мая", "июня", "июля", "августа", "сентября", "октября", "ноября", "декабря"];
    let now = Local::now();
    if is_russian {
        format!("Сегодня {}, {} {}.", DAYS[now.weekday().num_days_from_monday() as usize], now.day(), MONTHS[now.month0() as usize])
    } else {
        format!("It's {}.", now.format("%A, %B %-d"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn office() -> (tempfile::TempDir, Office) {
        let folder = tempfile::tempdir().unwrap();
        let office = Office::new(folder.path(), Settings::default()).unwrap();
        (folder, office)
    }

    #[test]
    fn where_names_lead() {
        let installed = ["Telegram".to_string(), "Google".into(), "browser".into()];
        assert_eq!(place("телеграм", &installed), Some(Place::App("Telegram".into())));
        assert!(matches!(place("ютуб", &installed), Some(Place::Site(s)) if s.contains("youtube")));
        assert!(matches!(place("google.com", &installed), Some(Place::Site(_))));
        assert_eq!(place("что-то непонятное", &installed), None);
    }

    #[test]
    fn files_come_back() {
        let (folder, mut office) = office();
        let file = folder.path().join("notes/a.txt");
        office.write(&file, "one", false).unwrap();
        office.write(&file, "two", false).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "two");
        office.act(&Action::Undo, true).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "one");
        office.act(&Action::Undo, true).unwrap();
        assert!(!file.exists());
        // It is put away, not gone.
        assert_eq!(fs::read_dir(folder.path().join("undone")).unwrap().count(), 1);
        assert_eq!(office.act(&Action::Undo, false).unwrap().as_deref(), Some("There is nothing to take back."));
    }

    #[test]
    fn reminders_and_memory_come_and_go() {
        let (_folder, mut office) = office();
        let at = Local::now() + chrono::Duration::minutes(20);
        let answer = office.act(&Action::Remind { text: "Чай".into(), at }, true).unwrap().unwrap();
        assert!(answer.starts_with("Напомню") && answer.ends_with("Чай."), "{answer}");
        assert_eq!(office.reminders.coming().unwrap().len(), 1);
        office.act(&Action::Remember { text: "Люблю чай".into() }, true).unwrap();
        assert!(office.about().contains("Люблю чай"));
        office.act(&Action::Undo, true).unwrap();
        office.act(&Action::Undo, true).unwrap();
        assert!(office.memory.facts().is_empty() && office.reminders.coming().unwrap().is_empty());
    }

    #[test]
    fn questions_to_the_computer() {
        let (_folder, mut office) = office();
        for (action, start) in [(Action::Time, "Сейчас"), (Action::Date, "Сегодня"), (Action::Reminders, "Напоминаний нет"), (Action::Memories, "Пока")] {
            let answer = office.act(&action, true).unwrap().unwrap();
            assert!(answer.starts_with(start), "{answer}");
        }
    }
}
