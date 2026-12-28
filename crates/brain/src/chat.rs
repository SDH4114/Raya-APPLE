//! Talking to a model through the API that OpenAI made and everyone else took over.

use anyhow::{Result, anyhow, bail};
use raya_core::redact::redact;
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader},
    time::Duration,
};

/// Where a model is.
#[derive(Clone, PartialEq)]
pub struct Endpoint {
    /// Up to and including `/v1`.
    pub url: String,
    pub key: Option<String>,
    pub model: String,
    /// It runs on this computer: what is said to it goes nowhere.
    pub is_local: bool,
    /// It may understand pictures. Whether it really does shows when it gets one.
    pub sees: bool,
    /// Too small to choose tools by itself, or to use windows.
    pub is_small: bool,
}

/// Keys stay out of logs.
impl std::fmt::Debug for Endpoint {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{} at {}", self.model, self.url)
    }
}

/// A tool the model wants used.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Call {
    pub id: String,
    pub name: String,
    pub args: Value,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answer {
    pub text: String,
    pub calls: Vec<Call>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tools<'a> {
    None,
    /// None, and the likeliest words: the same request has to be sorted the same way each time.
    Sorting,
    May(&'a [Value]),
    /// Exactly one has to be used.
    Must(&'a [Value]),
}

/// Something that answers: a model, or a stand-in for one in tests.
pub trait Mind {
    /// `on_text` gets the answer as it's written. Returning `false` from it ends the answer there.
    fn answer(&mut self, messages: &[Value], tools: Tools, on_text: &mut dyn FnMut(&str) -> bool) -> Result<Answer>;
    /// Whether it can be trusted to write several steps at once.
    fn is_strong(&self) -> bool;
    /// Whether it's too small to choose tools by itself, or to drive apps at all (docs/benchmarks.md).
    fn is_small(&self) -> bool {
        false
    }
    /// Whether pictures mean anything to it.
    fn can_see(&self) -> bool {
        false
    }
}

/// A message with a picture in it. `address` is one that starts with `data:`.
pub fn with_picture(text: &str, address: &str) -> Value {
    let picture = json!({ "type": "image_url", "image_url": { "url": address } });
    json!({ "role": "user", "content": [picture, { "type": "text", "text": text }] })
}

/// The same message without its picture. Pictures are large, old by the next request, and nobody's business later.
pub fn without_picture(message: &Value) -> Value {
    let Some(parts) = message["content"].as_array() else { return message.clone() };
    let mut message = message.clone();
    let text: Vec<&str> = parts.iter().filter_map(|p| p["text"].as_str()).collect();
    message["content"] = json!(text.join("\n"));
    message
}

pub struct Chat {
    pub endpoint: Endpoint,
    agent: ureq::Agent,
}

impl Chat {
    pub fn new(endpoint: Endpoint) -> Self {
        let config = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(10)))
            // A local model reads a long conversation before its first word.
            .timeout_recv_response(Some(Duration::from_secs(90)))
            .timeout_global(Some(Duration::from_secs(300)))
            .build();
        Self { endpoint, agent: config.into() }
    }

    fn body(&self, messages: &[Value], tools: Tools) -> Value {
        // Secrets don't leave the computer, wherever in the conversation they are.
        let messages: Vec<Value> = if self.endpoint.is_local { messages.to_vec() } else { messages.iter().map(covered).collect() };
        let mut body = json!({ "model": self.endpoint.model, "messages": messages, "stream": true });
        match tools {
            Tools::None | Tools::Sorting => (),
            Tools::May(tools) => body["tools"] = json!(tools),
            Tools::Must(tools) => {
                body["tools"] = json!(tools);
                body["tool_choice"] = json!("required");
            }
        }
        if self.endpoint.is_local {
            body["temperature"] = json!(if matches!(tools, Tools::Must(_) | Tools::Sorting) { 0.0 } else { 0.3 });
            body["max_tokens"] = json!(800);
            // Small models think long and to little use.
            body["chat_template_kwargs"] = json!({ "enable_thinking": false });
            body["cache_prompt"] = json!(true);
        }
        body
    }
}

/// How the address of a picture starts that is itself the picture.
pub const PICTURE: &str = "data:image/jpeg;base64,";

