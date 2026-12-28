//! Which steps go ahead, which wait for a yes, and which never happen.

use crate::{
    redact,
    screen::{Item, Role, Screen},
    steps::Step,
    words::plain,
};

#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    Free,
    /// Waits for a yes. The words say what is about to happen.
    Ask(String),
    Never(&'static str),
}

/// Starts of words on buttons that can't be taken back.
const FINAL: &[&str] = &[
    "send", "post", "publish", "tweet", "reply", "submit", "buy", "pay", "purchase", "order", "checkout", "subscribe", "donate", "transfer", "book",
    "delete", "remove", "erase", "empty", "format", "reset", "uninstall", "discard", "unsubscribe", "sign out", "log out", "shut down", "restart",
    "confirm", "accept", "agree", "authorize", "allow", "install", "share", "call", "don't save", "overwrite", "replace",
    "отправ", "опублик", "запост", "ответить", "куп", "оплат", "заплат", "заказ", "оформ", "подпис", "перевест", "перевод", "заброниров",
    "удал", "стер", "очист", "сброс", "отпис", "выйти", "выключ", "перезагруз", "подтверд", "принять", "соглас", "разреш", "установ", "поделит",
    "позвон", "не сохран", "замен", "перезапис",
];

/// Where Enter sends what was written.
const MESSENGERS: &[&str] = &[
    "telegram", "whatsapp", "messages", "slack", "discord", "teams", "signal", "messenger", "viber", "skype", "vk", "wechat", "line", "element", "mail",
];
const MESSAGE_FIELDS: &[&str] = &["message", "comment", "reply", "post", "tweet", "chat", "сообщен", "коммент", "ответ", "запис"];

fn is_final(name: &str) -> bool {
    let name = plain(name);
    FINAL.iter().any(|w| {
        name.match_indices(w).any(|(at, found)| {
            let is_start = name[..at].chars().last().is_none_or(|c| !c.is_alphanumeric());
            // English ones as whole words, give or take an ending; Russian ones are stems.
            let ending = name[at + found.len()..].split(' ').next().unwrap_or_default();
            is_start && (!found.is_ascii() || matches!(ending, "" | "s" | "ed" | "ing" | "e"))
        })
    })
}

fn is_message(screen: &Screen, field: Option<&Item>) -> bool {
    let app = screen.app.to_lowercase();
    let is_messenger = MESSENGERS.iter().any(|m| app.split(|c: char| !c.is_alphanumeric()).any(|w| w == *m));
    is_messenger || field.is_some_and(|f| MESSAGE_FIELDS.iter().any(|m| f.name.to_lowercase().contains(m)))
}

pub fn judge(step: &Step, screen: &Screen) -> Verdict {
    match step {
        Step::Click { item, .. } => match screen.item(*item) {
            Some(item) if !matches!(item.role, Role::Field | Role::Text | Role::Heading) && is_final(&item.name) => {
                Verdict::Ask(format!("“{}” — {}", item.name, screen.app))
            }
            _ => Verdict::Free,
        },
        Step::Type { item, text } => {
            let field = item.map_or_else(|| screen.focused(), |n| screen.item(n));
            if field.is_some_and(|f| f.is_secret) {
                Verdict::Never("Raya never types passwords.")
            } else if redact::has_secret(text) {
                Verdict::Never("Raya never types keys or card numbers.")
            } else if text.contains('\n') && is_message(screen, field) {
                Verdict::Ask(format!("“{}” — {}", text.trim(), screen.app))
            } else {
                Verdict::Free
            }
        }
        Step::Press { keys } => {
            let is_send = keys == "enter" && is_message(screen, screen.focused()) || matches!(keys.as_str(), "cmd+enter" | "ctrl+enter");
            let is_loss = matches!(keys.as_str(), "cmd+delete" | "cmd+backspace" | "shift+delete" | "cmd+alt+escape" | "ctrl+alt+delete" | "cmd+shift+q");
            // Enter on a focused button presses it.
            let is_button = matches!(keys.as_str(), "enter" | "space") && screen.focused().is_some_and(|f| f.role == Role::Button && is_final(&f.name));
            if is_send || is_loss || is_button { Verdict::Ask(format!("{keys} — {}", screen.app)) } else { Verdict::Free }
        }
        _ => Verdict::Free,
    }
}

