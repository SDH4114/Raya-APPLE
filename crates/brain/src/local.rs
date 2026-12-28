//! A model on this computer: llama.cpp's own server or MLX's, in a process of its own that ends when it has had nothing to do.

use crate::{
    chat::Endpoint,
    download::{Wanted, fetch},
    kept::Kept,
    mlx,
    own::{self, Files},
};
use anyhow::{Context, Result, anyhow, bail};
use raya_core::budget::Size;
use serde_json::Value;
use std::{
    fs,
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};

/// The release of llama.cpp that was tried with these models.
const RELEASE: &str = "b13747";

#[derive(Clone, Copy)]
struct Build {
    name: &'static str,
    sha256: &'static str,
    bytes: u64,
}

/// The build for this computer; `None` where llama.cpp offers none that was tried.
const BUILD: Option<Build> = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    Some(Build {
        name: "bin-macos-arm64.tar.gz",
        sha256: "87464f483e936986ea70a4b7c195ee1ef73f6a9afefcd998168e7682752dadd9",
        bytes: 17_927_314,
    })
} else if cfg!(all(windows, target_arch = "x86_64")) {
    Some(Build {
        name: "bin-win-vulkan-x64.zip",
        sha256: "d59fc922d5e0a133ea489d1167b1887c5b1e890160aa5a9b499b4d7e013b6b62",
        bytes: 31_199_959,
    })
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    Some(Build {
        name: "bin-ubuntu-vulkan-x64.tar.gz",
        sha256: "6c1b57d0f7f0d9fa9c3be81b80c06b9571f9cfb05150d352b30f387ca20ff36f",
        bytes: 29_543_028,
    })
} else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
    Some(Build {
        name: "bin-ubuntu-vulkan-arm64.tar.gz",
        sha256: "7c012f605ebd0128996f5eb7c6b2630f4ca819e10647929469f3a55f04cb2732",
        bytes: 24_974_950,
    })
} else {
    None
};

pub struct Model {
    pub name: &'static str,
    file: Remote,
    /// What it sees with. Without it, it only reads.
    eyes: Option<Remote>,
}

struct Remote {
    name: &'static str,
    repository: &'static str,
    revision: &'static str,
    sha256: &'static str,
    bytes: u64,
}

impl Remote {
    fn fetch(&self, home: &Path, on_progress: &mut dyn FnMut(u64) -> bool) -> Result<()> {
        let url = format!("https://huggingface.co/{}/resolve/{}/{}", self.repository, self.revision, self.name);
        fetch(&Wanted { url: &url, sha256: self.sha256, bytes: self.bytes }, &folder(home).join(self.name), on_progress)
    }
}

impl Model {
    pub fn bytes(&self) -> u64 {
        self.file.bytes + self.eyes.as_ref().map_or(0, |e| e.bytes)
    }
}

