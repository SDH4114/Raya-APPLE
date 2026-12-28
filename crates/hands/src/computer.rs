//! What is the same on every system.

use crate::quiet;
use anyhow::{Result, bail};
use raya_core::budget::Means;
use std::path::Path;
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

#[cfg_attr(target_os = "macos", allow(dead_code))]
/// Whether a program of this name is running.
pub fn is_running(name: &str) -> bool {
    let mut system = System::new();
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    system.processes().values().any(|p| {
        let process = p.name().to_string_lossy();
        // Windows calls it `notepad.exe`, Linux cuts names at fifteen letters.
        let process = process.strip_suffix(".exe").unwrap_or(&process);
        process.eq_ignore_ascii_case(name) || cfg!(target_os = "linux") && process.len() == 15 && name.to_lowercase().starts_with(&process.to_lowercase())
    })
}

/// Ends programs started from `folder` that were left behind when the one that started them crashed.
pub fn end_orphans(folder: &Path) {
    let mut system = System::new();
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_exe(UpdateKind::Always));
    let own = std::env::current_exe().ok();
    for process in system.processes().values().filter(|p| p.exe().is_some_and(|e| e.starts_with(folder))) {
        let parent = process.parent().and_then(|id| system.process(id)).and_then(|p| p.exe());
        // Another Raya may be at work, from the command line for one.
        if parent.is_none() || parent.and_then(Path::file_name) != own.as_deref().and_then(Path::file_name) {
            process.kill();
        }
    }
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
