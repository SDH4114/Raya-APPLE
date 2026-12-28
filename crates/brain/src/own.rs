//! Models the user brings along: a GGUF file or an MLX folder on this computer, or either of them from Hugging Face.

use crate::download::{Wanted, fetch};
use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;
use serde_json::Value;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

/// What a model is made of, once it's here.
#[derive(Clone, Debug, PartialEq)]
pub enum Files {
    /// For llama.cpp. `eyes` is the second file with which it understands pictures.
    Gguf { model: PathBuf, eyes: Option<PathBuf> },
    /// For Apple's MLX: a whole folder.
    Mlx(PathBuf),
}

/// MLX is made for Apple's own processors.
pub const HAS_MLX: bool = cfg!(all(target_os = "macos", target_arch = "aarch64"));

/// Something on Hugging Face: whose, which, and which of its files, if that was said.
#[derive(Clone, Debug, PartialEq)]
struct Source {
    repository: String,
    /// "Q8_0", or the name of a file.
    kind: String,
}

impl Source {
    /// From `maker/model`, `maker/model:Q8_0`, or an address copied from the browser.
    fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let text = match text.strip_prefix("https://") {
            Some(address) => address.strip_prefix("huggingface.co/").or_else(|| address.strip_prefix("hf.co/"))?,
            None => text,
        };
        let (path, kind) = text.split_once(':').unwrap_or((text, ""));
        let parts: Vec<&str> = path.trim_end_matches('/').split('/').collect();
        let is_name = |n: &str| {
            !n.is_empty() && !n.starts_with('.') && n.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) && !n.contains("..")
        };
        let (maker, model, rest) = match parts[..] {
            [maker, model, ref rest @ ..] => (maker, model, rest),
            _ => return None,
        };
        // …/blob/main/model-Q8_0.gguf
        let file = rest.last().filter(|f| rest.len() >= 3 && f.ends_with(".gguf")).copied();
        (is_name(maker) && is_name(model)).then(|| Self { repository: format!("{maker}/{model}"), kind: file.unwrap_or(kind).into() })
    }

    fn folder(&self, models: &Path) -> PathBuf {
        // Two kinds of the same model may both be wanted.
        let kind = if self.kind.is_empty() { String::new() } else { format!("--{}", self.kind.trim_end_matches(".gguf")) };
        models.join(format!("{}{kind}", self.repository.replace('/', "--")))
    }
}

/// The model of this name, if all of it is here.
pub fn find(models: &Path, name: &str) -> Option<Files> {
    let own = match name.strip_prefix("~/") {
        Some(rest) => std::env::home_dir()?.join(rest),
        None => PathBuf::from(name),
    };
    if own.is_absolute() {
        return in_place(&own);
    }
    let folder = Source::parse(name)?.folder(models);
    // Written when the last file has come.
    folder.join(DONE).is_file().then(|| in_place(&folder))?
}

const DONE: &str = ".complete";
const BROKEN: &str = "This file isn't a GGUF model.";

fn in_place(path: &Path) -> Option<Files> {
    let is_gguf = |p: &Path| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("gguf"));
    let is_eyes = |p: &Path| p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().contains("mmproj"));
    let folder = if path.is_dir() { path } else { path.parent()? };
    let mut all: Vec<PathBuf> = fs::read_dir(folder).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
    all.sort();
    let (eyes, models): (Vec<&PathBuf>, Vec<&PathBuf>) = all.iter().filter(|p| is_gguf(p)).partition(|p| is_eyes(p));
    let with_eyes = |model: &Path| {
        // Next to other models only those that carry its name are surely its own: "Qwen3.5-4B-Q4_K_M" and "mmproj-Qwen3.5-4B-F16".
        let name = |p: &Path| p.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
        let own = name(model).rsplit_once(['-', '.']).map_or_else(|| name(model), |(own, _)| own.into());
        let eyes = eyes.iter().find(|e| models.len() < 2 || name(e).contains(&own)).map(|e| e.to_path_buf());
        Files::Gguf { model: model.into(), eyes }
    };
    if path.is_file() {
        return is_gguf(path).then(|| with_eyes(path));
    }
    if let Some(model) = models.first() {
        return Some(with_eyes(model));
    }
    let has = |end: &str| all.iter().any(|p| p.to_string_lossy().ends_with(end));
    (HAS_MLX && has("config.json") && has(".safetensors")).then(|| Files::Mlx(path.into()))
}

