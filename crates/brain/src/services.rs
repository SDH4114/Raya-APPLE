//! Services with an API of the kind `chat` speaks.

use crate::chat::{Endpoint, models};
use anyhow::{Result, bail};
use raya_core::settings::{Brain, Keys};

pub struct Service {
    pub id: &'static str,
    pub name: &'static str,
    pub url: &'static str,
    /// Where programs usually look for its key.
    pub variable: &'static str,
    /// Where one gets a key.
    pub page: &'static str,
}

pub const ALL: &[Service] = &[
    Service {
        id: "openrouter",
        name: "OpenRouter",
        url: "https://openrouter.ai/api/v1",
        variable: "OPENROUTER_API_KEY",
        page: "https://openrouter.ai/keys",
    },
    Service {
        id: "openai",
        name: "OpenAI",
        url: "https://api.openai.com/v1",
        variable: "OPENAI_API_KEY",
        page: "https://platform.openai.com/api-keys",
    },
    // Their page calls this way of access one for trying things out; their own API would be the lasting one.
    Service {
        id: "claude",
        name: "Claude",
        url: "https://api.anthropic.com/v1",
        variable: "ANTHROPIC_API_KEY",
        page: "https://platform.claude.com/settings/keys",
    },
    Service {
        id: "gemini",
        name: "Gemini",
        url: "https://generativelanguage.googleapis.com/v1beta/openai",
        variable: "GEMINI_API_KEY",
        page: "https://aistudio.google.com/apikey",
    },
    Service {
        id: "deepseek",
        name: "DeepSeek",
        url: "https://api.deepseek.com/v1",
        variable: "DEEPSEEK_API_KEY",
        page: "https://platform.deepseek.com/api_keys",
    },
    Service {
        id: "groq",
        name: "Groq",
        url: "https://api.groq.com/openai/v1",
        variable: "GROQ_API_KEY",
        page: "https://console.groq.com/keys",
    },
    Service { id: "custom", name: "Custom", url: "", variable: "RAYA_API_KEY", page: "" },
];

pub fn find(id: &str) -> Option<&'static Service> {
    ALL.iter().find(|s| s.id == id)
}

/// Programs that run models on this computer, when they are open: Ollama and LM Studio.
pub const NEIGHBOURS: &[(&str, &str)] = &[("Ollama", "http://127.0.0.1:11434/v1"), ("LM Studio", "http://127.0.0.1:1234/v1")];

/// Whether nothing said to this address leaves the computer.
fn is_here(url: &str) -> bool {
    let host = url.split("://").nth(1).unwrap_or_default().split('/').next().unwrap_or_default();
    let name = host.rsplit_once(':').map_or(host, |(name, _)| name);
    matches!(name, "localhost" | "127.0.0.1" | "[::1]")
}

/// The connected service, if there is one that can be used.
pub fn connected(brain: &Brain, keys: &Keys) -> Result<Option<Endpoint>> {
    if brain.service.is_empty() {
        return Ok(None);
    }
    let Some(service) = find(&brain.service) else { bail!("Raya doesn't know the service “{}”.", brain.service) };
    let url = if service.id == "custom" { brain.url.trim() } else { service.url };
    if !url.starts_with("https://") && !(url.starts_with("http://") && is_here(url)) {
        bail!("The service's address has to start with https://");
    }
    if brain.model.is_empty() {
        bail!("No model of {} was chosen.", service.name);
    }
    let key = keys.get(service.id, service.variable);
    if key.is_none() && !is_here(url) {
        bail!("There is no key for {}.", service.name);
    }
    // Though it is here, it was chosen by hand and may well be a large one.
    Ok(Some(Endpoint { url: url.into(), key, model: brain.model.clone(), is_local: is_here(url), sees: true, is_small: false }))
}

/// Models of the service, to choose from. Also shows whether the key works.
pub fn offered(service: &Service, url: &str, key: Option<&str>) -> Result<Vec<String>> {
    let url = if service.id == "custom" { url } else { service.url };
    let mut found = models(url, key)?;
    // Those that don't talk.
    let others =
        ["embed", "whisper", "tts", "dall-e", "image", "moderation", "audio", "realtime", "transcribe", "rerank", "video", "sora", "veo"];
    found.retain(|id| !others.iter().any(|o| id.to_lowercase().contains(o)));
    found.sort();
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn custom(url: &str) -> Result<Option<Endpoint>> {
        let brain = Brain { service: "custom".into(), url: url.into(), model: "m".into(), ..Default::default() };
        connected(&brain, &Keys::default())
    }

    #[test]
    fn a_key_never_goes_out_in_the_clear() {
        assert!(custom("http://example.com/v1").is_err());
        assert!(custom("http://127.0.0.1.example.com/v1").is_err());
        assert!(custom("http://localhost@example.com/v1").is_err());
        assert!(custom("").is_err());
        assert!(custom("http://localhost:8080/v1").unwrap().unwrap().is_local);
    }

    #[test]
    fn nothing_connected_is_no_error() {
        assert!(connected(&Brain::default(), &Keys::default()).unwrap().is_none());
        assert!(connected(&Brain { service: "nope".into(), ..Default::default() }, &Keys::default()).is_err());
    }
}
