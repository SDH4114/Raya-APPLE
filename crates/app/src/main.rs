//! Raya, an assistant that lives on the computer and does things on it.

mod driver;
mod minds;
mod office;
mod raya;
mod terminal;

fn main() -> std::process::ExitCode {
    terminal::run()
}