#[derive(Clone, Debug, PartialEq)]
struct Remote {
    name: String,
    bytes: u64,
    /// Only large files have one.
    sha256: String,
}

/// Which of a repository's files make up the model.
fn choose(all: &[Remote], kind: &str) -> Result<Vec<Remote>> {
    let lower = |r: &Remote| r.name.to_lowercase();
    // Files in folders, and programs, are never needed.
    let plain: Vec<&Remote> = all.iter().filter(|r| !r.name.contains(['/', '\\']) && !r.name.starts_with('.')).collect();
    let (eyes, models): (Vec<&Remote>, Vec<&Remote>) =
        plain.iter().copied().filter(|r| lower(r).ends_with(".gguf")).partition(|r| lower(r).contains("mmproj"));
    if !models.is_empty() {
        let wanted = kind.to_lowercase();
        let named = |end: &str| models.iter().find(|r| lower(r).trim_end_matches(".gguf").ends_with(end)).copied();
        let model = if wanted.is_empty() {
            // Good and small first. Whatever the rest is called, the smallest of it is the most likely to fit.
            let best = ["q4_k_m", "q4_k_s", "iq4_xs", "q4_0", "q5_k_m", "q6_k", "q8_0"].iter().find_map(|k| named(k));
            best.or_else(|| models.iter().min_by_key(|r| r.bytes).copied())
        } else {
            named(wanted.trim_end_matches(".gguf"))
        };
        let model = model.with_context(|| format!("There is no “{kind}” in it."))?;
        if model.name.contains("-of-0") {
            bail!("This model comes in several pieces, which Raya can't put together.");
        }
        let eyes = ["q8_0", "f16", "bf16"].iter().find_map(|k| eyes.iter().find(|r| lower(r).contains(k))).or(eyes.first());
        return Ok(std::iter::once(model).chain(eyes.copied()).cloned().collect());
    }
    if !HAS_MLX {
        bail!("There is no GGUF file in it, and MLX runs only on Macs with Apple's processor.");
    }
    let is_part = |r: &&Remote| [".safetensors", ".json", ".jinja", ".model", ".txt"].iter().any(|e| r.name.ends_with(e));
    let parts: Vec<Remote> = plain.into_iter().filter(is_part).cloned().collect();
    if !parts.iter().any(|r| r.name.ends_with(".safetensors")) || !parts.iter().any(|r| r.name == "config.json") {
        bail!("There is no model in it that Raya can run: GGUF or MLX.");
    }
    Ok(parts)
}

/// The names of all that were downloaded from Hugging Face.
pub fn downloaded(models: &Path) -> Vec<String> {
    let folders = fs::read_dir(models).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.join(DONE).is_file());
    let name = |folder: PathBuf| {
        let name = folder.file_name()?.to_str()?.to_string();
        let (maker, rest) = name.split_once("--")?;
        let name = rest.split_once("--").map_or(format!("{maker}/{rest}"), |(model, kind)| format!("{maker}/{model}:{kind}"));
        // Whatever has more of these signs in its name than Raya puts there would lead somewhere else.
        (Source::parse(&name)?.folder(models) == folder).then_some(name)
    };
    let mut all: Vec<String> = folders.filter_map(name).collect();
    all.sort();
    all
}

/// A model on Hugging Face, for the user to choose.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Offer {
    pub name: String,
    pub bytes: u64,
    /// How often it was downloaded in the last month.
    pub downloads: u64,
}

/// How many are looked at. For each one its files have to be asked for.
const MOST: usize = 10;

