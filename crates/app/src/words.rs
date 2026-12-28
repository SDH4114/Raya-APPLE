//! The language Raya speaks, and what may go wrong said in it. Such messages are written in English where they arise.

use raya_core::{language::Language, settings::Settings};

const RUSSIAN: &[(&str, &str)] = &[
    (
        "Raya has no model yet. Open her settings and choose one: on this computer, or a service.",
        "У меня пока нет модели. Открой настройки и выбери: на этом компьютере или через сервис.",
    ),
    (
        "There is too little memory or battery for a model on this computer right now. Close something, or connect a service.",
        "Сейчас не хватает памяти или заряда для модели на компьютере. Закрой что-нибудь или подключи сервис.",
    ),
    ("There is no microphone.", "Микрофон не найден."),
    ("The microphone doesn't answer.", "Микрофон не отвечает."),
    (
        "The microphone gives nothing but silence. Is Raya allowed to use it in the system's settings?",
        "Микрофон даёт только тишину. Разрешён ли он для Raya в настройках системы?",
    ),
    ("The speech model isn't downloaded yet.", "Модель речи ещё не скачана."),
    ("The speech model gave no answer.", "Модель речи не ответила."),
    (
        "The connection broke off. The download goes on from here next time.",
        "Связь прервалась. В следующий раз загрузка продолжится с этого места.",
    ),
    ("The file arrived damaged.", "Файл пришёл повреждённым."),
    ("The search found nothing.", "Поиск ничего не нашёл."),
    ("No window is open.", "Ни одно окно не открыто."),
    ("The local model takes too long to start.", "Модель на компьютере слишком долго запускается."),
    (
        "Raya's window needs Microsoft Edge WebView2. Install it and start Raya again: https://go.microsoft.com/fwlink/p/?LinkId=2124703",
        "Окну Raya нужен Microsoft Edge WebView2. Установи его и запусти Raya снова: https://go.microsoft.com/fwlink/p/?LinkId=2124703",
    ),
    (
        "The program that runs models doesn't start on this system. On Linux it needs Ubuntu 24.04, Debian 13, Fedora 40 or newer, on Windows the Visual C++ runtime. A service works in any case.",
        "Программа, которая запускает модели, на этой системе не работает. На Linux ей нужна Ubuntu 24.04, Debian 13, Fedora 40 или новее, на Windows — Visual C++ runtime. Сервис будет работать в любом случае.",
    ),
    ("Nothing is playing.", "Сейчас ничего не играет."),
    ("This app doesn't let it be pressed.", "Это приложение не даёт на это нажать."),
    ("This app takes no text from other programs.", "Это приложение не принимает текст от других программ."),
    ("The app doesn't answer.", "Приложение не отвечает."),
    ("Wayland lets no program use the mouse and keyboard.", "Wayland не даёт программам мышь и клавиатуру."),
    ("The browser didn't open.", "Браузер не открылся."),
    ("The volume of this output can't be changed from here.", "Громкость этого устройства меняется только на нём самом."),
    ("Raya doesn't keep passwords, codes or card numbers.", "Пароли, коды и номера карт я не храню."),
    ("Raya's memory is full. Something has to be forgotten first.", "Память заполнена. Сначала надо что-то забыть."),
    ("It took too many steps.", "Понадобилось слишком много шагов."),
    ("It keeps doing the same thing, and nothing changes.", "Повторяю одно и то же, а ничего не меняется."),
    (
        "This app was started before it could be read. Close it and open it again.",
        "Это приложение открыли до того, как его стало можно читать. Закрой его и открой снова.",
    ),
    ("There is no such service.", "Такого сервиса нет."),
    ("This file isn't a GGUF model.", "Этот файл не модель GGUF."),
    (
        "There is no such model: a file or folder on this computer, or maker/model from Hugging Face.",
        "Такой модели нет. Нужен файл или папка на этом компьютере или имя с Hugging Face: автор/модель.",
    ),
    (
        "Hugging Face has no model of this name, or gives it only to those who signed in.",
        "На Hugging Face нет такой модели, или её дают только тем, кто вошёл.",
    ),
    (
        "There is no GGUF file in it, and MLX runs only on Macs with Apple's processor.",
        "Там нет файла GGUF, а MLX работает только на Mac с процессором Apple.",
    ),
    ("There is no model in it that Raya can run: GGUF or MLX.", "Там нет модели, которую я могу запустить: GGUF или MLX."),
    ("This model comes in several pieces, which Raya can't put together.", "Эта модель разбита на части, собрать их я не умею."),
    (
        "What MLX needs couldn't be set up. Is there a connection, and a gigabyte of room?",
        "Не вышло установить то, что нужно для MLX. Есть ли интернет и гигабайт свободного места?",
    ),
    ("MLX can't run this model.", "MLX не может запустить эту модель."),
    (
        "I can't understand speech with this file. It has to be a GGUF speech model, such as Whisper or Parakeet.",
        "С этим файлом я не понимаю речь. Нужна модель речи GGUF, например Whisper или Parakeet.",
    ),
    ("There is no lively voice for this kind of computer yet.", "Для такого компьютера живого голоса пока нет."),
    (
        "The lively voice doesn't work on this computer. On Windows it needs the Visual C++ runtime.",
        "Живой голос на этом компьютере не работает. На Windows ему нужен Visual C++ runtime.",
    ),
    ("The window can't be seen.", "Окно увидеть не получилось."),
    ("Wayland lets no program see the screen.", "Wayland не даёт программам видеть экран."),
    ("Seeing the screen needs macOS 14 or newer.", "Чтобы видеть экран, нужна macOS 14 или новее."),
    (
        "Raya isn't allowed to see the screen yet: System Settings → Privacy & Security → Screen Recording.",
        "Мне пока нельзя видеть экран: Системные настройки → Конфиденциальность и безопасность → Запись экрана.",
    ),
];

