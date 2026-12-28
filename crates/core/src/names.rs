//! What people call apps and sites, against what they are called on the computer.

/// Sites that people open by name.
const SITES: &[(&[&str], &str)] = &[
    (&["ютуб", "ютюб", "youtube", "you tube"], "https://www.youtube.com"),
    (&["гугл", "google"], "https://www.google.com"),
    (&["гмейл", "джимейл", "gmail"], "https://mail.google.com"),
    (&["гитхаб", "github"], "https://github.com"),
    (&["википедия", "википедию", "wikipedia"], "https://www.wikipedia.org"),
    (&["вк", "вконтакте"], "https://vk.com"),
    (&["твиттер", "twitter", "x"], "https://x.com"),
    (&["реддит", "reddit"], "https://www.reddit.com"),
    (&["нетфликс", "netflix"], "https://www.netflix.com"),
];

/// Words for the same thing on every system. The first that is installed counts.
const APPS: &[(&[&str], &[&str])] = &[
    (&["браузер", "browser", "navigateur", "navegador", "tarayıcı", "tarayıcıyı", "brauzer", "brauzeri"], &["browser"]),
    (&["хром", "гугл хром", "chrome"], &["Google Chrome", "Chrome", "google-chrome", "Chromium", "Helium"]),
    (&["хелиум", "гелиум", "helium"], &["Helium"]),
    (&["файрфокс", "фаерфокс", "firefox"], &["Firefox"]),
    (&["эдж", "edge"], &["Microsoft Edge"]),
    (
        &[
            "калькулятор",
            "calculator",
            "calc",
            "rechner",
            "taschenrechner",
            "calculatrice",
            "calculadora",
            "calcolatrice",
            "hesap makinesi",
            "hesap makinesini",
            "kalkulyator",
            "kalkulyatoru",
        ],
        &["Calculator", "GNOME Calculator", "KCalc", "calc"],
    ),
    (
        &["заметки", "блокнот", "notes", "notepad", "нотатки", "notizen", "notas", "note", "notlar", "notları", "qeydlər", "qeydləri"],
        &["Notes", "Notepad", "Text Editor", "KWrite", "notepad"],
    ),
    (
        &[
            "текстовый редактор",
            "text editor",
            "texteditor",
            "текстовий редактор",
            "éditeur de texte",
            "editor de texto",
            "editor di testo",
            "metin düzenleyici",
            "metin düzenleyiciyi",
            "mətn redaktoru",
            "mətn redaktorunu",
        ],
        &["TextEdit", "Notepad", "Text Editor", "Mousepad", "Kate", "KWrite", "gedit"],
    ),
    (&["терминал", "консоль", "terminal", "console"], &["Terminal", "Windows Terminal", "Konsole", "GNOME Terminal", "Console", "cmd"]),
    (
        &[
            "настройки",
            "параметры",
            "settings",
            "system settings",
            "налаштування",
            "einstellungen",
            "réglages",
            "paramètres",
            "ajustes",
            "configuración",
            "configurações",
            "definições",
            "impostazioni",
            "ayarlar",
            "ayarları",
            "parametrlər",
            "parametrləri",
        ],
        &["System Settings", "Settings", "GNOME Settings", "ms-settings:"],
    ),
    (
        &[
            "проводник",
            "файндер",
            "файлы",
            "finder",
            "explorer",
            "files",
            "file explorer",
            "файли",
            "dateien",
            "fichiers",
            "archivos",
            "arquivos",
            "ficheiros",
            "file",
            "dosyalar",
            "dosyaları",
            "fayllar",
            "faylları",
        ],
        &["Finder", "File Explorer", "Files", "Dolphin", "explorer"],
    ),
    (
        &["почта", "почту", "почтовый клиент", "mail", "email", "пошта", "пошту", "correo", "posta", "poçt", "poçtu"],
        &["Mail", "Outlook", "Thunderbird"],
    ),
    (
        &["музыка", "музыку", "music", "музика", "музику", "musik", "musique", "música", "musica", "müzik", "müziği", "musiqi", "musiqini"],
        &["Music", "Spotify", "Media Player", "Rhythmbox"],
    ),
    (
        &[
            "календарь",
            "calendar",
            "календар",
            "kalender",
            "calendrier",
            "calendario",
            "calendário",
            "takvim",
            "takvimi",
            "təqvim",
            "təqvimi",
        ],
        &["Calendar", "GNOME Calendar"],
    ),
    (&["карты", "maps", "карти", "karten", "plans", "mapas", "mappe", "haritalar", "haritaları", "xəritələr", "xəritələri"], &["Maps"]),
    (
        &[
            "фото",
            "фотографии",
            "photos",
            "фотографії",
            "світлини",
            "fotos",
            "foto",
            "fotoğraflar",
            "fotoğrafları",
            "şəkillər",
            "şəkilləri",
        ],
        &["Photos"],
    ),
    (
        &["сообщения", "messages", "повідомлення", "nachrichten", "mensajes", "mensagens", "messaggi", "mesajlar", "mesajları"],
        &["Messages"],
    ),
    (&["ворд", "word"], &["Microsoft Word", "Word", "LibreOffice Writer"]),
    (&["эксель", "excel"], &["Microsoft Excel", "Excel", "LibreOffice Calc"]),
    (&["вс код", "вскод", "вижуал студио код", "vs code", "vscode", "code"], &["Visual Studio Code"]),
    (&["вотсап", "ватсап", "whatsapp"], &["WhatsApp"]),
    (&["телега", "телегу", "телеграм", "телеграмм", "telegram"], &["Telegram", "Telegram Desktop"]),
];

