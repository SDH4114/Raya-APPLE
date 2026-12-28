//! Raya from the command line.

use crate::{
    hearing::speech,
    raya::{Face, Raya, Status},
    window,
};
use anyhow::{Context, Result, bail};
use raya_brain::{
    local::{self, Which},
    services,
};
use raya_core::{
    budget::Size,
    files,
    settings::{Keys, Prefers, Settings},
};
use raya_voice::{ears, lively};
use std::{
    io::{self, IsTerminal, Write},
    path::Path,
    process::ExitCode,
    thread,
    time::Duration,
};

const HELP: &str = "Raya, an assistant that lives on your computer and does things on it.

  raya                          opens her window; she stays in the tray
  raya open the calculator      does what you say (quotes aren't needed)
  raya chat                     talks here, in the terminal

  raya setup [small|middle]     downloads a model that runs on this computer
  raya connect <service> [model]  uses a service; the key is asked for, or taken from the environment
  raya local                    keeps everything on this computer from now on
  raya learned                  what she can repeat without a model
  raya status                   what she uses and whether it works
  raya --open, raya --listen    for a shortcut of your desktop's own, when hers doesn't work

Services: ";

/// Blue, as her window is.
const BLUE: &str = "\x1b[38;2;64;140;255m";
const DIM: &str = "\x1b[2m";
const END: &str = "\x1b[0m";

#[derive(Default)]
struct Terminal {
    has_text: bool,
    is_mid_line: bool,
    has_driven: bool,
}

impl Terminal {
    fn note(&mut self, text: &str) {
        if std::mem::take(&mut self.is_mid_line) {
            println!();
        }
        if io::stderr().is_terminal() { eprintln!("{DIM}{text}{END}") } else { eprintln!("{text}") }
    }
}

impl Face for Terminal {
    fn status(&mut self, status: Status) {
        self.has_driven |= status == Status::Driving;
        match status {
            Status::Waking => self.note("Waking the model…"),
            Status::Driving if raya_hands::has_mouse_and_keys() => {
                self.note("Using the computer. Press Esc twice or take the mouse to stop.")
            }
            Status::Driving => self.note("Using the computer. Press Ctrl+C to stop."),
            Status::Thinking => (),
        }
    }
    fn text(&mut self, piece: &str) {
        self.has_text = true;
        self.is_mid_line = !piece.ends_with('\n');
        print!("{piece}");
        let _ = io::stdout().flush();
    }
    fn step(&mut self, what: &str) {
        self.note(&format!("· {what}"));
    }
    fn ask(&mut self, what: &str) -> bool {
        // Nobody can say yes to a script.
        if !io::stdin().is_terminal() {
            self.note(&format!("{what}\nNot confirmed: nobody is at the keyboard."));
            return false;
        }
        eprint!("{what}\n[y/N] ");
        let mut answer = String::new();
        io::stdin().read_line(&mut answer).is_ok() && matches!(answer.trim().to_lowercase().as_str(), "y" | "yes" | "д" | "да")
    }
    fn is_stopped(&self) -> bool {
        false
    }
}

pub fn run() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match dispatch(&arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error:#}");
            // Started with a click there is no console to read it in.
            #[cfg(windows)]
            if arguments.is_empty() {
                raya_hands::alert(&crate::words::translate(&format!("{error:#}"), crate::words::own(&Settings::default())));
            }
            ExitCode::FAILURE
        }
    }
}

