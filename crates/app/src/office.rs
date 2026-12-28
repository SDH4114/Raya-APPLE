//! What Raya can do without a model, and everything she keeps: settings, memory, reminders, learned chains, the undo journal.

use crate::{driver::Driver, raya::Face};
use anyhow::{Result, anyhow, bail};
use chrono::{Datelike, Local};
use raya_brain::{chat::Chat, drive::End, web};
use raya_core::{
    chains::{Chain, Chains, Learned},
    instant::{Action, Change},
    language::{Language, fill},
    memory::Memory,
    names,
    reminders::{Reminders, Repeat},
    screen::short,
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
    // Models like to add what sort of thing it is.
    let bare = || {
        let said = said.to_lowercase();
        let before = ["приложение ", "программа ", "сайт "].iter().find_map(|kind| said.strip_prefix(kind));
        before.or_else(|| [" app", " website"].iter().find_map(|kind| said.strip_suffix(kind))).map(str::to_string)
    };
    named(said, installed).or_else(|| named(&bare()?, installed))
}

fn named(said: &str, installed: &[String]) -> Option<Place> {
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
    pub fn act(&mut self, action: &Action, language: Language) -> Result<Option<String>> {
        let say = |russian: &str, english: &str| language.say(russian, english).to_string();
        let with = |russian: &str, english: &str, what: &[&str]| fill(language.say(russian, english), what);
        let now = Local::now();
        Ok(Some(match action {
            Action::Open { what } => return self.open(what, language),
            Action::Close { what } => {
                let installed = hands::installed();
                let Some(name) = names::app(what, &installed) else { return Ok(None) };
                if !hands::is_open(name) {
                    return Ok(Some(with("{} и так закрыто.", "{} isn't open.", &[name])));
                }
                hands::close(name)?;
                self.journal.add(&with("закрыла {}", "closed {}", &[name]), vec![Opposite::OpenApp { name: name.into() }])?;
                with("Закрыла {}.", "Closed {}.", &[name])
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
                    Change::To(new) => self.louder(*new, is_muted, language)?,
                    Change::By(step) => self.louder((i16::from(level) + i16::from(*step)).clamp(0, 100) as u8, is_muted, language)?,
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
            Action::Time => with("Сейчас {}.", "It's {}.", &[&now.format("%H:%M").to_string()]),
            Action::Date => day(language),
            Action::Battery => {
                let means = hands::means();
                let charge = means.battery.to_string();
                if means.is_on_battery {
                    with("{}%, от батареи.", "{}%, on battery.", &[&charge])
                } else {
                    with("{}%, от сети.", "{}%, plugged in.", &[&charge])
                }
            }
            Action::Remind { text, at } => {
                let id = self.reminders.add(text, *at, Repeat::None)?;
                self.journal.add(&say("поставила напоминание", "set a reminder"), vec![Opposite::CancelReminder { id }])?;
                let when = when::say(*at, now, language);
                let is_today = when.starts_with(|c: char| c.is_ascii_digit()) && !when.contains(' ');
                if is_today {
                    with("Напомню в {}: {}.", "I'll remind you at {}: {}.", &[&when, text])
                } else {
                    with("Напомню {}: {}.", "I'll remind you {}: {}.", &[&when, text])
                }
            }
            Action::Reminders => {
                let coming = self.reminders.coming()?;
                if coming.is_empty() {
                    say("Напоминаний нет.", "There are no reminders.")
                } else {
                    coming
                        .iter()
                        .take(5)
                        .map(|r| format!("{} — {}.", when::say(r.next_run.into(), now, language), r.message))
                        .collect::<Vec<_>>()
                        .join("\n")
                }
            }
            Action::Remember { text } => self.remember(text, language)?,
            Action::Memories => {
                let facts = self.memory.facts();
                if facts.is_empty() { say("Пока ничего не помню.", "Nothing so far.") } else { facts.join("\n") }
            }
            Action::Search { query } => {
                hands::open_address(&format!("https://www.google.com/search?q={}", web::encode(query)))?;
                with("Ищу “{}”.", "Searching for “{}”.", &[query])
            }
            Action::Watch { what, .. } if what.is_empty() => {
                hands::open_address("https://www.youtube.com")?;
                with("Открываю {}.", "Opening {}.", &["YouTube"])
            }
            Action::Watch { what, plays } => {
                let video = plays.then(|| web::video(what)).flatten();
                hands::open_address(
                    video.as_deref().unwrap_or(&format!("https://www.youtube.com/results?search_query={}", web::encode(what))),
                )?;
                if video.is_some() {
                    with("Включаю “{}” на YouTube.", "Playing “{}” on YouTube.", &[what])
                } else {
                    with("Ищу “{}” на YouTube.", "Searching YouTube for “{}”.", &[what])
                }
            }
            Action::Undo => self.undo(language)?,
            Action::Stop => say("Остановилась.", "Stopped."),
            // Those need hands: `Driver::by_hand`.
            Action::Press { .. } | Action::Scroll { .. } | Action::Click { .. } | Action::Type { .. } | Action::Send => return Ok(None),
        }))
    }

    fn louder(&self, level: u8, was_muted: bool, language: Language) -> Result<String> {
        hands::set_volume(level)?;
        if was_muted && level > 0 {
            hands::set_muted(false)?;
        }
        Ok(fill(language.say("Громкость {}%.", "Volume {}%."), &[&level.to_string()]))
    }

    pub fn open(&mut self, what: &str, language: Language) -> Result<Option<String>> {
        Ok(match place(what, &hands::installed()) {
            Some(Place::App(name)) => {
                let was_open = hands::is_open(&name);
                hands::open(&name)?;
                if !was_open {
                    self.journal
                        .add(&fill(language.say("открыла {}", "opened {}"), &[&name]), vec![Opposite::CloseApp { name: name.clone() }])?;
                }
                Some(fill(language.say("Открываю {}.", "Opening {}."), &[&name]))
            }
            Some(Place::Site(address)) => {
                hands::open_address(&address)?;
                let short = address.split("://").nth(1).unwrap_or(&address).trim_start_matches("www.").trim_end_matches('/');
                Some(fill(language.say("Открываю {}.", "Opening {}."), &[short]))
            }
            None => None,
        })
    }

    pub fn remember(&mut self, fact: &str, language: Language) -> Result<String> {
        self.memory.add(fact)?;
        self.journal.add(language.say("запомнила", "remembered something"), vec![Opposite::Forget { fact: fact.trim().into() }])?;
        Ok(language.say("Запомнила.", "I'll remember that.").into())
    }

    /// Writes a file and notes how to get the old one back.
    pub fn write(&mut self, path: &Path, text: &str, language: Language) -> Result<String> {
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
        self.journal
            .add(&fill(language.say("записала {}", "wrote {}"), &[&name]), vec![Opposite::Restore { path: path.into(), before }])?;
        Ok(fill(language.say("Записала в {}.", "Wrote it to {}."), &[&path.display().to_string()]))
    }

    /// Takes the last change back.
    fn undo(&mut self, language: Language) -> Result<String> {
        let Some(entry) = self.journal.take()? else {
            return Ok(language.say("Возвращать нечего.", "There is nothing to take back.").into());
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
                Opposite::Nothing { why } => {
                    return Ok(fill(language.say("Это назад не вернуть: {}", "That can't be taken back: {}"), &[why]));
                }
            }
        }
        Ok(fill(language.say("Вернула как было: {}.", "Taken back: {}."), &[&entry.what]))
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
    pub fn about(&self, language: Language) -> String {
        let system = if cfg!(target_os = "macos") {
            "macOS"
        } else if cfg!(windows) {
            "Windows"
        } else {
            "Linux"
        };
        let facts = self.memory.facts();
        let known = if facts.is_empty() { String::new() } else { format!("\nWhat you know about the user:\n- {}", facts.join("\n- ")) };
        // "Write there", "close this": about the app in use.
        let front = hands::front_app().map(|app| format!(" The app in front: {}.", short(&app, 40))).unwrap_or_default();
        let tongue = if language == Language::English { String::new() } else { format!(" The user speaks {language:?}.") };
        format!("The computer runs {system}. Now: {}.{front}{tongue}{known}", Local::now().format("%A, %-d %B %Y, %H:%M"))
    }

    /// Lets a model drive towards `goal`.
    pub fn drive(
        &mut self,
        mind: &mut Chat,
        goal: &str,
        done: Vec<String>,
        language: Language,
        face: &mut dyn Face,
    ) -> Result<(End, Option<Chain>)> {
        Driver::new(self, goal, language, face).drive(mind, goal, done)
    }

    /// Repeats a learned chain. The inner error is what was done until it got lost.
    pub fn repeat(
        &mut self,
        chain: &Chain,
        steps: &[Learned],
        language: Language,
        face: &mut dyn Face,
    ) -> Result<std::result::Result<End, Vec<String>>> {
        Driver::new(self, &chain.phrase, language, face).repeat(chain, steps)
    }
}

fn day(language: Language) -> String {
    const DAYS: [(&str, &str); 7] = [
        ("понедельник", "Monday"),
        ("вторник", "Tuesday"),
        ("среда", "Wednesday"),
        ("четверг", "Thursday"),
        ("пятница", "Friday"),
        ("суббота", "Saturday"),
        ("воскресенье", "Sunday"),
    ];
    const MONTHS: [(&str, &str); 12] = [
        ("января", "January"),
        ("февраля", "February"),
        ("марта", "March"),
        ("апреля", "April"),
        ("мая", "May"),
        ("июня", "June"),
        ("июля", "July"),
        ("августа", "August"),
        ("сентября", "September"),
        ("октября", "October"),
        ("ноября", "November"),
        ("декабря", "December"),
    ];
    let now = Local::now();
    let (weekday, month) = (DAYS[now.weekday().num_days_from_monday() as usize], MONTHS[now.month0() as usize]);
    // The order isn't the same everywhere.
    let text = language.say("Сегодня [weekday], [day] [month].", "It's [weekday], [month] [day].");
    let text = text.replace("[weekday]", language.say(weekday.0, weekday.1)).replace("[month]", language.say(month.0, month.1));
    text.replace("[day]", &now.day().to_string())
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
        // The way models write names.
        for said in ["YouTube", "Youtube", "YouTube app", "сайт Ютуб", "YouTube website"] {
            assert!(matches!(place(said, &installed), Some(Place::Site(s)) if s.contains("youtube")), "{said}");
        }
        assert_eq!(place("Telegram app", &installed), Some(Place::App("Telegram".into())));
        assert_eq!(place("приложение Телеграм", &installed), Some(Place::App("Telegram".into())));
        assert_eq!(place("Cash App", &["Cash App".to_string()]), Some(Place::App("Cash App".into())), "a name of its own");
        assert_eq!(place("что-то непонятное", &installed), None);
    }

    #[test]
    fn files_come_back() {
        let (folder, mut office) = office();
        let file = folder.path().join("notes/a.txt");
        office.write(&file, "one", Language::English).unwrap();
        office.write(&file, "two", Language::English).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "two");
        office.act(&Action::Undo, Language::Russian).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "one");
        office.act(&Action::Undo, Language::Russian).unwrap();
        assert!(!file.exists());
        // It is put away, not gone.
        assert_eq!(fs::read_dir(folder.path().join("undone")).unwrap().count(), 1);
        assert_eq!(office.act(&Action::Undo, Language::English).unwrap().as_deref(), Some("There is nothing to take back."));
    }

    #[test]
    fn reminders_and_memory_come_and_go() {
        let (_folder, mut office) = office();
        let at = Local::now() + chrono::Duration::minutes(20);
        let answer = office.act(&Action::Remind { text: "Чай".into(), at }, Language::Russian).unwrap().unwrap();
        assert!(answer.starts_with("Напомню") && answer.ends_with("Чай."), "{answer}");
        assert_eq!(office.reminders.coming().unwrap().len(), 1);
        office.act(&Action::Remember { text: "Люблю чай".into() }, Language::Russian).unwrap();
        let about = office.about(Language::Russian);
        assert!(about.contains("Люблю чай") && about.contains("speaks Russian"), "{about}");
        assert!(!office.about(Language::English).contains("English"), "it may be another language, one that Raya doesn't know");
        office.act(&Action::Undo, Language::Russian).unwrap();
        office.act(&Action::Undo, Language::Russian).unwrap();
        assert!(office.memory.facts().is_empty() && office.reminders.coming().unwrap().is_empty());
    }

    #[test]
    fn questions_to_the_computer() {
        let (_folder, mut office) = office();
        for (action, start) in
            [(Action::Time, "Сейчас"), (Action::Date, "Сегодня"), (Action::Reminders, "Напоминаний нет"), (Action::Memories, "Пока")]
        {
            let answer = office.act(&action, Language::Russian).unwrap().unwrap();
            assert!(answer.starts_with(start), "{answer}");
        }
    }
}
