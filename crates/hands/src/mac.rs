//! macOS.

use crate::{
    computer::is_first_look,
    output,
    picture::{Picture, WIDTH},
    quiet,
};
use anyhow::{Context, Result, anyhow, bail};
use block2::RcBlock;
use core_foundation::{
    array::{CFArray, CFArrayRef},
    base::{CFType, CFTypeRef, TCFType},
    boolean::CFBoolean,
    data::CFData,
    dictionary::{CFDictionary, CFDictionaryRef},
    number::CFNumber,
    string::{CFString, CFStringRef},
};
use dispatch2::DispatchQueue;
use objc2::{AnyThread, MainThreadMarker, Message, rc::Retained, runtime::AnyClass};
use objc2_app_kit::{NSRunningApplication, NSWorkspace};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGDataProvider, CGImage};
use objc2_foundation::{NSArray, NSBundle, NSError, NSString, NSURL};
use objc2_screen_capture_kit::{SCContentFilter, SCDisplay, SCScreenshotManager, SCShareableContent, SCStreamConfiguration};
use raya_core::screen::{Item, Rect, Role, Screen};
use std::{
    ffi::{CStr, c_char, c_void},
    path::PathBuf,
    ptr::null,
    sync::{Once, mpsc},
    thread,
    time::{Duration, Instant},
};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

// Apps

const FOLDERS: &[&str] =
    &["/Applications", "/Applications/Utilities", "/System/Applications", "/System/Applications/Utilities", "/System/Library/CoreServices"];

fn apps() -> impl Iterator<Item = PathBuf> {
    let own = std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Applications"));
    let folders = FOLDERS.iter().map(PathBuf::from).chain(own);
    let all = folders.flat_map(|f| std::fs::read_dir(f).into_iter().flatten().flatten().map(|e| e.path()));
    // One level deeper: some makers keep a folder of their own.
    all.flat_map(|p| {
        if p.extension().is_none() && p.is_dir() {
            std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).collect()
        } else {
            vec![p]
        }
    })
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
    let own = |p: &&sysinfo::Process| {
        p.exe().is_some_and(|e| e.to_string_lossy().rsplit_once(".app/").is_some() && e.to_string_lossy().contains(&folder))
    };
    system.processes().values().filter(own).map(|p| p.pid().as_u32() as i32).collect()
}

pub fn is_open(name: &str) -> bool {
    !processes(name).is_empty()
}

/// Asks the app to quit, as its menu does: it can still ask about unsaved changes.
pub fn close(name: &str) -> Result<()> {
    let asked = processes(name)
        .into_iter()
        .filter_map(NSRunningApplication::runningApplicationWithProcessIdentifier)
        .filter(|a| a.terminate())
        .count();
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
    fn CGRectMakeWithDictionaryRepresentation(from: CFTypeRef, to: *mut CGRect) -> bool;
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
}

pub(crate) fn is_escape_down() -> bool {
    // SAFETY: takes numbers only.
    unsafe { CGEventSourceKeyState(1, 53) }
}

pub fn has_mouse_and_keys() -> bool {
    true
}

pub fn can_drive() -> bool {
    // SAFETY: takes nothing.
    unsafe { AXIsProcessTrusted() }
}

/// macOS puts its own question only once, and from then on says no without a word. A permission given to an earlier build stays in its
/// list, switched on, though it doesn't count any more. So the old one goes, Raya asks anew, and opens the place in the settings.
fn ask_for(what: &str, is_new: &Once, ask: impl FnOnce()) {
    // Only once: the next time it could be the one that was given a moment ago.
    is_new.call_once(|| {
        if let Some(own) = NSBundle::mainBundle().bundleIdentifier() {
            let _ = output("tccutil", &["reset", what, &own.to_string()]);
        }
    });
    ask();
    let _ = quiet("open").arg(format!("x-apple.systempreferences:com.apple.preference.security?Privacy_{what}")).status();
}

pub fn ask_to_drive() {
    static IS_NEW: Once = Once::new();
    let options = CFDictionary::from_CFType_pairs(&[(CFString::from_static_string("AXTrustedCheckOptionPrompt"), CFBoolean::true_value())]);
    ask_for("Accessibility", &IS_NEW, || {
        // SAFETY: the dictionary lives until the call is over.
        unsafe { AXIsProcessTrustedWithOptions(options.as_concrete_TypeRef()) };
    });
}

