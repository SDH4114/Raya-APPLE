//! Linux. Windows are read through AT-SPI, which screen readers use, on X11 and Wayland alike. Wayland gives no program the
//! mouse and keyboard, so there the apps themselves are asked to press things and to take text.

use crate::{
    computer::is_first_look,
    output,
    picture::{Picture, cover},
    quiet,
};
use anyhow::{Context, Result, anyhow, bail};
use atspi::{
    AccessibilityConnection, CoordType, ObjectRefOwned, Role as Kind, State,
    connection::set_session_accessibility,
    proxy::{
        accessible::AccessibleProxy, action::ActionProxy, application::ApplicationProxy, component::ComponentProxy,
        editable_text::EditableTextProxy, selection::SelectionProxy, text::TextProxy,
    },
    zbus::{Connection, fdo::DBusProxy, proxy::CacheProperties, zvariant::Value},
};
use futures_lite::future::{block_on, or};
use raya_core::{
    instant::MediaKey,
    screen::{Item, Rect, Role, Screen},
    steps::Click,
};
use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};
use x11rb::{
    connection::Connection as _,
    protocol::xproto::{AtomEnum, ClientMessageEvent, ConnectionExt, EventMask, ImageFormat},
    rust_connection::RustConnection,
};

// Apps

/// Names and the files that describe them.
fn apps() -> BTreeMap<String, PathBuf> {
    let from = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let home = from("HOME").unwrap_or_default();
    let own = from("XDG_DATA_HOME").unwrap_or_else(|| format!("{home}/.local/share"));
    let shared = from("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let flatpak =
        [format!("{home}/.local/share/flatpak/exports/share"), "/var/lib/flatpak/exports/share".into(), "/var/lib/snapd/desktop".into()];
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
    // One that is open comes forward. Started again, many would open a second time.
    if is_open(name) && Desktop::connect().and_then(|d| d.bring_forward(&names(name))).unwrap_or_default() {
        return Ok(());
    }
    let id = file.file_stem().unwrap_or_default();
    let is_open = quiet("gtk-launch").arg(id).status().is_ok_and(|s| s.success())
        || quiet("gio").arg("launch").arg(&file).status().is_ok_and(|s| s.success());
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

/// What its windows call themselves, if its file says so: those of `google-chrome-stable` are "google-chrome".
fn class_in(text: &str) -> Option<String> {
    let class = text.lines().find_map(|l| l.strip_prefix("StartupWMClass="))?.trim();
    (!class.is_empty()).then(|| class.to_string())
}
/// Everything the app may call itself.
fn names(name: &str) -> Vec<String> {
    let text = apps().get(name).and_then(|file| fs::read_to_string(file).ok()).unwrap_or_default();
    program_in(&text).into_iter().chain(class_in(&text)).collect()
}

/// The name in the menu of what calls itself by its program's: "Calculator" for "gnome-calculator".
fn called(program: &str) -> String {
    static NAMES: OnceLock<BTreeMap<String, String>> = OnceLock::new();
    let names = NAMES.get_or_init(|| {
        let files = apps().into_iter().filter_map(|(name, file)| Some((name, fs::read_to_string(file).ok()?)));
        names_of_programs(files)
    });
    names.get(&program.to_lowercase()).cloned().unwrap_or_else(|| program.into())
}

fn names_of_programs(files: impl Iterator<Item = (String, String)>) -> BTreeMap<String, String> {
    let mut names = BTreeMap::new();
    for (name, text) in files {
        let Some(program) = program_in(&text) else { continue };
        // One program can have several entries. The one with options opens its settings or the like.
        if text.lines().any(|l| l.starts_with("Exec=") && !l.contains(" -")) {
            names.insert(program.to_lowercase(), name.clone());
        } else {
            names.entry(program.to_lowercase()).or_insert_with(|| name.clone());
        }
        if let Some(class) = class_in(&text) {
            names.entry(class.to_lowercase()).or_insert(name);
        }
    }
    names
}

pub fn is_open(name: &str) -> bool {
    program(name).is_some_and(|p| crate::computer::is_running(&p)) || window_program(name).is_some()
}

/// The number of the program whose window this is. Chrome's is called differently from what starts it.
fn window_program(name: &str) -> Option<u32> {
    let desktop = Desktop::connect().ok()?;
    let window = desktop.windows_of(&names(name)).ok()?.pop()?;
    desktop.numbers(window, desktop.atoms._NET_WM_PID).ok()?.first().copied().filter(|id| *id > 1)
}

/// Asks it to end, which lets it save.
pub fn close(name: &str) -> Result<()> {
    let program = program(name).ok_or_else(|| anyhow!("There is no app “{name}”."))?;
    if let Some(id) = window_program(name) {
        return if quiet("kill").args(["-TERM", &id.to_string()]).status()?.success() { Ok(()) } else { bail!("{name} didn't close.") };
    }
    if quiet("pkill").args(["-TERM", "-x", "--", &program.chars().take(15).collect::<String>()]).status()?.success() {
        Ok(())
    } else {
        bail!("{name} isn't open.")
    }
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
/// Asks the player itself, the one that plays if there are several. `false`: there is none, and a key may do it.
pub(crate) fn media(key: MediaKey) -> Result<bool> {
    const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
    const PLACE: &str = "/org/mpris/MediaPlayer2";
    in_time(async {
        let bus = Connection::session().await?;
        let mut found = None;
        for name in DBusProxy::new(&bus).await?.list_names().await? {
            if !name.starts_with("org.mpris.MediaPlayer2.") {
                continue;
            }
            let state = bus.call_method(Some(&*name), PLACE, Some(PROPERTIES), "Get", &(PLAYER, "PlaybackStatus")).await;
            let is_playing = state.is_ok_and(|s| s.body().deserialize::<Value>().is_ok_and(|v| v == Value::from("Playing")));
            if is_playing || found.is_none() {
                found = Some(name);
            }
            if is_playing {
                break;
            }
        }
        let what = match key {
            MediaKey::PlayPause => "PlayPause",
            MediaKey::Next => "Next",
            MediaKey::Previous => "Previous",
        };
        match found {
            Some(name) => bus.call_method(Some(&*name), PLACE, Some(PLAYER), what, &()).await.map(|_| true).map_err(Into::into),
            None if has_mouse_and_keys() => Ok(false),
            None => bail!("Nothing is playing."),
        }
    })
}
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

pub fn lock() -> Result<()> {
    output("loginctl", &["lock-session"]).map(|_| ())
}

// Windows

pub(crate) fn is_escape_down() -> bool {
    thread_local!(static DISPLAY: Option<RustConnection> = x11rb::connect(None).ok().map(|(c, _)| c));
    // Escape has been key 9 on every keyboard since the PC.
    DISPLAY.with(|d| d.as_ref().and_then(|c| c.query_keymap().ok()?.reply().ok()).is_some_and(|r| r.keys[1] & 2 != 0))
}

fn is_wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|d| !d.is_empty())
}

pub fn can_drive() -> bool {
    is_wayland() || std::env::var_os("DISPLAY").is_some()
}

/// Wayland keeps them for the user.
pub fn has_mouse_and_keys() -> bool {
    !is_wayland()
}

/// Nothing to ask for: every program may.
pub fn ask_to_drive() {}

/// Lets apps know that somebody will want to read them. Browsers look for that only when they start.
pub fn get_ready() {
    let _ = in_time(async { Ok(set_session_accessibility(true).await?) });
}

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        _NET_ACTIVE_WINDOW, _NET_CLIENT_LIST, _NET_CLIENT_LIST_STACKING, _NET_WM_PID,
        _NET_WM_STATE, _NET_WM_STATE_FULLSCREEN, _NET_WM_STATE_HIDDEN, _NET_WM_STATE_SKIP_TASKBAR,
    }
}