fn covered(message: &Value) -> Value {
    match message {
        Value::String(text) => Value::String(redact(text)),
        Value::Array(parts) => parts.iter().map(covered).collect(),
        // Names of tools and roles are safe, and so are ids, which must stay as they are.
        Value::Object(fields) => {
            let is_kept = |k: &str, v: &Value| matches!(k, "id" | "tool_call_id") || v.as_str().is_some_and(|v| v.starts_with(PICTURE));
            fields.iter().map(|(k, v)| (k.clone(), if is_kept(k, v) { v.clone() } else { covered(v) })).collect()
        }
        other => other.clone(),
    }
}

impl Mind for Chat {
    fn answer(&mut self, messages: &[Value], tools: Tools, on_text: &mut dyn FnMut(&str) -> bool) -> Result<Answer> {
        let address = format!("{}/chat/completions", self.endpoint.url.trim_end_matches('/'));
        let mut request = self.agent.post(&address);
        if let Some(key) = &self.endpoint.key {
            request = request.header("Authorization", format!("Bearer {key}"));
        }
        let response = request.send_json(self.body(messages, tools)).map_err(|e| self.unreachable(&e))?;
        let status = response.status().as_u16();
        let mut body = response.into_body();
        if status != 200 {
            let text = body.read_to_string().unwrap_or_default();
            // Not every model of a service knows pictures, and nothing says which do.
            if self.endpoint.sees && matches!(status, 400 | 404 | 415 | 422) && messages.iter().any(|m| m["content"].is_array()) {
                self.endpoint.sees = false;
                let messages: Vec<Value> = messages.iter().map(without_picture).collect();
                return self.answer(&messages, tools, on_text);
            }
            bail!("{}", refusal(status, &text));
        }
        let mut parts = Parts::default();
        for line in BufReader::new(body.into_reader()).lines() {
            let line = line.map_err(|e| self.unreachable(&e))?;
            let Some(data) = line.strip_prefix("data:").map(str::trim) else { continue };
            if data == "[DONE]" {
                break;
            }
            let chunk: Value = serde_json::from_str(data).map_err(|_| anyhow!("The model's server sent something unreadable."))?;
            if let Some(error) = chunk.get("error").filter(|e| !e.is_null()) {
                bail!("{}", refusal(500, &error.to_string()));
            }
            let text = parts.add(&chunk);
            if !text.is_empty() && !on_text(&text) {
                break;
            }
        }
        let (answer, rest) = parts.finish();
        if !rest.is_empty() {
            on_text(&rest);
        }
        Ok(answer)
    }

    fn is_strong(&self) -> bool {
        !self.endpoint.is_local
    }
    fn is_small(&self) -> bool {
        self.endpoint.is_small
    }
    fn can_see(&self) -> bool {
        self.endpoint.sees
    }
}

impl Chat {
    fn unreachable(&self, error: &dyn std::fmt::Display) -> anyhow::Error {
        let host = self.endpoint.url.split('/').nth(2).unwrap_or(&self.endpoint.url);
        anyhow!("Can't reach {host}: {error}")
    }
}

/// What went wrong, in words that say what to do about it.
fn refusal(status: u16, body: &str) -> String {
    let value: Value = serde_json::from_str(body).unwrap_or_default();
    let said = value["error"]["message"].as_str().or(value["message"].as_str()).unwrap_or_default();
    let said = redact(&said.chars().take(300).collect::<String>());
    let reason = match status {
        401 | 403 => "The service doesn't accept the key.",
        402 => "The account with the service is out of money.",
        404 => "The service doesn't know this model.",
        429 => "The service asks to slow down, or its limit is used up.",
        500.. => "The service has a problem of its own.",
        _ => "The service refused the request.",
    };
    if said.is_empty() { format!("{reason} ({status})") } else { format!("{reason} ({status}) {said}") }
}

/// An answer that comes in pieces.
#[derive(Default)]
struct Parts {
    text: String,
    /// How much of `text` was passed on.
    told: usize,
    calls: Vec<(String, String, String)>,
}

const THINKS: (&str, &str) = ("<think>", "</think>");

impl Parts {
    /// What of the text is new and meant to be seen.
    fn add(&mut self, chunk: &Value) -> String {
        let delta = &chunk["choices"][0]["delta"];
        for call in delta["tool_calls"].as_array().into_iter().flatten() {
            let at = call["index"].as_u64().unwrap_or(self.calls.len() as u64) as usize;
            // An absurd number must not take all the memory.
            if at >= 32 {
                continue;
            }
            if self.calls.len() <= at {
                self.calls.resize_with(at + 1, Default::default);
            }
            let (id, name, args) = &mut self.calls[at];
            id.push_str(call["id"].as_str().unwrap_or_default());
            name.push_str(call["function"]["name"].as_str().unwrap_or_default());
            args.push_str(call["function"]["arguments"].as_str().unwrap_or_default());
        }
        self.text.push_str(delta["content"].as_str().unwrap_or_default());
        self.told(false)
    }

