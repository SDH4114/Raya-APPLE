//! Raya, an assistant that lives on the computer and does things on it.

// No console opens with the window. For the command line there is src/bin/raya-cli.rs.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod autostart;
mod ball;
mod choose;
mod driver;
mod hearing;
mod link;
mod minds;
mod news;
mod office;
mod raya;
mod terminal;
mod thinking;
mod window;
mod words;

fn main() -> std::process::ExitCode {
    #[cfg(windows)]
    if std::env::args_os().len() > 1 {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn AttachConsole(process: u32) -> i32;
        }
        // SAFETY: takes a number, here "the one that started me". Without a console there it just fails.
        unsafe { AttachConsole(u32::MAX) };
    }
    terminal::run()
}
