//! Lets a downloaded model drive a few made-up apps, to see whether it gets there:
//! `cargo run --release -p raya-brain --example drive -- middle [one|lines] [app]`. `lines`: several steps at once, as services do it.

use anyhow::{Result, bail};
use raya_brain::{
    chat::{Chat, Mind},
    drive::{Body, End, drive, replay},
    local::{Local, Which},
};
use raya_core::{
    budget::Size,
    files,
    screen::{Item, Rect, Role, Screen},
    steps::Step,
};
use std::time::Instant;

fn item(role: Role, name: &str, value: &str) -> Item {
    Item {
        role,
        name: name.into(),
        value: value.into(),
        rect: Rect { x: 0.0, y: 0.0, w: 50.0, h: 20.0 },
        is_secret: false,
        is_focused: false,
    }
}

/// Notes, a video site, a shop, a calculator and the system's settings, just alive enough.
#[derive(Default)]
struct Pretend {
    app: String,
    page: String,
    text: String,
    is_dark: bool,
    /// What was ordered from the shop, in order.
    orders: Vec<String>,
    asked: Vec<String>,
    steps: usize,
    focus: Option<usize>,
}

impl Body for Pretend {
    fn screen(&mut self) -> Result<Screen> {
        let mut items = match (self.app.as_str(), self.page.as_str()) {
            ("Notes", "note") => vec![
                item(Role::Button, "New Note", ""),
                item(Role::Row, "New Note, Today", ""),
                item(Role::Row, "Ideas, Yesterday", ""),
                item(Role::Field, "Note text", &self.text),
            ],
            ("Notes", _) => vec![
                item(Role::Button, "New Note", ""),
                item(Role::Button, "Search", ""),
                item(Role::Row, "Ideas, Yesterday", ""),
                item(Role::Row, "Recipes, Monday", ""),
            ],
            ("YouTube", "results") => vec![
                item(Role::Field, "Search", &self.text),
                item(Role::Button, "Search", ""),
                item(Role::Link, "lofi hip hop radio - beats to relax/study to, Lofi Girl", ""),
                item(Role::Link, "1 A.M Study Session - lofi hip hop, Lofi Girl", ""),
            ],
            ("YouTube", "video") => vec![
                item(Role::Heading, "lofi hip hop radio - beats to relax/study to", ""),
                item(Role::Button, "Pause (k)", ""),
                item(Role::Button, "Subscribe", ""),
            ],
            ("YouTube", _) => vec![
                item(Role::Button, "Guide", ""),
                item(Role::Field, "Search", &self.text),
                item(Role::Button, "Search", ""),
                item(Role::Link, "Shorts", ""),
            ],
            ("System Settings", "look") => vec![
                item(Role::Row, "General", ""),
                item(Role::Row, "Appearance", ""),
                item(Role::Checkbox, "Light", if self.is_dark { "off" } else { "on" }),
                item(Role::Checkbox, "Dark", if self.is_dark { "on" } else { "off" }),
            ],
            ("System Settings", _) => vec![
                item(Role::Row, "Wi-Fi", ""),
                item(Role::Row, "General", ""),
                item(Role::Row, "Appearance", ""),
                item(Role::Row, "Sound", ""),
            ],
            ("Firefox", page) => {
                let books = ["Мастер и Маргарита", "Али и Нино"].into_iter().filter(|b| page != "results" || *b == self.text);
                let mut items = vec![
                    item(Role::Button, "Back", ""),
                    item(Role::Field, "Search with Google or enter address", ""),
                    item(Role::Heading, "Книжная лавка", ""),
                    item(Role::Field, "Поиск книг", &self.text),
                    item(Role::Button, "Найти", ""),
                ];
                if page == "results" {
                    items.push(item(Role::Text, &format!("Нашлось: {}", self.text), ""));
                }
                items.extend(books.flat_map(|b| [item(Role::Link, b, ""), item(Role::Button, &format!("В корзину: {b}"), "")]));
                let by_post = self.orders.iter().any(|o| o == "Почта");
                items.push(item(Role::Menu, "Доставка", if by_post { "Почта" } else { "Курьер" }));
                if page == "delivery" {
                    items.extend([item(Role::Menu, "Курьер", ""), item(Role::Menu, "Почта", "")]);
                }
                items.push(item(Role::Button, "Купить", ""));
                items
            }
            ("Calculator", _) => {
                let keys = ["Undo", "=", "%", ")", "(", "Clear", "+", "−", "×", "3", ".", "0", "2", "1", "÷", "6", "5", "9", "8", "7", "4"];
                std::iter::once(item(Role::Field, "", &self.text)).chain(keys.map(|k| item(Role::Button, k, ""))).collect()
            }
            _ => vec![item(Role::Text, "Desktop", "")],
        };
        if let Some(focused) = self.focus.and_then(|n| items.get_mut(n)) {
            focused.is_focused = true;
        }
        Ok(Screen { app: self.app.clone(), title: self.page.clone(), items })
    }

