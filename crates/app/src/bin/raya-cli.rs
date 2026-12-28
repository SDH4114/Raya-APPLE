//! For Windows, where one program can't both have a console and open without one: this one has it, and passes everything on to
//! Raya.exe beside it.

fn main() -> std::process::ExitCode {
    let beside = std::env::current_exe().map(|own| own.with_file_name(if cfg!(windows) { "Raya.exe" } else { "raya" }));
    // Without words it would open the window, and this isn't the way to.
    let words: Vec<_> = std::env::args_os().skip(1).collect();
    let words = if words.is_empty() { vec!["help".into()] } else { words };
    match beside.and_then(|program| std::process::Command::new(program).args(words).status()) {
        Ok(status) => u8::try_from(status.code().unwrap_or(1)).unwrap_or(1).into(),
        Err(error) => {
            eprintln!("Raya.exe can't be started: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}