/// What Hugging Face has under these words, the most used first. For a name or an address it's this one model.
pub fn search(words: &str) -> Result<Vec<Offer>> {
    let words = words.trim();
    if let Some(source) = Source::parse(words) {
        let (_, all) = list(&source.repository)?;
        let bytes = choose(&all, &source.kind)?.iter().map(|f| f.bytes).sum();
        let kind = if source.kind.is_empty() { String::new() } else { format!(":{}", source.kind) };
        return Ok(vec![Offer { name: source.repository + &kind, bytes, downloads: 0 }]);
    }
    let kind = if HAS_MLX && words.to_lowercase().contains("mlx") { "mlx" } else { "gguf" };
    let request = agent().get("https://huggingface.co/api/models").query("search", words).query("filter", kind);
    let mut response = request.query("sort", "downloads").query("direction", "-1").query("limit", "30").call()?;
    if response.status() != 200 {
        bail!("Hugging Face doesn't answer ({}).", response.status().as_u16());
    }
    let found = named(&response.body_mut().read_json()?);
    let offer = |(name, downloads): &(String, u64)| {
        let bytes = choose(&list(name).ok()?.1, "").ok()?.iter().map(|f| f.bytes).sum();
        Some(Offer { name: name.clone(), bytes, downloads: *downloads })
    };
    // Those that Raya can't run are left out.
    Ok(thread::scope(|scope| {
        let all: Vec<_> = found.iter().map(|one| scope.spawn(move || offer(one))).collect();
        all.into_iter().filter_map(|one| one.join().ok().flatten()).collect()
    }))
}

/// Of all that was found, those that talk: names, and how often they were downloaded.
fn named(found: &Value) -> Vec<(String, u64)> {
    let talks =
        |m: &&Value| m["pipeline_tag"].as_str().is_none_or(|k| ["text-generation", "image-text-to-text", "any-to-any"].contains(&k));
    let is_open = |m: &&Value| !matches!(&m["gated"], Value::Bool(true) | Value::String(_));
    let all = found.as_array().into_iter().flatten().filter(talks).filter(is_open);
    all.filter_map(|m| Some((m["id"].as_str()?.to_string(), m["downloads"].as_u64().unwrap_or(0)))).take(MOST).collect()
}

/// Downloads a model from Hugging Face, unless it's on this computer already.
pub fn prepare(models: &Path, name: &str, on_progress: &mut dyn FnMut(u64, u64) -> bool) -> Result<Files> {
    if let Some(files) = find(models, name) {
        // What a server or a browser left half done has the right name, too.
        if let Files::Gguf { model, .. } = &files {
            let mut start = [0; 4];
            let is_whole = fs::File::open(model)?.read_exact(&mut start).is_ok() && &start == b"GGUF";
            ensure!(is_whole, BROKEN);
        }
        return Ok(files);
    }
    let source =
        Source::parse(name).context("There is no such model: a file or folder on this computer, or maker/model from Hugging Face.")?;
    let (revision, all) = list(&source.repository)?;
    let wanted = choose(&all, &source.kind)?;
    let (folder, bytes) = (source.folder(models), wanted.iter().map(|w| w.bytes).sum());
    let mut before = 0;
    for file in &wanted {
        let url = format!("https://huggingface.co/{}/resolve/{revision}/{}", source.repository, file.name);
        let wanted = Wanted { url: &url, sha256: &file.sha256, bytes: file.bytes };
        fetch(&wanted, &folder.join(&file.name), &mut |n| on_progress(before + n, bytes))?;
        before += file.bytes;
    }
    fs::write(folder.join(DONE), "")?;
    find(models, name).context("The download isn't a model.")
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().http_status_as_error(false).timeout_global(Some(Duration::from_secs(20))).build().into()
}

/// What is in a repository right now, and the name of this very state.
fn list(repository: &str) -> Result<(String, Vec<Remote>)> {
    let mut response = agent().get(format!("https://huggingface.co/api/models/{repository}?blobs=true")).call()?;
    match response.status().as_u16() {
        200 => (),
        401 | 403 | 404 => bail!("Hugging Face has no model of this name, or gives it only to those who signed in."),
        status => bail!("Hugging Face doesn't answer ({status})."),
    }
    let about: Value = response.body_mut().read_json()?;
    let revision =
        about["sha"].as_str().filter(|s| s.chars().all(|c| c.is_ascii_hexdigit())).context("Hugging Face sent something unreadable.")?;
    Ok((revision.into(), remotes(&about)))
}

