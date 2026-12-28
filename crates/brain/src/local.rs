//! A model on this computer: llama.cpp's own server, in a process of its own that ends when it has had nothing to do.

use crate::{
    chat::{self, Endpoint},
    download::{Wanted, fetch},
};
use anyhow::{Context, Result, anyhow, bail};
use raya_core::budget::Size;
use std::{
    fs,
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

/// The release of llama.cpp that was tried with these models.
const RELEASE: &str = "b13747";

struct Build {
    name: &'static str,
    sha256: &'static str,
    bytes: u64,
}

/// The build for this computer; `None` where llama.cpp offers none that was tried.
const BUILD: Option<Build> = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    Some(Build { name: "bin-macos-arm64.tar.gz", sha256: "87464f483e936986ea70a4b7c195ee1ef73f6a9afefcd998168e7682752dadd9", bytes: 17_927_314 })
} else if cfg!(all(windows, target_arch = "x86_64")) {
    Some(Build { name: "bin-win-vulkan-x64.zip", sha256: "d59fc922d5e0a133ea489d1167b1887c5b1e890160aa5a9b499b4d7e013b6b62", bytes: 31_199_959 })
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    Some(Build { name: "bin-ubuntu-vulkan-x64.tar.gz", sha256: "6c1b57d0f7f0d9fa9c3be81b80c06b9571f9cfb05150d352b30f387ca20ff36f", bytes: 29_543_028 })
} else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
    Some(Build { name: "bin-ubuntu-vulkan-arm64.tar.gz", sha256: "7c012f605ebd0128996f5eb7c6b2630f4ca819e10647929469f3a55f04cb2732", bytes: 24_974_950 })
} else {
    None
};

pub struct Model {
    pub name: &'static str,
    file: &'static str,
    repository: &'static str,
    revision: &'static str,
    sha256: &'static str,
    pub bytes: u64,
}

const SMALL: Model = Model {
    name: "Qwen3.5 2B",
    file: "Qwen3.5-2B-Q4_K_M.gguf",
    repository: "unsloth/Qwen3.5-2B-GGUF",
    revision: "f6d5376be1edb4d416d56da11e5397a961aca8ae",
    sha256: "aaf42c8b7c3cab2bf3d69c355048d4a0ee9973d48f16c731c0520ee914699223",
    bytes: 1_280_835_840,
};
const MIDDLE: Model = Model {
    name: "Qwen3.5 4B",
    file: "Qwen3.5-4B-Q4_K_M.gguf",
    repository: "unsloth/Qwen3.5-4B-GGUF",
    revision: "e87f176479d0855a907a41277aca2f8ee7a09523",
    sha256: "00fe7986ff5f6b463e62455821146049db6f9313603938a70800d1fb69ef11a4",
    bytes: 2_740_937_888,
};

pub fn model(size: Size) -> &'static Model {
    match size {
        Size::Small => &SMALL,
        Size::Middle => &MIDDLE,
    }
}

pub fn is_supported() -> bool {
    BUILD.is_some()
}

/// Where everything large is kept.
pub fn folder(home: &Path) -> PathBuf {
    home.join("models")
}

pub fn is_ready(home: &Path, size: Size) -> bool {
    server(home).is_file() && folder(home).join(model(size).file).is_file()
}

fn engine(home: &Path) -> PathBuf {
    home.join("engine").join(RELEASE)
}
fn server(home: &Path) -> PathBuf {
    engine(home).join(if cfg!(windows) { "llama-server.exe" } else { "llama-server" })
}

/// Downloads what is missing. `on_progress` gets bytes so far and in all.
pub fn prepare(home: &Path, size: Size, on_progress: &mut dyn FnMut(u64, u64) -> bool) -> Result<()> {
    let Some(build) = BUILD else { bail!("There is no local model for this kind of computer yet. Ollama or a service works.") };
    let model = model(size);
    let all = build.bytes + model.bytes;
    if !server(home).is_file() {
        let archive = home.join("engine").join(format!("{RELEASE}-{}", build.name));
        let url = format!("https://github.com/ggml-org/llama.cpp/releases/download/{RELEASE}/llama-{RELEASE}-{}", build.name);
        fetch(&Wanted { url: &url, sha256: build.sha256, bytes: build.bytes }, &archive, &mut |n| on_progress(n, all))?;
        unpack(&archive, &engine(home))?;
        let _ = fs::remove_file(&archive);
    }
    let url = format!("https://huggingface.co/{}/resolve/{}/{}", model.repository, model.revision, model.file);
    let to = folder(home).join(model.file);
    fetch(&Wanted { url: &url, sha256: model.sha256, bytes: model.bytes }, &to, &mut |n| on_progress(build.bytes + n, all))
}

