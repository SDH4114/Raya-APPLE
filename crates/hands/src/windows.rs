//! Windows.

use crate::{
    computer::is_first_look,
    picture::{Picture, cover},
    quiet,
};
use anyhow::{Context, Result, anyhow, bail};
use raya_core::screen::{Item, Rect, Role, Screen};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::Stdio,
    sync::OnceLock,
    thread,
    time::{Duration, Instant},
};
use uiautomation::{
    UIAutomation, UIElement,
    controls::ControlType,
    types::{Handle, TreeScope, UIProperty},
};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, RECT, WPARAM},
        Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject,
            GetDC, ReleaseDC, SRCCOPY, SelectObject,
        },
        Media::Audio::{Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender},
        System::{
            Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
            Shutdown::LockWorkStation,
        },
        UI::{
            Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE},
            WindowsAndMessaging::{
                EnumWindows, GetClassNameW, GetForegroundWindow, GetSystemMetrics, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId,
                IsIconic, IsWindowVisible, MB_ICONWARNING, MB_SETFOREGROUND, MessageBoxW, PostMessageW, SM_CXVIRTUALSCREEN,
                SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_RESTORE, SetForegroundWindow, ShowWindow, WM_CLOSE,
            },
        },
    },
    core::{BOOL, HSTRING, w},
};

/// The system's own message, for when Raya's window can't be there. Returns once it's closed.
pub fn alert(text: &str) {
    // SAFETY: both texts live until the call is over.
    unsafe { MessageBoxW(None, &HSTRING::from(text), w!("Raya"), MB_ICONWARNING | MB_SETFOREGROUND) };
}

// Apps

/// What opens an app: a shortcut from the start menu, or what the shell calls it.
#[derive(Clone)]
enum App {
    Shortcut(PathBuf),
    Shell(String),
}

fn apps() -> &'static BTreeMap<String, App> {
    static APPS: OnceLock<BTreeMap<String, App>> = OnceLock::new();
    APPS.get_or_init(|| {
        let mut found = BTreeMap::new();
        for (name, target) in [
            ("Notepad", "notepad.exe"),
            ("Calculator", "calc.exe"),
            ("File Explorer", "explorer.exe"),
            ("Settings", "ms-settings:"),
            ("cmd", "cmd.exe"),
        ] {
            found.insert(name.to_string(), App::Shell(target.into()));
        }
        // Those from the store have no shortcuts; only PowerShell lists them.
        for (name, id) in from_store() {
            found.insert(name, App::Shell(format!("shell:AppsFolder\\{id}")));
        }
        for folder in ["ProgramData", "APPDATA"].iter().filter_map(std::env::var_os) {
            shortcuts(&PathBuf::from(folder).join("Microsoft/Windows/Start Menu/Programs"), 0, &mut found);
        }
        found
    })
}

fn shortcuts(folder: &Path, depth: usize, found: &mut BTreeMap<String, App>) {
    for path in std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()) {
        if path.is_dir() && depth < 3 {
            shortcuts(&path, depth + 1, found);
        } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")) {
            let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            if !name.to_lowercase().contains("uninstall") {
                found.insert(name, App::Shortcut(path));
            }
        }
    }
}

fn from_store() -> Vec<(String, String)> {
    let script = "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-StartApps | ForEach-Object { $_.Name + \"`t\" + $_.AppID }";
    let result = quiet("powershell").args(["-NoProfile", "-NonInteractive", "-Command", script]).stdout(Stdio::piped()).output();
    let text = result.map(|r| String::from_utf8_lossy(&r.stdout).into_owned()).unwrap_or_default();
    text.lines().filter_map(|l| l.split_once('\t')).map(|(n, id)| (n.trim().into(), id.trim().into())).collect()
}

pub fn installed() -> Vec<String> {
    apps().keys().cloned().chain(["browser".into()]).collect()
}

pub fn open(name: &str) -> Result<()> {
    if name == "browser" {
        return crate::open_address("https://www.google.com");
    }
    // One that is open comes forward. Started again, many would open a second time.
    if let Some((window, _)) = windows().into_iter().find(|(_, title)| is_of(title, name)) {
        // SAFETY: a window that is gone by now only gives an error.
        let is_there = unsafe {
            if IsIconic(window).as_bool() {
                let _ = ShowWindow(window, SW_RESTORE);
            }
            SetForegroundWindow(window).as_bool()
        };
        if is_there {
            return Ok(());
        }
    }
    let mut command = quiet("explorer.exe");
    match apps().get(name).ok_or_else(|| anyhow!("There is no app “{name}”."))? {
        App::Shortcut(path) => command.arg(path),
        App::Shell(target) => command.arg(target),
    };
    // It says 1 even when all went well.
    command.status().map(|_| ()).with_context(|| format!("{name} didn't open."))
}

