//! The lively voice: what it's made of and where that comes from. The model is Supertonic 3 by Supertone, whose licence (OpenRAIL-M)
//! comes along with it; what runs it is Microsoft's ONNX Runtime (MIT).

use crate::{
    download::{Wanted, fetch},
    local::unpack,
};
use anyhow::{Context, Result, bail};
use std::{
    fs,
    path::{Path, PathBuf},
};

const RELEASE: &str = "1.32.0";

struct Runtime {
    archive: &'static str,
    sha256: &'static str,
    bytes: u64,
    /// The library in it. All the rest is for programmers, and on Windows takes half a gigabyte.
    library: &'static str,
}

const RUNTIME: Option<Runtime> = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    Some(Runtime {
        archive: "onnxruntime-osx-arm64-1.32.0.tgz",
        sha256: "8ddca23f532b9d4fbb279ba9b08dab6c0ac94fdc9aec2eb44a1db7049216c043",
        bytes: 38_721_388,
        library: "libonnxruntime.1.32.0.dylib",
    })
} else if cfg!(all(windows, target_arch = "x86_64")) {
    Some(Runtime {
        archive: "onnxruntime-win-x64-1.32.0.zip",
        sha256: "aaa1d04fcf86bd31e84b90bc0cbde80e632bd0720dcc5d8ba05c4fe45c09d127",
        bytes: 96_945_131,
        library: "onnxruntime.dll",
    })
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    Some(Runtime {
        archive: "onnxruntime-linux-x64-1.32.0.tgz",
        sha256: "bb169b7e374731730d2ae406fb39de7be4b315f413a9132efe896261c31bb503",
        bytes: 13_425_244,
        library: "libonnxruntime.so.1.32.0",
    })
} else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
    Some(Runtime {
        archive: "onnxruntime-linux-aarch64-1.32.0.tgz",
        sha256: "81a46251dd90da4122f4b9ceb4433f836fbc79ee1eddffca7c09033af81a1939",
        bytes: 11_167_120,
        library: "libonnxruntime.so.1.32.0",
    })
} else {
    None
};

const MODEL: &str = "https://huggingface.co/Supertone/supertonic-3/resolve/3cadd1ee6394adea1bd021217a0e650ede09a323";

/// Where each file is there, its size and its checksum.
#[rustfmt::skip]
const FILES: &[(&str, u64, &str)] = &[
    ("LICENSE", 15_007, "0d944a9110fed9a9602d60e0423a272903e7bd21ab060490774efc77c2275e9f"),
    ("onnx/tts.json", 8_253, "42078d3aef1cd43ab43021f3c54f47d2d75ceb4e75f627f118890128b06a0d09"),
    ("onnx/unicode_indexer.json", 277_676, "9bf7346e43883a81f8645c81224f786d43c5b57f3641f6e7671a7d6c493cb24f"),
    ("onnx/duration_predictor.onnx", 3_700_147, "c3eb91414d5ff8a7a239b7fe9e34e7e2bf8a8140d8375ffb14718b1c639325db"),
    ("onnx/text_encoder.onnx", 36_416_150, "c7befd5ea8c3119769e8a6c1486c4edc6a3bc8365c67621c881bbb774b9902ff"),
    ("onnx/vocoder.onnx", 101_424_195, "085de76dd8e8d5836d6ca66826601f615939218f90e519f70ee8a36ed2a4c4ba"),
    ("onnx/vector_estimator.onnx", 256_534_781, "883ac868ea0275ef0e991524dc64f16b3c0376efd7c320af6b53f5b780d7c61c"),
    ("voice_styles/F1.json", 292_046, "bbdec6ee00231c2c742ad05483df5334cab3b52fda3ba38e6a07059c4563dbc2"),
    ("voice_styles/F2.json", 292_423, "7c722c6a72707b1a77f035d67f0d1351ba187738e06f7683e8c72b1df3477fc6"),
    ("voice_styles/F3.json", 290_794, "12f6ef2573baa2defa1128069cb59f203e3ab67c92af77b42df8a0e3a2f7c6ab"),
    ("voice_styles/F4.json", 291_808, "c2fa764c1225a76dfc3e2c73e8aa4f70d9ee48793860eb34c295fff01c2e032b"),
    ("voice_styles/F5.json", 291_479, "45966e73316415626cf41a7d1c6f3b4c70dbc1ba2bee5c1978ef0ce33244fc8d"),
    ("voice_styles/M1.json", 291_748, "e35604687f5d23694b8e91593a93eec0e4eca6c0b02bb8ed69139ab2ea6b0a5b"),
    ("voice_styles/M2.json", 292_055, "b76cbf62bac707c710cf0ae5aba5e31eea1a6339a9734bfae33ab98499534a50"),
    ("voice_styles/M3.json", 290_198, "ea1ac35ccb91b0d7ecad533a2fbd0eec10c91513d8951e3b25fbba99954e159b"),
    ("voice_styles/M4.json", 291_522, "ca8eefad4fcd989c9379032ff3e50738adc547eeb5e221b82593a6d7b3bac303"),
    ("voice_styles/M5.json", 291_469, "dd22b92740314321f8ae11c5e87f8dd60d060f15dd3a632b5adf77f471f77af2"),
];