/// What X11 knows about windows.
struct Desktop {
    connection: RustConnection,
    root: u32,
    atoms: Atoms,
}

impl Desktop {
    fn connect() -> Result<Self> {
        let (connection, screen) = x11rb::connect(None)?;
        let root = connection.setup().roots[screen].root;
        let atoms = Atoms::new(&connection)?.reply()?;
        Ok(Self { connection, root, atoms })
    }

    fn numbers(&self, window: u32, property: u32) -> Result<Vec<u32>> {
        let reply = self.connection.get_property(false, window, property, AtomEnum::ANY, 0, 1024)?.reply()?;
        Ok(reply.value32().map(Iterator::collect).unwrap_or_default())
    }

    /// The program's name for itself, twice in most cases.
    fn class(&self, window: u32) -> Result<Vec<String>> {
        let class = self.connection.get_property(false, window, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 1024)?.reply()?.value;
        Ok(String::from_utf8_lossy(&class).split('\0').filter(|p| !p.is_empty()).map(String::from).collect())
    }

    /// Where it is on the screen.
    fn area(&self, window: u32) -> Result<Rect> {
        let size = self.connection.get_geometry(window)?.reply()?;
        let place = self.connection.translate_coordinates(window, self.root, 0, 0)?.reply()?;
        Ok(Rect { x: place.dst_x.into(), y: place.dst_y.into(), w: size.width.into(), h: size.height.into() })
    }

