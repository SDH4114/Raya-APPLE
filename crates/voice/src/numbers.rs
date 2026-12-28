//! Numbers as words. The lively voice stumbles over figures: "18:45" and "1500" come out as something else. In languages that
//! aren't here they stay as they are.

/// The words of a language, from which all numbers below a million are made.
struct Words {
    /// From 0 to 19.
    small: [&'static str; 20],
    /// 20, 30 and so on to 90.
    tens: [&'static str; 8],
    /// From 100 to 900.
    hundreds: [&'static str; 9],
    /// "2.5", "45%", "3°".
    point: &'static str,
    percent: [&'static str; 3],
    degree: [&'static str; 3],
    minus: &'static str,
}

#[rustfmt::skip]
const RUSSIAN: Words = Words {
    small: ["ноль", "один", "два", "три", "четыре", "пять", "шесть", "семь", "восемь", "девять", "десять", "одиннадцать", "двенадцать", "тринадцать", "четырнадцать", "пятнадцать", "шестнадцать", "семнадцать", "восемнадцать", "девятнадцать"],
    tens: ["двадцать", "тридцать", "сорок", "пятьдесят", "шестьдесят", "семьдесят", "восемьдесят", "девяносто"],
    hundreds: ["сто", "двести", "триста", "четыреста", "пятьсот", "шестьсот", "семьсот", "восемьсот", "девятьсот"],
    point: "и", percent: ["процент", "процента", "процентов"], degree: ["градус", "градуса", "градусов"], minus: "минус",
};
#[rustfmt::skip]
const UKRAINIAN: Words = Words {
    small: ["нуль", "один", "два", "три", "чотири", "п'ять", "шість", "сім", "вісім", "дев'ять", "десять", "одинадцять", "дванадцять", "тринадцять", "чотирнадцять", "п'ятнадцять", "шістнадцять", "сімнадцять", "вісімнадцять", "дев'ятнадцять"],
    tens: ["двадцять", "тридцять", "сорок", "п'ятдесят", "шістдесят", "сімдесят", "вісімдесят", "дев'яносто"],
    hundreds: ["сто", "двісті", "триста", "чотириста", "п'ятсот", "шістсот", "сімсот", "вісімсот", "дев'ятсот"],
    point: "і", percent: ["відсоток", "відсотки", "відсотків"], degree: ["градус", "градуси", "градусів"], minus: "мінус",
};
#[rustfmt::skip]
const ENGLISH: Words = Words {
    small: ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen"],
    tens: ["twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"],
    hundreds: ["one hundred", "two hundred", "three hundred", "four hundred", "five hundred", "six hundred", "seven hundred", "eight hundred", "nine hundred"],
    point: "point", percent: ["percent"; 3], degree: ["degree", "degrees", "degrees"], minus: "minus",
};
#[rustfmt::skip]
const GERMAN: Words = Words {
    small: ["null", "eins", "zwei", "drei", "vier", "fünf", "sechs", "sieben", "acht", "neun", "zehn", "elf", "zwölf", "dreizehn", "vierzehn", "fünfzehn", "sechzehn", "siebzehn", "achtzehn", "neunzehn"],
    tens: ["zwanzig", "dreißig", "vierzig", "fünfzig", "sechzig", "siebzig", "achtzig", "neunzig"],
    hundreds: ["einhundert", "zweihundert", "dreihundert", "vierhundert", "fünfhundert", "sechshundert", "siebenhundert", "achthundert", "neunhundert"],
    point: "Komma", percent: ["Prozent"; 3], degree: ["Grad"; 3], minus: "minus",
};
#[rustfmt::skip]
const FRENCH: Words = Words {
    small: ["zéro", "un", "deux", "trois", "quatre", "cinq", "six", "sept", "huit", "neuf", "dix", "onze", "douze", "treize", "quatorze", "quinze", "seize", "dix-sept", "dix-huit", "dix-neuf"],
    tens: ["vingt", "trente", "quarante", "cinquante", "soixante", "soixante", "quatre-vingt", "quatre-vingt"],
    hundreds: ["cent", "deux cents", "trois cents", "quatre cents", "cinq cents", "six cents", "sept cents", "huit cents", "neuf cents"],
    point: "virgule", percent: ["pour cent"; 3], degree: ["degré", "degrés", "degrés"], minus: "moins",
};
#[rustfmt::skip]
const SPANISH: Words = Words {
    small: ["cero", "uno", "dos", "tres", "cuatro", "cinco", "seis", "siete", "ocho", "nueve", "diez", "once", "doce", "trece", "catorce", "quince", "dieciséis", "diecisiete", "dieciocho", "diecinueve"],
    tens: ["veinte", "treinta", "cuarenta", "cincuenta", "sesenta", "setenta", "ochenta", "noventa"],
    hundreds: ["ciento", "doscientos", "trescientos", "cuatrocientos", "quinientos", "seiscientos", "setecientos", "ochocientos", "novecientos"],
    point: "coma", percent: ["por ciento"; 3], degree: ["grado", "grados", "grados"], minus: "menos",
};
#[rustfmt::skip]
const PORTUGUESE: Words = Words {
    small: ["zero", "um", "dois", "três", "quatro", "cinco", "seis", "sete", "oito", "nove", "dez", "onze", "doze", "treze", "catorze", "quinze", "dezesseis", "dezessete", "dezoito", "dezenove"],
    tens: ["vinte", "trinta", "quarenta", "cinquenta", "sessenta", "setenta", "oitenta", "noventa"],
    hundreds: ["cento", "duzentos", "trezentos", "quatrocentos", "quinhentos", "seiscentos", "setecentos", "oitocentos", "novecentos"],
    point: "vírgula", percent: ["por cento"; 3], degree: ["grau", "graus", "graus"], minus: "menos",
};
#[rustfmt::skip]
const ITALIAN: Words = Words {
    small: ["zero", "uno", "due", "tre", "quattro", "cinque", "sei", "sette", "otto", "nove", "dieci", "undici", "dodici", "tredici", "quattordici", "quindici", "sedici", "diciassette", "diciotto", "diciannove"],
    tens: ["venti", "trenta", "quaranta", "cinquanta", "sessanta", "settanta", "ottanta", "novanta"],
    hundreds: ["cento", "duecento", "trecento", "quattrocento", "cinquecento", "seicento", "settecento", "ottocento", "novecento"],
    point: "virgola", percent: ["per cento"; 3], degree: ["grado", "gradi", "gradi"], minus: "meno",
};
#[rustfmt::skip]
const TURKISH: Words = Words {
    small: ["sıfır", "bir", "iki", "üç", "dört", "beş", "altı", "yedi", "sekiz", "dokuz", "on", "on bir", "on iki", "on üç", "on dört", "on beş", "on altı", "on yedi", "on sekiz", "on dokuz"],
    tens: ["yirmi", "otuz", "kırk", "elli", "altmış", "yetmiş", "seksen", "doksan"],
    hundreds: ["yüz", "iki yüz", "üç yüz", "dört yüz", "beş yüz", "altı yüz", "yedi yüz", "sekiz yüz", "dokuz yüz"],
    point: "virgül", percent: ["yüzde"; 3], degree: ["derece"; 3], minus: "eksi",
};

fn words(language: &str) -> Option<&'static Words> {
    Some(match language {
        "ru" => &RUSSIAN,
        "uk" => &UKRAINIAN,
        "en" => &ENGLISH,
        "de" => &GERMAN,
        "fr" => &FRENCH,
        "es" => &SPANISH,
        "pt" => &PORTUGUESE,
        "it" => &ITALIAN,
        "tr" => &TURKISH,
        _ => return None,
    })
}

/// The number as one says it. Only below a million.
fn number(n: usize, language: &str, all: &Words) -> String {
    let (thousands, rest) = (n / 1000, n % 1000);
    if thousands == 0 {
        return below_thousand(rest, language, all);
    }
    let many = below_thousand(thousands, language, all);
    let head = match language {
        "ru" => format!("{} {}", feminine(&many, language), form(thousands, &["тысяча", "тысячи", "тысяч"])),
        "uk" => format!("{} {}", feminine(&many, language), form(thousands, &["тисяча", "тисячі", "тисяч"])),
        "en" => format!("{many} thousand"),
        "de" => format!("{}tausend", many.strip_suffix("eins").map_or(many.clone(), |m| format!("{m}ein"))),
        "it" => {
            if thousands == 1 {
                "mille".into()
            } else {
                format!("{many}mila")
            }
        }
        // "Mille", "mil", "bin": one thousand is said without the one.
        "fr" => {
            if thousands == 1 {
                "mille".into()
            } else {
                format!("{} mille", many.replace("cents", "cent"))
            }
        }
        "tr" => {
            if thousands == 1 {
                "bin".into()
            } else {
                format!("{many} bin")
            }
        }
        _ => {
            if thousands == 1 {
                "mil".into()
            } else {
                format!("{} mil", many.strip_suffix("uno").map_or(many.clone(), |m| format!("{m}ún")))
            }
        }
    };
    if rest == 0 {
        return head;
    }
    let between = match language {
        "de" | "it" => "",
        // "Mil e quinhentos", but "mil duzentos e trinta".
        "pt" if rest < 100 || rest.is_multiple_of(100) => " e ",
        _ => " ",
    };
    format!("{head}{between}{}", below_thousand(rest, language, all))
}

fn below_thousand(n: usize, language: &str, all: &Words) -> String {
    let (hundreds, rest) = (n / 100, n % 100);
    if hundreds == 0 {
        return below_hundred(rest, language, all);
    }
    let head = all.hundreds[hundreds - 1];
    if rest == 0 {
        return match (language, hundreds) {
            ("es", 1) => "cien".into(),
            ("pt", 1) => "cem".into(),
            _ => head.into(),
        };
    }
    let tail = below_hundred(rest, language, all);
    match language {
        "de" | "it" => format!("{head}{tail}"),
        "pt" => format!("{head} e {tail}"),
        "fr" => format!("{} {tail}", head.trim_end_matches('s')),
        _ => format!("{head} {tail}"),
    }
}

fn below_hundred(n: usize, language: &str, all: &Words) -> String {
    if n < 20 {
        return all.small[n].into();
    }
    let (tens, ones) = (all.tens[n / 10 - 2], n % 10);
    let one = all.small[ones];
    match (language, ones) {
        ("fr", _) if n >= 70 => {
            // Sixty and ten, four times twenty and eleven.
            let rest = if n < 80 { n - 60 } else { n - 80 };
            match rest {
                0 => format!("{tens}s"),
                11 if n < 80 => format!("{tens} et onze"),
                _ => format!("{tens}-{}", all.small[rest]),
            }
        }
        (_, 0) => tens.into(),
        ("de", _) => format!("{}und{tens}", if ones == 1 { "ein" } else { one }),
        ("fr", 1) => format!("{tens} et un"),
        ("en" | "fr", _) => format!("{tens}-{one}"),
        ("es", _) if n < 30 => format!("veinti{}", ["", "uno", "dós", "trés", "cuatro", "cinco", "séis", "siete", "ocho", "nueve"][ones]),
        ("es", _) => format!("{tens} y {one}"),
        ("pt", _) => format!("{tens} e {one}"),
        // "Ventuno", "ventotto".
        ("it", 1 | 8) => format!("{}{one}", &tens[..tens.len() - 1]),
        ("it", _) => format!("{tens}{one}"),
        _ => format!("{tens} {one}"),
    }
}

/// 1 процент, 2 процента, 5 процентов. Elsewhere there's one and many.
fn form<'a>(n: usize, forms: &[&'a str; 3]) -> &'a str {
    match (n % 10, n % 100) {
        (_, 11..=14) => forms[2],
        (1, _) => forms[0],
        (2..=4, _) => forms[1],
        _ => forms[2],
    }
}

/// "Две тысячи", "одна минута".
fn feminine(said: &str, language: &str) -> String {
    let (one, two) = if language == "uk" { ("одна", "дві") } else { ("одна", "две") };
    if let Some(before) = said.strip_suffix("один") {
        format!("{before}{one}")
    } else if let Some(before) = said.strip_suffix("два") {
        format!("{before}{two}")
    } else {
        said.into()
    }
}

/// The number agrees with what is counted: "двадцать одну минуту", "одно окно".
fn agreeing(said: String, language: &str, next: &str) -> String {
    #[rustfmt::skip]
    const SHE: &[&str] = &[
        "минут", "секунд", "недел", "страниц", "вкладк", "вкладок", "папк", "папок", "песн", "песен", "задач", "строк", "программ", "штук",
        "хвилин", "годин", "сторін", "пісн", "вкладок",
    ];
    const IT: &[&str] = &["окн", "письм", "сообщени", "напоминани", "приложени", "уведомлени", "вікн", "повідомленн", "нагадуванн"];
    let next = next.to_lowercase();
    if !matches!(language, "ru" | "uk") {
        said
    } else if SHE.iter().any(|s| next.starts_with(s)) {
        let she = feminine(&said, language);
        // Whom or what: "напомню через одну минуту".
        if next.ends_with('у') { she.strip_suffix("одна").map_or(she.clone(), |before| format!("{before}одну")) } else { she }
    } else if IT.iter().any(|s| next.starts_with(s)) {
        said.strip_suffix("один").map_or(said.clone(), |before| format!("{before}{}", if language == "uk" { "одне" } else { "одно" }))
    } else {
        said
    }
}

/// "Двадцать восьмого декабря", "две тысячи двадцать шестого года": the last word tells which one. `end`: for "первый", as "ого".
fn which(n: usize, end: &str) -> Option<String> {
    #[rustfmt::skip]
    const LAST: [&str; 20] = [
        "", "перв", "втор", "трет", "четвёрт", "пят", "шест", "седьм", "восьм", "девят", "десят", "одиннадцат", "двенадцат", "тринадцат",
        "четырнадцат", "пятнадцат", "шестнадцат", "семнадцат", "восемнадцат", "девятнадцат",
    ];
    const TENS: [&str; 8] = ["двадцат", "тридцат", "сороков", "пятидесят", "шестидесят", "семидесят", "восьмидесят", "девяност"];
    let rest = n % 100;
    let (last, begins) = match rest {
        0 => return None,
        1..=19 => (LAST[rest], n - rest),
        _ if rest.is_multiple_of(10) => (TENS[rest / 10 - 2], n - rest),
        _ => (LAST[rest % 10], n - rest % 10),
    };
    let end = match (last, end) {
        ("трет", "ое") => "ье",
        ("трет", "ого") => "ьего",
        ("трет", "ом") => "ьем",
        ("трет", "ый") => "ий",
        ("втор" | "шест" | "седьм" | "восьм" | "сороков", "ый") => "ой",
        _ => end,
    };
    let before = if begins == 0 { String::new() } else { number(begins, "ru", &RUSSIAN) + " " };
    Some(format!("{before}{last}{end}"))
}

/// Days and years in Russian aren't counted but told apart.
fn russian_date(n: usize, digits: usize, next: &str, before: &str) -> Option<String> {
    const MONTHS: &[&str] =
        &["января", "февраля", "марта", "апреля", "мая", "июня", "июля", "августа", "сентября", "октября", "ноября", "декабря"];
    let next = next.to_lowercase();
    if (1..=31).contains(&n) && MONTHS.contains(&next.as_str()) {
        let before = before.to_lowercase();
        let is_named = ["сегодня", "завтра", "вчера"].iter().any(|day| before.contains(day));
        return which(n, if is_named { "ое" } else { "ого" });
    }
    let end = match next.as_str() {
        "год" => "ый",
        "года" => "ого",
        "году" => "ом",
        _ => return None,
    };
    if digits == 4 { which(n, end) } else { None }
}

/// The text with its numbers written out.
pub fn spoken(text: &str, language: &str) -> String {
    let Some(all) = words(language) else { return text.into() };
    let letters: Vec<char> = text.chars().collect();
    let (mut said, mut at) = (String::with_capacity(text.len()), 0);
    while at < letters.len() {
        if !letters[at].is_ascii_digit() {
            said.push(letters[at]);
            at += 1;
            continue;
        }
        let end = at + letters[at..].iter().take_while(|c| c.is_ascii_digit()).count();
        // "M3", "h264", "18h45", "2-й": a name, or something one can't tell.
        let is_name = at > 0 && letters[at - 1].is_alphabetic()
            || letters.get(end).is_some_and(|c| c.is_alphabetic())
            || letters.get(end) == Some(&'-') && letters.get(end + 1).is_some_and(|c| c.is_alphabetic());
        if is_name {
            said.extend(&letters[at..end]);
            at = end;
            continue;
        }
        if said.ends_with(['-', '−', '–']) && !said.trim_end_matches(['-', '−', '–']).ends_with(|c: char| !c.is_whitespace() && c != '(')
        {
            said.pop();
            said += all.minus;
            said.push(' ');
        }
        at = one(&letters, at, language, all, &mut said);
    }
    said
}

/// Writes out what begins here with a number. Returns where it ends.
fn one(letters: &[char], start: usize, language: &str, all: &Words, said: &mut String) -> usize {
    let digits = |from: usize| letters.get(from..).unwrap_or_default().iter().take_while(|c| c.is_ascii_digit()).count();
    let value = |from: usize, many: usize| letters[from..from + many].iter().collect::<String>().parse::<usize>().unwrap_or(usize::MAX);
    let many = digits(start);
    let (mut end, mut n) = (start + many, value(start, many));
    let mut is_whole = true;
    let mut text;
    let after = digits(end + 1);
    match letters.get(end) {
        Some(':') if many <= 2 && after == 2 && n < 24 && value(end + 1, 2) < 60 => {
            let minutes = value(end + 1, 2);
            end += 3;
            let zero = all.small[0];
            let tail = match minutes {
                0 => format!("{zero} {zero}"),
                1..10 => format!("{zero} {}", number(minutes, language, all)),
                _ => number(minutes, language, all),
            };
            said.push_str(&format!("{} {tail}", number(n, language, all)));
            return end;
        }
        // "1 500", "1,500" in English and "1.500" in German are one number.
        Some(mark) if many <= 3 && n > 0 && after == 3 && is_between(*mark, language) => {
            n = n * 1000 + value(end + 1, 3);
            end += 4;
        }
        Some('.' | ',') if after > 0 && after <= 2 && letters.get(end + 1 + after) != Some(&'.') => {
            is_whole = false;
        }
        _ => (),
    }
    if n >= 1_000_000 || many > 1 && letters[start] == '0' {
        // A telephone, or a code.
        let each: Vec<&str> = letters[start..start + many].iter().filter_map(|c| Some(all.small[c.to_digit(10)? as usize])).collect();
        said.push_str(&each.join(" "));
        return start + many;
    }
    text = number(n, language, all);
    if !is_whole {
        let after_point: String = letters[end + 1..end + 1 + after].iter().collect();
        let zeros = after_point.len() - after_point.trim_start_matches('0').len();
        let mut tail = vec![all.small[0]; zeros.min(after - 1)].join(" ");
        if !tail.is_empty() {
            tail.push(' ');
        }
        text = format!("{text} {} {tail}{}", all.point, number(value(end + 1, after), language, all));
        end += 1 + after;
    }
    let mut next = end;
    while letters.get(next).is_some_and(|c| c.is_whitespace()) {
        next += 1;
    }
    let forms = match letters.get(next) {
        Some('%') => Some((&all.percent, next + 1)),
        Some('°') => Some((&all.degree, next + if letters.get(next + 1) == Some(&'C') { 2 } else { 1 })),
        _ => None,
    };
    if let Some((forms, end)) = forms {
        // "Две целых пять десятых градуса": of a part of one there's only this form.
        let word = if !is_whole {
            forms[1]
        } else if matches!(language, "ru" | "uk") {
            form(n, forms)
        } else {
            forms[usize::from(n != 1)]
        };
        let is_first = language == "tr" && letters[next] == '%';
        said.push_str(&if is_first { format!("{word} {text}") } else { format!("{text} {word}") });
        return end;
    }
    let next: String = letters[next..].iter().take_while(|c| c.is_alphabetic()).collect();
    if is_whole {
        let date = if language == "ru" { russian_date(n, many, &next, said) } else { None };
        text = date.unwrap_or_else(|| agreeing(text, language, &next));
    }
    said.push_str(&text);
    end
}

/// Whether thousands are set apart with this.
fn is_between(mark: char, language: &str) -> bool {
    matches!(mark, ' ' | '\u{a0}' | '\u{202f}') || mark == if language == "en" { ',' } else { '.' }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(language: &str, expected: &[(usize, &str)]) {
        for (n, said) in expected {
            assert_eq!(number(*n, language, words(language).unwrap()), *said, "{language} {n}");
        }
    }

    #[test]
    fn numbers_in_nine_languages() {
        all(
            "ru",
            &[
                (0, "ноль"),
                (45, "сорок пять"),
                (90, "девяносто"),
                (365, "триста шестьдесят пять"),
                (1500, "одна тысяча пятьсот"),
                (2026, "две тысячи двадцать шесть"),
                (21_000, "двадцать одна тысяча"),
                (115_011, "сто пятнадцать тысяч одиннадцать"),
            ],
        );
        all("uk", &[(90, "дев'яносто"), (2002, "дві тисячі два"), (5000, "п'ять тисяч")]);
        all("en", &[(21, "twenty-one"), (100, "one hundred"), (365, "three hundred sixty-five"), (1500, "one thousand five hundred")]);
        all("de", &[(21, "einundzwanzig"), (101, "einhunderteins"), (1500, "eintausendfünfhundert"), (2026, "zweitausendsechsundzwanzig")]);
        all(
            "fr",
            &[
                (21, "vingt et un"),
                (71, "soixante et onze"),
                (77, "soixante-dix-sept"),
                (80, "quatre-vingts"),
                (81, "quatre-vingt-un"),
                (95, "quatre-vingt-quinze"),
                (200, "deux cents"),
                (365, "trois cent soixante-cinq"),
                (1500, "mille cinq cents"),
                (2026, "deux mille vingt-six"),
            ],
        );
        all(
            "es",
            &[
                (22, "veintidós"),
                (31, "treinta y uno"),
                (100, "cien"),
                (115, "ciento quince"),
                (1500, "mil quinientos"),
                (21_000, "veintiún mil"),
            ],
        );
        all(
            "pt",
            &[
                (45, "quarenta e cinco"),
                (100, "cem"),
                (365, "trezentos e sessenta e cinco"),
                (1500, "mil e quinhentos"),
                (1230, "mil duzentos e trinta"),
                (2026, "dois mil e vinte e seis"),
            ],
        );
        all(
            "it",
            &[(21, "ventuno"), (28, "ventotto"), (365, "trecentosessantacinque"), (1500, "millecinquecento"), (2026, "duemilaventisei")],
        );
        all("tr", &[(11, "on bir"), (67, "altmış yedi"), (1500, "bin beş yüz"), (2026, "iki bin yirmi altı")]);
    }

    #[test]
    fn times_shares_and_degrees() {
        for (language, text, said) in [
            ("ru", "Напомню в 18:45.", "Напомню в восемнадцать сорок пять."),
            ("ru", "Сейчас 09:05, потом 7:00", "Сейчас девять ноль пять, потом семь ноль ноль"),
            ("ru", "Громкость 45%, батарея 21 %.", "Громкость сорок пять процентов, батарея двадцать один процент."),
            ("ru", "Завтра -3 °C, потом 22°", "Завтра минус три градуса, потом двадцать два градуса"),
            ("ru", "Файл на 2,5 ГБ, 1,05 мм", "Файл на два и пять ГБ, один и ноль пять мм"),
            (
                "en",
                "It's 6:45, 45% and 1,500 more, 2.5 km",
                "It's six forty-five, forty-five percent and one thousand five hundred more, two point five km",
            ),
            ("de", "Es sind 1.500 Seiten", "Es sind eintausendfünfhundert Seiten"),
            ("tr", "Ses 45%", "Ses yüzde kırk beş"),
            // Not a time, and not a share of anything.
            ("ru", "Счёт 45:75", "Счёт сорок пять:семьдесят пять"),
            ("ru", "Пройдёт 5–7 минут, 5-7", "Пройдёт пять–семь минут, пять-семь"),
        ] {
            assert_eq!(spoken(text, language), said);
        }
    }

    #[test]
    fn numbers_agree_with_what_is_counted() {
        for (text, said) in [
            ("Напомню через 21 минуту.", "Напомню через двадцать одну минуту."),
            ("Прошло 2 минуты, открыто 1 окно и 2 файла", "Прошло две минуты, открыто одно окно и два файла"),
            ("Встреча 28 декабря 2026 года", "Встреча двадцать восьмого декабря две тысячи двадцать шестого года"),
            ("Сегодня понедельник, 28 декабря", "Сегодня понедельник, двадцать восьмое декабря"),
            ("3 мая, 10 июня, 30 июля", "третьего мая, десятого июня, тридцатого июля"),
            ("в 2006 году, 1983 год", "в две тысячи шестом году, одна тысяча девятьсот восемьдесят третий год"),
            ("ему 45 года", "ему сорок пять года"),
        ] {
            assert_eq!(spoken(text, "ru"), said);
        }
    }

    #[test]
    fn what_isnt_a_number_stays() {
        for text in ["MacBook M3 и h264", "в 18h45", "2-й этаж", "без чисел"] {
            assert_eq!(spoken(text, "ru"), text);
        }
        assert_eq!(spoken("Нас 15", "xx"), "Нас 15");
        // Telephones and codes, digit by digit. And nothing is too long for it.
        assert_eq!(spoken("код 0451", "ru"), "код ноль четыре пять один");
        assert_eq!(spoken("99999999999999999999999999", "en").split(' ').count(), 26);
        assert_eq!(spoken("версия 1.5.2.", "ru"), "версия один.пять.два.");
    }
}