    fn told(&mut self, is_over: bool) -> String {
        let seen = without_thoughts(&self.text);
        // "<thi" may still become a thought.
        let is_unsure = |cut: usize| seen.is_char_boundary(cut) && THINKS.0.starts_with(&seen[cut..]) && cut < seen.len();
        let end = if is_over {
            seen.len()
        } else {
            (seen.len().saturating_sub(THINKS.0.len())..seen.len()).find(|c| is_unsure(*c)).unwrap_or(seen.len())
        };
        let new = seen.get(self.told..end).unwrap_or_default().to_string();
        self.told = self.told.max(end);
        new
    }

    fn finish(mut self) -> (Answer, String) {
        let rest = self.told(true);
        let calls = self.calls.into_iter().filter(|(_, name, _)| !name.is_empty()).enumerate().map(|(n, (id, name, args))| Call {
            id: if id.is_empty() { format!("call_{n}") } else { id },
            name,
            args: serde_json::from_str(&args).unwrap_or_else(|_| json!({})),
        });
        (Answer { text: without_thoughts(&self.text).trim().to_string(), calls: calls.collect() }, rest)
    }
}

fn without_thoughts(text: &str) -> String {
    let mut result = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(THINKS.0) {
        result.push_str(&rest[..at]);
        match rest[at..].find(THINKS.1) {
            Some(end) => rest = rest[at + end + THINKS.1.len()..].trim_start(),
            None => return result,
        }
    }
    result + rest
}

/// The models a service offers to this key.
pub fn models(url: &str, key: Option<&str>) -> Result<Vec<String>> {
    let config = ureq::Agent::config_builder().http_status_as_error(false).timeout_global(Some(Duration::from_secs(8))).build();
    let mut request = ureq::Agent::from(config).get(format!("{}/models", url.trim_end_matches('/')));
    if let Some(key) = key {
        request = request.header("Authorization", format!("Bearer {key}"));
    }
    let mut response = request.call()?;
    let status = response.status().as_u16();
    if status != 200 {
        bail!("{}", refusal(status, &response.body_mut().read_to_string().unwrap_or_default()));
    }
    let list: Value = response.body_mut().read_json()?;
    let ids = list["data"].as_array().into_iter().flatten().filter_map(|m| m["id"].as_str());
    // Gemini puts a folder in front.
    Ok(ids.map(|id| id.trim_start_matches("models/").to_string()).collect())
}