const SMALL: Model = Model {
    name: "Qwen3.5 2B",
    file: Remote {
        name: "Qwen3.5-2B-Q4_K_M.gguf",
        repository: "unsloth/Qwen3.5-2B-GGUF",
        revision: "f6d5376be1edb4d416d56da11e5397a961aca8ae",
        sha256: "aaf42c8b7c3cab2bf3d69c355048d4a0ee9973d48f16c731c0520ee914699223",
        bytes: 1_280_835_840,
    },
    eyes: None,
};
const MIDDLE: Model = Model {
    name: "Qwen3.5 4B",
    file: Remote {
        name: "Qwen3.5-4B-Q4_K_M.gguf",
        repository: "unsloth/Qwen3.5-4B-GGUF",
        revision: "e87f176479d0855a907a41277aca2f8ee7a09523",
        sha256: "00fe7986ff5f6b463e62455821146049db6f9313603938a70800d1fb69ef11a4",
        bytes: 2_740_937_888,
    },
    eyes: Some(Remote {
        name: "mmproj-Qwen3.5-4B-Q8_0.gguf",
        repository: "ggml-org/Qwen3.5-4B-GGUF",
        revision: "8d43d974efc48399cb58957ad49c8b26bf5a109c",
        sha256: "5a5ba634d46f9888599963bfc52194eadf099e1efdbee46d71957d911cf62654",
        bytes: 366_894_560,
    }),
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

/// Which model: one of those Raya knows, or one the user brought along (`own`).
#[derive(Clone, Debug, PartialEq)]
pub enum Which {
    Known(Size),
    Own(String),
}

impl Which {
    pub fn name(&self) -> &str {
        match self {
            Self::Known(size) => model(*size).name,
            // The end of a path or of an address says most.
            Self::Own(name) => name.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or(name),
        }
    }

    fn files(&self, home: &Path) -> Option<Files> {
        match self {
            Self::Known(size) => {
                let place = |remote: &Remote| Some(folder(home).join(remote.name)).filter(|p| p.is_file());
                let model = model(*size);
                Some(Files::Gguf { model: place(&model.file)?, eyes: model.eyes.as_ref().and_then(place) })
            }
            Self::Own(name) => own::find(&folder(home), name),
        }
    }
}

/// Whether it can be started: `eyes` may still be missing.
pub fn is_ready(home: &Path, which: &Which) -> bool {
    which.files(home).is_some_and(|files| match files {
        Files::Gguf { .. } => server(home).is_file(),
        Files::Mlx(_) => mlx::is_ready(home),
    })
}
/// Whether it understands pictures.
pub fn has_eyes(home: &Path, which: &Which) -> bool {
    matches!(which.files(home), Some(Files::Gguf { eyes: Some(_), .. } | Files::Mlx(_)))
}
/// Gigabytes it takes while it runs, with room for the conversation.
pub fn needs(home: &Path, which: &Which) -> f64 {
    let size = |path: &Path| path.metadata().map_or(0, |m| m.len());
    let bytes = match (which, which.files(home)) {
        (Which::Known(size), _) => return size.needs(),
        (_, Some(Files::Gguf { model, eyes })) => size(&model) + eyes.map_or(0, |e| size(&e)),
        (_, Some(Files::Mlx(folder))) => fs::read_dir(folder).into_iter().flatten().flatten().map(|e| size(&e.path())).sum(),
        (_, None) => 0,
    };
    bytes as f64 / (1u64 << 30) as f64 * 1.2 + 0.5
}

fn engine(home: &Path) -> PathBuf {
    home.join("engine").join(RELEASE)
}
fn server(home: &Path) -> PathBuf {
    engine(home).join(if cfg!(windows) { "llama-server.exe" } else { "llama-server" })
}

const UNFIT: &str = "The program that runs models doesn't start on this system. On Linux it needs Ubuntu 24.04, Debian 13, Fedora 40 or newer, on Windows the Visual C++ runtime. A service works in any case.";

/// Downloads what is missing. `on_progress` gets bytes so far and in all.
pub fn prepare(home: &Path, which: &Which, on_progress: &mut dyn FnMut(u64, u64) -> bool) -> Result<()> {
    let size = match which {
        Which::Known(size) => *size,
        Which::Own(name) => {
            // The model first: only then it's known which program it needs.
            return match own::prepare(&folder(home), name, on_progress)? {
                Files::Gguf { .. } => prepare_engine(home, &mut |n| on_progress(n, BUILD.map_or(0, |b| b.bytes))),
                Files::Mlx(_) => mlx::prepare(home, &mut |n| on_progress(n, mlx::BYTES)),
            };
        }
    };
    let (model, engine) = (model(size), BUILD.map_or(0, |b| b.bytes));
    let all = engine + model.bytes();
    prepare_engine(home, &mut |n| on_progress(n, all))?;
    model.file.fetch(home, &mut |n| on_progress(engine + n, all))?;
    match &model.eyes {
        Some(eyes) => eyes.fetch(home, &mut |n| on_progress(engine + model.file.bytes + n, all)),
        None => Ok(()),
    }
}

fn prepare_engine(home: &Path, on_progress: &mut dyn FnMut(u64) -> bool) -> Result<()> {
    let Some(build) = BUILD else { bail!("There is no local model for this kind of computer yet. Ollama or a service works.") };
    if !server(home).is_file() {
        let archive = home.join("engine").join(format!("{RELEASE}-{}", build.name));
        let url = format!("https://github.com/ggml-org/llama.cpp/releases/download/{RELEASE}/llama-{RELEASE}-{}", build.name);
        fetch(&Wanted { url: &url, sha256: build.sha256, bytes: build.bytes }, &archive, on_progress)?;
        unpack(&archive, &engine(home))?;
        let _ = fs::remove_file(&archive);
    }
    // Better to know before the gigabytes.
    if !quiet(Command::new(server(home)).arg("--version")).status().is_ok_and(|s| s.success()) {
        bail!(UNFIT);
    }
    Ok(())
}

/// The system's own `tar` reads both kinds of archive; on Windows it does since 2018.
pub(crate) fn unpack(archive: &Path, to: &Path) -> Result<()> {
    let beside = to.with_added_extension("new");
    fs::create_dir_all(&beside)?;
    let mut tar = Command::new("tar");
    tar.arg("-xf").arg(archive).arg("-C").arg(&beside);
    let status = quiet(&mut tar).status().context("The system has no tar.")?;
    if !status.success() {
        bail!("The engine couldn't be unpacked.");
    }
    // Some of the archives have a folder around everything.
    let all: Vec<PathBuf> = fs::read_dir(&beside)?.flatten().map(|e| e.path()).collect();
    let inner = Some(&all).filter(|a| a.len() == 1).and_then(|a| a.first()).filter(|p| p.is_dir());
    fs::rename(inner.unwrap_or(&beside), to)?;
    // Empty by now, or gone.
    let _ = fs::remove_dir(&beside);
    Ok(())
}

/// No console window of its own on Windows.
pub(crate) fn quiet(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(command, 0x0800_0000);
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
}

/// Left to itself it keeps up to 8 GB of earlier conversations in memory.
const FRUGAL: [&str; 4] = ["--cache-ram", "256", "--ctx-checkpoints", "2"];

/// A running model. It ends with this value.
pub struct Local {
    process: Kept,
    pub endpoint: Endpoint,
    pub which: Which,
    used: Instant,
}

impl Local {
    pub fn start(home: &Path, which: &Which) -> Result<Self> {
        let Some(files) = which.files(home).filter(|_| is_ready(home, which)) else { bail!("{} isn't downloaded yet.", which.name()) };
        let mut local = Self::launch(home, which, &files, true)?;
        if let Some(status) = local.wait()? {
            // A broken graphics driver takes the whole program down with it. The processor alone is slower, but works.
            let again = if matches!(files, Files::Gguf { .. }) { Some(Self::launch(home, which, &files, false)?) } else { None };
            let ended = match again {
                Some(again) => {
                    local = again;
                    local.wait()?
                }
                None => Some(status),
            };
            if let Some(status) = ended {
                bail!("The local model ended while starting ({status}).");
            }
        }
        Ok(local)
    }

    fn launch(home: &Path, which: &Which, files: &Files, with_card: bool) -> Result<Self> {
        // Taken by asking the system for a free one. Someone else could get it in between; then the server ends at once.
        let port = TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
        // Any page in a browser can reach a port on this computer: only those who know the key are answered.
        let key = secret()?;
        let (mut command, name, sees) = match files {
            Files::Gguf { model, eyes } => {
                let mut command = Command::new(server(home));
                command.args(["--host", "127.0.0.1", "--port", &port.to_string(), "-c", "8192", "-np", "1"]);
                command.args(if with_card { ["-ngl", "99"] } else { ["--device", "none"] });
                command.args(["--jinja", "--no-webui", "--reasoning-budget", "0"]).args(FRUGAL).arg("-m").arg(model);
                if let Some(eyes) = eyes {
                    command.arg("--mmproj").arg(eyes);
                }
                command.env("LLAMA_API_KEY", &key);
                (command, which.name().to_string(), eyes.is_some())
            }
            Files::Mlx(folder) => {
                let mut command = mlx::command(home, folder, port);
                command.env("MLX_VLM_SERVER_API_KEY", &key);
                // It goes by the path: under another name it would look for another model.
                (command, folder.to_string_lossy().into_owned(), true)
            }
        };
        let process = Kept::spawn(&mut command).context("The local model couldn't be started.")?;
        let endpoint = Endpoint {
            url: format!("http://127.0.0.1:{port}/v1"),
            key: Some(key),
            model: name,
            is_local: true,
            sees,
            is_small: is_small(which, files),
        };
        Ok(Self { process, endpoint, which: which.clone(), used: Instant::now() })
    }

    /// Until it answers. If it ends instead, how it did.
    fn wait(&mut self) -> Result<Option<ExitStatus>> {
        // The first start on a computer prepares the graphics card's programs, which can take a good while.
        let end = Instant::now() + Duration::from_secs(120);
        while Instant::now() < end {
            if let Some(status) = self.process.try_wait()? {
                return Ok(Some(status));
            }
            if self.is_up()? {
                return Ok(None);
            }
            thread::sleep(Duration::from_millis(80));
        }
        Err(anyhow!("The local model takes too long to start."))
    }

    /// Both servers have such an address. MLX's answers there while it's still loading, and says so.
    fn is_up(&self) -> Result<bool> {
        let config = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(5))).build();
        let request = ureq::Agent::from(config).get(self.endpoint.url.replace("/v1", "/health"));
        let request = request.header("Authorization", format!("Bearer {}", self.endpoint.key.as_deref().unwrap_or_default()));
        let Ok(mut response) = request.call() else { return Ok(false) };
        let health: Value = response.body_mut().read_json().unwrap_or_default();
        if health["preload_failures"].as_array().is_some_and(|f| !f.is_empty()) {
            bail!("MLX can't run this model.");
        }
        Ok(health["preload_in_progress"] != true && health["model_ready"] != false)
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
}

