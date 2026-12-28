//! What is the same on every system.

use crate::quiet;
use anyhow::{Result, bail};
use raya_core::budget::Means;
use std::{
    path::Path,
    sync::{Mutex, PoisonError},
};
use sysinfo::{MemoryRefreshKind, ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System, UpdateKind};

/// Memory and battery right now.
pub fn means() -> Means {
    let system = System::new_with_specifics(RefreshKind::nothing().with_memory(MemoryRefreshKind::nothing().with_ram()));
    let gigabytes = |bytes: u64| bytes as f64 / (1u64 << 30) as f64;
    let battery = starship_battery::Manager::new().ok().and_then(|m| m.batteries().ok()?.flatten().next());
    let charge = battery.as_ref().map_or(1.0, |b| b.state_of_charge().value);
    Means {
        memory: gigabytes(system.total_memory()),
        free: gigabytes(system.available_memory()),
        is_on_battery: battery.is_some_and(|b| b.state() == starship_battery::State::Discharging),
        battery: (charge * 100.0).round().clamp(0.0, 100.0) as u8,
    }
}

/// Whether this program is looked at for the first time: some pages are empty and stay so.
pub(crate) fn is_first_look(program: &str) -> bool {
    static SEEN: Mutex<Vec<String>> = Mutex::new(vec![]);
    let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    let is_first = !seen.iter().any(|s| s == program);
    if is_first {
        seen.push(program.into());
    }
    is_first
}

#[cfg_attr(target_os = "macos", allow(dead_code))]
/// Whether a program of this name is running.
pub fn is_running(name: &str) -> bool {
    let mut system = System::new();
    let kind = ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always);
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
    system.processes().values().any(|p| {
        // Firefox is started as `firefox` and calls itself `firefox-bin`.
        let started = p.cmd().first().map(Path::new).and_then(Path::file_name);
        if started.is_some_and(|s| s.eq_ignore_ascii_case(name)) {
            return true;
        }
        let process = p.name().to_string_lossy();
        // Windows calls it `notepad.exe`, Linux cuts names at fifteen letters.
        let process = process.strip_suffix(".exe").unwrap_or(&process);
        process.eq_ignore_ascii_case(name)
            || cfg!(target_os = "linux") && process.len() == 15 && name.to_lowercase().starts_with(&process.to_lowercase())
    })
}

/// In the user's own browser.
pub fn open_address(address: &str) -> Result<()> {
    if !address.starts_with("https://") && !address.starts_with("http://") {
        bail!("That isn't a web address.");
    }
    let mut command = if cfg!(target_os = "macos") {
        quiet("open")
    } else if cfg!(windows) {
        // Unlike `cmd /c start`, it takes the address as it is, with any `&` in it.
        let mut command = quiet("rundll32");
        command.arg("url.dll,FileProtocolHandler");
        command
    } else {
        quiet("xdg-open")
    };
    if !command.arg(address).status()?.success() {
        bail!("The browser didn't open.");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_computer_has_something() {
        let means = means();
        assert!(means.memory > 0.5 && means.free > 0.0 && means.free <= means.memory, "{means:?}");
        assert!(means.battery <= 100);
    }

    #[test]
    fn only_web_addresses_are_opened() {
        for address in ["file:///etc/hosts", "calc.exe", "-a Calculator", "javascript:1"] {
            assert!(open_address(address).is_err(), "{address}");
        }
    }

    #[test]
    fn what_does_not_run() {
        assert!(!is_running("no such program at all"));
    }
}
