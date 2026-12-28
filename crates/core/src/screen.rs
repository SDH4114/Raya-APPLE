//! The front window as a model sees it: numbered things with names, not a picture.

use crate::words::plain;
use serde::{Deserialize, Serialize};
use std::fmt::Write;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn middle(&self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    fn has(&self, (x, y): (f64, f64)) -> bool {
        (self.x..=self.x + self.w).contains(&x) && (self.y..=self.y + self.h).contains(&y)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Button,
    Link,
    Field,
    Checkbox,
    Menu,
    Tab,
    Row,
    Heading,
    Text,
    Other,
}

impl Role {
    pub fn name(self) -> &'static str {
        match self {
            Role::Button => "button",
            Role::Link => "link",
            Role::Field => "field",
            Role::Checkbox => "checkbox",
            Role::Menu => "menu",
            Role::Tab => "tab",
            Role::Row => "row",
            Role::Heading => "heading",
            Role::Text => "text",
            Role::Other => "item",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub role: Role,
    pub name: String,
    /// What a field holds, or whether a box is ticked.
    pub value: String,
    pub rect: Rect,
    /// A password goes here.
    pub is_secret: bool,
    pub is_focused: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Screen {
    pub app: String,
    pub title: String,
    pub items: Vec<Item>,
}

/// More than this a small model loses track of.
const MOST: usize = 150;

impl Screen {
    /// Item number `n` of the list, counted from one.
    pub fn item(&self, n: usize) -> Option<&Item> {
        self.items.get(n.checked_sub(1)?).filter(|_| n <= MOST)
    }

    pub fn focused(&self) -> Option<&Item> {
        self.items.iter().find(|i| i.is_focused)
    }

    /// The thing of this name, counted from one: something to press rather than a text, and the same name rather than a longer one,
    /// like "basket" for "Basket, 3 items". `None` if there is none, or if it could be several.
    pub fn named(&self, what: &str) -> Option<usize> {
        let what = plain(what);
        if what.is_empty() {
            return None;
        }
        let words: Vec<&str> = what.split(' ').collect();
        let is_same = |i: &Item| plain(&i.name) == what;
        let is_part = |i: &Item| plain(&i.name).split(' ').collect::<Vec<_>>().windows(words.len()).any(|w| w == words);
        let is_text = |i: &Item| matches!(i.role, Role::Text | Role::Heading);
        let ways: [&dyn Fn(&Item) -> bool; 3] =
            [&|i| !is_text(i) && is_same(i), &|i| is_text(i) && is_same(i), &|i| !is_text(i) && is_part(i)];
        let found = ways.iter().find_map(|fits| {
            let all: Vec<_> = self.items.iter().take(MOST).enumerate().filter(|(_, i)| i.role != Role::Other && fits(i)).collect();
            (!all.is_empty()).then_some(all)
        })?;
        let (at, first) = found[0];
        // A button inside a link is one thing. Some windows don't say where things are, then nothing is known to be inside.
        let is_one = |i: &Item| first.rect.w > 0.0 && first.rect.has(i.rect.middle());
        found[1..].iter().all(|(_, i)| is_one(i)).then_some(at + 1)
    }

    /// Whether there's next to nothing in it to press or to write into: the app draws everything itself and tells nobody.
    pub fn is_bare(&self) -> bool {
        // Every window has buttons to close it and the like.
        const FRAME: &[&str] = &["close", "minimize", "minimise", "zoom", "maximize", "restore", "full screen", "enter full screen"];
        let is_use = |i: &&Item| !matches!(i.role, Role::Text | Role::Heading | Role::Other);
        let is_frame = |i: &&Item| {
            let name = i.name.to_lowercase();
            name.is_empty() && i.role == Role::Button || FRAME.contains(&name.trim_end_matches(" button")) || name.contains("окно")
        };
        self.items.iter().filter(is_use).filter(|i| !is_frame(i)).count() < 3
    }

    pub fn describe(&self) -> String {
        if self.app.is_empty() && self.items.is_empty() {
            return "(no window is open)\n".into();
        }
        let mut text = format!("App: {}\nWindow: {}\n", short(&self.app, 60), short(&self.title, 100));
        for (n, item) in self.items.iter().take(MOST).enumerate() {
            let _ = write!(text, "{} {} \"{}\"", n + 1, item.role.name(), short(&item.name, 80));
            if item.is_secret {
                text.push_str(" (password)");
            } else if !item.value.is_empty() && item.value != item.name {
                let _ = write!(text, " = \"{}\"", short(&item.value, 120));
            }
            if item.is_focused {
                text.push_str(" (focused)");
            }
            text.push('\n');
        }
        if self.items.len() > MOST {
            let _ = writeln!(text, "… and {} more below: scroll to see them.", self.items.len() - MOST);
        }
        if self.items.is_empty() {
            text.push_str("The window doesn't tell what is in it.\n");
        }
        text
    }
}

/// On one line, no longer than `most` letters, without quotes that would end it early.
pub fn short(text: &str, most: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ").replace('"', "'");
    if line.chars().count() <= most { line } else { line.chars().take(most).chain(['…']).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn item(role: Role, name: &str) -> Item {
        Item { role, name: name.into(), value: String::new(), rect: Rect::default(), is_secret: false, is_focused: false }
    }

    #[test]
    fn a_window_in_words() {
        let password = Item { is_secret: true, value: "hunter2".into(), ..item(Role::Field, "Password") };
        let search = Item { value: "a \"b\"\nc".into(), is_focused: true, ..item(Role::Field, "Search") };
        let screen = Screen { app: "Safari".into(), title: "Sign in".into(), items: vec![item(Role::Button, "OK"), password, search] };
        let text = screen.describe();
        assert_eq!(
            text,
            "App: Safari\nWindow: Sign in\n1 button \"OK\"\n2 field \"Password\" (password)\n3 field \"Search\" = \"a 'b' c\" (focused)\n"
        );
        assert!(!text.contains("hunter2"));
    }

    #[test]
    fn things_by_their_names() {
        let items = vec![
            item(Role::Heading, "Search"),
            item(Role::Field, "Search books"),
            item(Role::Button, "Search"),
            item(Role::Link, "Basket, 3 items"),
            item(Role::Button, "Add Ali and Nino"),
            item(Role::Button, "Add Margarita"),
            item(Role::Text, "Total"),
        ];
        let screen = Screen { items, ..Default::default() };
        assert_eq!(screen.named("search"), Some(3), "not the heading, and not the longer name");
        assert_eq!(screen.named("basket"), Some(4));
        assert_eq!(screen.named("add margarita"), Some(6));
        assert_eq!(screen.named("Total"), Some(7), "a text, if there's nothing else");
        assert_eq!(screen.named("add"), None, "there are two");
        assert_eq!(screen.named("ask"), None, "part of a word isn't a word");
        assert_eq!(screen.named(""), None);
    }

    #[test]
    fn one_of_several_is_not_guessed() {
        let at = |role, name: &str, y: f64| Item { rect: Rect { x: 0.0, y, w: 100.0, h: 20.0 }, ..item(role, name) };
        let screen = |items| Screen { items, ..Default::default() };
        let rows = screen(vec![at(Role::Button, "Delete", 0.0), at(Role::Button, "Delete", 40.0)]);
        assert_eq!(rows.named("delete"), None, "which of the two?");
        let nested = screen(vec![at(Role::Link, "Sign in", 0.0), at(Role::Button, "Sign in", 0.0)]);
        assert_eq!(nested.named("sign in"), Some(1), "a button in a link is one thing");
    }

    #[test]
    fn windows_that_tell_nothing() {
        let frame = [item(Role::Button, "close button"), item(Role::Button, ""), item(Role::Button, "Zoom"), item(Role::Text, "Song")];
        let screen = |more: &[Item]| Screen { items: frame.iter().chain(more).cloned().collect(), ..Default::default() };
        assert!(Screen::default().is_bare() && screen(&[]).is_bare() && screen(&[item(Role::Button, "Menu")]).is_bare());
        assert!(!screen(&[item(Role::Button, "Play"), item(Role::Button, "Next"), item(Role::Field, "")]).is_bare());
    }

    #[test]
    fn numbers_beyond_the_list_name_nothing() {
        let screen = Screen { items: vec![item(Role::Button, "x"); 200], ..Default::default() };
        assert!(screen.item(0).is_none() && screen.item(1).is_some() && screen.item(150).is_some());
        assert!(screen.item(151).is_none(), "it was never shown");
        assert!(screen.describe().contains("50 more"));
    }
}