/// Commands that only look. Everything else in a shell is asked about.
pub fn is_harmless_command(command: &str) -> bool {
    if command.contains(['|', ';', '&', '>', '<', '`', '$', '\n', '\r', '(', ')', '%', '^']) {
        return false;
    }
    let words: Vec<&str> = command.split_whitespace().collect();
    match words[..] {
        // These two can also set.
        ["date" | "hostname"] => true,
        ["pwd" | "ls" | "dir" | "whoami" | "uptime" | "df" | "du" | "uname" | "wc" | "sw_vers", ..] => true,
        ["git", "status" | "log" | "diff", ref rest @ ..] => !rest.iter().any(|a| a.starts_with("--output") || a.starts_with("--ext") || a.starts_with("-o")),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{screen::Rect, steps::Click};

    fn item(role: Role, name: &str, is_secret: bool, is_focused: bool) -> Item {
        Item { role, name: name.into(), value: String::new(), rect: Rect::default(), is_secret, is_focused }
    }
    fn click(app: &str, name: &str) -> Verdict {
        let screen = Screen { app: app.into(), items: vec![item(Role::Button, name, false, false)], ..Default::default() };
        judge(&Step::Click { item: 1, how: Click::Once }, &screen)
    }
    fn press(app: &str, keys: &str, focused: Item) -> Verdict {
        judge(&Step::Press { keys: keys.into() }, &Screen { app: app.into(), items: vec![focused], ..Default::default() })
    }

    #[test]
    fn what_cannot_be_taken_back_is_asked_about() {
        for name in ["Send", "Post", "Buy now", "Place order", "Delete…", "Move and Replace", "Отправить", "Удалить чат", "Оплатить 500 ₽", "Подтвердить"] {
            assert!(matches!(click("Safari", name), Verdict::Ask(_)), "{name}");
        }
        for name in ["OK", "Search", "Sender", "Postal code", "Payment history", "Next", "Далее", "7", "Bookmarks", "Settings", "Копировать"] {
            assert_eq!(click("Safari", name), Verdict::Free, "{name}");
        }
    }

    #[test]
    fn enter_that_sends_is_asked_about() {
        let field = |name| item(Role::Field, name, false, true);
        assert!(matches!(press("Telegram", "enter", field("Write")), Verdict::Ask(_)));
        assert!(matches!(press("Google Chrome", "enter", field("Add a comment…")), Verdict::Ask(_)));
        assert!(matches!(press("Notes", "cmd+enter", field("")), Verdict::Ask(_)));
        assert!(matches!(press("Finder", "cmd+backspace", field("")), Verdict::Ask(_)));
        assert!(matches!(press("Shop", "enter", item(Role::Button, "Pay", false, true)), Verdict::Ask(_)));
        assert_eq!(press("Google Chrome", "enter", field("Search")), Verdict::Free);
        assert_eq!(press("Pipeline", "enter", field("Search")), Verdict::Free);
    }

    #[test]
    fn passwords_and_keys_are_never_typed() {
        let screen = Screen { items: vec![item(Role::Field, "Password", true, true), item(Role::Field, "Name", false, false)], ..Default::default() };
        let typed = |item, text: &str| judge(&Step::Type { item, text: text.into() }, &screen);
        assert!(matches!(typed(Some(1), "x"), Verdict::Never(_)));
        assert!(matches!(typed(None, "x"), Verdict::Never(_)), "it has the focus");
        assert!(matches!(typed(Some(2), "4111 1111 1111 1111"), Verdict::Never(_)));
        assert_eq!(typed(Some(2), "Haos"), Verdict::Free);
    }

    #[test]
    fn a_line_break_sends_in_a_messenger() {
        let screen = Screen { app: "Slack".into(), items: vec![item(Role::Field, "", false, true)], ..Default::default() };
        assert!(matches!(judge(&Step::Type { item: None, text: "hi\n".into() }, &screen), Verdict::Ask(_)));
    }

    #[test]
    fn commands_that_only_look() {
        for command in ["ls -la", "git status", "df -h", "date"] {
            assert!(is_harmless_command(command), "{command}");
        }
        for command in ["touch x", "ls; touch x", "ls $(touch x)", "git push", "git diff --output=x", "date 0101", "cat x > y", "ls %PATH%", ""] {
            assert!(!is_harmless_command(command), "{command}");
        }
    }
}