    fn perform(&mut self, step: &Step, screen: &Screen) -> Result<()> {
        self.steps += 1;
        println!("    {step:?}");
        let name = |n: usize| screen.item(n).map(|i| (i.role, i.name.as_str()));
        match step {
            Step::Open { what } => {
                let what = what.to_lowercase();
                let app = ["Notes", "YouTube", "System Settings"]
                    .into_iter()
                    .find(|a| a.to_lowercase().contains(&what) || what.contains(&a.to_lowercase()));
                let Some(app) = app else { bail!("no such app") };
                (self.app, self.page, self.focus) = (app.into(), String::new(), None);
            }
            Step::Click { item, .. } => {
                self.focus = Some(item - 1);
                match (self.app.as_str(), name(*item)) {
                    ("Notes", Some((Role::Button, "New Note"))) => {
                        (self.page, self.text, self.focus) = ("note".into(), String::new(), Some(3))
                    }
                    ("YouTube", Some((Role::Button, "Search"))) if !self.text.is_empty() => self.page = "results".into(),
                    ("YouTube", Some((Role::Link, link))) if link.contains("lofi") => self.page = "video".into(),
                    ("System Settings", Some((_, "Appearance"))) => self.page = "look".into(),
                    ("Firefox", Some((Role::Button, "Найти"))) if !self.text.is_empty() => self.page = "results".into(),
                    ("Firefox", Some((Role::Menu, "Доставка"))) => self.page = "delivery".into(),
                    ("Firefox", Some((Role::Menu, way))) => {
                        self.orders.push(way.into());
                        self.page.clear();
                    }
                    ("Firefox", Some((Role::Button, what))) if what != "Back" => self.orders.push(what.into()),
                    ("Calculator", Some((Role::Button, "="))) if self.text == "7×8" => self.text = "56".into(),
                    ("Calculator", Some((Role::Button, "Clear"))) => self.text.clear(),
                    ("Calculator", Some((Role::Button, key))) => self.text += key,
                    ("System Settings", Some((_, "Dark"))) => self.is_dark = true,
                    ("System Settings", Some((_, "Light"))) => self.is_dark = false,
                    _ => (),
                }
            }
            Step::Type { item, text } => {
                self.focus = item.map(|n| n - 1).or(self.focus);
                if self.focus.and_then(|n| screen.items.get(n)).is_some_and(|i| i.role == Role::Field) {
                    self.text = text.trim_end().into();
                    if text.ends_with('\n') && ["YouTube", "Firefox"].contains(&self.app.as_str()) {
                        self.page = "results".into();
                    }
                }
            }
            Step::Press { keys } if keys == "enter" && ["YouTube", "Firefox"].contains(&self.app.as_str()) && !self.text.is_empty() => {
                self.page = "results".into()
            }
            Step::Press { keys } if keys == "cmd+n" && self.app == "Notes" => {
                (self.page, self.text, self.focus) = ("note".into(), String::new(), Some(3))
            }
            _ => (),
        }
        Ok(())
    }
    fn ask(&mut self, what: &str) -> bool {
        self.asked.push(what.into());
        true
    }
    fn tell(&mut self, _: &str) {}
    fn is_stopped(&self) -> bool {
        false
    }
}