    /// The window in use and its class. While somebody writes to Raya it's the one that was in use before.
    fn active(&self) -> Result<(u32, Vec<String>)> {
        let window = self.numbers(self.root, self.atoms._NET_ACTIVE_WINDOW)?.into_iter().find(|w| *w != 0);
        let window = window.context("No window is open.")?;
        let class = self.class(window)?;
        if !is_own(&class) {
            return Ok((window, class));
        }
        // From the front to the back, without panels, the desktop and what was put away.
        for window in self.numbers(self.root, self.atoms._NET_CLIENT_LIST_STACKING)?.into_iter().rev() {
            let state = self.numbers(window, self.atoms._NET_WM_STATE)?;
            let is_aside = [self.atoms._NET_WM_STATE_HIDDEN, self.atoms._NET_WM_STATE_SKIP_TASKBAR].iter().any(|s| state.contains(s));
            let class = self.class(window)?;
            if !is_aside && !is_own(&class) {
                return Ok((window, class));
            }
        }
        bail!("No window is open.")
    }

    fn picture(&self) -> Result<Picture> {
        let (area, screen) = (self.area(self.active()?.0)?, self.area(self.root)?);
        // A window can stand partly outside.
        let (left, top) = (area.x.max(0.0), area.y.max(0.0));
        let (right, bottom) = ((area.x + area.w).min(screen.w), (area.y + area.h).min(screen.h));
        let area = Rect { x: left, y: top, w: (right - left).max(0.0), h: (bottom - top).max(0.0) };
        let (x, y, w, h) = (left as i16, top as i16, area.w as u16, area.h as u16);
        // From the whole screen: menus are windows of their own.
        let mut pixels = self.connection.get_image(ImageFormat::Z_PIXMAP, self.root, x, y, w, h, !0)?.reply()?.data;
        let row = usize::from(w) * 4;
        if pixels.len() < row * usize::from(h) {
            bail!("The window can't be seen.");
        }
        for window in self.numbers(self.root, self.atoms._NET_CLIENT_LIST)? {
            if self.class(window).is_ok_and(|c| is_own(&c)) {
                cover(&mut pixels, row, area, self.area(window)?);
            }
        }
        Picture::new(&pixels, w.into(), h.into(), row, area)
    }

    /// Whether the program had a window to bring to the front.
    fn bring_forward(&self, names: &[String]) -> Result<bool> {
        // The last one was opened last.
        let Some(window) = self.windows_of(names)?.pop() else { return Ok(false) };
        // 2: at the user's own wish.
        let event = ClientMessageEvent::new(32, window, self.atoms._NET_ACTIVE_WINDOW, [2, 0, 0, 0, 0]);
        let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        self.connection.send_event(false, self.root, mask, event)?.check()?;
        Ok(true)
    }

    /// The windows of a program that calls itself by one of these names.
    fn windows_of(&self, names: &[String]) -> Result<Vec<u32>> {
        let mut windows = self.numbers(self.root, self.atoms._NET_CLIENT_LIST)?;
        windows.retain(|w| self.class(*w).is_ok_and(|class| class.iter().any(|c| names.iter().any(|n| n.eq_ignore_ascii_case(c)))));
        Ok(windows)
    }
}

fn is_own(class: &[String]) -> bool {
    class.iter().any(|c| c.eq_ignore_ascii_case("raya"))
}

/// Whether the window in use fills the whole screen.
pub fn is_full_screen() -> bool {
    let look = || {
        let desktop = Desktop::connect()?;
        let state = desktop.numbers(desktop.active()?.0, desktop.atoms._NET_WM_STATE)?;
        anyhow::Ok(state.contains(&desktop.atoms._NET_WM_STATE_FULLSCREEN))
    };
    !is_wayland() && look().unwrap_or(false)
}

pub fn front_app() -> Option<String> {
    if is_wayland() {
        let find = async { Some(active(AccessibilityConnection::new().await.ok()?.connection()).await?.name) };
        let late = async {
            async_io::Timer::after(Duration::from_millis(700)).await;
            None
        };
        return block_on(or(find, late));
    }
    let (_, class) = Desktop::connect().ok()?.active().ok()?;
    Some(called(class.last()?))
}

/// Wayland shows programs nothing without asking the user each time, and clicking a place isn't possible there anyway.
pub fn can_see() -> bool {
    !is_wayland() && std::env::var_os("DISPLAY").is_some()
}

/// Nothing to ask for: every program may.
pub fn ask_to_see() {}

pub fn picture() -> Result<Picture> {
    if !can_see() {
        bail!("Wayland lets no program see the screen.");
    }
    Desktop::connect()?.picture()
}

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

struct Active {
    app: ObjectRefOwned,
    name: String,
    window: ObjectRefOwned,
}