fn remotes(about: &Value) -> Vec<Remote> {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let files = about["siblings"].as_array().into_iter().flatten();
    files
        .map(|f| Remote { name: text(&f["rfilename"]), bytes: f["size"].as_u64().unwrap_or(0), sha256: text(&f["lfs"]["sha256"]) })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn source(text: &str) -> Option<(String, String)> {
        Source::parse(text).map(|s| (s.repository, s.kind))
    }
    fn remote(name: &str, bytes: u64) -> Remote {
        Remote { name: name.into(), bytes, sha256: String::new() }
    }
    fn chosen(names: &[&str], kind: &str) -> Vec<String> {
        let all: Vec<Remote> = names.iter().enumerate().map(|(n, name)| remote(name, 100 - n as u64)).collect();
        choose(&all, kind).map(|f| f.into_iter().map(|r| r.name).collect()).unwrap_or_default()
    }

    #[test]
    fn names_as_people_paste_them() {
        let is = |a: &str, b: &str| Some((a.to_string(), b.to_string()));
        assert_eq!(source("unsloth/Qwen3.5-4B-GGUF"), is("unsloth/Qwen3.5-4B-GGUF", ""));
        assert_eq!(source(" unsloth/Qwen3.5-4B-GGUF:Q8_0 "), is("unsloth/Qwen3.5-4B-GGUF", "Q8_0"));
        assert_eq!(source("https://huggingface.co/mlx-community/Qwen3.5-4B-MLX-4bit/"), is("mlx-community/Qwen3.5-4B-MLX-4bit", ""));
        assert_eq!(source("https://huggingface.co/a/b/tree/main"), is("a/b", ""));
        assert_eq!(source("https://huggingface.co/a/b/blob/main/b-Q6_K.gguf"), is("a/b", "b-Q6_K.gguf"));
        for bad in ["", "qwen", "a/..", "../b", "a/b c", "https://evil.example/a/b?x=1"] {
            assert_eq!(source(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_right_files_of_many() {
        let gguf =
            ["README.md", "m-BF16.gguf", "m-Q4_K_M.gguf", "m-Q8_0.gguf", "mmproj-F16.gguf", "mmproj-m-Q8_0.gguf", "old/m-Q4_K_M.gguf"];
        assert_eq!(chosen(&gguf, ""), ["m-Q4_K_M.gguf", "mmproj-m-Q8_0.gguf"]);
        assert_eq!(chosen(&gguf, "Q8_0"), ["m-Q8_0.gguf", "mmproj-m-Q8_0.gguf"]);
        assert_eq!(chosen(&gguf, "m-BF16.gguf")[0], "m-BF16.gguf");
        assert!(chosen(&gguf, "Q2_K").is_empty() && chosen(&["m-Q4_K_M-00001-of-00003.gguf"], "").is_empty());
        let mlx = ["config.json", "model.safetensors", "tokenizer.json", "chat_template.jinja", "README.md", "run.py", "weights.bin"];
        assert_eq!(chosen(&mlx, "").len(), if HAS_MLX { 4 } else { 0 });
        assert!(chosen(&["config.json", "pytorch_model.bin"], "").is_empty());
    }

    /// With another model's eyes the program ends at the start.
    #[test]
    fn eyes_go_with_their_own_model() {
        let folder = tempfile::tempdir().unwrap();
        let eyes_of = |name: &str| match find(folder.path(), folder.path().join(name).to_str().unwrap()) {
            Some(Files::Gguf { eyes, .. }) => eyes.map(|e| e.file_name().unwrap().to_string_lossy().into_owned()),
            _ => panic!("{name} isn't found"),
        };
        let add = |name: &str| fs::write(folder.path().join(name), "").unwrap();
        add("Qwen3.5-4B-Q4_K_M.gguf");
        add("mmproj-F16.gguf");
        assert_eq!(eyes_of("Qwen3.5-4B-Q4_K_M.gguf").as_deref(), Some("mmproj-F16.gguf"));
        // With more than one model in the folder only the name tells.
        add("Qwen3.5-2B-Q4_K_M.gguf");
        add("gemma-4-it.Q8_0.gguf");
        add("mmproj-Qwen3.5-4B-Q8_0.gguf");
        add("gemma-4-it.mmproj-f16.gguf");
        assert_eq!(eyes_of("Qwen3.5-4B-Q4_K_M.gguf").as_deref(), Some("mmproj-Qwen3.5-4B-Q8_0.gguf"));
        assert_eq!(eyes_of("gemma-4-it.Q8_0.gguf").as_deref(), Some("gemma-4-it.mmproj-f16.gguf"));
        assert_eq!(eyes_of("Qwen3.5-2B-Q4_K_M.gguf"), None);
    }

    /// Found out before anything else is downloaded for it.
    #[test]
    fn a_broken_file_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("m.gguf");
        let take = |inside: &[u8]| {
            fs::write(&file, inside).unwrap();
            prepare(folder.path(), file.to_str().unwrap(), &mut |_, _| true)
        };
        assert!(take(b"GGUF\x03\0\0\0").is_ok());
        for broken in [&b""[..], b"GG", b"<!DOCTYPE html>"] {
            assert_eq!(take(broken).unwrap_err().to_string(), BROKEN);
        }
    }

    #[test]
    fn what_is_there_already() {
        let folder = tempfile::tempdir().unwrap();
        let (models, own) = (folder.path().join("models"), folder.path().join("own"));
        fs::create_dir_all(&own).unwrap();
        let file = own.join("m.gguf");
        fs::write(&file, "").unwrap();
        assert_eq!(find(&models, file.to_str().unwrap()), Some(Files::Gguf { model: file.clone(), eyes: None }));
        fs::write(own.join("mmproj-m.gguf"), "").unwrap();
        assert!(matches!(find(&models, own.to_str().unwrap()), Some(Files::Gguf { model, eyes: Some(_) }) if model == file));
        // Half a download is none.
        let loaded = Source::parse("a/b:Q8_0").unwrap().folder(&models);
        fs::create_dir_all(&loaded).unwrap();
        fs::write(loaded.join("b-Q8_0.gguf"), "").unwrap();
        assert_eq!(find(&models, "a/b:Q8_0"), None);
        fs::write(loaded.join(DONE), "").unwrap();
        assert!(find(&models, "a/b:Q8_0").is_some() && find(&models, "a/b").is_none() && find(&models, "/no/such.gguf").is_none());
    }

    #[test]
    fn what_was_downloaded_has_its_name_back() {
        let models = tempfile::tempdir().unwrap();
        assert!(downloaded(models.path()).is_empty() && downloaded(Path::new("/no/such")).is_empty());
        for name in ["a/b", "a/b:Q8_0", "un.sloth/Qwen-4-GGUF"] {
            let folder = Source::parse(name).unwrap().folder(models.path());
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("m.gguf"), "").unwrap();
            fs::write(folder.join(DONE), "").unwrap();
            assert!(find(models.path(), name).is_some());
        }
        // Half a download, and Raya's own models, which lie there as files.
        fs::create_dir_all(models.path().join("c--d")).unwrap();
        fs::write(models.path().join("e--f.gguf"), "").unwrap();
        assert_eq!(downloaded(models.path()), ["a/b", "a/b:Q8_0", "un.sloth/Qwen-4-GGUF"]);
    }

    #[test]
    fn only_models_that_talk_are_offered() {
        let found = json!([
            { "id": "a/talks", "downloads": 9, "pipeline_tag": "text-generation", "gated": false },
            { "id": "a/draws", "downloads": 8, "pipeline_tag": "text-to-image" },
            { "id": "a/sees", "downloads": 7, "pipeline_tag": "image-text-to-text" },
            { "id": "a/closed", "downloads": 6, "gated": "manual" },
            { "id": "a/says-nothing" },
        ]);
        assert_eq!(named(&found), [("a/talks".into(), 9), ("a/sees".into(), 7), ("a/says-nothing".into(), 0)]);
        assert!(named(&json!({ "error": "busy" })).is_empty());
    }

    #[test]
    fn what_hugging_face_answers() {
        let about = json!({ "siblings": [{ "rfilename": "config.json", "size": 5 }, { "rfilename": "m.gguf", "size": 9, "lfs": { "sha256": "ab" } }] });
        assert_eq!(remotes(&about), [remote("config.json", 5), Remote { sha256: "ab".into(), ..remote("m.gguf", 9) }]);
        assert!(remotes(&json!({})).is_empty());
    }
}