pub fn site(said: &str) -> Option<&'static str> {
    let said = said.to_lowercase();
    SITES.iter().find(|(names, _)| names.contains(&said.as_str())).map(|(_, address)| *address)
}

/// `example.com` as someone would say or type it.
pub fn address(said: &str) -> Option<String> {
    let said = said.replace(" точка ", ".").replace(" dot ", ".");
    if said.starts_with("https://") || said.starts_with("http://") {
        return Some(said);
    }
    let (host, path) = said.split_once('/').map_or((said.as_str(), ""), |(h, p)| (h, p));
    let (name, ending) = host.rsplit_once('.')?;
    let is_host = !name.is_empty() && host.chars().all(|c| c.is_ascii_alphanumeric() || ".-".contains(c));
    let is_ending = (2..=12).contains(&ending.len()) && ending.chars().all(|c| c.is_ascii_alphabetic());
    // `notes.app` and `setup.exe` are files.
    let is_file = matches!(ending, "app" | "exe" | "txt" | "pdf" | "md" | "js" | "py" | "rs" | "docx" | "xlsx" | "png" | "jpg" | "zip");
    (is_host && is_ending && !is_file).then(|| format!("https://{host}/{path}").trim_end_matches('/').to_string())
}

pub fn alias(said: &str) -> Option<&'static [&'static str]> {
    APPS.iter().find(|(names, _)| names.contains(&said)).map(|(_, apps)| *apps)
}

/// The installed app that was meant. `None` rather than a guess that is far off.
pub fn app<'a>(said: &str, installed: &'a [String]) -> Option<&'a str> {
    let said = said.to_lowercase();
    if let Some(names) = alias(&said) {
        let found = names.iter().find_map(|n| installed.iter().find(|i| i.eq_ignore_ascii_case(n)));
        if let Some(found) = found {
            return Some(found);
        }
    }
    let wanted = sound(&said);
    if wanted.is_empty() {
        return None;
    }
    let far = |name: &String| {
        let name = sound(&name.to_lowercase());
        let whole = distance(&wanted, &name) * 10;
        // "Code" for "Visual Studio Code": one of its words, or how it starts, but less sure than the whole name.
        let part = if name.starts_with(&wanted) && wanted.chars().count() >= 4 { 9 } else { usize::MAX };
        (whole.min(part), name.len())
    };
    let (best, name) = installed.iter().map(|i| (far(i), i)).min()?;
    // One letter off in four is how names sound when written down in another alphabet.
    let allowed = wanted.chars().count() / 4 * 10;
    (best.0 <= allowed.max(if best.0 == 9 { 9 } else { 0 })).then_some(name.as_str())
}

