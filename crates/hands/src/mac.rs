//! macOS.

use crate::{output, quiet};
use anyhow::{Context, Result, anyhow, bail};
use core_foundation::{
    array::{CFArray, CFArrayRef},
    base::{CFType, CFTypeRef, TCFType},
    boolean::CFBoolean,
    dictionary::{CFDictionary, CFDictionaryRef},
    number::CFNumber,
    string::{CFString, CFStringRef},
};
use objc2_app_kit::{NSRunningApplication, NSWorkspace};
use objc2_foundation::{NSString, NSURL};
use raya_core::screen::{Item, Rect, Role, Screen};
use std::{
    ffi::{CStr, c_char, c_void},
    path::PathBuf,
    ptr::null,
    time::{Duration, Instant},
};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

// Apps

const FOLDERS: &[&str] = &["/Applications", "/Applications/Utilities", "/System/Applications", "/System/Applications/Utilities", "/System/Library/CoreServices"];

fn apps() -> impl Iterator<Item = PathBuf> {
    let own = std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Applications"));
    let folders = FOLDERS.iter().map(PathBuf::from).chain(own);
    let all = folders.flat_map(|f| std::fs::read_dir(f).into_iter().flatten().flatten().map(|e| e.path()));
    // One level deeper: some makers keep a folder of their own.
    all.flat_map(|p| if p.extension().is_none() && p.is_dir() { std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).collect() } else { vec![p] })
        .filter(|p| p.extension().is_some_and(|e| e == "app"))
        // Of the system's own helpers, only the one people know.
        .filter(|p| !p.starts_with("/System/Library/CoreServices") || p.ends_with("Finder.app"))
}

/// Names of all apps, and "browser" for whichever one opens pages.
pub fn installed() -> Vec<String> {
    let names = apps().filter_map(|p| Some(p.file_stem()?.to_string_lossy().into_owned()));
    let mut names: Vec<String> = names.chain(["browser".into()]).collect();
    names.sort();
    names.dedup();
    names
}

/// `name` is one of `installed`.
pub fn open(name: &str) -> Result<()> {
    let path = if name == "browser" { browser() } else { apps().find(|p| p.file_stem().is_some_and(|s| s == name)) };
    let path = path.ok_or_else(|| anyhow!("There is no app “{name}”."))?;
    if !quiet("open").arg(path).status()?.success() {
        bail!("{name} didn't open.");
    }
    Ok(())
}

fn browser() -> Option<PathBuf> {
    let page = NSURL::URLWithString(&NSString::from_str("https://example.com"))?;
    let app = NSWorkspace::sharedWorkspace().URLForApplicationToOpenURL(&page)?;
    Some(app.path()?.to_string().into())
}

/// The app's own processes, without those of helpers inside it.
fn processes(name: &str) -> Vec<i32> {
    let mut system = System::new();
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_exe(UpdateKind::Always));
    let folder = format!("/{name}.app/Contents/MacOS/");
    let own = |p: &&sysinfo::Process| p.exe().is_some_and(|e| e.to_string_lossy().rsplit_once(".app/").is_some() && e.to_string_lossy().contains(&folder));
    system.processes().values().filter(own).map(|p| p.pid().as_u32() as i32).collect()
}

pub fn is_open(name: &str) -> bool {
    !processes(name).is_empty()
}

/// Asks the app to quit, as its menu does: it can still ask about unsaved changes.
pub fn close(name: &str) -> Result<()> {
    let asked = processes(name).into_iter().filter_map(NSRunningApplication::runningApplicationWithProcessIdentifier).filter(|a| a.terminate()).count();
    if asked == 0 { bail!("{name} isn't open.") } else { Ok(()) }
}

// Sound and the screen's lock

/// How loud, in percent, and whether it's muted.
pub fn volume() -> Result<(u8, bool)> {
    let script = "set v to get volume settings\nreturn ((output volume of v) as text) & \",\" & ((output muted of v) as text)";
    let answer = output("osascript", &["-e", script])?;
    let (level, muted) = answer.split_once(',').context("The system doesn't say how loud it is.")?;
    // Sound that goes to a screen or a receiver is set there.
    Ok((level.trim().parse().map_err(|_| anyhow!("The volume of this output can't be changed from here."))?, muted.trim() == "true"))
}
pub fn set_volume(level: u8) -> Result<()> {
    output("osascript", &["-e", &format!("set volume output volume {}", level.min(100))]).map(|_| ())
}
pub fn set_muted(is_muted: bool) -> Result<()> {
    output("osascript", &["-e", &format!("set volume output muted {is_muted}")]).map(|_| ())
}

unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: i32) -> *mut c_void;
    fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
}

pub fn lock() -> Result<()> {
    let path: &CStr = c"/System/Library/PrivateFrameworks/login.framework/Versions/Current/login";
    // SAFETY: the function takes nothing and gives back a number; when it's gone from the system, `dlsym` says so.
    let locked = unsafe {
        let library = dlopen(path.as_ptr(), 1);
        let function = if library.is_null() { library } else { dlsym(library, c"SACLockScreenImmediate".as_ptr()) };
        (!function.is_null()).then(|| std::mem::transmute::<*mut c_void, extern "C" fn() -> i32>(function)())
    };
    if locked.is_none() {
        // Locks where the system asks for the password right away.
        output("pmset", &["displaysleepnow"])?;
    }
    Ok(())
}

// Windows, through the interface made for screen readers

type Element = CFType;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Pair(f64, f64);

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> bool;
    fn AXUIElementCreateApplication(pid: i32) -> CFTypeRef;
    fn AXUIElementSetMessagingTimeout(element: CFTypeRef, seconds: f32) -> i32;
    fn AXUIElementCopyAttributeValue(element: CFTypeRef, name: CFStringRef, value: *mut CFTypeRef) -> i32;
    fn AXUIElementSetAttributeValue(element: CFTypeRef, name: CFStringRef, value: CFTypeRef) -> i32;
    fn AXUIElementCopyMultipleAttributeValues(element: CFTypeRef, names: CFArrayRef, options: u32, values: *mut CFArrayRef) -> i32;
    fn AXValueGetValue(value: CFTypeRef, kind: u32, to: *mut Pair) -> bool;
    fn AXValueGetTypeID() -> usize;
    fn CGWindowListCopyWindowInfo(option: u32, relative_to: u32) -> CFArrayRef;
    fn CGEventSourceKeyState(state: i32, key: u16) -> bool;
}

pub(crate) fn is_escape_down() -> bool {
    // SAFETY: takes numbers only.
    unsafe { CGEventSourceKeyState(1, 53) }
}

pub fn can_drive() -> bool {
    // SAFETY: takes nothing.
    unsafe { AXIsProcessTrusted() }
}

/// Shows the system's question, which leads to its settings.
pub fn ask_to_drive() {
    let options = CFDictionary::from_CFType_pairs(&[(CFString::from_static_string("AXTrustedCheckOptionPrompt"), CFBoolean::true_value())]);
    // SAFETY: the dictionary lives until the call is over.
    unsafe { AXIsProcessTrustedWithOptions(options.as_concrete_TypeRef()) };
}

/// Whose window is in front. The workspace's own answer is old on threads other than the main one.
fn front_app() -> Option<(i32, String)> {
    // SAFETY: the list is handed over to us.
    let list = unsafe {
        let list = CGWindowListCopyWindowInfo(1 | 16, 0);
        if list.is_null() {
            return None;
        }
        CFArray::<CFDictionary<CFString, CFType>>::wrap_under_create_rule(list)
    };
    let number = |window: &CFDictionary<CFString, CFType>, name| window.find(CFString::from_static_string(name))?.downcast::<CFNumber>()?.to_i64();
    list.iter().find_map(|window| {
        let pid = number(&window, "kCGWindowOwnerPID")? as i32;
        let is_ordinary = number(&window, "kCGWindowLayer")? == 0 && pid != std::process::id() as i32;
        let name = window.find(CFString::from_static_string("kCGWindowOwnerName"))?.downcast::<CFString>()?.to_string();
        is_ordinary.then_some((pid, name))
    })
}

fn attribute(element: &Element, name: &'static str) -> Option<CFType> {
    let mut value = null();
    // SAFETY: on success the value is handed over to us.
    unsafe {
        let status = AXUIElementCopyAttributeValue(element.as_CFTypeRef(), CFString::from_static_string(name).as_concrete_TypeRef(), &mut value);
        (status == 0 && !value.is_null()).then(|| CFType::wrap_under_create_rule(value))
    }
}