/// All there is to download. `None`: this kind of computer can't have it.
pub fn bytes() -> Option<u64> {
    Some(RUNTIME?.bytes + FILES.iter().map(|(_, bytes, _)| bytes).sum::<u64>())
}

fn engine(home: &Path) -> PathBuf {
    home.join(format!("engine/onnx-{RELEASE}"))
}

fn folder(home: &Path) -> PathBuf {
    home.join("models/supertonic-3")
}

/// The library that runs it, and the folder with the model. `None` until all of it is there.
pub fn files(home: &Path) -> Option<(PathBuf, PathBuf)> {
    let (library, model) = (engine(home).join(RUNTIME?.library), folder(home));
    let is_ready = library.is_file() && FILES.iter().all(|(name, ..)| model.join(last(name)).is_file());
    is_ready.then_some((library, model))
}

pub fn prepare(home: &Path, on_progress: &mut dyn FnMut(u64, u64) -> bool) -> Result<()> {
    let (Some(runtime), Some(all)) = (RUNTIME, bytes()) else { bail!("There is no lively voice for this kind of computer yet.") };
    let engine = engine(home);
    if !engine.join(runtime.library).is_file() {
        let archive = home.join("engine").join(runtime.archive);
        let url = format!("https://github.com/microsoft/onnxruntime/releases/download/v{RELEASE}/{}", runtime.archive);
        let wanted = Wanted { url: &url, sha256: runtime.sha256, bytes: runtime.bytes };
        fetch(&wanted, &archive, &mut |n| on_progress(n, all))?;
        let whole = engine.with_added_extension("whole");
        unpack(&archive, &whole)?;
        fs::create_dir_all(&engine)?;
        for name in ["LICENSE", "ThirdPartyNotices.txt", &format!("lib/{}", runtime.library)] {
            fs::rename(whole.join(name), engine.join(last(name))).with_context(|| name.to_string())?;
        }
        let _ = fs::remove_dir_all(&whole);
        let _ = fs::remove_file(&archive);
    }
    let mut before = runtime.bytes;
    for (name, bytes, sha256) in FILES {
        let wanted = Wanted { url: &format!("{MODEL}/{name}"), sha256, bytes: *bytes };
        fetch(&wanted, &folder(home).join(last(name)), &mut |n| on_progress(before + n, all))?;
        before += bytes;
    }
    Ok(())
}

fn last(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_ready_only_when_all_of_it_is_there() {
        let home = tempfile::tempdir().unwrap();
        let Some(runtime) = RUNTIME else { return };
        assert_eq!(files(home.path()), None);
        fs::create_dir_all(engine(home.path())).unwrap();
        fs::create_dir_all(folder(home.path())).unwrap();
        fs::write(engine(home.path()).join(runtime.library), "").unwrap();
        for (name, ..) in &FILES[1..] {
            fs::write(folder(home.path()).join(last(name)), "").unwrap();
        }
        // Its licence belongs to it.
        assert_eq!(files(home.path()), None);
        fs::write(folder(home.path()).join("LICENSE"), "").unwrap();
        assert!(files(home.path()).is_some_and(|(library, model)| library.is_file() && model.is_dir()));
    }
}