/// The system's own `tar` reads both kinds of archive; on Windows it does since 2018.
fn unpack(archive: &Path, to: &Path) -> Result<()> {
    let beside = to.with_added_extension("new");
    fs::create_dir_all(&beside)?;
    let mut tar = Command::new("tar");
    tar.arg("-xf").arg(archive).arg("-C").arg(&beside);
    let status = quiet(&mut tar).status().context("The system has no tar.")?;
    if !status.success() {
        bail!("The engine couldn't be unpacked.");
    }
    // Some of the archives have a folder around everything.
    let inner = fs::read_dir(&beside)?.flatten().map(|e| e.path()).find(|p| p.is_dir() && p.join("LICENSE").is_file());
    fs::rename(inner.as_ref().unwrap_or(&beside), to)?;
    // Empty by now, or gone.
    let _ = fs::remove_dir(&beside);
    Ok(())
}

/// No console window of its own on Windows.
fn quiet(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(command, 0x0800_0000);
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
}

/// A running model. It ends with this value.
pub struct Local {
    process: Child,
    pub endpoint: Endpoint,
    pub size: Size,
    used: Instant,
}

impl Local {
    pub fn start(home: &Path, size: Size) -> Result<Self> {
        let file = folder(home).join(model(size).file);
        if !is_ready(home, size) {
            bail!("{} isn't downloaded yet.", model(size).name);
        }
        // Taken by asking the system for a free one. Someone else could get it in between; then the server ends at once.
        let port = TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
        // Any page in a browser can reach a port on this computer: only those who know the key are answered.
        let key = secret()?;
        let mut command = Command::new(server(home));
        command.args(["--host", "127.0.0.1", "--port", &port.to_string(), "-c", "8192", "-np", "1", "-ngl", "99"]);
        command.args(["--jinja", "--no-webui", "--reasoning-budget", "0"]).arg("-m").arg(&file).env("LLAMA_API_KEY", &key);
        let process = quiet(&mut command).spawn().context("The local model couldn't be started.")?;
        let endpoint = Endpoint { url: format!("http://127.0.0.1:{port}/v1"), key: Some(key), model: model(size).name.into(), is_local: true };
        let mut local = Self { process, endpoint, size, used: Instant::now() };
        local.wait()?;
        Ok(local)
    }

    fn wait(&mut self) -> Result<()> {
        // The first start on a computer prepares the graphics card's programs, which can take a good while.
        let end = Instant::now() + Duration::from_secs(120);
        while Instant::now() < end {
            if let Some(status) = self.process.try_wait()? {
                bail!("The local model ended while starting ({status}).");
            }
            if chat::models(&self.endpoint.url, self.endpoint.key.as_deref()).is_ok_and(|m| !m.is_empty()) {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(80));
        }
        Err(anyhow!("The local model takes too long to start."))
    }

    /// To be called whenever it's used, so that `is_idle` knows.
    pub fn touch(&mut self) {
        self.used = Instant::now();
    }
    pub fn is_idle(&self, after: Duration) -> bool {
        self.used.elapsed() >= after
    }
    pub fn is_alive(&mut self) -> bool {
        matches!(self.process.try_wait(), Ok(None))
    }
    pub fn id(&self) -> u32 {
        self.process.id()
    }
}

impl Drop for Local {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

/// From the system's own source of randomness.
fn secret() -> Result<String> {
    let mut bytes = [0u8; 24];
    getrandom::fill(&mut bytes).map_err(|e| anyhow!("The system gives no random numbers: {e}"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_differ() {
        let (a, b) = (secret().unwrap(), secret().unwrap());
        assert!(a.len() == 48 && a != b);
    }

    #[test]
    fn nothing_starts_without_its_files() {
        let folder = tempfile::tempdir().unwrap();
        assert!(!is_ready(folder.path(), Size::Small));
        assert!(Local::start(folder.path(), Size::Small).is_err());
    }
}