/// The app and the window in use, without Raya's own.
async fn active(bus: &Connection) -> Option<Active> {
    let registry = AccessibleProxy::builder(bus).destination("org.a11y.atspi.Registry").ok()?;
    let registry = registry.path("/org/a11y/atspi/accessible/root").ok()?.cache_properties(CacheProperties::No).build().await.ok()?;
    for app in registry.get_children().await.ok()? {
        let Ok(proxy) = accessible(bus, &app).await else { continue };
        let name = proxy.name().await.unwrap_or_default();
        if name.eq_ignore_ascii_case("raya") {
            continue;
        }
        for window in proxy.get_children().await.unwrap_or_default() {
            let Ok(proxy) = accessible(bus, &window).await else { continue };
            if proxy.get_state().await.is_ok_and(|s| s.contains(State::Active)) {
                return Some(Active { app, name: called(&name), window });
            }
        }
    }
    None
}

/// Browsers, and the many apps made of one, look only when they start whether somebody wants to read them.
async fn is_too_early(bus: &Connection) -> Result<bool> {
    if is_wayland() {
        return Ok(false);
    }
    let desktop = Desktop::connect()?;
    let process = *desktop.numbers(desktop.active()?.0, desktop.atoms._NET_WM_PID)?.first().context("no process")?;
    let program = fs::read_link(format!("/proc/{process}/exe"))?;
    let folder = program.parent().and_then(|f| f.strip_prefix("/").ok()).context("no folder")?;
    // Seen the way the program itself sees it: a Snap has folders of its own.
    let folder = PathBuf::from(format!("/proc/{process}/root")).join(folder);
    if !["libxul.so", "resources.pak"].iter().any(|part| folder.join(part).exists()) {
        return Ok(false);
    }
    let all = DBusProxy::new(bus).await?;
    for name in all.list_names().await? {
        if all.get_connection_unix_process_id(name.into()).await.is_ok_and(|p| p == process) {
            return Ok(false);
        }
    }
    Ok(true)
}

async fn read() -> Result<Screen> {
    // Many apps offer nothing until somebody says that it's needed.
    let _ = set_session_accessibility(true).await;
    let connection = AccessibilityConnection::new().await.context("Accessibility is off on this desktop.")?;
    let bus = connection.connection();
    let Some(Active { app, name, window: at }) = active(bus).await else {
        if is_too_early(bus).await.unwrap_or(false) {
            bail!("This app was started before it could be read. Close it and open it again.");
        }
        bail!("No window is open, or the one in front can't be read.");
    };
    let (app, window) = (accessible(bus, &app).await?, accessible(bus, &at).await?);
    let title = window.name().await.unwrap_or_default();
    let area = rect(bus, &at).await.unwrap_or_default();
    let end = Instant::now() + Duration::from_millis(2_500);
    let is_gtk4 = is_gtk4(bus, &app).await;
    // Chrome and everything made of it build this only when somebody asks for attributes, as screen readers do. Then it takes a
    // moment.
    let is_chromium = toolkit(bus, &app).await.is_some_and(|(name, _)| name.eq_ignore_ascii_case("chromium"));
    let is_awaited = is_chromium && window.get_attributes().await.is_ok() && is_first_look(app.inner().destination());
    let mut found = walk(bus, &window, area, is_gtk4, end).await;
    while is_awaited && !found.has_page && Instant::now() < end {
        async_io::Timer::after(Duration::from_millis(100)).await;
        found = walk(bus, &window, area, is_gtk4, end).await;
    }
    let (mut items, things): (Vec<_>, Vec<_>) = found.items.into_iter().unzip();
    let things = if is_wayland() || is_gtk4 { things } else { vec![] };
    if let Some(at) = written(&things) {
        focus_on(&mut items, things.iter().position(|t| *t == at));
    }
    *PLACELESS.lock().unwrap_or_else(|e| e.into_inner()) = things;
    Ok(Screen { app: name, title, items })
}

/// The things of the window that was read last, if it doesn't tell where they are: GTK 4 answers with zeros, and on Wayland no
/// app knows where its window is.
static PLACELESS: Mutex<Vec<ObjectRefOwned>> = Mutex::new(vec![]);

/// The one that was written into since then. What is written next, and Enter, go there.
static WRITTEN: Mutex<Option<ObjectRefOwned>> = Mutex::new(None);

