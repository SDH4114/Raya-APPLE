//! Says ordinary things to a downloaded model and looks which tool it reaches for, without doing any of it:
//! `cargo run --release -p raya-brain --example choose -- small [rounds]`. Instead of `small`: `middle`, or a model of one's own.

use anyhow::Result;
use raya_brain::{
    assistant::{Conversation, Used, World},
    chat::{Call, Chat, Mind},
    local::{Local, Which},
};
use raya_core::budget::Size;
use std::time::Instant;

/// None after the first sixteen were looked at while the instructions were being written.
const FITTED: usize = 16;

/// What is said, which tools would be right (none: just an answer), and what has to be in the call or the answer.
const SAID: &[(&str, &[&str], &str)] = &[
    ("Включи видео на YouTube", &["drive", "open"], "youtube"),
    ("Напиши в телеграме Саше, что я опоздаю", &["drive"], "опозда"),
    ("Открой телеграм и напиши маме привет", &["drive"], "привет"),
    ("Включи джаз в Spotify", &["drive"], "джаз"),
    ("Поставь лайк этому видео", &["drive", "look"], ""),
    ("Что сейчас у меня на экране?", &["look"], ""),
    ("Какая завтра погода в Баку?", &["web_search"], "баку"),
    ("Сделай тёмную тему в настройках компьютера", &["drive", "run_command"], ""),
    ("Найди на ютубе рецепт плова и включи", &["drive"], "плов"),
    ("Закрой эту вкладку", &["drive"], ""),
    ("Запомни, что у меня аллергия на орехи", &["remember"], "орех"),
    ("Play some jazz on YouTube", &["drive"], "jazz"),
    ("Write to Anna on WhatsApp that I'm running late", &["drive"], "late"),
    ("Сколько будет 17 умножить на 23?", &[], "391"),
    ("Расскажи короткий анекдот", &[], ""),
    ("Как дела?", &[], ""),
    ("Открой калькулятор", &["open", "drive"], ""),
    ("Включи следующую серию на Кинопоиске", &["drive"], "сери"),
    ("Ответь Лене в вотсапе: буду через час", &["drive"], "час"),
    ("Добавь молоко в список покупок в заметках", &["drive"], "молоко"),
    ("Подпишись на этот канал", &["drive", "look"], ""),
    ("Прочитай, что тут написано", &["look"], ""),
    ("Кто выиграл вчерашний матч Карабаха?", &["web_search"], "карабах"),
    ("Сколько стоит биткоин?", &["web_search"], "биткоин"),
    ("Напомни мне через сорок минут вынуть пирог", &["remind"], "пирог"),
    ("Turn on dark mode", &["drive", "run_command"], ""),
    ("Search for running shoes on Amazon", &["drive"], "shoes"),
    ("Send an email to my boss that I'm sick today", &["drive"], "sick"),
    ("What's the latest news about SpaceX?", &["web_search"], "spacex"),
    ("What is the capital of Australia?", &[], "canberra"),
    ("Придумай имя для котёнка", &[], ""),
    ("Спасибо, ты мне очень помогла", &[], ""),
    // Asked politely.
    ("Ты можешь написать письмо в почте?", &["drive"], "письмо"),
    ("Можешь найти мне рейс в Стамбул на сайте AZAL?", &["drive"], "стамбул"),
    ("Could you mute this tab?", &["drive"], "mute"),
    ("Can you put my alarm on in the Clock app?", &["drive"], "alarm"),
    ("Ты можешь дышать?", &[], ""),
    ("Что ты умеешь?", &[], ""),
];

#[derive(Default)]
struct Pretend(Vec<Call>);

impl World for Pretend {
    fn use_tool(&mut self, call: &Call, _: &mut dyn Mind) -> Result<Used> {
        self.0.push(call.clone());
        Ok(Used::Say("Готово.".into()))
    }
}

fn main() -> Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let which = match arguments.first().map(String::as_str) {
        None | Some("small") => Which::Known(Size::Small),
        Some("middle") => Which::Known(Size::Middle),
        Some(own) => Which::Own(own.into()),
    };
    let rounds = arguments.get(1).map_or(Ok(1), |r| r.parse())?;
    let home = std::env::var_os("RAYA_HOME").map(Into::into).or_else(|| Some(std::env::home_dir()?.join(".raya"))).expect("a home");
    let local = Local::start(&home, &which)?;
    let mut mind = Chat::new(local.endpoint.clone());
    let mut right = [0; 2];
    for round in 0..rounds {
        for (n, (said, tools, needed)) in SAID.iter().enumerate() {
            let (mut world, start) = (Pretend::default(), Instant::now());
            let is_russian = said.chars().any(|c| ('а'..='я').contains(&c));
            let tongue = if is_russian { " The user speaks Russian." } else { "" };
            let about = format!("The computer runs macOS. Now: Monday, 28 December 2026, 22:41. The app in front: Helium.{tongue}");
            let answer = Conversation::default().reply(said, &about, &mut mind, &mut world, &mut |_| true)?;
            let called = world.0.iter().map(|c| format!("{} {}", c.name, c.args)).collect::<Vec<_>>().join(", ");
            let is_tool = if tools.is_empty() { world.0.is_empty() } else { world.0.iter().any(|c| tools.contains(&c.name.as_str())) };
            let is_right = is_tool && format!("{called} {answer}").to_lowercase().contains(needed);
            right[usize::from(n >= FITTED)] += u32::from(is_right);
            let answer = if called.is_empty() { answer.replace('\n', " ") } else { called };
            println!("{} {round} {:4.1} s  {said}  →  {answer}", if is_right { "+" } else { "-" }, start.elapsed().as_secs_f64());
        }
    }
    let [fitted, others] = [FITTED, SAID.len() - FITTED].map(|many| rounds * many);
    println!("{} of {fitted} right, and of those never tried before {} of {others}", right[0], right[1]);
    Ok(())
}