/// Windows that people see, with their titles.
fn windows() -> Vec<(HWND, String)> {
    unsafe extern "system" fn each(window: HWND, list: LPARAM) -> BOOL {
        // SAFETY: `list` is the vector below, which waits for this to end.
        unsafe {
            let list = &mut *(list.0 as *mut Vec<(HWND, String)>);
            let title = title(window);
            if IsWindowVisible(window).as_bool() && !title.is_empty() {
                list.push((window, title));
            }
        }
        true.into()
    }
    let mut list: Vec<(HWND, String)> = vec![];
    // SAFETY: the function is called only until this call is over.
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut list as isize)) };
    list
}

fn is_own(window: HWND) -> bool {
    let mut process = 0;
    // SAFETY: the number lives until the call is over.
    unsafe { GetWindowThreadProcessId(window, Some(&raw mut process)) };
    process == std::process::id()
}

fn title(window: HWND) -> String {
    let mut buffer = [0u16; 512];
    // SAFETY: the buffer's length goes along with it.
    let length = unsafe { GetWindowTextW(window, &mut buffer) };
    String::from_utf16_lossy(&buffer[..length.max(0) as usize])
}

/// "Document - Notepad" is Notepad's.
fn is_of(title: &str, name: &str) -> bool {
    let (title, name) = (title.to_lowercase(), name.to_lowercase());
    title == name || [" - ", " – ", " — "].iter().any(|dash| title.rsplit_once(dash).is_some_and(|(_, app)| app == name))
}

pub fn is_open(name: &str) -> bool {
    windows().iter().any(|(_, title)| is_of(title, name)) || crate::computer::is_running(name)
}

/// Closes its windows as their cross does: the app can still ask about unsaved changes.
pub fn close(name: &str) -> Result<()> {
    let found: Vec<HWND> = windows().into_iter().filter(|(_, title)| is_of(title, name)).map(|(window, _)| window).collect();
    if found.is_empty() {
        bail!("{name} isn't open.");
    }
    for window in found {
        // SAFETY: a window that is gone by now only gives an error.
        unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0))? };
    }
    Ok(())
}

// Sound and the screen's lock

fn speaker() -> Result<IAudioEndpointVolume> {
    // SAFETY: plain calls; what they give releases itself. A thread that was set up before says so, which is no error here.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        Ok(all.GetDefaultAudioEndpoint(eRender, eConsole)?.Activate(CLSCTX_ALL, None)?)
    }
}

pub fn volume() -> Result<(u8, bool)> {
    let speaker = speaker()?;
    // SAFETY: plain calls.
    unsafe { Ok(((speaker.GetMasterVolumeLevelScalar()? * 100.0).round().clamp(0.0, 100.0) as u8, speaker.GetMute()?.as_bool())) }
}
pub fn set_volume(level: u8) -> Result<()> {
    // SAFETY: a plain call; the second value may be nothing.
    unsafe { speaker()?.SetMasterVolumeLevelScalar(f32::from(level.min(100)) / 100.0, std::ptr::null())? };
    Ok(())
}
pub fn set_muted(is_muted: bool) -> Result<()> {
    // SAFETY: as above.
    unsafe { speaker()?.SetMute(is_muted, std::ptr::null())? };
    Ok(())
}
pub fn lock() -> Result<()> {
    // SAFETY: takes nothing.
    unsafe { LockWorkStation()? };
    Ok(())
}

// Windows, through the interface made for screen readers

pub(crate) fn is_escape_down() -> bool {
    // SAFETY: takes a number. The highest bit says that the key is down.
    unsafe { GetAsyncKeyState(VK_ESCAPE.0.into()) < 0 }
}

pub fn has_mouse_and_keys() -> bool {
    true
}

pub fn can_drive() -> bool {
    true
}

/// There is nothing to ask for: every program may, except in windows of those run as administrator.
pub fn ask_to_drive() {}

/// The app's name is at the end of most titles.
fn app_of(title: &str) -> String {
    [" - ", " – ", " — "].iter().find_map(|dash| title.rsplit_once(dash)).map_or(title, |(_, app)| app).to_string()
}

pub fn front_app() -> Option<String> {
    windows().into_iter().find(|(w, _)| !is_own(*w)).map(|(_, title)| app_of(&title))
}

// The screen as a picture

pub fn can_see() -> bool {
    true
}

/// Nothing to ask for: every program may.
pub fn ask_to_see() {}

fn area(window: HWND) -> Rect {
    let mut r = RECT::default();
    // SAFETY: the place for the answer lives until the call is over. A window that is gone by now leaves it at zero.
    let _ = unsafe { GetWindowRect(window, &mut r) };
    Rect { x: r.left.into(), y: r.top.into(), w: (r.right - r.left).into(), h: (r.bottom - r.top).into() }
}