fn dispatch(arguments: &[String]) -> Result<()> {
    let home = files::home();
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match words[..] {
        [ears::ARGUMENT, model] => ears::serve(Path::new(model), io::stdin(), io::stdout()),
        [lively::ARGUMENT, library, model] => {
            lively::serve(&lively::Files { library: library.into(), model: model.into() }, io::stdin(), io::stdout())
        }
        [] => window::run(&home, false),
        ["--quiet"] => window::run(&home, true),
        ["--open"] => window::ask_running("open"),
        ["--listen"] => window::ask_running("listen"),
        ["help" | "--help" | "-h"] => {
            let services: Vec<&str> = services::ALL.iter().map(|s| s.id).collect();
            println!("{HELP}{}", services.join(", "));
            Ok(())
        }
        ["--version" | "-V" | "version"] => {
            println!("raya {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        ["status"] => status(&home),
        ["setup"] => setup(&home, None),
        ["setup", "small"] => setup(&home, Some(Which::Known(Size::Small))),
        ["setup", "middle"] => setup(&home, Some(Which::Known(Size::Middle))),
        ["setup", own] => setup(&home, Some(Which::Own((*own).into()))),
        ["connect", service] => connect(&home, service, None),
        ["connect", service, model] => connect(&home, service, Some(model)),
        ["local"] => {
            let mut settings = Settings::load(&home)?;
            settings.brain.prefers = Prefers::Local;
            settings.save(&home)?;
            println!("From now on nothing you say leaves this computer.");
            Ok(())
        }
        ["learned"] => learned(&home),
        ["chat"] => chat(&home),
        _ => {
            let mut raya = Raya::new(&home)?;
            say(&mut raya, &arguments.join(" "))
        }
    }
}

fn say(raya: &mut Raya, said: &str) -> Result<()> {
    let mut terminal = Terminal::default();
    let answer = raya.reply(said, &mut terminal);
    if cfg!(target_os = "linux") && terminal.has_driven {
        // Chromium 159 crashes when whoever reads it is gone in the very moment it opens a page.
        thread::sleep(Duration::from_millis(300));
    }
    let answer = answer?;
    // What came in pieces is there already.
    if terminal.has_text {
        println!()
    } else if !answer.is_empty() {
        println!("{answer}")
    }
    Ok(())
}

fn chat(home: &Path) -> Result<()> {
    let mut raya = Raya::new(home)?;
    println!("{BLUE}Raya{END} {DIM}— an empty line ends it{END}");
    loop {
        print!("{BLUE}›{END} ");
        io::stdout().flush()?;
        let mut line = String::new();
        if io::stdin().read_line(&mut line)? == 0 || line.trim().is_empty() {
            return Ok(());
        }
        if let Err(error) = say(&mut raya, &line) {
            eprintln!("{error:#}");
        }
    }
}

fn setup(home: &Path, wanted: Option<Which>) -> Result<()> {
    if !local::is_supported() {
        bail!("There is no local model for this kind of computer yet. Use a service, or Ollama: raya connect custom");
    }
    let is_chosen = wanted.is_some();
    // What the computer can hold, not what is free at the moment.
    let which = wanted.unwrap_or(Which::Known(if raya_hands::means().memory >= 15.5 { Size::Middle } else { Size::Small }));
    match &which {
        Which::Known(size) => println!("{}: {:.1} GB", which.name(), local::model(*size).bytes() as f64 / 1e9),
        Which::Own(_) => println!("{}", which.name()),
    }
    local::prepare(home, &which, &mut progress)?;
    if is_chosen {
        // Asked for by name: that's the one to use, whatever else is there.
        let mut settings = Settings::load(home)?;
        settings.brain.local = match which {
            Which::Known(Size::Small) => "small".into(),
            Which::Known(Size::Middle) => "middle".into(),
            Which::Own(name) => name,
        };
        settings.save(home)?;
    }
    println!("\rReady. Try: raya what can you do");
    Ok(())
}

fn progress(done: u64, all: u64) -> bool {
    if io::stdout().is_terminal() {
        print!("\r{:>3}%", done * 100 / all.max(1));
        let _ = io::stdout().flush();
    }
    true
}

fn connect(home: &Path, id: &str, model: Option<&str>) -> Result<()> {
    let service = services::find(id).with_context(|| {
        format!("There is no service “{id}”. Known ones: {}", services::ALL.iter().map(|s| s.id).collect::<Vec<_>>().join(", "))
    })?;
    let mut settings = Settings::load(home)?;
    let mut keys = Keys::load(home)?;
    if service.id == "custom" && settings.brain.url.is_empty() {
        settings.brain.url = question("Address of its API, up to /v1: ")?;
    }
    if keys.get(service.id, service.variable).is_none() {
        if !service.page.is_empty() {
            println!("Get a key here: {}", service.page);
        }
        let key = question("Key: ")?;
        keys.set(home, service.id, &key)?;
    }
    let offered = services::offered(service, &settings.brain.url, keys.get(service.id, service.variable).as_deref())?;
    let model = match model {
        Some(model) => model.to_string(),
        None => {
            println!("{}", offered.join("\n"));
            question("Model: ")?
        }
    };
    if !offered.contains(&model) {
        bail!("{} doesn't offer “{model}”.", service.name);
    }
    settings.brain.prefers = Prefers::Auto;
    (settings.brain.service, settings.brain.model) = (service.id.into(), model);
    settings.save(home)?;
    println!("Connected: {}, {}.", service.name, settings.brain.model);
    Ok(())
}

fn question(text: &str) -> Result<String> {
    if !io::stdin().is_terminal() {
        bail!("{text}nobody is at the keyboard.");
    }
    print!("{text}");
    io::stdout().flush()?;
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    Ok(line.trim().into())
}

fn learned(home: &Path) -> Result<()> {
    let chains = raya_core::chains::Chains::load(home)?;
    if chains.all().is_empty() {
        println!("Nothing yet. What a model does in an app once, she repeats without it from then on.");
    }
    for chain in chains.all() {
        println!("{} ({} steps, used {} times)", chain.phrase, chain.steps.len(), chain.used);
    }
    Ok(())
}

fn status(home: &Path) -> Result<()> {
    let settings = Settings::load(home)?;
    let means = raya_hands::means();
    let brain = match services::connected(&settings.brain, &Keys::load(home)?) {
        Ok(Some(endpoint)) if settings.brain.prefers == Prefers::Auto => format!("{} ({})", endpoint.model, settings.brain.service),
        Err(error) if settings.brain.prefers == Prefers::Auto => error.to_string(),
        _ => crate::minds::suited(home, &settings).map_or_else(|e| e.to_string(), |which| format!("{}, on this computer", which.name())),
    };
    let speech = speech(home, &settings);
    println!("Model:    {brain}");
    println!("Speech:   {}{}", speech.name, if speech.file.is_file() { "" } else { " (not downloaded)" });
    println!(
        "Windows:  {}",
        if raya_hands::can_drive() { "may be used" } else { "not allowed yet: the system's settings for accessibility" }
    );
    println!("Memory:   {:.1} of {:.1} GB free", means.free, means.memory);
    println!("Files:    {}", home.display());
    Ok(())
}
