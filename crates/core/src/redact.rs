//! Keys, card numbers and one-time codes, which no model has to see.

use regex::Regex;
use std::sync::LazyLock;

static KEYS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"\b(?:sk|pk|rk)[-_][A-Za-z0-9_-]{16,}|\bgh[pousr]_[A-Za-z0-9]{20,}|\bgithub_pat_[A-Za-z0-9_]{20,}|\bAKIA[0-9A-Z]{16}\b|\bAIza[0-9A-Za-z_-]{30,}",
        r"|\bxox[abprs]-[A-Za-z0-9-]{10,}|\bnvapi-[A-Za-z0-9_-]{20,}|\bhf_[A-Za-z0-9]{20,}|\bglpat-[A-Za-z0-9_-]{16,}|\b\d{8,10}:[A-Za-z0-9_-]{35}\b",
        r"|\beyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}|-----BEGIN [A-Z ]*PRIVATE KEY-----[\s\S]*?(?:-----END [A-Z ]*PRIVATE KEY-----|$)"
    ))
    .expect("the pattern is right")
});
static NAMED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)\b(password|passwd|api[ _-]?key|secret|access[ _-]?token|пароль|секрет)(\s*(?:[:=]|is|это)\s*)("[^"\n]+"|\S+)"#)
        .expect("the pattern is right")
});
static CODES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b((?:one[- ]time|verification|security|confirmation|login)\s+code|otp|код(?:\s+(?:подтверждения|из смс|для входа|безопасности))?)(\D{1,12})(\d{4,8})\b")
        .expect("the pattern is right")
});
static DIGITS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b\d(?:[ -]?\d){12,18}\b").expect("the pattern is right"));

const HIDDEN: &str = "[hidden]";

/// The text with every secret in it covered.
pub fn redact(text: &str) -> String {
    let text = KEYS.replace_all(text, HIDDEN);
    let text = NAMED.replace_all(&text, |c: &regex::Captures| format!("{}{}{HIDDEN}", &c[1], &c[2]));
    let text = CODES.replace_all(&text, |c: &regex::Captures| format!("{}{}{HIDDEN}", &c[1], &c[2]));
    DIGITS.replace_all(&text, |c: &regex::Captures| if is_card(&c[0]) { HIDDEN.to_string() } else { c[0].to_string() }).into_owned()
}

pub fn has_secret(text: &str) -> bool {
    KEYS.is_match(text) || DIGITS.find_iter(text).any(|d| is_card(d.as_str()))
}

/// The checksum that every card number satisfies, and one in ten other numbers.
fn is_card(text: &str) -> bool {
    let digits: Vec<u32> = text.chars().filter_map(|c| c.to_digit(10)).collect();
    let sum: u32 = digits.iter().rev().enumerate().map(|(i, d)| if i % 2 == 1 { d * 2 / 10 + d * 2 % 10 } else { *d }).sum();
    (13..=19).contains(&digits.len()) && sum.is_multiple_of(10) && digits.iter().any(|d| *d != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_are_covered() {
        // Put together here, so that no scanner takes it for a real one.
        let key = format!("sk-{}", "a1B2".repeat(8));
        assert_eq!(redact(&format!("key {key} end")), "key [hidden] end");
        assert_eq!(redact("card 4111 1111 1111 1111, ok"), "card [hidden], ok");
        assert_eq!(redact("Пароль: qwerty123 и всё"), "Пароль: [hidden] и всё");
        assert_eq!(redact("Your verification code is 482913."), "Your verification code is [hidden].");
        assert_eq!(redact("код подтверждения 4821"), "код подтверждения [hidden]");
        assert!(has_secret(&key) && !has_secret("обычный текст 12345"));
    }

    #[test]
    fn ordinary_text_stays() {
        for text in ["Звонить +994 50 123 45 67", "order 1234567890123", "в 19:30", "the secret garden", "код 5 этажа", "skeleton"]
        {
            assert_eq!(redact(text), text);
        }
    }
}
