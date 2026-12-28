//! The language in which a model drives the computer: one step per line, each run as soon as its line is complete.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum Step {
    Click {
        item: usize,
        how: Click,
    },
    /// A place in the picture of the window, in thousandths of its width and height.
    Point {
        x: u16,
        y: u16,
        /// What the model takes it for.
        what: String,
    },
    /// Into an item, or into whatever has the focus.
    Type {
        item: Option<usize>,
        text: String,
    },
    Press {
        keys: String,
    },
    Scroll {
        is_down: bool,
    },
    /// Asks for a picture of the window: the list isn't enough.
    Look,
    Open {
        what: String,
    },
    Wait {
        ms: u64,
    },
    Say {
        text: String,
    },
    Done {
        text: String,
    },
    /// Ends without the result.
    Fail {
        text: String,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Click {
    #[default]
    Once,
    Double,
    Right,
}

impl Step {
    /// `None` for anything that isn't a step: models like to explain themselves.
    pub fn parse(line: &str) -> Option<Self> {
        let line = line.trim_start_matches(['-', '*', '`', ' ', '\t']).trim_end_matches(['`', ' ', '\r', '\t']);
        let (verb, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = rest.trim();
        let quoted = || unquote(rest);
        // Some leave the quotes out.
        let words = || quoted().or_else(|| (!rest.is_empty()).then(|| rest.to_string()));
        let number = rest.split(|c: char| !c.is_ascii_digit()).find(|p| !p.is_empty());
        Some(match verb.to_lowercase().trim_end_matches(':') {
            "click" => {
                let how = match rest.to_lowercase() {
                    r if r.contains("double") => Click::Double,
                    r if r.contains("right") => Click::Right,
                    _ => Click::Once,
                };
                Step::Click { item: number?.parse().ok()?, how }
            }
            "point" => {
                let before = rest.split('"').next().unwrap_or_default();
                let mut numbers = before.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).map(str::parse::<u16>);
                let (x, y) = (numbers.next()?.ok()?, numbers.next()?.ok()?);
                (x <= 1000 && y <= 1000).then(|| Step::Point { x, y, what: quoted().unwrap_or_default() })?
            }
            "type" => {
                let before = rest.split('"').next().unwrap_or_default();
                let item = before.split(|c: char| !c.is_ascii_digit()).find(|p| !p.is_empty());
                Step::Type { item: item.map(str::parse).transpose().ok()?, text: quoted()? }
            }
            "press" => Step::Press { keys: keys(rest)? },
            "scroll" => Step::Scroll { is_down: !rest.to_lowercase().contains("up") },
            // "Look for the button" is an explanation.
            "look" if rest.is_empty() => Step::Look,
            "open" => Step::Open { what: words()? },
            "wait" => Step::Wait { ms: number.and_then(|n| n.parse().ok()).unwrap_or(500).min(5_000) },
            "say" => Step::Say { text: words()? },
            "done" => Step::Done { text: words().unwrap_or_default() },
            "fail" => Step::Fail { text: words().unwrap_or_default() },
            _ => return None,
        })
    }

    /// Whether the screen is likely another one afterwards, so that numbers from the old one mean nothing.
    pub fn changes_screen(&self) -> bool {
        match self {
            Step::Click { .. } | Step::Point { .. } | Step::Open { .. } | Step::Scroll { .. } => true,
            Step::Press { keys } => !matches!(keys.as_str(), "tab" | "left" | "right" | "up" | "down" | "backspace" | "home" | "end"),
            _ => false,
        }
    }
}

/// What stands between the first quote and the last. `\"` and `\n` mean what they usually do.
fn unquote(text: &str) -> Option<String> {
    let start = text.find('"')?;
    let mut result = String::new();
    let mut letters = text[start + 1..].chars();
    loop {
        match letters.next()? {
            '"' => return Some(result),
            '\\' => match letters.next()? {
                'n' => result.push('\n'),
                't' => result.push('\t'),
                other => result.push(other),
            },
            other => result.push(other),
        }
    }
}

/// `Cmd + Shift + T` as `cmd+shift+t`; `None` for what isn't a key.
fn keys(text: &str) -> Option<String> {
    let text: String = text.to_lowercase().chars().filter(|c| !c.is_whitespace() && *c != '"').collect();
    let parts: Vec<&str> = text
        .split('+')
        .map(|part| match part {
            "command" | "⌘" | "meta" | "super" | "win" | "windows" => "cmd",
            "control" => "ctrl",
            "option" | "opt" => "alt",
            "return" => "enter",
            "esc" => "escape",
            "del" => "delete",
            "pgdn" | "page_down" => "pagedown",
            "pgup" | "page_up" => "pageup",
            other => other,
        })
        .collect();
    let (key, held) = parts.split_last()?;
    let is_key = key.chars().count() == 1
        || matches!(
            *key,
            "enter"
                | "escape"
                | "tab"
                | "space"
                | "backspace"
                | "delete"
                | "up"
                | "down"
                | "left"
                | "right"
                | "home"
                | "end"
                | "pageup"
                | "pagedown"
        )
        || key.strip_prefix('f').and_then(|n| n.parse().ok()).is_some_and(|n: u8| (1..=12).contains(&n));
    (is_key && held.iter().all(|h| matches!(*h, "cmd" | "ctrl" | "alt" | "shift"))).then(|| parts.join("+"))
}

/// Puts what a model writes, in whatever pieces it comes, together into lines.
#[derive(Default)]
pub struct Lines(String);

impl Lines {
    pub fn add(&mut self, piece: &str) -> Vec<Step> {
        self.0.push_str(piece);
        let Some(end) = self.0.rfind('\n') else { return vec![] };
        let rest = self.0.split_off(end + 1);
        std::mem::replace(&mut self.0, rest).lines().filter_map(Step::parse).collect()
    }
    /// The last line has no end of its own.
    pub fn finish(self) -> Option<Step> {
        Step::parse(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(line: &str) -> Step {
        Step::parse(line).unwrap_or_else(|| panic!("{line}"))
    }

    #[test]
    fn steps_as_models_write_them() {
        assert_eq!(step("click 12"), Step::Click { item: 12, how: Click::Once });
        assert_eq!(step("- `click #3 double`"), Step::Click { item: 3, how: Click::Double });
        assert_eq!(step(r#"type 4 "say \"hi\" to 5""#), Step::Type { item: Some(4), text: "say \"hi\" to 5".into() });
        assert_eq!(step(r#"type "2+3=""#), Step::Type { item: None, text: "2+3=".into() });
        assert_eq!(step("press Command + Shift + T"), Step::Press { keys: "cmd+shift+t".into() });
        assert_eq!(step("Press Return"), Step::Press { keys: "enter".into() });
        assert_eq!(step("scroll up"), Step::Scroll { is_down: false });
        assert_eq!(step(r#"point 512, 300 "2 arrows""#), Step::Point { x: 512, y: 300, what: "2 arrows".into() });
        assert_eq!(step("look"), Step::Look);
        assert_eq!(step("open Safari"), Step::Open { what: "Safari".into() });
        assert_eq!(step("wait 90000"), Step::Wait { ms: 5_000 });
        assert_eq!(step("done"), Step::Done { text: String::new() });
        assert_eq!(step(r#"fail "Нет такого чата.""#), Step::Fail { text: "Нет такого чата.".into() });
        assert_eq!(step(r#"done: "Готово.""#), Step::Done { text: "Готово.".into() });
    }

    #[test]
    fn what_is_not_a_step() {
        for line in [
            "",
            "I will click the button",
            "click the button",
            "type hello",
            "type \"unfinished",
            "press the button",
            "press cmd+shift",
            "point 1200 300 \"outside\"",
            "point 300",
            "look for the button",
            "rm -rf /",
            "click 99999999999999999999999",
        ] {
            assert_eq!(Step::parse(line), None, "{line}");
        }
    }

    #[test]
    fn a_step_is_ready_when_its_line_ends() {
        let mut lines = Lines::default();
        assert!(lines.add("cli").is_empty());
        assert!(lines.add("ck 1").is_empty());
        assert_eq!(lines.add("2\npress enter\nty"), [step("click 12"), step("press enter")]);
        assert!(lines.add("pe \"x\"").is_empty());
        assert_eq!(lines.finish(), Some(step("type \"x\"")));
    }
}
