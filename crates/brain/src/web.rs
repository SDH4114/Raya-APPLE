//! Searching the web and reading pages. Addresses inside the home network are off limits: a page must not be able to make
//! Raya talk to a router.

use anyhow::{Result, anyhow, bail};
use regex::Regex;
use std::{fmt::Write, io::Read, net::IpAddr, sync::LazyLock, time::Duration};
use ureq::{
    http::Uri,
    unversioned::{
        resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver},
        transport::{DefaultConnector, NextTimeout},
    },
};

const MOST_BYTES: u64 = 2 << 20;

pub struct Found {
    pub title: String,
    pub address: String,
    pub about: String,
}

/// Looks names up as usual, and refuses those that lead somewhere private. The connection goes to the very address that
/// was checked.
#[derive(Debug)]
struct Public(DefaultResolver);

impl Resolver for Public {
    fn resolve(&self, uri: &Uri, config: &ureq::config::Config, timeout: NextTimeout) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let found = self.0.resolve(uri, config, timeout)?;
        if found.iter().any(|a| is_private(a.ip())) { Err(ureq::Error::HostNotFound) } else { Ok(found) }
    }
}

fn is_private(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(ip) => {
            let [a, b, ..] = ip.octets();
            ip.is_private() || ip.is_loopback() || ip.is_link_local() || ip.is_unspecified() || ip.is_multicast() || ip.is_broadcast()
                || a == 0 || a >= 240 || a == 100 && (64..128).contains(&b) || a == 198 && (18..20).contains(&b)
        }
        IpAddr::V6(ip) => {
            let first = ip.segments()[0];
            // Older addresses can be wrapped in newer ones.
            ip.to_ipv4_mapped().or_else(|| ip.to_ipv4()).is_some_and(|v4| is_private(v4.into()))
                || ip.is_loopback() || ip.is_unspecified() || ip.is_multicast() || first & 0xfe00 == 0xfc00 || first & 0xffc0 == 0xfe80
                || first == 0x64 && ip.segments()[1] == 0xff9b
        }
    }
}

fn get(address: &str) -> Result<String> {
    let uri: Uri = address.parse().map_err(|_| anyhow!("That isn't a web address."))?;
    if !matches!(uri.scheme_str(), Some("http" | "https")) || uri.authority().is_none_or(|a| a.as_str().contains('@')) {
        bail!("That isn't a web address.");
    }
    // Without a proxy: it would do the looking up instead of us.
    let config = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(12))).max_redirects(5).proxy(None).user_agent("Mozilla/5.0 (compatible; Raya)").build();
    let agent = ureq::Agent::with_parts(config, DefaultConnector::default(), Public(DefaultResolver::default()));
    let mut body = vec![];
    agent.get(uri).call()?.into_body().into_reader().take(MOST_BYTES).read_to_end(&mut body)?;
    Ok(String::from_utf8_lossy(&body).into_owned())
}

pub fn search(query: &str) -> Result<Vec<Found>> {
    let query = encode(query);
    let first = get(&format!("https://html.duckduckgo.com/html/?q={query}")).map(|page| duckduckgo(&page));
    if let Ok(found) = first && !found.is_empty() {
        return Ok(found);
    }
    let found = bing(&get(&format!("https://www.bing.com/search?q={query}"))?);
    if found.is_empty() { bail!("The search found nothing.") } else { Ok(found) }
}

/// For a model to read.
pub fn describe(found: &[Found]) -> String {
    found.iter().fold(String::new(), |mut text, f| {
        let _ = writeln!(text, "{}\n{}\n{}\n", f.title, f.address, f.about);
        text
    })
}

pub fn read(address: &str) -> Result<String> {
    let text = plain(&get(address)?);
    if text.is_empty() { bail!("There is no text on that page.") } else { Ok(text) }
}

static DUCK: LazyLock<Regex> = LazyLock::new(|| pattern(r#"(?is)<a[^>]+class="[^"]*result__a[^"]*"[^>]+href="([^"]+)"[^>]*>(.*?)</a>(?:.*?class="[^"]*result__snippet[^"]*"[^>]*>(.*?)</a>)?"#));
static BING: LazyLock<Regex> = LazyLock::new(|| pattern(r#"(?is)<li[^>]+class="[^"]*b_algo[^"]*".*?<h2[^>]*>\s*<a[^>]+href="([^"]+)"[^>]*>(.*?)</a>(?:.*?<p[^>]*>(.*?)</p>)?"#));
static HIDDEN: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    let parts = ["script", "style", "noscript", "svg", "head", "nav", "footer"].map(|t| pattern(&format!(r"(?is)<{t}\b.*?</{t}\s*>")));
    parts.into_iter().chain([pattern(r"(?s)<!--.*?-->")]).collect()
});
static BREAKS: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)<(?:br|/p|/div|/li|/tr|/h[1-6])\b[^>]*>"));
static TAGS: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?s)<[^>]*>"));
static CODES: LazyLock<Regex> = LazyLock::new(|| pattern(r"&(#x?[0-9a-fA-F]+|[a-zA-Z]+);"));

fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("the pattern is right")
}

fn duckduckgo(page: &str) -> Vec<Found> {
    results(&DUCK, page, |link| {
        // Its links go through itself, with the real address inside.
        let inner = link.split("uddg=").nth(1).and_then(|r| r.split('&').next());
        inner.map_or(link.to_string(), decode)
    })
}
fn bing(page: &str) -> Vec<Found> {
    results(&BING, page, |link| link.to_string())
}
fn results(pattern: &Regex, page: &str, address: impl Fn(&str) -> String) -> Vec<Found> {
    let all = pattern.captures_iter(page).map(|c| Found {
        title: plain(&c[2]),
        address: address(&plain(&c[1])),
        about: c.get(3).map(|a| plain(a.as_str())).unwrap_or_default(),
    });
    // Advertisements stay with the search engine.
    all.filter(|f| f.address.starts_with("http") && !f.title.is_empty() && !f.address.contains("duckduckgo.com/y.js")).take(5).collect()
}

/// The text of a page, a line for each paragraph.
fn plain(html: &str) -> String {
    let text = HIDDEN.iter().fold(html.to_string(), |t, hidden| hidden.replace_all(&t, " ").into_owned());
    let text = BREAKS.replace_all(&text, "\n");
    let text = TAGS.replace_all(&text, "");
    let text = CODES.replace_all(&text, |c: &regex::Captures| letter(&c[1]).unwrap_or_else(|| c[0].to_string()));
    let lines = text.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "));
    lines.filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}

fn letter(code: &str) -> Option<String> {
    let number = match code.strip_prefix('#') {
        Some(hex) if hex.starts_with(['x', 'X']) => u32::from_str_radix(&hex[1..], 16).ok()?,
        Some(number) => number.parse().ok()?,
        None => {
            return Some(match code {
                "amp" => "&", "lt" => "<", "gt" => ">", "quot" => "\"", "apos" => "'", "nbsp" => " ", "mdash" => "—", "ndash" => "–", "hellip" => "…",
                "laquo" => "«", "raquo" => "»", "deg" => "°", _ => return None,
            }.into());
        }
    };
    char::from_u32(number).map(String::from)
}

pub fn encode(text: &str) -> String {
    text.bytes().fold(String::new(), |mut out, b| {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { out.push(b.into()) } else { let _ = write!(out, "%{b:02X}"); }
        out
    })
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let (mut out, mut at) = (vec![], 0);
    while at < bytes.len() {
        let hex = bytes.get(at + 1..at + 3).and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        match (bytes[at], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                at += 3;
            }
            (byte, _) => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_addresses_are_refused() {
        for ip in ["127.0.0.1", "10.0.0.1", "192.168.1.1", "172.16.0.1", "169.254.169.254", "100.64.0.1", "0.0.0.0", "::1", "fe80::1", "fd00::1", "::ffff:192.168.1.1", "64:ff9b::c0a8:101"] {
            assert!(is_private(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["1.1.1.1", "172.32.0.1", "2606:4700:4700::1111"] {
            assert!(!is_private(ip.parse().unwrap()), "{ip}");
        }
        for address in ["http://127.0.0.1:1/", "http://localhost:1/", "http://[::1]:1/", "file:///etc/hosts", "http://user@example.com/", "nonsense"] {
            assert!(get(address).is_err(), "{address}");
        }
    }

    #[test]
    fn a_page_becomes_text() {
        let page = "<html><head><title>x</title></head><body><script>if (a<b) {}</script><h1>Погода&nbsp;&#8212; Баку</h1><p>+12&deg; <b>дождь</b></p><!-- <p>no</p> --><div>&unknown; A&amp;B</div></body>";
        assert_eq!(plain(page), "Погода — Баку\n+12° дождь\n&unknown; A&B");
    }

    #[test]
    fn results_of_a_search() {
        let page = r#"<div><a rel="nofollow" class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fexample.com%2Fa%3Fb%3D1&amp;rut=x">An <b>example</b></a>
            <a class="result__snippet" href="x">What it says</a></div>"#;
        let found = duckduckgo(page);
        assert_eq!((found[0].title.as_str(), found[0].address.as_str(), found[0].about.as_str()), ("An example", "https://example.com/a?b=1", "What it says"));
        assert!(duckduckgo("<html>").is_empty() && bing("<html>").is_empty());
    }

    #[test]
    fn words_in_addresses() {
        assert_eq!(encode("погода & x"), "%D0%BF%D0%BE%D0%B3%D0%BE%D0%B4%D0%B0%20%26%20x");
        assert_eq!(decode("%D0%BF%zz%4"), "п%zz%4");
    }
}
