//! What Raya does on the computer: apps, sound, windows, mouse and keyboard, on each system in its own way.

mod computer;
mod input;
mod picture;
#[cfg(target_os = "linux")]
mod shortcut;
#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod system;
#[cfg(target_os = "macos")]
#[path = "mac.rs"]
mod system;
#[cfg(windows)]
#[path = "windows.rs"]
mod system;

pub use computer::{means, open_address};
pub use input::{Hands, Watch};
pub use picture::Picture;
#[cfg(target_os = "linux")]
pub use shortcut::watch_shortcut;
#[cfg(windows)]
pub use system::alert;
#[cfg(target_os = "macos")]
#[doc(hidden)]
pub use system::read;
/// Each system has the same functions.
pub use system::{
    ask_to_drive, ask_to_see, can_drive, can_see, close, front, front_app, has_mouse_and_keys, installed, is_open, lock, open, picture,
    set_muted, set_volume, volume,
};
#[cfg(target_os = "linux")]
pub use system::{get_ready, is_full_screen};

use std::process::{Command, Stdio};

/// A command without a window or output of its own.
fn quiet(program: &str) -> Command {
    let mut command = Command::new(program);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    command
}

/// What a command wrote, or an error if it failed.
#[cfg_attr(windows, allow(dead_code))]
fn output(program: &str, args: &[&str]) -> anyhow::Result<String> {
    let result = quiet(program).args(args).stdout(Stdio::piped()).stderr(Stdio::piped()).output();
    let result = result.map_err(|e| anyhow::anyhow!("{program}: {e}"))?;
    if !result.status.success() {
        anyhow::bail!("{program}: {}", String::from_utf8_lossy(&result.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&result.stdout).trim().to_string())
}
