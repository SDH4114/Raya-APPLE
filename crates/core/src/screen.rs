//! The front window as a model sees it: numbered things with names, not a picture.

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

    pub fn describe(&self) -> String {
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
            text.push_str("Nothing in this window can be read.\n");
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
        assert_eq!(text, "App: Safari\nWindow: Sign in\n1 button \"OK\"\n2 field \"Password\" (password)\n3 field \"Search\" = \"a 'b' c\" (focused)\n");
        assert!(!text.contains("hunter2"));
    }

    #[test]
    fn numbers_beyond_the_list_name_nothing() {
        let screen = Screen { items: vec![item(Role::Button, "x"); 200], ..Default::default() };
        assert!(screen.item(0).is_none() && screen.item(1).is_some() && screen.item(150).is_some());
        assert!(screen.item(151).is_none(), "it was never shown");
        assert!(screen.describe().contains("50 more"));
    }
}