/// Asked for all at once: each question goes to the other app and back.
const ASKED: &[&str] = &[
    "AXRole", "AXSubrole", "AXTitle", "AXDescription", "AXValue", "AXPosition", "AXSize", "AXFocused", "AXPlaceholderValue", "AXHelp", "AXChildren", "AXVisibleRows",
];

struct Node(Vec<CFType>);

impl Node {
    fn read(element: &Element, names: &CFArray<CFString>) -> Option<Self> {
        let mut values = null();
        // SAFETY: on success the list is handed over to us.
        let values = unsafe {
            if AXUIElementCopyMultipleAttributeValues(element.as_CFTypeRef(), names.as_concrete_TypeRef(), 0, &mut values) != 0 || values.is_null() {
                return None;
            }
            CFArray::<CFType>::wrap_under_create_rule(values)
        };
        // What an element doesn't have comes as an error in its place.
        (values.len() as usize == ASKED.len()).then(|| Self(values.iter().map(|v| v.clone()).collect()))
    }
    fn text(&self, at: usize) -> String {
        self.0[at].downcast::<CFString>().map(|s| s.to_string().trim().to_string()).unwrap_or_default()
    }
    fn number(&self, at: usize) -> Option<f64> {
        self.0[at].downcast::<CFNumber>().and_then(|n| n.to_f64()).or_else(|| self.0[at].downcast::<CFBoolean>().map(|b| f64::from(u8::from(bool::from(b)))))
    }
    fn pair(&self, at: usize, kind: u32) -> Option<Pair> {
        let mut pair = Pair::default();
        // SAFETY: the function checks the kind itself, once it's sure to be such a value.
        let is_read = unsafe { self.0[at].type_of() == AXValueGetTypeID() && AXValueGetValue(self.0[at].as_CFTypeRef(), kind, &mut pair) };
        is_read.then_some(pair)
    }
    fn rect(&self) -> Option<Rect> {
        let (place, size) = (self.pair(5, 1)?, self.pair(6, 2)?);
        Some(Rect { x: place.0, y: place.1, w: size.0, h: size.1 })
    }
    fn children(&self) -> Vec<Element> {
        // A long list gives only the rows one sees.
        elements(&self.0[11]).filter(|rows| !rows.is_empty()).or_else(|| elements(&self.0[10])).unwrap_or_default()
    }
}

fn elements(value: &CFType) -> Option<Vec<Element>> {
    if !value.instance_of::<CFArray>() {
        return None;
    }
    // SAFETY: it's a list, checked above, and lists from here hold objects.
    let list = unsafe { CFArray::<CFType>::wrap_under_get_rule(value.as_CFTypeRef().cast()) };
    Some(list.iter().map(|e| e.clone()).collect())
}

struct Reader {
    names: CFArray<CFString>,
    window: Rect,
    end: Instant,
    left: usize,
    items: Vec<Item>,
}