struct Front {
    pid: i32,
    app: String,
    area: Rect,
}

/// The window in front. The workspace's own answer is old on threads other than the main one.
fn front_window() -> Option<Front> {
    // SAFETY: the list is handed over to us.
    let list = unsafe {
        let list = CGWindowListCopyWindowInfo(1 | 16, 0);
        if list.is_null() {
            return None;
        }
        CFArray::<CFDictionary<CFString, CFType>>::wrap_under_create_rule(list)
    };
    let number =
        |window: &CFDictionary<CFString, CFType>, name| window.find(CFString::from_static_string(name))?.downcast::<CFNumber>()?.to_i64();
    list.iter().find_map(|window| {
        let pid = number(&window, "kCGWindowOwnerPID")? as i32;
        let is_ordinary = number(&window, "kCGWindowLayer")? == 0 && pid != std::process::id() as i32;
        let app = window.find(CFString::from_static_string("kCGWindowOwnerName"))?.downcast::<CFString>()?.to_string();
        let bounds = window.find(CFString::from_static_string("kCGWindowBounds"))?;
        let mut area = CGRect::default();
        // SAFETY: the system puts a dictionary of four numbers there; anything else makes the call fail.
        let is_read =
            bounds.instance_of::<CFDictionary>() && unsafe { CGRectMakeWithDictionaryRepresentation(bounds.as_CFTypeRef(), &mut area) };
        let area = Rect { x: area.origin.x, y: area.origin.y, w: area.size.width, h: area.size.height };
        (is_ordinary && is_read).then_some(Front { pid, app, area })
    })
}

pub fn front_app() -> Option<String> {
    front_window().map(|w| w.app)
}

// The screen as a picture

pub fn can_see() -> bool {
    // SAFETY: takes nothing.
    unsafe { CGPreflightScreenCaptureAccess() }
}

pub fn ask_to_see() {
    static IS_NEW: Once = Once::new();
    ask_for("ScreenCapture", &IS_NEW, || {
        // SAFETY: takes nothing.
        unsafe { CGRequestScreenCaptureAccess() };
    });
}

/// What the system hands over once it's ready, or an error if it takes too long.
fn handed<T: Message + 'static>(ask: impl FnOnce(&RcBlock<dyn Fn(*mut T, *mut NSError)>)) -> Result<Retained<T>> {
    let (found, wait) = mpsc::channel();
    let block = RcBlock::new(move |thing: *mut T, _: *mut NSError| {
        // SAFETY: it's valid during the call or null, and is kept from here on.
        let _ = found.send(Handed(unsafe { Retained::retain(thing) }));
    });
    ask(&block);
    wait.recv_timeout(Duration::from_secs(3)).ok().and_then(|h| h.0).context("The window can't be seen.")
}

/// Objects of ScreenCaptureKit may go from thread to thread; its answers come on one of its own.
struct Handed<T>(Option<Retained<T>>);
// SAFETY: see above. Only descriptions of the screen and finished pictures go through here, and nothing changes them.
unsafe impl<T> Send for Handed<T> {}