/// The language of the window and of Raya's own words: the one that was chosen, or the first of the system's that she speaks.
pub fn own(settings: &Settings) -> Language {
    let chosen = Language::from_code(&settings.language);
    chosen.or_else(|| sys_locale::get_locales().find_map(|l| Language::from_code(&l))).unwrap_or_default()
}

pub fn translate(text: &str, language: Language) -> String {
    RUSSIAN.iter().fold(text.to_string(), |t, (english, russian)| t.replace(english, language.say(russian, english)))
}

/// What the page needs to speak a language: its own texts, and what may go wrong.
pub fn for_page(language: Language) -> serde_json::Value {
    let errors: serde_json::Map<_, _> =
        RUSSIAN.iter().map(|(english, russian)| (english.to_string(), language.say(russian, english).into())).collect();
    serde_json::json!({ "language": language.code(), "texts": language.book().texts, "errors": errors })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Local;
    use raya_core::{
        instant::{self, Action, Change},
        names,
    };
    use regex::Regex;
    use std::collections::BTreeSet;

    /// Everything that is said somewhere in both Russian and English.
    fn said() -> BTreeSet<String> {
        const PAIR: &str = r#"\(\s*"((?:[^"\\]|\\.)*)"\s*,\s*"((?:[^"\\]|\\.)*)"\s*[,)]"#;
        let pair = Regex::new(PAIR).unwrap();
        let sources = [
            include_str!("page.html"),
            include_str!("office.rs"),
            include_str!("raya.rs"),
            include_str!("driver.rs"),
            include_str!("thinking.rs"),
            include_str!("hearing.rs"),
            include_str!("window.rs"),
            include_str!("../../core/src/instant.rs"),
            include_str!("../../core/src/when.rs"),
        ];
        let is_russian = |text: &str| text.chars().any(|c| matches!(c, 'а'..='я' | 'А'..='Я'));
        let mut all: BTreeSet<String> = RUSSIAN.iter().map(|(english, _)| english.to_string()).collect();
        for source in sources {
            let source = source.split("mod tests {").next().unwrap();
            for found in pair.captures_iter(source).filter(|f| is_russian(&f[1]) && !is_russian(&f[2])) {
                all.insert(found[2].replace("\\\"", "\""));
            }
        }
        all
    }

    #[test]
    fn every_language_says_everything() {
        let said = said();
        assert!(said.len() > 200 && said.contains("Smart") && said.contains("Monday") && said.contains("tomorrow at {}"), "{said:?}");
        for language in Language::ALL.into_iter().skip(2) {
            let own: BTreeSet<String> = language.book().texts.keys().cloned().collect();
            assert_eq!(said.difference(&own).collect::<Vec<_>>(), Vec::<&String>::new(), "missing in {language:?}");
            assert_eq!(own.difference(&said).collect::<Vec<_>>(), Vec::<&String>::new(), "never said in {language:?}");
            for (english, own) in &language.book().texts {
                let places = |text: &str| (text.matches("{}").count(), text.matches('[').count());
                assert!(places(english) == places(own) && !own.is_empty(), "{language:?}: {own}");
            }
        }
    }

    /// The window offers these to be clicked.
    #[test]
    fn what_the_page_suggests_is_understood() {
        for language in Language::ALL {
            let find = |russian, english| instant::find(language.say(russian, english), Local::now(), language);
            let Some(Action::Open { what }) = find("Открой калькулятор", "Open the calculator") else {
                panic!("{language:?}")
            };
            assert!(names::alias(&what).is_some(), "{language:?}: {what}");
            assert!(matches!(find("Сделай потише", "Turn it down"), Some(Action::Volume { change: Change::By(..0) })), "{language:?}");
            assert_eq!(find("Верни как было", "Undo that"), Some(Action::Undo), "{language:?}");
        }
    }

    #[test]
    fn errors_are_told_in_the_language_of_the_window() {
        let error = "It didn't work: No window is open.";
        assert_eq!(translate(error, Language::German), "It didn't work: Es ist kein Fenster offen.");
        assert_eq!(translate(error, Language::English), error);
        assert_eq!(translate("No window is open.", Language::Russian), "Ни одно окно не открыто.");
        let page = for_page(Language::French);
        assert_eq!((&page["language"], &page["errors"]["No window is open."]), (&"fr".into(), &"Aucune fenêtre n'est ouverte.".into()));
    }

    #[test]
    fn a_chosen_language_counts_more_than_that_of_the_system() {
        assert_eq!(own(&Settings { language: "it".into(), ..Default::default() }), Language::Italian);
    }
}