/// Roughly how it sounds, in Latin letters: "дискорд" and "Discord" come out the same.
fn sound(text: &str) -> String {
    let text = [("ph", "f"), ("ck", "k"), ("ea", "i"), ("ee", "i"), ("oo", "u")]
        .iter()
        .fold(text.to_string(), |t, (two, one)| t.replace(two, one));
    let mut result = String::new();
    for c in text.chars() {
        let latin = match c {
            'а' => "a",
            'б' => "b",
            'в' => "v",
            'г' | 'ґ' => "g",
            'д' => "d",
            'е' | 'э' | 'ё' | 'є' => "e",
            'ж' => "j",
            'з' => "z",
            'и' | 'й' | 'ы' | 'і' | 'ї' => "i",
            'к' => "k",
            'л' => "l",
            'м' => "m",
            'н' => "n",
            'о' => "o",
            'п' => "p",
            'р' => "r",
            'с' => "s",
            'т' => "t",
            'у' => "u",
            'ф' => "f",
            'х' => "h",
            'ц' => "ts",
            'ч' => "ch",
            'ш' | 'щ' => "sh",
            'ю' => "iu",
            'я' => "ia",
            'ь' | 'ъ' => "",
            'c' | 'q' => "k",
            'w' => "v",
            'x' => "ks",
            'y' => "i",
            c if c.is_alphanumeric() => {
                result.push(c);
                continue;
            }
            _ => "",
        };
        result.push_str(latin);
    }
    result
}

/// How many letters differ.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut before = i;
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let here = (before + usize::from(x != *y)).min(row[j] + 1).min(row[j + 1] + 1);
            before = std::mem::replace(&mut row[j + 1], here);
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(said: &str) -> Option<String> {
        let installed = [
            "Safari",
            "Google Chrome",
            "Discord",
            "Figma",
            "Spotify",
            "Telegram",
            "Notes",
            "Visual Studio Code",
            "Zed",
            "Steam",
            "Obsidian",
        ];
        app(said, &installed.map(String::from)).map(String::from)
    }

    #[test]
    fn apps_said_in_russian() {
        for (said, name) in [
            ("сафари", "Safari"),
            ("хром", "Google Chrome"),
            ("дискорд", "Discord"),
            ("фигма", "Figma"),
            ("спотифай", "Spotify"),
            ("телегу", "Telegram"),
            ("заметки", "Notes"),
            ("обсидиан", "Obsidian"),
            ("зед", "Zed"),
            ("стим", "Steam"),
        ] {
            assert_eq!(found(said).as_deref(), Some(name), "{said}");
        }
    }

    #[test]
    fn part_of_a_name_and_no_wild_guesses() {
        assert_eq!(found("visual studio").as_deref(), Some("Visual Studio Code"));
        for other in ["холодильник", "фотошоп", "к", "", "!!!"] {
            assert_eq!(found(other), None, "{other}");
        }
    }

    #[test]
    fn a_kind_of_app_is_enough() {
        for (own, others) in [("TextEdit", "Safari"), ("Notepad", "Paint"), ("Text Editor", "Files"), ("Mousepad", "Thunar")] {
            for said in ["текстовый редактор", "Text Editor", "texteditor"] {
                assert_eq!(app(said, &[others.to_string(), own.into()]), Some(own), "{said}");
            }
        }
        assert_eq!(app("почтовый клиент", &["Thunderbird".to_string()]), Some("Thunderbird"));
        assert_eq!(app("текстовый редактор", &["Safari".to_string()]), None);
    }

    #[test]
    fn a_browser_like_chrome_will_do() {
        let only_helium = ["Helium".to_string(), "Zed".into()];
        for said in ["хелиум", "helium", "хром", "chrome"] {
            assert_eq!(app(said, &only_helium), Some("Helium"), "{said}");
        }
        assert_eq!(app("хром", &["Helium".to_string(), "Google Chrome".into()]), Some("Google Chrome"));
    }

    #[test]
    fn addresses() {
        assert_eq!(address("amikolabs.com").as_deref(), Some("https://amikolabs.com"));
        assert_eq!(address("github.com/SDH4114").as_deref(), Some("https://github.com/SDH4114"));
        assert_eq!(address("пример точка ком"), None);
        for file in ["setup.exe", "телеграм", ".com", "file:///etc/passwd", "javascript:alert(1)"] {
            assert_eq!(address(file), None, "{file}");
        }
    }
}