/// The part of the screen with the front window, menus over it included, without Raya's own window.
pub fn picture() -> Result<Picture> {
    if !can_see() {
        bail!("Raya isn't allowed to see the screen yet: System Settings → Privacy & Security → Screen Recording.");
    }
    // Part of macOS since 14.
    if AnyClass::get(c"SCScreenshotManager").is_none() {
        bail!("Seeing the screen needs macOS 14 or newer.");
    }
    let area = front_window().context("No window is open.")?.area;
    let content = handed::<SCShareableContent>(|block| {
        // SAFETY: the block takes what the system gives and may be called on any thread.
        unsafe { SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(false, true, block) }
    })?;
    // SAFETY: reads properties and makes objects as the documentation says; everything lives until the picture is there.
    unsafe {
        let (x, y) = area.middle();
        let displays = content.displays();
        let is_there = |d: &Retained<SCDisplay>| {
            let f = d.frame();
            x >= f.origin.x && y >= f.origin.y && x < f.origin.x + f.size.width && y < f.origin.y + f.size.height
        };
        let display = displays.iter().find(is_there).context("The window can't be seen.")?;
        let frame = display.frame();
        // A window can stand partly outside.
        let left = area.x.max(frame.origin.x);
        let top = area.y.max(frame.origin.y);
        let right = (area.x + area.w).min(frame.origin.x + frame.size.width);
        let bottom = (area.y + area.h).min(frame.origin.y + frame.size.height);
        let area = Rect { x: left, y: top, w: right - left, h: bottom - top };
        let own = std::process::id() as i32;
        let own: Vec<_> = content.applications().iter().filter(|a| a.processID() == own).collect();
        let filter = SCContentFilter::initWithDisplay_excludingApplications_exceptingWindows(
            SCContentFilter::alloc(),
            &display,
            &NSArray::from_retained_slice(&own),
            &NSArray::new(),
        );
        let setup = SCStreamConfiguration::new();
        setup.setSourceRect(CGRect::new(CGPoint::new(left - frame.origin.x, top - frame.origin.y), CGSize::new(area.w, area.h)));
        // The graphics card makes it small already.
        let width = area.w.min(WIDTH as f64).max(1.0);
        setup.setWidth(width as usize);
        setup.setHeight((area.h * width / area.w).max(1.0) as usize);
        setup.setShowsCursor(false);
        let image = handed::<CGImage>(|block| {
            SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(&filter, &setup, Some(block))
        })?;
        let data = CGDataProvider::data(CGImage::data_provider(Some(&image)).as_deref()).context("The window can't be seen.")?;
        let (width, height, row) = (CGImage::width(Some(&image)), CGImage::height(Some(&image)), CGImage::bytes_per_row(Some(&image)));
        Picture::new(data.as_bytes_unchecked(), width, height, row, area)
    }
}

fn attribute(element: &Element, name: &'static str) -> Option<CFType> {
    let mut value = null();
    // SAFETY: on success the value is handed over to us.
    unsafe {
        let status =
            AXUIElementCopyAttributeValue(element.as_CFTypeRef(), CFString::from_static_string(name).as_concrete_TypeRef(), &mut value);
        (status == 0 && !value.is_null()).then(|| CFType::wrap_under_create_rule(value))
    }
}

/// Asked for all at once: each question goes to the other app and back.
const ASKED: &[&str] = &[
    "AXRole",
    "AXSubrole",
    "AXTitle",
    "AXDescription",
    "AXValue",
    "AXPosition",
    "AXSize",
    "AXPlaceholderValue",
    "AXHelp",
    "AXChildren",
    "AXVisibleRows",
];

struct Node(Vec<CFType>);

