//! Starting with the computer, in each system's own way. Then no window opens: nobody asked for one.

use anyhow::Result;
#[cfg(not(windows))]
use std::{fs, path::PathBuf};

#[cfg(target_os = "macos")]
fn file() -> Option<PathBuf> {
    Some(std::env::home_dir()?.join("Library/LaunchAgents/com.sdh4114.raya.plist"))
}
#[cfg(target_os = "linux")]
fn file() -> Option<PathBuf> {
    let folder = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| Some(std::env::home_dir()?.join(".config")))?;
    Some(folder.join("autostart/raya.desktop"))
}

#[cfg(target_os = "macos")]
fn text(program: &str) -> String {
    let program = program.replace('&', "&amp;").replace('<', "&lt;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>com.sdh4114.raya</string>
<key>ProgramArguments</key><array><string>{program}</string><string>--quiet</string></array>
<key>RunAtLoad</key><true/>
</dict></plist>
"#
    )
}
#[cfg(target_os = "linux")]
fn text(program: &str) -> String {
    format!("[Desktop Entry]\nType=Application\nName=Raya\nExec=\"{program}\" --quiet\nX-GNOME-Autostart-enabled=true\n")
}

#[cfg(not(windows))]
pub fn is_on() -> bool {
    file().is_some_and(|f| f.is_file())
}
#[cfg(not(windows))]
pub fn set(on: bool) -> Result<()> {
    let Some(file) = file() else { return Ok(()) };
    if on {
        fs::create_dir_all(file.parent().unwrap_or(&file))?;
        fs::write(file, text(&std::env::current_exe()?.to_string_lossy()))?;
    } else if file.is_file() {
        fs::remove_file(file)?;
    }
    Ok(())
}

#[cfg(windows)]
fn registry(arguments: &[&str]) -> Result<bool> {
    use std::{
        os::windows::process::CommandExt,
        process::{Command, Stdio},
    };
    const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    let mut command = Command::new("reg");
    command.arg(arguments[0]).arg(KEY).args(["/v", "Raya"]).args(&arguments[1..]);
    Ok(command.creation_flags(0x0800_0000).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status()?.success())
}
#[cfg(windows)]
pub fn is_on() -> bool {
    registry(&["query"]).unwrap_or_default()
}
#[cfg(windows)]
pub fn set(on: bool) -> Result<()> {
    let program = format!("\"{}\" --quiet", std::env::current_exe()?.display());
    if on {
        registry(&["add", "/t", "REG_SZ", "/d", &program, "/f"])?
    } else {
        registry(&["delete", "/f"])?
    };
    Ok(())
}
