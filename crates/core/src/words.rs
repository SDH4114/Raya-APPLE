//! Putting what someone said into a form that can be compared.

/// How people address Raya, or ask nicely. None of it changes what is asked for.
const OPENINGS: &[&str] = &[
    "эй",
    "окей",
    "ок",
    "рая",
    "райя",
    "слушай",
    "пожалуйста",
    "плиз",
    "будь добра",
    "можешь",
    "ты можешь",
    "давай",
    "ну",
    "а",
    "hey",
    "ok",
    "okay",
    "raya",
    "please",
    "can you",
    "could you",
    "would you",
    "будь ласка",
    "гей",
    "bitte",
    "por favor",
    "per favore",
    "s'il te plaît",
    "s'il vous plaît",
    "lütfen",
    "zəhmət olmasa",
];
const CLOSINGS: &[&str] = &[
    "пожалуйста",
    "плиз",
    "рая",
    "please",
    "raya",
    "for me",
    "сейчас",
    "now",
    "спасибо",
    "thanks",
    "будь ласка",
    "дякую",
    "bitte",
    "danke",
    "por favor",
    "gracias",
    "obrigado",
    "obrigada",
    "per favore",
    "grazie",
    "s'il te plaît",
    "s'il vous plaît",
    "merci",
    "lütfen",
    "teşekkürler",
    "zəhmət olmasa",
    "təşəkkürlər",
];

/// Lower case, one space between words, no punctuation around them, `ё` as `е`.
pub fn plain(text: &str) -> String {
    // A capital İ leaves a dot of its own behind.
    let lower = text.to_lowercase().replace('ё', "е").replace('’', "'").replace('\u{307}', "");
    let words = lower.split_whitespace().map(|w| {
        // The percent sign and what is inside a word, as in 19:30 or node.js, mean something.
        w.trim_matches(|c: char| !(c.is_alphanumeric() || "%+#".contains(c)))
    });
    words.filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// `plain`, without calling Raya by name and without politeness.
pub fn request(text: &str) -> String {
    let mut rest = plain(text);
    while let Some(cut) = OPENINGS.iter().find_map(|o| rest.strip_prefix(o)?.strip_prefix(' ').map(str::to_string)) {
        rest = cut;
    }
    while let Some(cut) = CLOSINGS.iter().find_map(|c| rest.strip_suffix(c)?.strip_suffix(' ').map(str::to_string)) {
        rest = cut;
    }
    rest
}

/// The same piece of `original` that `part` is of its plain form: what someone wants remembered keeps its capitals.
pub fn as_written(original: &str, part: &str) -> String {
    let wanted: Vec<&str> = part.split(' ').collect();
    let written: Vec<&str> = original.split_whitespace().filter(|w| !plain(w).is_empty()).collect();
    let place = written.windows(wanted.len().max(1)).position(|w| w.iter().zip(&wanted).all(|(a, b)| plain(a) == *b));
    match place {
        Some(at) => written[at..at + wanted.len()].join(" ").trim_end_matches(['.', '!', ',']).to_string(),
        None => part.to_string(),
    }
}

/// A whole number at the start of `words`, in digits or in words, and how many words it took.
pub fn number(words: &[&str]) -> Option<(u32, usize)> {
    let first = words.first()?;
    if let Ok(n) = first.trim_end_matches('%').parse() {
        return Some((n, 1));
    }
    let (mut total, mut taken, mut last) = (0, 0, u32::MAX);
    for word in words {
        let Some(n) = value(word) else { break };
        // Twenty five, but not five twenty.
        let fits = if last == u32::MAX { true } else { (last >= 100 && n < 100) || ((20..100).contains(&last) && n < 10 && n > 0) };
        if !fits {
            break;
        }
        (total, taken, last) = (total + n, taken + 1, n);
    }
    (taken > 0).then_some((total, taken))
}

fn value(word: &str) -> Option<u32> {
    Some(match word {
        "ноль" | "zero" => 0,
        "один" | "одну" | "одна" | "one" => 1,
        "два" | "две" | "two" => 2,
        "три" | "three" => 3,
        "четыре" | "four" => 4,
        "пять" | "five" => 5,
        "шесть" | "six" => 6,
        "семь" | "seven" => 7,
        "восемь" | "eight" => 8,
        "девять" | "nine" => 9,
        "десять" | "ten" => 10,
        "одиннадцать" | "eleven" => 11,
        "двенадцать" | "twelve" => 12,
        "тринадцать" | "thirteen" => 13,
        "четырнадцать" | "fourteen" => 14,
        "пятнадцать" | "fifteen" => 15,
        "шестнадцать" | "sixteen" => 16,
        "семнадцать" | "seventeen" => 17,
        "восемнадцать" | "eighteen" => 18,
        "девятнадцать" | "nineteen" => 19,
        "двадцать" | "twenty" => 20,
        "тридцать" | "thirty" => 30,
        "сорок" | "forty" => 40,
        "пятьдесят" | "fifty" => 50,
        "шестьдесят" | "sixty" => 60,
        "семьдесят" | "seventy" => 70,
        "восемьдесят" | "eighty" => 80,
        "девяносто" | "ninety" => 90,
        "сто" | "hundred" => 100,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_politeness_are_left_out() {
        assert_eq!(request("Эй, Рая, открой, пожалуйста, Телеграм!"), "открой пожалуйста телеграм");
        assert_eq!(request("Рая, сделай тише, пожалуйста."), "сделай тише");
        assert_eq!(request("Hey Raya, could you pause the music please?"), "pause the music");
        // A name alone isn't cut down to nothing.
        assert_eq!(request("Рая"), "рая");
        // A word that only starts like one of them stays.
        assert_eq!(request("окно закрой"), "окно закрой");
    }

    #[test]
    fn times_and_names_keep_what_is_inside_them() {
        assert_eq!(plain("В 19:30, node.js — ок?"), "в 19:30 node.js ок");
    }

    #[test]
    fn numbers_in_digits_and_words() {
        assert_eq!(number(&["40%"]), Some((40, 1)));
        assert_eq!(number(&["двадцать", "пять", "минут"]), Some((25, 2)));
        assert_eq!(number(&["five", "twenty"]), Some((5, 1)));
        assert_eq!(number(&["сто"]), Some((100, 1)));
        assert_eq!(number(&["минут"]), None);
        assert_eq!(number(&[]), None);
    }

    #[test]
    fn a_piece_keeps_its_capitals() {
        assert_eq!(as_written("Рая, запомни: я паркуюсь на Уровне 3.", "я паркуюсь на уровне 3"), "я паркуюсь на Уровне 3");
        assert_eq!(as_written("нет такого", "чего-то"), "чего-то");
    }
}
