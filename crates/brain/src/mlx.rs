//! The program that runs MLX models. It's written in Python, so it comes with a Python of its own that nothing else sees.

use crate::{
    download::{Wanted, fetch},
    local::{quiet, unpack},
};
use anyhow::{Context, Result, bail};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

/// Tried with these models, and with what was there on this day: later releases of anything it needs are left out.
const RELEASE: &str = "0.8.6";
const DAY: &str = "2026-12-28T00:00:00Z";

/// Sets up Python and what's in it.
const UV: Wanted = Wanted {
    url: "https://github.com/astral-sh/uv/releases/download/0.14.0/uv-aarch64-apple-darwin.tar.gz",
    sha256: "9f29a3f22aff771cb5695eb5e3f77e359177e6d09ea0278b0aa3928ec6b63fb1",
    bytes: 14_761_448,
};
/// About what all of it takes on the disk.
pub const BYTES: u64 = 860_000_000;

fn folder(home: &Path) -> PathBuf {
    home.join("engine").join(format!("mlx-{RELEASE}"))
}
fn python(home: &Path) -> PathBuf {
    folder(home).join("env/bin/python")
}
pub fn is_ready(home: &Path) -> bool {
    folder(home).join("ready").is_file()
}

/// `on_progress` gets the bytes so far, as well as they can be known.
pub fn prepare(home: &Path, on_progress: &mut dyn FnMut(u64) -> bool) -> Result<()> {
    if is_ready(home) {
        return Ok(());
    }
    let (folder, archive) = (folder(home), home.join("engine/uv.tar.gz"));
    let tools = folder.join("uv");
    if !tools.join("uv").is_file() {
        fetch(&UV, &archive, on_progress)?;
        unpack(&archive, &tools)?;
        let _ = fs::remove_file(&archive);
    }
    let run = |arguments: &[&str]| -> Result<()> {
        let mut command = Command::new(tools.join("uv"));
        command.args(arguments).args(["--no-cache", "--no-config"]).env("UV_PYTHON_INSTALL_DIR", folder.join("python"));
        if !quiet(&mut command).status()?.success() {
            bail!("What MLX needs couldn't be set up. Is there a connection, and a gigabyte of room?");
        }
        Ok(())
    };
    let python = python(home);
    run(&["venv", "--clear", "--managed-python", "--python", "3.12", &folder.join("env").to_string_lossy()])?;
    on_progress(BYTES / 10);
    let package = format!("mlx-vlm=={RELEASE}");
    // Only what's ready made: building something would run its code.
    let only = ["--only-binary", ":all:", "--exclude-newer", DAY];
    run(&[&["pip", "install", "--python", &python.to_string_lossy(), &package][..], &only].concat())?;
    on_progress(BYTES);
    fs::write(folder.join("ready"), "").context("The disk is full.")
}

/// The command that serves a model, except for its key.
pub fn command(home: &Path, model: &Path, port: u16) -> Command {
    let mut command = Command::new(python(home));
    // `-I`: whatever Python things the user has set up for themselves stay out of it.
    command.args(["-I", "-m", "mlx_vlm.server", "--host", "127.0.0.1", "--port", &port.to_string()]);
    command.args(["--vision-cache-size", "1", "--max-tokens", "800", "--model"]).arg(model);
    // Everything is here. It has no reason to ask anyone anything.
    command.env("HF_HUB_OFFLINE", "1").env("HF_HUB_DISABLE_TELEMETRY", "1");
    command
}