/// The part of the screen with the front window, menus over it included.
pub fn picture() -> Result<Picture> {
    let all = windows();
    let front = all.iter().map(|(w, _)| *w).find(|w| !is_own(*w)).context("No window is open.")?;
    let whole = area(front);
    // SAFETY: takes numbers only.
    let screen =
        unsafe { [SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN].map(|m| f64::from(GetSystemMetrics(m))) };
    // A window can stand partly outside.
    let (left, top) = (whole.x.max(screen[0]), whole.y.max(screen[1]));
    let (right, bottom) = ((whole.x + whole.w).min(screen[0] + screen[2]), (whole.y + whole.h).min(screen[1] + screen[3]));
    let area_seen = Rect { x: left, y: top, w: (right - left).max(0.0), h: (bottom - top).max(0.0) };
    let (w, h) = (area_seen.w as usize, area_seen.h as usize);
    if w == 0 || h == 0 {
        bail!("The window can't be seen.");
    }
    let mut pixels = copy(left as i32, top as i32, w, h)?;
    for (own, _) in all.iter().filter(|(w, _)| is_own(*w)) {
        cover(&mut pixels, w * 4, area_seen, area(*own));
    }
    Picture::new(&pixels, w, h, w * 4, area_seen)
}

/// So much of the screen, from the top down, four bytes a point.
fn copy(x: i32, y: i32, w: usize, h: usize) -> Result<Vec<u8>> {
    let header = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: w as i32,
        // Below zero: the first row is the top one.
        biHeight: -(h as i32),
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB.0,
        ..Default::default()
    };
    let info = BITMAPINFO { bmiHeader: header, ..Default::default() };
    // SAFETY: what is made here is released here. The bitmap has room for w × h points of four bytes and is read before it goes.
    unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let mut bits = std::ptr::null_mut();
        let result = CreateDIBSection(Some(screen), &info, DIB_RGB_COLORS, &mut bits, None, 0).and_then(|bitmap| {
            let old = SelectObject(memory, bitmap.into());
            let result = BitBlt(memory, 0, 0, w as i32, h as i32, Some(screen), x, y, SRCCOPY);
            let pixels = result.map(|()| std::slice::from_raw_parts(bits.cast::<u8>(), w * h * 4).to_vec());
            SelectObject(memory, old);
            let _ = DeleteObject(bitmap.into());
            pixels
        });
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        Ok(result?)
    }
}

const ASKED: &[UIProperty] = &[
    UIProperty::Name,
    UIProperty::ControlType,
    UIProperty::BoundingRectangle,
    UIProperty::IsOffscreen,
    UIProperty::IsPassword,
    UIProperty::HasKeyboardFocus,
    UIProperty::ValueValue,
    UIProperty::ToggleToggleState,
    UIProperty::HelpText,
];

/// The front window. All of it comes in one answer: asking for each part would take seconds.
pub fn front() -> Result<Screen> {
    // SAFETY: takes nothing.
    let mut window = unsafe { GetForegroundWindow() };
    if window.is_invalid() || is_own(window) {
        // The one under Raya's, brought to the front so that typing goes there too.
        window = windows().into_iter().map(|(w, _)| w).find(|w| !is_own(*w)).context("No window is open.")?;
        // SAFETY: a window that is gone by now only gives an error.
        let _ = unsafe { SetForegroundWindow(window) };
    }
    let automation = UIAutomation::new()?;
    let request = automation.create_cache_request()?;
    for property in ASKED {
        request.add_property(*property)?;
    }
    request.set_tree_scope(TreeScope::Subtree)?;
    request.set_tree_filter(automation.create_property_condition(UIProperty::IsOffscreen, false.into(), None)?)?;
    let look = || -> Result<Reader> {
        let root = automation.element_from_handle_build_cache(Handle::from(window.0 as isize), &request)?;
        let mut reader = Reader { window: rect(&root), left: 4_000, items: vec![], has_page: false };
        for child in root.get_cached_children().unwrap_or_default() {
            reader.walk(&child, 0);
        }
        Ok(reader)
    };
    let mut reader = look()?;
    // Browsers, and apps made of them, build this only when somebody looks for the first time. Then it takes a moment.
    if !reader.has_page && is_made_of_pages(window) && is_first_look(&format!("{window:?}")) {
        let end = Instant::now() + Duration::from_secs(3);
        while !reader.has_page && Instant::now() < end {
            thread::sleep(Duration::from_millis(150));
            reader = look()?;
        }
    }
    let title = title(window);
    let app = app_of(&title);
    Ok(Screen { app, title, items: reader.items })
}

/// Whether Chromium or Firefox draws this window.
fn is_made_of_pages(window: HWND) -> bool {
    let mut class = [0; 64];
    // SAFETY: the place for the answer lives until the call is over. A window that is gone by now leaves it empty.
    let length = unsafe { GetClassNameW(window, &mut class) };
    let class = String::from_utf16_lossy(&class[..length.max(0) as usize]);
    class.starts_with("Chrome_WidgetWin") || class.starts_with("Mozilla")
}