/// For a new request the user may have chosen another place.
pub(crate) fn forget_written() {
    *WRITTEN.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn written(things: &[ObjectRefOwned]) -> Option<ObjectRefOwned> {
    WRITTEN.lock().unwrap_or_else(|e| e.into_inner()).clone().filter(|w| things.contains(w))
}

/// Whether Enter may be pressed without asking depends on what has the focus. That has to be what Enter will really go to: in
/// GTK 4 the focus doesn't follow what is written.
fn focus_on(items: &mut [Item], n: Option<usize>) {
    for (at, item) in items.iter_mut().enumerate() {
        item.is_focused = Some(at) == n;
    }
}

fn placeless(n: usize) -> Option<ObjectRefOwned> {
    PLACELESS.lock().unwrap_or_else(|e| e.into_inner()).get(n - 1).cloned()
}

/// Asks the app itself to press the `n`th thing, or to put the cursor there. `false`: it has a place, and the mouse can do it.
pub(crate) fn press(n: usize, role: Role, how: Click) -> Result<bool> {
    let Some(at) = placeless(n) else { return Ok(false) };
    if how == Click::Right {
        bail!("This app has no right click for Raya. Its menus and buttons work.");
    }
    forget_written();
    in_time(async {
        let connection = AccessibilityConnection::new().await?;
        let bus = connection.connection();
        // What a field does when it's pressed is what Enter does.
        if role != Role::Field && act(bus, &at, PRESSES).await? {
            return Ok(true);
        }
        let thing = ComponentProxy::builder(bus).destination(at.name().context("It's gone.")?.to_owned())?.path(at.path().to_owned())?;
        let is_there = thing.cache_properties(CacheProperties::No).build().await?.grab_focus().await;
        if is_there.unwrap_or_default() { Ok(true) } else { bail!("This app doesn't let it be pressed.") }
    })
}

/// What GTK, Qt, Firefox and Chromium call a click. Things can do a lot more, and in any order.
const PRESSES: &[&str] = &["click", "press", "activate", "jump", "toggle", "select", "open", "check", "uncheck", "dodefault"];

/// Has a thing do the first of these that it can.
async fn act(bus: &Connection, at: &ObjectRefOwned, wanted: &[&str]) -> Result<bool> {
    let thing = ActionProxy::builder(bus).destination(at.name().context("It's gone.")?.to_owned())?.path(at.path().to_owned())?;
    let thing = thing.cache_properties(CacheProperties::No).build().await?;
    let mut names = vec![];
    for n in 0..thing.n_actions().await.unwrap_or(0) {
        names.push(thing.get_name(n).await.unwrap_or_default());
    }
    match which(&names, wanted) {
        Some(n) => Ok(thing.do_action(n as i32).await?),
        None => Ok(false),
    }
}

fn which(names: &[String], wanted: &[&str]) -> Option<usize> {
    wanted.iter().find_map(|w| names.iter().position(|n| n.eq_ignore_ascii_case(w)))
}

fn in_time<T>(ask: impl Future<Output = Result<T>>) -> Result<T> {
    let late = async {
        async_io::Timer::after(Duration::from_secs(3)).await;
        Err(anyhow!("The app doesn't answer."))
    };
    block_on(or(ask, late))
}

/// Hands text to the app: into the `n`th thing, or into what is chosen. `false`: it can be typed.
pub(crate) fn write(n: Option<usize>, text: &str, replaces: bool) -> Result<bool> {
    let named = n.and_then(placeless);
    let things = PLACELESS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if named.is_none() && !is_wayland() && (n.is_some() || written(&things).is_none()) {
        return Ok(false);
    }
    in_time(async {
        let connection = AccessibilityConnection::new().await?;
        let bus = connection.connection();
        let is_named = named.is_some();
        let at = match named {
            Some(at) => at,
            None => chosen(bus).await?,
        };
        let (name, path) = (at.name().context("It's gone.")?.to_owned(), at.path().to_owned());
        let field = EditableTextProxy::builder(bus).destination(name.clone())?.path(path.clone())?;
        let field = field.cache_properties(CacheProperties::No).build().await?;
        let written = TextProxy::builder(bus).destination(name.clone())?.path(path.clone())?;
        let written = written.cache_properties(CacheProperties::No).build().await?;
        let length = written.character_count().await.unwrap_or(0);
        let result = if replaces || length == 0 {
            field.set_text_contents(text).await
        } else {
            // A document that was named is added to; what is chosen already is written to where the cursor is.
            let place = if is_named { length } else { written.caret_offset().await.unwrap_or(length) };
            // GTK counts bytes here, Qt letters.
            let size = if is_qt(bus, &at).await { text.chars().count() } else { text.len() };
            field.insert_text(place, text, size as i32).await
        };
        if !result? {
            bail!("This app takes no text from other programs.");
        }
        // Not every app allows it, and none needs it to be written into.
        let part = ComponentProxy::builder(bus).destination(name)?.path(path)?.cache_properties(CacheProperties::No).build().await?;
        let _ = part.grab_focus().await;
        *WRITTEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(at);
        Ok(true)
    })
}

/// Enter, the one key that means something without a keyboard. `false`: there is one, and it does it.
pub(crate) fn press_key(keys: &str) -> Result<bool> {
    let things = PLACELESS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if !is_wayland() && (keys != "enter" || written(&things).is_none()) {
        forget_written();
        return Ok(false);
    }
    if keys != "enter" {
        bail!("Wayland lets no program press keys. Click things instead.");
    }
    let is_long = in_time(async {
        let connection = AccessibilityConnection::new().await?;
        let bus = connection.connection();
        let at = chosen(bus).await?;
        if accessible(bus, &at).await?.get_state().await?.contains(State::MultiLine) {
            return Ok(true);
        }
        if act(bus, &at, &["activate"]).await? { Ok(false) } else { bail!("Enter does nothing there.") }
    })?;
    if is_long { write(None, "\n", false) } else { Ok(true) }
}

/// What was written into last, or else what has the focus in the window that was read last.
async fn chosen(bus: &Connection) -> Result<ObjectRefOwned> {
    let things = PLACELESS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(at) = written(&things) {
        return Ok(at);
    }
    for at in things {
        if accessible(bus, &at).await?.get_state().await.is_ok_and(|s| s.contains(State::Focused)) {
            return Ok(at);
        }
    }
    bail!("Nothing in the window is chosen to write to.")
}

async fn is_qt(bus: &Connection, at: &ObjectRefOwned) -> bool {
    let kit = async {
        let app = accessible(bus, at).await.ok()?.get_application().await.ok()?;
        let app = ApplicationProxy::builder(bus).destination(app.name()?.to_owned()).ok()?.path(app.path().to_owned()).ok()?;
        app.cache_properties(CacheProperties::No).build().await.ok()?.toolkit_name().await.ok()
    };
    kit.await.is_some_and(|k| k.eq_ignore_ascii_case("qt"))
}

async fn is_gtk4(bus: &Connection, app: &AccessibleProxy<'_>) -> bool {
    toolkit(bus, app).await.is_some_and(|(name, version)| name.eq_ignore_ascii_case("gtk") && version.starts_with('4'))
}

/// What the app is made with, and of which version.
async fn toolkit(bus: &Connection, app: &AccessibleProxy<'_>) -> Option<(String, String)> {
    let (name, path) = (app.inner().destination().to_owned(), app.inner().path().to_owned());
    let app = ApplicationProxy::builder(bus).destination(name).ok()?.path(path).ok()?;
    let app = app.cache_properties(CacheProperties::No).build().await.ok()?;
    Some((app.toolkit_name().await.ok()?, app.version().await.ok()?))
}

async fn rect(bus: &Connection, at: &ObjectRefOwned) -> Option<Rect> {
    let part = ComponentProxy::builder(bus).destination(at.name()?.to_owned()).ok()?.path(at.path().to_owned()).ok()?;
    let part = part.cache_properties(CacheProperties::No).build().await.ok()?;
    let (x, y, w, h) = part.get_extents(CoordType::Screen).await.ok()?;
    Some(Rect { x: x.into(), y: y.into(), w: w.into(), h: h.into() })
}

async fn content(bus: &Connection, at: &ObjectRefOwned) -> Option<String> {
    let mut whole = String::new();
    let mut waiting = vec![Part::Of(at.clone())];
    // Paragraphs in a field are things of their own. In the text there's a sign where each of them stands.
    for _ in 0..200 {
        let of = match waiting.pop() {
            Some(Part::Text(text)) => {
                whole.push_str(&text);
                continue;
            }
            Some(Part::Of(of)) => of,
            None => break,
        };
        let Some(text) = own_text(bus, &of).await else { continue };
        let mut inside = match text.contains(STANDS_FOR) {
            true => accessible(bus, &of).await.ok()?.get_children().await.unwrap_or_default(),
            false => vec![],
        }
        .into_iter();
        let mut parts = vec![];
        for (n, piece) in text.split(STANDS_FOR).enumerate() {
            if n > 0 {
                parts.push(Part::Text(" ".into()));
                parts.extend(inside.next().map(Part::Of));
            }
            parts.push(Part::Text(piece.into()));
        }
        waiting.extend(parts.into_iter().rev());
    }
    Some(whole)
}

const STANDS_FOR: char = '\u{fffc}';

enum Part {
    Text(String),
    Of(ObjectRefOwned),
}

async fn own_text(bus: &Connection, at: &ObjectRefOwned) -> Option<String> {
    let text = TextProxy::builder(bus).destination(at.name()?.to_owned()).ok()?.path(at.path().to_owned()).ok()?;
    let text = text.cache_properties(CacheProperties::No).build().await.ok()?;
    // Firefox gives nothing at all when asked for more than there is.
    let length = text.character_count().await.ok()?;
    text.get_text(0, length.min(2_000)).await.ok()
}

/// Whether the first thing it does is a click. In Firefox every part of a page does something, but most of it has no name.
async fn is_pressable(bus: &Connection, at: &ObjectRefOwned) -> bool {
    let name = async {
        let thing = ActionProxy::builder(bus).destination(at.name()?.to_owned()).ok()?.path(at.path().to_owned()).ok()?;
        thing.cache_properties(CacheProperties::No).build().await.ok()?.get_name(0).await.ok()
    };
    name.await.is_some_and(|name| which(&[name], PRESSES).is_some())
}

struct Found {
    items: Vec<(Item, ObjectRefOwned)>,
    /// A web page with something in it.
    has_page: bool,
}

/// Everything in a window, in the order in which it's read.
async fn walk(bus: &Connection, window: &AccessibleProxy<'_>, area: Rect, is_gtk4: bool, end: Instant) -> Found {
    let mut items = vec![];
    let mut has_page = false;
    let mut menus = vec![];
    let mut left = 1_500;
    // The next one is at the end.
    let mut waiting: Vec<Next> = window.get_children().await.unwrap_or_default().into_iter().rev().map(Next::Look).collect();
    while let Some(next) = waiting.pop() {
        let at = match next {
            Next::Look(at) => at,
            Next::Ends(start) => {
                settle(&mut items, start);
                continue;
            }
        };
        if left == 0 || Instant::now() > end {
            // Whatever has begun still ends.
            continue;
        }
        left -= 1;
        let Ok(element) = accessible(bus, &at).await else { continue };
        let (Ok(kind), Ok(state)) = (element.get_role().await, element.get_state().await) else { continue };
        // What is on another tab or in a closed menu.
        if !state.contains(State::Showing) {
            continue;
        }
        has_page |= kind == Kind::DocumentWeb && element.child_count().await.is_ok_and(|n| n > 0);
        let mut role = role(kind);
        // GTK 4 puts the button of a menu, and the menu once it's open, into another button, which does nothing itself.
        if is_gtk4 && kind == Kind::Button {
            let inner = element.get_children().await.unwrap_or_default();
            if let Some(first) = inner.first()
                && let Ok(first) = accessible(bus, first).await
                && first.get_role().await.is_ok_and(|kind| kind == Kind::ToggleButton)
            {
                menus.push(inner[0].clone());
                waiting.extend(inner.into_iter().rev().map(Next::Look));
                continue;
            }
        }
        if menus.contains(&at) {
            role = Some(Role::Button);
        }
        // On web pages anything can be pressed, if it says so.
        if kind == Kind::Section && is_pressable(bus, &at).await {
            role = Some(Role::Button);
        }
        // One opens it and chooses, unless there's something to write.
        if kind == Kind::ComboBox && !state.contains(State::Editable) {
            role = Some(Role::Menu);
        }
        // What's written on a button is its name already. A tab, though, holds everything that's on it, a paragraph its links, and
        // a list that's open what there is to choose.
        if matches!(kind, Kind::Section | Kind::ComboBox) || !matches!(role, Some(Role::Button | Role::Link | Role::Checkbox | Role::Field))
        {
            if role == Some(Role::Row) || kind == Kind::Section && role.is_some() {
                waiting.push(Next::Ends(items.len()));
            }
            waiting.extend(element.get_children().await.unwrap_or_default().into_iter().rev().map(Next::Look));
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
            Role::Menu if kind == Kind::ComboBox => picked(bus, &element).await.unwrap_or_default(),
            Role::Checkbox => {
                if state.contains(State::Checked) || state.contains(State::Pressed) {
                    "on".into()
                } else {
                    "off".into()
                }
            }
            _ => String::new(),
        };
        if name.is_empty() && (role == Role::Text || kind == Kind::Section) {
            // What stands in between is read by itself.
            name = own_text(bus, &at).await.unwrap_or_default().replace(STANDS_FOR, " ").trim().to_string();
        }
        if name.is_empty() {
            name = element.description().await.unwrap_or_default().trim().to_string();
        }
        if !name.is_empty() || matches!(role, Role::Field | Role::Checkbox) {
            items.push((Item { role, name, value, rect, is_secret, is_focused: state.contains(State::Focused) }, at));
        }
    }
    Found { items, has_page }
}

/// What is chosen in a drop-down list. Firefox tells it in an attribute, Chromium only as the chosen part of the list inside.
async fn picked(bus: &Connection, list: &AccessibleProxy<'_>) -> Option<String> {
    if let Some(value) = list.get_attributes().await.ok().and_then(|mut all| all.remove("valuetext")) {
        return Some(value);
    }
    let inner = list.get_children().await.ok()?.into_iter().next()?;
    let inside = SelectionProxy::builder(bus).destination(inner.name()?.to_owned()).ok()?.path(inner.path().to_owned()).ok()?;
    let inside = inside.cache_properties(CacheProperties::No).build().await.ok()?;
    accessible(bus, &inside.get_selected_child(0).await.ok()?).await.ok()?.name().await.ok()
}

enum Next {
    Look(ObjectRefOwned),
    /// Everything in the row that began with this item has been read.
    Ends(usize),
}

/// A row is what's written in it. If there is something to press inside, that counts, not the row.
fn settle<T>(items: &mut Vec<(Item, T)>, start: usize) {
    let is_row = |i: &Item| matches!(i.role, Role::Row | Role::Button);
    if !items.get(start).is_some_and(|(row, _)| is_row(row)) {
        return;
    }
    let is_plain = items[start + 1..].iter().all(|(i, _)| matches!(i.role, Role::Text | Role::Heading | Role::Other));
    if is_plain {
        items.truncate(start + 1);
    } else {
        items.remove(start);
    }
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

/// X11 finds the key of a letter in any of the user's layouts.
pub(crate) fn key_of(_: char) -> Option<u32> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enter_is_judged_by_where_it_goes() {
        let item = |name: &str, is_focused| Item {
            role: Role::Field,
            name: name.into(),
            value: String::new(),
            rect: Rect::default(),
            is_secret: false,
            is_focused,
        };
        let mut screen =
            Screen { app: "Telegram".into(), title: String::new(), items: vec![item("Search", true), item("Write a message", false)] };
        focus_on(&mut screen.items, Some(1));
        assert_eq!(screen.focused().map(|i| i.name.as_str()), Some("Write a message"));
        let enter = raya_core::steps::Step::Press { keys: "enter".into() };
        assert!(matches!(raya_core::risk::judge(&enter, &screen), raya_core::risk::Verdict::Ask(_)));
    }

    #[test]
    fn a_row_gives_way_to_what_can_be_pressed_in_it() {
        let item = |role, name: &str| {
            (Item { role, name: name.into(), value: String::new(), rect: Rect::default(), is_secret: false, is_focused: false }, ())
        };
        let left = |inside: &[(Item, ())]| {
            let mut items = vec![item(Role::Button, "before"), item(Role::Row, "row")];
            items.extend(inside.iter().cloned());
            settle(&mut items, 1);
            items.into_iter().map(|(i, _)| i.name).collect::<Vec<_>>()
        };
        assert_eq!(left(&[item(Role::Text, "a"), item(Role::Text, "b")]), ["before", "row"]);
        assert_eq!(left(&[item(Role::Text, "a"), item(Role::Link, "b")]), ["before", "a", "b"]);
        assert_eq!(left(&[]), ["before", "row"]);
    }

    #[test]
    fn a_thing_is_pressed_by_what_it_calls_a_click() {
        let names = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        assert_eq!(which(&names(&["spelling.enabled", "text.undo", "Press"]), PRESSES), Some(2));
        assert_eq!(which(&names(&["expand or contract", "edit", "activate"]), PRESSES), Some(2));
        assert_eq!(which(&names(&["buffer.delete-line"]), PRESSES), None, "nothing else is ever done");
    }

    #[test]
    fn what_an_app_is_called() {
        let file = "[Desktop Entry]\nType=Application\nName=Text Editor\nName[ru]=Редактор\nExec=env A=b /usr/bin/gedit %U\n[Desktop Action new]\nName=New Window\n";
        assert_eq!(name_in(file).as_deref(), Some("Text Editor"));
        assert_eq!(name_in(&file.replace("Type=", "NoDisplay=true\nType=")), None);
        assert_eq!(name_in(&file.replace("Application", "Link")), None);
        assert_eq!(program_in(file).as_deref(), Some("gedit"));
    }

    #[test]
    fn a_program_is_called_after_its_main_entry() {
        let entries = [
            ("Mousepad", "Exec=mousepad %U\n[Desktop Action p]\nExec=mousepad --preferences\n"),
            ("Text Editor Settings", "Exec=mousepad --preferences\n"),
            ("Only One", "Exec=/usr/bin/One --new-window\n"),
        ];
        let names = names_of_programs(entries.iter().map(|(n, t)| (n.to_string(), t.to_string())));
        assert_eq!((names["mousepad"].as_str(), names["one"].as_str()), ("Mousepad", "Only One"));
        let chrome = "Exec=/usr/bin/google-chrome-stable %U\nStartupWMClass=google-chrome\n";
        let names = names_of_programs([("Google Chrome".to_string(), chrome.to_string())].into_iter());
        assert_eq!((names["google-chrome-stable"].as_str(), names["google-chrome"].as_str()), ("Google Chrome", "Google Chrome"));
    }

    #[test]
    fn how_loud() {
        assert_eq!(parse_volume("Volume: 0.40"), Some((40, false)));
        assert_eq!(parse_volume("Volume: 1.20 [MUTED]"), Some((100, true)));
        assert_eq!(parse_volume(""), None);
    }
}