impl Reader {
    fn walk(&mut self, element: &Element, depth: usize) {
        if depth > 60 || self.left == 0 || Instant::now() > self.end {
            return;
        }
        self.left -= 1;
        let Some(node) = Node::read(element, &self.names) else { return };
        let (role, subrole) = (node.text(0), node.text(1));
        let rect = node.rect().unwrap_or_default();
        let is_seen = rect.w > 1.0 && rect.h > 1.0 && {
            let ((x, y), w) = (rect.middle(), self.window);
            x >= w.x && y >= w.y && x <= w.x + w.w && y <= w.y + w.h
        };
        let kind = match role.as_str() {
            "AXButton" | "AXPopUpButton" | "AXMenuButton" | "AXDisclosureTriangle" => Some(Role::Button),
            "AXRadioButton" if subrole == "AXTabButton" => Some(Role::Tab),
            "AXRadioButton" | "AXCheckBox" | "AXSwitch" => Some(Role::Checkbox),
            "AXLink" => Some(Role::Link),
            "AXTextField" | "AXTextArea" | "AXSearchField" | "AXComboBox" => Some(Role::Field),
            "AXMenuItem" | "AXMenuBarItem" => Some(Role::Menu),
            "AXRow" | "AXCell" | "AXOutlineRow" => Some(Role::Row),
            "AXHeading" => Some(Role::Heading),
            "AXStaticText" => Some(Role::Text),
            "AXImage" | "AXSlider" | "AXIncrementor" => Some(Role::Other),
            _ => None,
        };
        let value = node.text(4);
        let first = |all: &[usize]| all.iter().map(|at| node.text(*at)).find(|t| !t.is_empty()).unwrap_or_default();
        let start = self.items.len();
        let is_whole = matches!(kind, Some(Role::Field | Role::Text | Role::Checkbox | Role::Tab | Role::Menu));
        if !is_whole {
            for child in node.children() {
                self.walk(&child, depth + 1);
            }
        }
        let Some(kind) = kind.filter(|_| is_seen) else { return };
        let is_secret = subrole == "AXSecureTextField";
        let mut item = Item {
            role: kind,
            name: match kind {
                Role::Field => first(&[2, 3, 8, 9]),
                Role::Text => value.clone(),
                _ => first(&[2, 3]),
            },
            value: match kind {
                _ if is_secret => String::new(),
                Role::Field => value,
                Role::Checkbox => if node.number(4).unwrap_or_default() > 0.0 { "on".into() } else { "off".into() },
                Role::Other => node.number(4).map(|n| format!("{n:.1}")).unwrap_or_default(),
                _ => String::new(),
            },
            rect,
            is_secret,
            is_focused: node.number(7) == Some(1.0),
        };
        // A button or a row is what's written on it. If there is something to press inside, that counts, not the row.
        let inside = &self.items[start..];
        let is_plain = inside.iter().all(|i| matches!(i.role, Role::Text | Role::Heading | Role::Other));
        if matches!(kind, Role::Row | Role::Button | Role::Link | Role::Heading) {
            if item.name.is_empty() {
                item.name = inside.iter().map(|i| i.name.as_str()).filter(|n| !n.is_empty()).take(6).collect::<Vec<_>>().join(", ");
            }
            if is_plain {
                self.items.truncate(start);
            } else if kind == Role::Row {
                return;
            }
        }
        if item.name.is_empty() && kind == Role::Button {
            item.name = first(&[9]);
        }
        // Nameless pictures and texts tell nothing. A field without a name is still one to write into.
        if !item.name.is_empty() || matches!(kind, Role::Field | Role::Checkbox) {
            self.items.push(item);
        }
    }
}

/// The front window, or as much of it as can be read in a short while.
pub fn front() -> Result<Screen> {
    if !can_drive() {
        bail!("Raya isn't allowed to see and use windows yet: System Settings → Privacy & Security → Accessibility.");
    }
    let (pid, name) = front_app().context("No window is open.")?;
    // SAFETY: the element is handed over to us and lives until the end.
    let app = unsafe {
        let app = AXUIElementCreateApplication(pid);
        AXUIElementSetMessagingTimeout(app, 1.0);
        // Apps made of web pages build this only when asked to.
        AXUIElementSetAttributeValue(app, CFString::from_static_string("AXManualAccessibility").as_concrete_TypeRef(), CFBoolean::true_value().as_CFTypeRef());
        CFType::wrap_under_create_rule(app)
    };
    let window = ["AXFocusedWindow", "AXMainWindow"].iter().find_map(|w| attribute(&app, w));
    let window = window.or_else(|| elements(&attribute(&app, "AXWindows")?)?.into_iter().next());
    let Some(window) = window else { return Ok(Screen { app: name, ..Default::default() }) };
    let names = CFArray::from_CFTypes(&ASKED.iter().map(|a| CFString::from_static_string(a)).collect::<Vec<_>>());
    let node = Node::read(&window, &names).context("The window can't be read.")?;
    let end = Instant::now() + Duration::from_millis(1_500);
    let mut reader = Reader { names, window: node.rect().unwrap_or_default(), end, left: 4_000, items: vec![] };
    for child in node.children() {
        reader.walk(&child, 0);
    }
    Ok(Screen { app: name, title: node.text(2), items: reader.items })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_systems_own_apps_are_found() {
        let all = installed();
        for name in ["Calculator", "Finder", "Notes", "browser"] {
            assert!(all.iter().any(|a| a == name), "{name}");
        }
        assert!(open("No Such App").is_err() && close("No Such App").is_err());
        assert!(browser().is_some_and(|b| b.exists()));
    }

    #[test]
    fn finder_is_always_open() {
        assert!(is_open("Finder") && !is_open("No Such App"));
    }
}