impl Node {
    fn read(element: &Element, names: &CFArray<CFString>) -> Option<Self> {
        let mut values = null();
        // SAFETY: on success the list is handed over to us.
        let values = unsafe {
            if AXUIElementCopyMultipleAttributeValues(element.as_CFTypeRef(), names.as_concrete_TypeRef(), 0, &mut values) != 0
                || values.is_null()
            {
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
        self.0[at]
            .downcast::<CFNumber>()
            .and_then(|n| n.to_f64())
            .or_else(|| self.0[at].downcast::<CFBoolean>().map(|b| f64::from(u8::from(bool::from(b)))))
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
        elements(&self.0[10]).filter(|rows| !rows.is_empty()).or_else(|| elements(&self.0[9])).unwrap_or_default()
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
    /// What the keyboard goes to. Rows of a list each say that it's them.
    focus: Option<Element>,
    /// Web pages, and whether one of them has nothing in it.
    pages: usize,
    is_empty: bool,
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
            "AXButton" if matches!(subrole.as_str(), "AXSwitch" | "AXToggle") => Some(Role::Checkbox),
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
        if role == "AXWebArea" {
            self.pages += 1;
            self.is_empty |= node.children().is_empty();
        }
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
                Role::Field => first(&[2, 3, 7, 8]),
                Role::Text => value.clone(),
                _ => first(&[2, 3]),
            },
            value: match kind {
                _ if is_secret => String::new(),
                Role::Field => value,
                Role::Checkbox => {
                    if node.number(4).unwrap_or_default() > 0.0 {
                        "on".into()
                    } else {
                        "off".into()
                    }
                }
                Role::Button if role == "AXPopUpButton" => value.clone(),
                Role::Other => node.number(4).map(|n| format!("{n:.1}")).unwrap_or_default(),
                _ => String::new(),
            },
            rect,
            is_secret,
            is_focused: self.focus.as_ref() == Some(element),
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
            item.name = first(&[8]);
            // A list to choose from is called by what's chosen.
            if item.name.is_empty() {
                item.name = std::mem::take(&mut item.value);
            }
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
    let Front { pid, app: name, .. } = front_window().context("No window is open.")?;
    read(pid, &name)
}

/// The front window of one program. Of its own windows a program may read everything without being allowed to.
#[doc(hidden)]
pub fn read(pid: i32, name: &str) -> Result<Screen> {
    // SAFETY: the element is handed over to us and lives until the end.
    let app = unsafe {
        let app = AXUIElementCreateApplication(pid);
        AXUIElementSetMessagingTimeout(app, 1.0);
        CFType::wrap_under_create_rule(app)
    };
    // Apps made of web pages build this only when asked to: those of Electron by this, Chrome and Firefox by being asked for a role.
    switch_on(&app, "AXManualAccessibility");
    attribute(&app, "AXRole");
    let (mut screen, mut has_page) = read_window(&app, name)?;
    if has_page || !is_first_look(&pid.to_string()) {
        return Ok(screen);
    }
    // Then it takes a moment. Chrome may want to be asked more plainly, and lets two seconds pass before it begins.
    for turn in 0..20 {
        thread::sleep(Duration::from_millis(250));
        (screen, has_page) = read_window(&app, name)?;
        if has_page {
            break;
        }
        if turn == 3 {
            switch_on(&app, "AXEnhancedUserInterface");
        }
    }
    Ok(screen)
}

fn switch_on(app: &Element, name: &'static str) {
    // SAFETY: all three live until the end of the call.
    unsafe {
        let yes = CFBoolean::true_value();
        AXUIElementSetAttributeValue(app.as_CFTypeRef(), CFString::from_static_string(name).as_concrete_TypeRef(), yes.as_CFTypeRef());
    }
}

/// And whether everything is there that should be: a web page without anything in it hasn't been built yet.
fn read_window(app: &Element, name: &str) -> Result<(Screen, bool)> {
    let window = ["AXFocusedWindow", "AXMainWindow"].iter().find_map(|w| attribute(app, w));
    let window = window.or_else(|| elements(&attribute(app, "AXWindows")?)?.into_iter().next());
    let Some(window) = window else { return Ok((Screen { app: name.into(), ..Default::default() }, true)) };
    let names = CFArray::from_CFTypes(&ASKED.iter().map(|a| CFString::from_static_string(a)).collect::<Vec<_>>());
    let node = Node::read(&window, &names).context("The window can't be read.")?;
    let end = Instant::now() + Duration::from_millis(1_500);
    let mut reader = Reader {
        names,
        window: node.rect().unwrap_or_default(),
        end,
        left: 4_000,
        items: vec![],
        focus: attribute(app, "AXFocusedUIElement"),
        pages: 0,
        is_empty: false,
    };
    for child in node.children() {
        reader.walk(&child, 0);
    }
    let is_browser = ["chrom", "firefox", "zen", "edge", "brave", "opera", "vivaldi", "arc", "helium"]
        .iter()
        .any(|b| name.to_lowercase().starts_with(b));
    let has_page = !reader.is_empty && (reader.pages > 0 || !is_browser);
    Ok((Screen { app: name.into(), title: node.text(2), items: reader.items }, has_page))
}

/// The key that gives this letter while Cmd is held: a Russian layout gives the English ones then, and a French one has them
/// in other places.
pub(crate) fn key_of(letter: char) -> Option<u32> {
    let letter = letter.to_ascii_lowercase();
    let there = with_layout(move |layout| (0..51).find(|key| letter_of(layout, *key) == Some(letter))).flatten();
    // Where they are on an English keyboard.
    let usual = || "asdfhgzxcv\u{0}bqweryt123465=97-80]ou[ip\u{0}lj'k;\\,/nm.".chars().position(|l| l == letter).map(|key| key as u16);
    there.or_else(usual).map(u32::from)
}

/// The system wants to be asked about layouts on the main thread, once that one shows windows.
fn with_layout<T: Send + 'static>(ask: impl FnOnce(&[u8]) -> T + Send + 'static) -> Option<T> {
    let ask = move || {
        // SAFETY: the source is ours until the end; its data belongs to it and is only read.
        unsafe {
            let source = TISCopyCurrentKeyboardLayoutInputSource();
            if source.is_null() {
                return None;
            }
            let source = CFType::wrap_under_create_rule(source);
            let data = TISGetInputSourceProperty(source.as_CFTypeRef(), kTISPropertyUnicodeKeyLayoutData);
            (!data.is_null()).then(|| ask(CFData::wrap_under_get_rule(data.cast()).bytes()))
        }
    };
    if MainThreadMarker::new().is_some() {
        return ask();
    }
    let (tell, wait) = mpsc::channel();
    DispatchQueue::main().exec_async(move || drop(tell.send(ask())));
    // From the command line there is nobody on the main thread to answer.
    wait.recv_timeout(Duration::from_millis(300)).ok().flatten()
}

/// What a key gives while Cmd is held.
fn letter_of(layout: &[u8], key: u16) -> Option<char> {
    const DOWN: u16 = 0;
    const CMD: u32 = 1;
    const NO_ACCENTS: u32 = 1;
    let (mut accent, mut length, mut letters) = (0, 0, [0u16; 4]);
    // SAFETY: the layout comes from the system, and there's room for as many letters as is said.
    let status = unsafe {
        UCKeyTranslate(
            layout.as_ptr().cast(),
            key,
            DOWN,
            CMD,
            LMGetKbdType().into(),
            NO_ACCENTS,
            &mut accent,
            4,
            &mut length,
            letters.as_mut_ptr(),
        )
    };
    (status == 0 && length == 1).then(|| char::from_u32(letters[0].into()))?
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    static kTISPropertyUnicodeKeyLayoutData: CFStringRef;
    fn TISCopyCurrentKeyboardLayoutInputSource() -> CFTypeRef;
    fn TISGetInputSourceProperty(source: CFTypeRef, key: CFStringRef) -> *const c_void;
    fn LMGetKbdType() -> u8;
    fn UCKeyTranslate(
        layout: *const c_void,
        key: u16,
        action: u16,
        modifiers: u32,
        keyboard: u32,
        options: u32,
        dead: *mut u32,
        most: usize,
        length: *mut usize,
        letters: *mut u16,
    ) -> i32;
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

    /// A layout that the system has, whether the user chose it or not.
    fn layout(id: &str) -> Vec<u8> {
        unsafe extern "C" {
            static kTISPropertyInputSourceID: CFStringRef;
            fn TISCreateInputSourceList(wanted: CFDictionaryRef, all: u8) -> CFArrayRef;
        }
        // SAFETY: as above; the list isn't empty, or this would end here.
        unsafe {
            let wanted = CFDictionary::from_CFType_pairs(&[(CFString::wrap_under_get_rule(kTISPropertyInputSourceID), CFString::new(id))]);
            let list: CFArray<CFType> = CFArray::wrap_under_create_rule(TISCreateInputSourceList(wanted.as_concrete_TypeRef(), 1));
            let data = TISGetInputSourceProperty(list.get(0).unwrap().as_CFTypeRef(), kTISPropertyUnicodeKeyLayoutData);
            CFData::wrap_under_get_rule(data.cast()).bytes().to_vec()
        }
    }

    #[test]
    fn shortcuts_work_in_any_layout() {
        let key = |layout: &[u8], letter| (0..51).find(|key| letter_of(layout, *key) == Some(letter));
        for id in ["com.apple.keylayout.US", "com.apple.keylayout.Russian"] {
            let layout = layout(id);
            assert_eq!([key(&layout, 'a'), key(&layout, 't'), key(&layout, 'w')], [Some(0), Some(17), Some(13)], "{id}");
        }
        // Q and A have changed places there: taking one for the other would quit the app.
        let french = layout("com.apple.keylayout.French");
        assert_eq!([key(&french, 'a'), key(&french, 'q')], [Some(12), Some(0)]);
        // Whatever this computer has.
        assert!(key_of('t').is_some() && key_of('ж').is_none());
    }

    #[test]
    fn finder_is_always_open() {
        assert!(is_open("Finder") && !is_open("No Such App"));
    }
}