/// Below three and a half billion parameters. Makers put the number into the name: "Qwen3.5-2B", "Bonsai-2-27B", "gemma-4-E2B".
fn is_small(which: &Which, files: &Files) -> bool {
    let (Files::Gguf { model: path, .. } | Files::Mlx(path)) = files;
    if let Which::Known(size) = which {
        return *size == Size::Small;
    }
    let path = path.to_string_lossy();
    let mut billions = path.split(|c: char| !c.is_ascii_alphanumeric() && c != '.').filter_map(|part| {
        let part = part.strip_prefix(['E', 'e']).unwrap_or(part);
        part.strip_suffix(['B', 'b'])?.parse::<f64>().ok()
    });
    billions.next_back().is_some_and(|b| b < 3.5)
}

/// Forty-eight letters nobody can guess.
pub fn secret() -> Result<String> {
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
        for which in [Which::Known(Size::Small), Which::Own("maker/model".into()), Which::Own("/no/such.gguf".into())] {
            assert!(!is_ready(folder.path(), &which) && Local::start(folder.path(), &which).is_err());
        }
    }

    #[test]
    fn models_the_user_brings_along() {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join("My-Model-Q4.gguf");
        std::fs::write(&file, vec![0; 1 << 20]).unwrap();
        let which = Which::Own(file.to_string_lossy().into());
        assert_eq!(which.name(), "My-Model-Q4.gguf");
        assert!(!is_ready(home.path(), &which) && !has_eyes(home.path(), &which), "there's no engine");
        assert!((0.5..0.51).contains(&needs(home.path(), &which)));
        std::fs::create_dir_all(engine(home.path())).unwrap();
        std::fs::write(server(home.path()), "").unwrap();
        std::fs::write(home.path().join("mmproj.gguf"), "").unwrap();
        assert!(is_ready(home.path(), &which) && has_eyes(home.path(), &which));
    }

    #[test]
    fn small_by_name() {
        let small = |path: &str| is_small(&Which::Own(path.into()), &Files::Mlx(path.into()));
        for name in ["/m/models--prism-ml--Ternary-Bonsai-2-2B-mlx-2bit/snapshots/1c6cbae", "Qwen3.5-0.8B-Q8_0.gguf", "gemma-4-E2B-it.gguf"]
        {
            assert!(small(name), "{name}");
        }
        for name in [
            "/m/models--x--Ternary-Bonsai-2-27B-mlx-2bit/snapshots/1c6cbae21f8c38830ce337972b46fdae7b18eaab",
            "Qwen3.5-4B-Q4_K_M.gguf",
            "/m/my-model.gguf",
            "Mixtral-8x7B",
        ] {
            assert!(!small(name), "{name}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_broken_graphics_card_is_left_out_the_second_time() {
        use std::os::unix::fs::PermissionsExt;
        let home = tempfile::tempdir().unwrap();
        let (program, file) = (server(home.path()), folder(home.path()).join(model(Size::Small).file.name));
        for path in [&program, &file] {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        }
        std::fs::write(&file, "").unwrap();
        std::fs::write(&program, "#!/bin/sh\necho \"$@\" >> \"$0.log\"\nexit 3\n").unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();

        assert!(Local::start(home.path(), &Which::Known(Size::Small)).is_err());
        let starts = std::fs::read_to_string(program.with_extension("log")).unwrap();
        let without_card: Vec<bool> = starts.lines().map(|l| l.contains("--device none")).collect();
        assert_eq!(without_card, [false, true]);
    }
}
