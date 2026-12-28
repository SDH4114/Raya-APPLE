//! Reminders and timers, in the file the first version kept them in.

use crate::files;
use anyhow::Result;
use chrono::{DateTime, Duration, Local, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reminder {
    pub id: String,
    pub message: String,
    pub next_run: DateTime<Utc>,
    pub repeat: Repeat,
    pub enabled: bool,
    /// What else the first version wrote there.
    #[serde(flatten)]
    rest: serde_json::Map<String, serde_json::Value>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Repeat {
    None,
    Daily,
}

pub struct Reminders(PathBuf);

impl Reminders {
    pub fn new(home: &Path) -> Self {
        Self(home.join("scheduled.json"))
    }

    fn all(&self) -> Result<Vec<Reminder>> {
        files::read(&self.0)
    }

    /// Those still to come, the next one first.
    pub fn coming(&self) -> Result<Vec<Reminder>> {
        let mut all = self.all()?;
        all.retain(|r| r.enabled);
        all.sort_by_key(|r| r.next_run);
        Ok(all)
    }

    pub fn add(&self, message: &str, at: DateTime<Local>, repeat: Repeat) -> Result<String> {
        let mut all = self.all()?;
        let at = at.with_timezone(&Utc);
        // Unique among them, and readable.
        let id = (0..).map(|n| format!("{:x}", at.timestamp_millis() + n)).find(|id| all.iter().all(|r| r.id != *id));
        let id = id.expect("numbers don't end");
        let rest = serde_json::json!({ "kind": "reminder", "source": "agent", "webNotification": false });
        let rest = rest.as_object().cloned().unwrap_or_default();
        all.push(Reminder { id: id.clone(), message: message.into(), next_run: at, repeat, enabled: true, rest });
        self.save(&all)?;
        Ok(id)
    }

    pub fn cancel(&self, id: &str) -> Result<bool> {
        let mut all = self.all()?;
        let is_found = all.iter_mut().find(|r| r.id == id && r.enabled).map(|r| r.enabled = false).is_some();
        if is_found {
            self.save(&all)?;
        }
        Ok(is_found)
    }

    /// What is due by now. Each comes up once, however late: a computer that slept still reminds.
    pub fn due(&self, now: DateTime<Local>) -> Result<Vec<Reminder>> {
        let (mut all, now) = (self.all()?, now.with_timezone(&Utc));
        let mut due = vec![];
        for reminder in all.iter_mut().filter(|r| r.enabled && r.next_run <= now) {
            due.push(reminder.clone());
            match reminder.repeat {
                Repeat::None => reminder.enabled = false,
                Repeat::Daily => reminder.next_run += Duration::days((now - reminder.next_run).num_days() + 1),
            }
        }
        if !due.is_empty() {
            // What is long over goes; the first version kept it all.
            all.retain(|r| r.enabled || now - r.next_run < Duration::days(7));
            self.save(&all)?;
        }
        Ok(due)
    }

    fn save(&self, all: &[Reminder]) -> Result<()> {
        let mut value = serde_json::to_value(all)?;
        // JavaScript's own way to write it, with milliseconds.
        for (row, reminder) in value.as_array_mut().into_iter().flatten().zip(all) {
            row["nextRun"] = reminder.next_run.to_rfc3339_opts(SecondsFormat::Millis, true).into();
        }
        Ok(files::write(&self.0, &serde_json::to_string_pretty(&value)?)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_comes_up_once() {
        let folder = tempfile::tempdir().unwrap();
        let reminders = Reminders::new(folder.path());
        let now = Local::now();
        let late = reminders.add("поздно", now + Duration::hours(2), Repeat::None).unwrap();
        reminders.add("рано", now + Duration::minutes(1), Repeat::None).unwrap();
        assert_eq!(reminders.coming().unwrap()[0].message, "рано");
        assert!(reminders.due(now).unwrap().is_empty());
        assert_eq!(reminders.due(now + Duration::minutes(5)).unwrap().len(), 1);
        assert!(reminders.due(now + Duration::minutes(5)).unwrap().is_empty());
        assert!(reminders.cancel(&late).unwrap() && !reminders.cancel(&late).unwrap());
        assert!(reminders.due(now + Duration::days(1)).unwrap().is_empty());
    }

    #[test]
    fn a_daily_one_returns_at_its_hour_after_days_asleep() {
        let folder = tempfile::tempdir().unwrap();
        let reminders = Reminders::new(folder.path());
        let start = Local::now();
        reminders.add("вода", start, Repeat::Daily).unwrap();
        assert_eq!(reminders.due(start + Duration::days(3) + Duration::hours(1)).unwrap().len(), 1);
        let next = reminders.coming().unwrap()[0].next_run;
        assert_eq!(next.timestamp_millis(), (start + Duration::days(4)).timestamp_millis());
    }

    #[test]
    fn the_first_versions_file_is_understood() {
        let folder = tempfile::tempdir().unwrap();
        let old = r#"[{"id":"a1","message":"m","nextRun":"2026-01-01T10:00:00.000Z","repeat":"daily","enabled":true,"kind":"scheduled","source":"web","webNotification":true}]"#;
        std::fs::write(folder.path().join("scheduled.json"), old).unwrap();
        let reminders = Reminders::new(folder.path());
        assert_eq!(reminders.due(Local::now()).unwrap()[0].message, "m");
        let text = std::fs::read_to_string(folder.path().join("scheduled.json")).unwrap();
        assert!(text.contains("\"webNotification\": true") && text.contains(".000Z"));
    }
}
