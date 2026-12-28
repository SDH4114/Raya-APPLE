//! What Raya does on the computer: apps, sound, windows, mouse and keyboard, on each system in its own way.

mod computer;
mod input;
#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod system;
#[cfg(target_os = "macos")]
#[path = "mac.rs"]
mod system;
#[cfg(windows)]
#[path = "windows.rs"]
mod system;

pub use computer::{end_orphans, means, open_address};
pub use input::{Hands, Watch};
/// Each system has the same functions.
pub use system::{ask_to_drive, can_drive, close, front, installed, is_open, lock, open, set_muted, set_volume, volume};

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