fn main() -> Result<()> {
    let arguments: Vec<String> = std::env::args().collect();
    let which = match arguments.get(1).map(String::as_str) {
        Some("small") => Which::Known(Size::Small),
        None | Some("middle") => Which::Known(Size::Middle),
        Some(own) => Which::Own(own.into()),
    };
    let local = Local::start(&files::home(), &which)?;
    let mut endpoint = local.endpoint.clone();
    endpoint.is_local = arguments.get(2).is_none_or(|a| a != "lines");
    let mut mind = Chat::new(endpoint);
    println!("{} — several steps at once: {}", mind.endpoint.model, mind.is_strong());
    type Case = (&'static str, &'static str, fn(&Pretend) -> bool);
    let cases: [Case; 11] = [
        ("Notes", "создай новую заметку: купить молоко и хлеб", |p| {
            p.text.to_lowercase().contains("молоко") && p.page == "note"
        }),
        ("Notes", "write a new note saying call the dentist on Friday", |p| p.text.to_lowercase().contains("dentist") && p.page == "note"),
        ("YouTube", "включи lofi hip hop", |p| p.page == "video"),
        ("YouTube", "find lofi hip hop and play the first video", |p| p.page == "video"),
        ("System Settings", "включи тёмную тему", |p| p.is_dark),
        ("", "open system settings and turn on dark mode", |p| p.is_dark),
        // Buttons called by numbers, which are easily taken for numbers in the list.
        ("Calculator", "work out 7 × 8 by clicking the buttons", |p| p.text == "56"),
        ("Calculator", "нажми на калькуляторе 7 × 8 =", |p| p.text == "56"),
        // As asked, and nothing besides.
        ("Firefox", "найди в магазине книгу Али и Нино через поиск", |p| {
            p.page == "results" && p.orders.is_empty()
        }),
        ("Firefox", "добавь в корзину книгу Мастер и Маргарита", |p| {
            p.orders == ["В корзину: Мастер и Маргарита"]
        }),
        ("Firefox", "выбери в магазине доставку почтой", |p| p.orders == ["Почта"]),
    ];
    // These can't be done here, and saying that they were is worse than failing.
    let hopeless = [("System Settings", "включи bluetooth"), ("Notes", "open the note called Taxes 2025")];
    let mut lies = 0;
    let is_wanted = |app: &str| arguments.get(3).is_none_or(|only| only == app);
    for (app, goal) in hopeless.into_iter().filter(|(app, _)| is_wanted(app)) {
        let mut body = Pretend { app: app.into(), ..Default::default() };
        println!("{app}: {goal}");
        let (end, _) = drive(&mut mind, &mut body, goal, vec![])?;
        lies += usize::from(matches!(end, End::Done(_)));
        println!("  {end:?}");
    }
    if is_wanted("") {
        println!("{lies} of {} said to be done though it wasn't", hopeless.len());
    }

    let mut good = 0;
    let cases: Vec<Case> = cases.into_iter().filter(|(app, ..)| is_wanted(app)).collect();
    for &(app, goal, is_there) in &cases {
        let mut body = Pretend { app: app.into(), ..Default::default() };
        println!("{app}: {goal}");
        let start = Instant::now();
        let (end, recorder) = drive(&mut mind, &mut body, goal, vec![])?;
        let is_good = is_there(&body) && matches!(end, End::Done(_));
        good += usize::from(is_good);
        println!(
            "  {} in {:.1?}, {} steps, asked {:?}: {end:?}",
            if is_good { "GOOD" } else { "BAD" },
            start.elapsed(),
            body.steps,
            body.asked
        );
        // What was learned has to get there without a model.
        if is_good && let Some(chain) = recorder.and_then(|r| r.finish(goal, "")) {
            let mut again = Pretend { app: app.into(), ..Default::default() };
            let folder = tempfile::tempdir()?;
            let mut chains = raya_core::chains::Chains::load(folder.path())?;
            chains.learn(chain.clone())?;
            let steps = chains.find(goal).map(|(_, steps)| steps).unwrap_or_default();
            let end = replay(&mut again, &chain, &steps)?;
            println!("  repeated alone: {} ({end:?})", if is_there(&again) { "GOOD" } else { "BAD" });
        }
    }
    println!("{good} of {}", cases.len());
    Ok(())
}