/// A message with the results of tools goes back with the calls that asked for them.
pub fn with_calls(answer: &Answer) -> Value {
    let calls: Vec<Value> = answer
        .calls
        .iter()
        .map(|c| json!({ "id": c.id, "type": "function", "function": { "name": c.name, "arguments": c.args.to_string() } }))
        .collect();
    let mut message = json!({ "role": "assistant", "content": answer.text });
    if !calls.is_empty() {
        message["tool_calls"] = json!(calls);
    }
    message
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
        thread,
    };

    fn text(piece: &str) -> Value {
        json!({ "choices": [{ "delta": { "content": piece } }] })
    }

    #[test]
    fn thoughts_are_not_shown() {
        let mut parts = Parts::default();
        let shown: Vec<String> =
            ["Hi <", "b> <thi", "nk>secret", "</thi", "nk>\n\nthe", "re <"].iter().map(|p| parts.add(&text(p))).collect();
        assert_eq!(shown.concat(), "Hi <b> there ");
        let (answer, rest) = parts.finish();
        assert_eq!((answer.text.as_str(), rest.as_str()), ("Hi <b> there <", "<"));
    }

    #[test]
    fn calls_come_in_pieces() {
        let mut parts = Parts::default();
        let piece = |v: Value| json!({ "choices": [{ "delta": { "tool_calls": [v] } }] });
        parts.add(&piece(json!({ "index": 0, "id": "a", "function": { "name": "open", "arguments": "{\"na" } })));
        parts.add(&piece(json!({ "index": 0, "function": { "arguments": "me\":\"Notes\"}" } })));
        parts.add(&piece(json!({ "index": 1, "function": { "name": "bad", "arguments": "{oops" } })));
        parts.add(&piece(json!({ "index": 4_000_000_000u64, "function": { "name": "far" } })));
        let (answer, _) = parts.finish();
        assert_eq!(answer.calls[0], Call { id: "a".into(), name: "open".into(), args: json!({ "name": "Notes" }) });
        assert_eq!(answer.calls[1], Call { id: "call_1".into(), name: "bad".into(), args: json!({}) });
        assert_eq!(answer.calls.len(), 2);
    }

    /// A server that gives one answer, and what it was asked.
    fn server(status: &str, body: &str) -> (String, thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        (format!("http://{}/v1", listener.local_addr().unwrap()), serve(listener, status, body))
    }
    fn serve(listener: TcpListener, status: &str, body: &str) -> thread::JoinHandle<String> {
        let reply = format!(
            "HTTP/1.1 {status}\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let (mut got, mut buffer) = (vec![], [0; 4096]);
            loop {
                let n = stream.read(&mut buffer).unwrap();
                got.extend(&buffer[..n]);
                let text = String::from_utf8_lossy(&got).into_owned();
                let is_whole = text.split_once("\r\n\r\n").is_some_and(|(head, body)| {
                    let length =
                        head.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length:").and_then(|v| v.trim().parse().ok()));
                    length.map_or(text.ends_with("0\r\n\r\n"), |length: usize| body.len() >= length)
                });
                if n == 0 || is_whole {
                    stream.write_all(reply.as_bytes()).unwrap();
                    return text;
                }
            }
        })
    }
    fn chat(url: String, is_local: bool) -> Chat {
        Chat::new(Endpoint { url, key: Some("k123".into()), model: "m".into(), is_local, sees: true, is_small: false })
    }

    #[test]
    fn sorting_leaves_nothing_to_chance() {
        let mind = chat("http://x/v1".into(), true);
        let sorting = mind.body(&[], Tools::Sorting);
        assert!(sorting["temperature"] == 0.0 && sorting.get("tools").is_none());
        assert_ne!(mind.body(&[], Tools::None)["temperature"], 0.0, "talk that never changes is dull");
    }

    #[test]
    fn a_whole_answer_over_the_network() {
        let (url, asked) = server(
            "200 OK",
            "data: {\"choices\":[{\"delta\":{\"content\":\"При\"}}]}\n\n: ping\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"вет\"}}]}\n\ndata: [DONE]\n\n",
        );
        let mut told = String::new();
        let messages = [json!({ "role": "user", "content": "my card is 4111 1111 1111 1111" })];
        let answer = chat(url, false)
            .answer(&messages, Tools::None, &mut |t| {
                told.push_str(t);
                true
            })
            .unwrap();
        assert_eq!((answer.text.as_str(), told.as_str()), ("Привет", "Привет"));
        let asked = asked.join().unwrap();
        assert!(asked.contains("Bearer k123") && asked.contains("[hidden]") && !asked.contains("4111"));
    }

    #[test]
    fn a_model_without_eyes_gets_the_words_alone() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        let first = serve(listener.try_clone().unwrap(), "400 Bad Request", r#"{"error":{"message":"no image input"}}"#);
        let mut mind = chat(url, false);
        assert!(mind.can_see());
        // What looks like a card's number in a picture is only the picture.
        let picture = format!("{PICTURE}4111111111111111AAAA");
        let messages = [with_picture("what is this", &picture)];
        let second = thread::spawn(move || {
            let asked = first.join().unwrap();
            (
                asked,
                serve(listener, "200 OK", "data: {\"choices\":[{\"delta\":{\"content\":\"A cat\"}}]}\n\ndata: [DONE]\n\n").join().unwrap(),
            )
        });
        let answer = mind.answer(&messages, Tools::None, &mut |_| true).unwrap();
        let (with, without) = second.join().unwrap();
        assert!(answer.text == "A cat" && !mind.can_see());
        assert!(with.contains(&picture) && !without.contains("data:image") && without.contains("what is this"));
    }

    #[test]
    fn a_refusal_says_what_to_do() {
        let (url, asked) = server("401 Unauthorized", r#"{"error":{"message":"Incorrect key"}}"#);
        let error = chat(url, true).answer(&[], Tools::None, &mut |_| true).unwrap_err().to_string();
        assert_eq!(error, "The service doesn't accept the key. (401) Incorrect key");
        asked.join().unwrap();
    }

    #[test]
    fn nobody_there() {
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let error = chat(format!("http://127.0.0.1:{port}/v1"), true).answer(&[], Tools::None, &mut |_| true).unwrap_err().to_string();
        assert!(error.starts_with("Can't reach 127.0.0.1"), "{error}");
    }
}
