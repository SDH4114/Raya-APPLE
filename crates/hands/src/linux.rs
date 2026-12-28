//! Linux. Windows are read through AT-SPI, which screen readers use, on X11 and Wayland alike. Mouse and keyboard need X11 or
//! XWayland for now.

use crate::{output, quiet};
use anyhow::{Context, Result, anyhow, bail};
use atspi::{
    AccessibilityConnection, CoordType, ObjectRefOwned, Role as Kind, State,
    connection::set_session_accessibility,
    proxy::{accessible::AccessibleProxy, component::ComponentProxy, text::TextProxy},
    zbus::{Connection, proxy::CacheProperties},
};
use futures_lite::future::{block_on, or};
use raya_core::screen::{Item, Rect, Role, Screen};
use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};
use x11rb::protocol::xproto::ConnectionExt;

// Apps

/// Names and the files that describe them.
fn apps() -> BTreeMap<String, PathBuf> {
    let from = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let home = from("HOME").unwrap_or_default();
    let own = from("XDG_DATA_HOME").unwrap_or_else(|| format!("{home}/.local/share"));
    let shared = from("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let flatpak = [format!("{home}/.local/share/flatpak/exports/share"), "/var/lib/flatpak/exports/share".into(), "/var/lib/snapd/desktop".into()];
    let folders = std::iter::once(own).chain(shared.split(':').map(String::from)).chain(flatpak);
    let files = folders.flat_map(|f| fs::read_dir(format!("{f}/applications")).into_iter().flatten().flatten().map(|e| e.path()));
    let mut found = BTreeMap::new();
    for file in files.filter(|f| f.extension().is_some_and(|e| e == "desktop")) {
        if let Some(name) = fs::read_to_string(&file).ok().and_then(|text| name_in(&text)) {
            // The user's own come first and hide the system's.
            found.entry(name).or_insert(file);
        }
    }
    found
}

/// The app's name, unless it's one that isn't shown to people.
fn name_in(text: &str) -> Option<String> {
    let main = text.split("[Desktop Entry]").nth(1)?.split("\n[").next()?;
    let value = |key: &str| main.lines().find_map(|l| l.strip_prefix(key)?.trim_start().strip_prefix('=').map(|v| v.trim().to_string()));
    let is_hidden = ["NoDisplay", "Hidden"].iter().any(|k| value(k).is_some_and(|v| v == "true"));
    value("Name").filter(|_| !is_hidden && value("Type").is_none_or(|t| t == "Application"))
}

pub fn installed() -> Vec<String> {
    apps().into_keys().chain(["browser".into()]).collect()
}

pub fn open(name: &str) -> Result<()> {
    if name == "browser" {
        return crate::open_address("https://www.google.com");
    }
    let file = apps().remove(name).ok_or_else(|| anyhow!("There is no app “{name}”."))?;
    let id = file.file_stem().unwrap_or_default();
    let is_open = quiet("gtk-launch").arg(id).status().is_ok_and(|s| s.success()) || quiet("gio").arg("launch").arg(&file).status().is_ok_and(|s| s.success());
    if is_open { Ok(()) } else { bail!("{name} didn't open.") }
}

/// The program that an app's file starts.
fn program(name: &str) -> Option<String> {
    program_in(&fs::read_to_string(apps().get(name)?).ok()?)
}
fn program_in(text: &str) -> Option<String> {
    let line = text.lines().find_map(|l| l.strip_prefix("Exec="))?;
    let word = line.split_whitespace().find(|w| !w.contains('=') && *w != "env")?.trim_matches('"');
    Some(word.rsplit('/').next()?.to_string())
}

pub fn is_open(name: &str) -> bool {
    program(name).is_some_and(|p| crate::computer::is_running(&p))
}

/// Asks it to end, which lets it save.
pub fn close(name: &str) -> Result<()> {
    let program = program(name).ok_or_else(|| anyhow!("There is no app “{name}”."))?;
    if quiet("pkill").args(["-TERM", "-x", "--", &program.chars().take(15).collect::<String>()]).status()?.success() { Ok(()) } else { bail!("{name} isn't open.") }
}

// Sound and the screen's lock

const SINK: &str = "@DEFAULT_AUDIO_SINK@";

pub fn volume() -> Result<(u8, bool)> {
    parse_volume(&output("wpctl", &["get-volume", SINK])?).context("The system doesn't say how loud it is.")
}

/// "Volume: 0.40 [MUTED]"
fn parse_volume(text: &str) -> Option<(u8, bool)> {
    let level: f64 = text.split_whitespace().nth(1)?.parse().ok()?;
    Some(((level * 100.0).round().clamp(0.0, 100.0) as u8, text.contains("MUTED")))
}
pub fn set_volume(level: u8) -> Result<()> {
    output("wpctl", &["set-volume", SINK, &format!("{}%", level.min(100))]).map(|_| ())
}
pub fn set_muted(is_muted: bool) -> Result<()> {
    output("wpctl", &["set-mute", SINK, if is_muted { "1" } else { "0" }]).map(|_| ())
}
pub fn lock() -> Result<()> {
    output("loginctl", &["lock-session"]).map(|_| ())
}

// Windows

pub(crate) fn is_escape_down() -> bool {
    thread_local!(static DISPLAY: Option<x11rb::rust_connection::RustConnection> = x11rb::connect(None).ok().map(|(c, _)| c));
    // Escape has been key 9 on every keyboard since the PC.
    DISPLAY.with(|d| d.as_ref().and_then(|c| c.query_keymap().ok()?.reply().ok()).is_some_and(|r| r.keys[1] & 2 != 0))
}

pub fn can_drive() -> bool {
    std::env::var_os("DISPLAY").is_some()
}

/// Nothing to ask for on X11: every program may.
pub fn ask_to_drive() {}

/// The front window, or as much of it as can be read in a short while.
pub fn front() -> Result<Screen> {
    let late = async {
        async_io::Timer::after(Duration::from_secs(5)).await;
        Err(anyhow!("The window takes too long to read."))
    };
    block_on(or(read(), late))
}

async fn accessible<'a>(bus: &'a Connection, at: &ObjectRefOwned) -> Result<AccessibleProxy<'a>> {
    let name = at.name().context("It's gone.")?.to_owned();
    Ok(AccessibleProxy::builder(bus).destination(name)?.path(at.path().to_owned())?.cache_properties(CacheProperties::No).build().await?)
}