fn rect(element: &UIElement) -> Rect {
    let found = element.get_cached_bounding_rectangle().map(|r| (r.get_left(), r.get_top(), r.get_right(), r.get_bottom()));
    let (left, top, right, bottom) = found.unwrap_or_default();
    Rect { x: left.into(), y: top.into(), w: (right - left).into(), h: (bottom - top).into() }
}

struct Reader {
    window: Rect,
    left: usize,
    items: Vec<Item>,
    /// A web page with something in it.
    has_page: bool,
}

impl Reader {
    fn walk(&mut self, element: &UIElement, depth: usize) {
        if depth > 60 || self.left == 0 {
            return;
        }
        self.left -= 1;
        let rect = rect(element);
        let is_seen = rect.w > 1.0 && rect.h > 1.0 && {
            let ((x, y), w) = (rect.middle(), self.window);
            x >= w.x && y >= w.y && x <= w.x + w.w && y <= w.y + w.h
        };
        let kind = match element.get_cached_control_type() {
            Ok(ControlType::Button | ControlType::SplitButton) => Some(Role::Button),
            Ok(ControlType::Hyperlink) => Some(Role::Link),
            Ok(ControlType::Edit | ControlType::ComboBox | ControlType::Document) => Some(Role::Field),
            Ok(ControlType::CheckBox | ControlType::RadioButton) => Some(Role::Checkbox),
            Ok(ControlType::MenuItem) => Some(Role::Menu),
            Ok(ControlType::TabItem) => Some(Role::Tab),
            Ok(ControlType::ListItem | ControlType::TreeItem | ControlType::DataItem) => Some(Role::Row),
            Ok(ControlType::Text) => Some(Role::Text),
            Ok(ControlType::Slider | ControlType::Image) => Some(Role::Other),
            _ => None,
        };
        let start = self.items.len();
        let children = element.get_cached_children().unwrap_or_default();
        self.has_page |= !children.is_empty() && element.get_cached_control_type().is_ok_and(|c| c == ControlType::Document);
        for child in children {
            self.walk(&child, depth + 1);
        }
        let Some(kind) = kind.filter(|_| is_seen) else { return };
        let text = |property| element.get_cached_property_value(property).ok().and_then(|v| v.try_into().ok()).unwrap_or_default();
        let is_secret = element.is_cached_password().unwrap_or_default();
        let inside = &self.items[start..];
        // A web page is a document full of things; an editor is one with nothing but text.
        let is_page = kind == Role::Field && inside.iter().any(|i| !matches!(i.role, Role::Text | Role::Other | Role::Button));
        if is_page {
            return;
        }
        let mut item = Item {
            role: kind,
            name: element.get_cached_name().unwrap_or_default().trim().into(),
            value: match kind {
                _ if is_secret => String::new(),
                Role::Field | Role::Other => text(UIProperty::ValueValue),
                Role::Checkbox => {
                    let state: Option<i32> =
                        element.get_cached_property_value(UIProperty::ToggleToggleState).ok().and_then(|v| v.try_into().ok());
                    if state == Some(1) { "on".into() } else { "off".into() }
                }
                _ => String::new(),
            },
            rect,
            is_secret,
            is_focused: element.has_cached_keyboard_focus().unwrap_or_default(),
        };
        // What's written on a button or a row is its name; what can be pressed inside a row stays on its own.
        if inside.iter().all(|i| matches!(i.role, Role::Text | Role::Other)) && kind != Role::Text {
            if item.name.is_empty() {
                item.name = inside.iter().map(|i| i.name.as_str()).filter(|n| !n.is_empty()).take(6).collect::<Vec<_>>().join(", ");
            }
            self.items.truncate(start);
        }
        if item.name.is_empty() {
            item.name = text(UIProperty::HelpText);
        }
        if !item.name.is_empty() || matches!(kind, Role::Field | Role::Checkbox) {
            self.items.push(item);
        }
    }
}

/// The key of a letter or digit, whatever the layout: Windows names them by what they are on an English one.
pub(crate) fn key_of(letter: char) -> Option<u32> {
    letter.is_ascii_alphanumeric().then(|| letter.to_ascii_uppercase().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whose_window_it_is() {
        assert!(is_of("Notes.txt - Notepad", "notepad") && is_of("Calculator", "Calculator"));
        assert!(!is_of("How to use Notepad - Google Chrome", "Notepad") && !is_of("", "Notepad"));
    }

    #[test]
    fn the_systems_own_apps_are_found() {
        let all = installed();
        assert!(all.iter().any(|a| a == "Notepad") && all.iter().any(|a| a == "browser"));
    }
}