async fn read() -> Result<Screen> {
    // Many apps offer nothing until somebody says that it's needed.
    let _ = set_session_accessibility(true).await;
    let connection = AccessibilityConnection::new().await.context("Accessibility is off on this desktop.")?;
    let bus = connection.connection();
    for at in connection.root_accessible_on_registry().await?.get_children().await? {
        let Ok(app) = accessible(bus, &at).await else { continue };
        for at in app.get_children().await.unwrap_or_default() {
            let Ok(window) = accessible(bus, &at).await else { continue };
            if !window.get_state().await.is_ok_and(|s| s.contains(State::Active)) {
                continue;
            }
            let (name, title) = (app.name().await.unwrap_or_default(), window.name().await.unwrap_or_default());
            let area = rect(bus, &at).await.unwrap_or_default();
            let end = Instant::now() + Duration::from_millis(2_500);
            let items = walk(bus, &window, area, end).await;
            return Ok(Screen { app: name, title, items });
        }
    }
    bail!("No window is open, or the one in front can't be read.")
}

async fn rect(bus: &Connection, at: &ObjectRefOwned) -> Option<Rect> {
    let part = ComponentProxy::builder(bus).destination(at.name()?.to_owned()).ok()?.path(at.path().to_owned()).ok()?;
    let part = part.cache_properties(CacheProperties::No).build().await.ok()?;
    let (x, y, w, h) = part.get_extents(CoordType::Screen).await.ok()?;
    Some(Rect { x: x.into(), y: y.into(), w: w.into(), h: h.into() })
}

async fn content(bus: &Connection, at: &ObjectRefOwned) -> Option<String> {
    let text = TextProxy::builder(bus).destination(at.name()?.to_owned()).ok()?.path(at.path().to_owned()).ok()?;
    text.cache_properties(CacheProperties::No).build().await.ok()?.get_text(0, 2_000).await.ok()
}

/// Everything in a window, in the order in which it's read.
async fn walk(bus: &Connection, window: &AccessibleProxy<'_>, area: Rect, end: Instant) -> Vec<Item> {
    let mut items = vec![];
    let mut left = 1_500;
    // The next one is at the end.
    let mut waiting = window.get_children().await.unwrap_or_default();
    waiting.reverse();
    while let Some(at) = waiting.pop() {
        if left == 0 || Instant::now() > end {
            break;
        }
        left -= 1;
        let Ok(element) = accessible(bus, &at).await else { continue };
        let (Ok(kind), Ok(state)) = (element.get_role().await, element.get_state().await) else { continue };
        // What is on another tab or in a closed menu.
        if !state.contains(State::Showing) {
            continue;
        }
        let role = role(kind);
        // What's written on a button is its name already.
        if !matches!(role, Some(Role::Button | Role::Link | Role::Checkbox | Role::Field | Role::Tab | Role::Text)) {
            let mut children = element.get_children().await.unwrap_or_default();
            children.reverse();
            waiting.extend(children);
        }
        let Some(role) = role else { continue };
        let Some(rect) = rect(bus, &at).await else { continue };
        let (x, y) = rect.middle();
        let is_seen = rect.w > 1.0 && rect.h > 1.0 && x >= area.x && y >= area.y && x <= area.x + area.w && y <= area.y + area.h;
        if !is_seen {
            continue;
        }
        let is_secret = kind == Kind::PasswordText;
        let mut name = element.name().await.unwrap_or_default().trim().to_string();
        let value = match role {
            Role::Field if !is_secret => content(bus, &at).await.unwrap_or_default().trim().to_string(),
            Role::Checkbox => if state.contains(State::Checked) || state.contains(State::Pressed) { "on".into() } else { "off".into() },
            _ => String::new(),
        };
        if name.is_empty() && role == Role::Text {
            name = content(bus, &at).await.unwrap_or_default().trim().to_string();
        }
        if name.is_empty() {
            name = element.description().await.unwrap_or_default().trim().to_string();
        }
        if !name.is_empty() || matches!(role, Role::Field | Role::Checkbox) {
            items.push(Item { role, name, value, rect, is_secret, is_focused: state.contains(State::Focused) });
        }
    }
    items
}

fn role(kind: Kind) -> Option<Role> {
    Some(match kind {
        Kind::Button | Kind::PushButtonMenu => Role::Button,
        Kind::ToggleButton | Kind::CheckBox | Kind::RadioButton => Role::Checkbox,
        Kind::Link => Role::Link,
        Kind::Entry | Kind::PasswordText | Kind::Text | Kind::SpinButton | Kind::ComboBox | Kind::Terminal => Role::Field,
        Kind::MenuItem | Kind::CheckMenuItem | Kind::RadioMenuItem | Kind::Menu => Role::Menu,
        Kind::PageTab => Role::Tab,
        Kind::ListItem | Kind::TreeItem | Kind::TableRow | Kind::TableCell => Role::Row,
        Kind::Heading => Role::Heading,
        Kind::Label | Kind::Static | Kind::Paragraph => Role::Text,
        Kind::Slider => Role::Other,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_an_app_is_called() {
        let file = "[Desktop Entry]\nType=Application\nName=Text Editor\nName[ru]=Редактор\nExec=env A=b /usr/bin/gedit %U\n[Desktop Action new]\nName=New Window\n";
        assert_eq!(name_in(file).as_deref(), Some("Text Editor"));
        assert_eq!(name_in(&file.replace("Type=", "NoDisplay=true\nType=")), None);
        assert_eq!(name_in(&file.replace("Application", "Link")), None);
        assert_eq!(program_in(file).as_deref(), Some("gedit"));
    }

    #[test]
    fn how_loud() {
        assert_eq!(parse_volume("Volume: 0.40"), Some((40, false)));
        assert_eq!(parse_volume("Volume: 1.20 [MUTED]"), Some((100, true)));
        assert_eq!(parse_volume(""), None);
    }
}
