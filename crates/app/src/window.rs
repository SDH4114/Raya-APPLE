//! The window, the icon in the tray and the shortcut. The window's page takes most of the memory, so it exists only while it's
//! needed.

use crate::{
    ball::{self, Ball, Feeling, Gaze, Spot, Wish},
    choose, hearing, link,
    news::{News, Place, Shared, Sound, Work},
    raya::Raya,
    thinking, words,
};
use anyhow::{Context, Result};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey};
use raya_core::{files, language::Language, screen::Rect, settings};
use serde_json::{Value, json};
use std::{
    path::Path,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};
use tao::{
    dpi::{LogicalPosition, LogicalSize, PhysicalPosition},
    event::{Event, StartCause, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopWindowTarget},
    window::{Window, WindowBuilder},
};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent, menu::MenuEvent};
use wry::{WebView, WebViewBuilder};

const PAGE: &str = include_str!("page.html");
const WIDTH: f64 = 640.0;
const NARROW: f64 = 380.0;
/// How long the page stays after the window was hidden. Opening it anew takes a moment.
const KEEP: Duration = Duration::from_secs(45);

struct Panel {
    // Goes before the window it's in.
    page: WebView,
    window: Window,
}

struct Shell {
    shared: Shared,
    language: Language,
    panel: Option<Panel>,
    place: Place,
    /// In the corner on the other side.
    is_aside: bool,
    ball: Option<Ball>,
    feeling: Feeling,
    /// For the dot of the mark in the page.
    gaze: Gaze,
    /// Opened with the ball, and so next to it.
    is_by_ball: bool,
    hidden_since: Instant,
    height: f64,
    /// What the page is told once it can listen.
    waiting: Vec<Value>,
    is_ready: bool,
    /// Where the user put the window.
    spots: settings::Window,
    /// The user has it by the mouse.
    is_held: bool,
    keys: Option<GlobalHotKeyManager>,
    shortcut: Option<HotKey>,
    tray: Option<TrayIcon>,
    /// The one at the top of the screen.
    #[cfg(target_os = "macos")]
    bar: Option<tray_icon::menu::Menu>,
}

/// `is_quiet`: started with the computer, not by the user.
pub fn run(home: &Path, is_quiet: bool) -> Result<()> {
    if link::pass_on(home, if is_quiet { "stay" } else { "open" }) {
        return Ok(());
    }
    let raya = Raya::new(home)?;
    let settings = raya.office.settings.clone();
    let events = EventLoopBuilder::<News>::with_user_event().build();
    let (shared, works, sounds) = Shared::new(events.create_proxy(), ball::is_possible());
    let own = shared.clone();
    link::listen(home, move |message| match message {
        "listen" => {
            own.tell(News::Place(Place::Center));
            own.sound(Sound::Click);
        }
        "stay" => (),
        _ => own.tell(News::Place(Place::Center)),
    })?;
    let is_new = !home.join("settings.json").is_file();
    #[cfg(target_os = "linux")]
    thread::spawn(raya_hands::get_ready);
    {
        let (home, shared, settings) = (home.to_path_buf(), shared.clone(), settings.clone());
        thread::Builder::new().name("hearing".into()).spawn(move || hearing::run(home, settings, shared, &sounds))?;
    }
    {
        let (home, shared) = (home.to_path_buf(), shared.clone());
        thread::Builder::new().name("thinking".into()).spawn(move || thinking::run(home, raya, shared, &works))?;
    }
    let own = shared.clone();
    GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| own.tell(News::Key(event.state() == HotKeyState::Pressed))));
    let own = shared.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| own.tell(News::Menu(event.id().0.clone())))));
    let own = shared.clone();
    TrayIconEvent::set_event_handler(Some(move |event| {
        // On a Mac the click has shown the menu already.
        if !cfg!(target_os = "macos")
            && let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event
        {
            own.tell(News::Tray);
        }
    }));

    let mut shell = Shell {
        shared,
        language: words::own(&settings),
        panel: None,
        place: Place::Hidden,
        is_aside: false,
        ball: None,
        feeling: Feeling::default(),
        gaze: Gaze::new(Instant::now()),
        is_by_ball: false,
        hidden_since: Instant::now(),
        height: 76.0,
        waiting: vec![],
        is_ready: false,
        spots: settings.window,
        is_held: false,
        keys: GlobalHotKeyManager::new().ok(),
        shortcut: None,
        tray: None,
        #[cfg(target_os = "macos")]
        bar: None,
    };
    #[cfg(target_os = "linux")]
    let alarm = std::rc::Rc::default();
    events.run(move |event, target, flow| {
        match event {
            Event::NewEvents(StartCause::Init) => {
                shell.set_menus();
                shell.set_shortcut(&settings.shortcut);
                shell.set_ball(settings.ball);
                if is_new || !is_quiet {
                    shell.go(Place::Center, target);
                }
                if is_new {
                    shell.page(json!({ "show": "welcome" }));
                }
            }
            Event::UserEvent(news) => {
                if shell.take(news, target) {
                    *flow = ControlFlow::Exit;
                    return;
                }
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => shell.go(Place::Hidden, target),
            #[cfg(target_os = "macos")]
            Event::Reopen { .. } => shell.go(Place::Center, target),
            _ => (),
        }
        if shell.place == Place::Hidden && shell.panel.is_some() && shell.hidden_since.elapsed() >= KEEP {
            shell.panel = None;
            shell.is_ready = false;
        }
        // Asleep unless there is a page to let go, or the ball moves.
        let page = (shell.place == Place::Hidden && shell.panel.is_some()).then(|| shell.hidden_since + KEEP);
        let ball = shell.ball.as_mut().and_then(Ball::tick);
        let next = page.into_iter().chain(ball).chain(shell.look()).min();
        #[cfg(target_os = "linux")]
        wake_at(next, &alarm);
        *flow = next.map_or(ControlFlow::Wait, ControlFlow::WaitUntil);
    })
}

impl Shell {
    /// `true`: that's the end.
    fn take(&mut self, news: News, target: &EventLoopWindowTarget<News>) -> bool {
        match news {
            News::Page(value) => {
                // Closed while she was at it: the answer still comes.
                if self.place == Place::Hidden && (value.get("done").is_some() || value.get("error").is_some()) {
                    self.go(Place::Corner, target);
                }
                // There's a button to press.
                if value.get("needs").is_some() && self.place != Place::Center {
                    self.go(Place::Center, target);
                }
                self.feeling.take(&value);
                if let Some(ball) = &mut self.ball {
                    ball.set_mood(self.feeling.mood());
                    ball.set_level(self.feeling.level);
                }
                self.page(value);
            }
            News::FromPage(message) => return self.heed(&message, target),
            News::Place(place) => self.go(place, target),
            News::Choose(what) => {
                if let Some(panel) = &self.panel {
                    let own = self.shared.clone();
                    let has_folders = raya_brain::own::HAS_MLX && what == "own";
                    let about = if has_folders {
                        self.language.say("Файл GGUF или папка MLX", "A GGUF file or an MLX folder")
                    } else {
                        self.language.say("Файл GGUF", "A GGUF file")
                    };
                    choose::model(&panel.window, about, has_folders, move |path| own.page(json!({ "chosen": format!("{what}:{path}") })));
                }
            }
            News::Called if self.is_behind() => self.go(Place::Corner, target),
            News::Called => (),
            News::Near(place) => {
                if self.shared.covers(place) && std::mem::take(&mut self.is_by_ball) {
                    self.arrange();
                }
                if self.shared.covers(place) {
                    self.is_aside = !self.is_aside;
                    self.arrange();
                }
                if let Some(ball) = &mut self.ball {
                    ball.go_along(place);
                }
            }
            News::Unseen => {
                if let Some(ball) = &mut self.ball {
                    ball.hide_for(Duration::from_millis(350));
                }
            }
            News::Touched(touch) => match self.ball.as_mut().and_then(|ball| ball.touch(touch)) {
                Some(Wish::Listen) if self.shared.is_busy() && !self.shared.is_asking() => self.shared.stop(),
                Some(Wish::Listen) => {
                    // The app in use keeps the keyboard.
                    if self.is_behind() {
                        self.is_by_ball = true;
                        self.go(Place::Corner, target);
                    }
                    self.shared.sound(Sound::Click);
                }
                Some(Wish::Choices) => {
                    let mut choices = choices(self.language).to_vec();
                    choices.insert(2, ("away", self.language.say("Убрать шарик", "Hide the ball")));
                    let own = self.shared.clone();
                    if let Some(ball) = &self.ball {
                        ball.offer(&choices, move |name| own.tell(News::Menu(name.into())));
                    }
                }
                Some(Wish::Live((x, y))) => {
                    self.shared.work(Work::Page(json!({ "do": "place", "x": x, "y": y })));
                    self.arrange();
                }
                None => (),
            },
            News::Ball(settings) => self.set_ball(settings),
            News::Key(true) => {
                let is_driving = self.shared.is_busy() && self.place == Place::Corner;
                // A question can be answered aloud. Otherwise the shortcut stops her, and the app in use keeps the keyboard.
                if is_driving && !self.shared.is_asking() {
                    self.shared.stop();
                    return false;
                }
                if !is_driving {
                    self.go(Place::Center, target);
                }
                self.shared.sound(Sound::Down);
            }
            News::Key(false) => self.shared.sound(Sound::Up),
            News::Tray => self.go(Place::Center, target),
            News::Shortcut(shortcut) => self.set_shortcut(&shortcut),
            News::Language(language, view) => {
                self.language = language;
                self.set_menus();
                // The page learns its words when it opens.
                self.panel = None;
                self.is_ready = false;
                self.go(Place::Center, target);
                self.page(json!({ "show": view, "tab": "computer" }));
            }
            News::Menu(id) => match id.as_str() {
                "quit" => return true,
                "close" => self.close(target),
                "away" => self.shared.work(Work::Page(json!({ "do": "switch", "name": "ball", "value": false }))),
                "settings" => {
                    self.go(Place::Center, target);
                    self.page(json!({ "show": "settings" }));
                }
                _ => self.go(Place::Center, target),
            },
        }
        false
    }

    fn heed(&mut self, message: &Value, target: &EventLoopWindowTarget<News>) -> bool {
        match message["do"].as_str().unwrap_or_default() {
            "ready" => {
                self.is_ready = true;
                for value in std::mem::take(&mut self.waiting) {
                    self.page(value);
                }
            }
            "height" => {
                self.height = message["value"].as_f64().unwrap_or(self.height).clamp(40.0, 760.0);
                self.arrange();
            }
            "drag" => self.drag(message),
            "drop" => self.drop(),
            "choose" => self.shared.tell(News::Choose(message["value"].as_str().unwrap_or("own").into())),
            "hide" => self.close(target),
            "quit" => return true,
            "say" => {
                let text = message["value"].as_str().unwrap_or_default().to_string();
                self.shared.work(Work::Say { text, aloud: false });
            }
            "stop" => {
                self.shared.stop();
                self.shared.sound(Sound::Cancel);
            }
            "answer" => drop(self.shared.answer(message["value"].as_bool().unwrap_or_default())),
            "listen" => self.shared.sound(Sound::Click),
            "browse" => {
                let _ = raya_hands::open_address(message["value"].as_str().unwrap_or_default());
            }
            _ => self.shared.work(Work::Page(message.clone())),
        }
        false
    }

    fn close(&mut self, target: &EventLoopWindowTarget<News>) {
        self.shared.sound(Sound::Cancel);
        self.go(Place::Hidden, target);
    }

    /// Hidden, or left open somewhere behind the app in use.
    fn is_behind(&self) -> bool {
        self.place == Place::Hidden || self.place == Place::Center && !self.panel.as_ref().is_some_and(|p| p.window.is_focused())
    }

    /// The page says so for each move of the mouse, and by which point of it the window is held.
    fn drag(&mut self, grip: &Value) {
        let Some(Panel { window, .. }) = &self.panel else { return };
        let is_first = !std::mem::replace(&mut self.is_held, true);
        if cfg!(target_os = "macos") {
            // Here only a program that is handling the click itself may ask the system to move its window. The page is another one.
            let (mouse, far) = (ball::mouse(), |name: &str| grip[name].as_f64().unwrap_or_default());
            // Below the menu bar it couldn't be taken again.
            let top = ball::nearest(&ball::screens(), mouse).map_or(0.0, |s| s.area.y);
            window.set_outer_position(LogicalPosition::new(mouse.0 - far("x"), (mouse.1 - far("y")).max(top)));
        } else if is_first {
            let _ = window.drag_window();
        }
    }

    fn drop(&mut self) {
        let (true, Some(Panel { window, .. })) = (std::mem::take(&mut self.is_held), &self.panel) else { return };
        let (x, y) = corner(window);
        let Some(screen) = ball::nearest(&ball::screens(), (x, y)) else { return };
        // Some desktops let it go above the screen, where it couldn't be taken again.
        let y = y.max(screen.area.y);
        let (w, h) = self.size(&screen);
        self.put(window, Rect { x, y, w, h }, screen.point);
        let spot = Some((x, y));
        self.is_by_ball = false;
        self.is_aside = false;
        match self.place {
            Place::Center => self.spots.large = spot,
            Place::Corner => self.spots.small = spot,
            Place::Hidden => return,
        }
        self.shared.work(Work::Page(json!({ "do": "window", "value": self.spots })));
    }

    /// Tells the page where the mouse is: it only knows while the mouse is over it. Returns when to look again.
    fn look(&mut self) -> Option<Instant> {
        let window = &self.panel.as_ref().filter(|_| self.place != Place::Hidden && self.is_ready)?.window;
        if let Some(mouse) = self.gaze.look(Instant::now(), ball::mouse) {
            let (corner, scale) = (corner(window), if cfg!(windows) { window.scale_factor() } else { 1.0 });
            let spot = [mouse.0 - corner.0, mouse.1 - corner.1].map(|v| (v / scale).round());
            self.page(json!({ "mouse": spot }));
        }
        Some(self.gaze.next)
    }

    fn page(&mut self, value: Value) {
        match &self.panel {
            Some(panel) if self.is_ready => {
                // As JSON it is JavaScript too.
                let _ = panel.page.evaluate_script(&format!("raya({value})"));
            }
            // Loudness and the like mean nothing later.
            _ if value.get("level").or(value.get("mouse")).is_none() => self.waiting.push(value),
            _ => (),
        }
        let most = self.waiting.len().saturating_sub(200);
        self.waiting.drain(..most);
    }

    fn go(&mut self, place: Place, target: &EventLoopWindowTarget<News>) {
        self.drop();
        let before = std::mem::replace(&mut self.place, place);
        if place == Place::Hidden {
            if before != Place::Hidden {
                self.hidden_since = Instant::now();
                self.is_aside = false;
                self.is_by_ball = false;
                self.shared.set_area(None);
                if let Some(panel) = &self.panel {
                    panel.window.set_visible(false);
                }
                give_way(target);
                self.page(json!({ "place": "hidden" }));
            }
            return;
        }
        if self.panel.is_none() {
            match panel(target, &self.shared, self.language) {
                Ok(panel) => self.panel = Some(panel),
                Err(error) => {
                    eprintln!("{error:#}");
                    self.place = Place::Hidden;
                    #[cfg(windows)]
                    let language = self.language;
                    #[cfg(windows)]
                    thread::spawn(move || {
                        // Part of Windows 11; an old Windows 10 may be without it.
                        let text = "Raya's window needs Microsoft Edge WebView2. Install it and start Raya again: https://go.microsoft.com/fwlink/p/?LinkId=2124703";
                        raya_hands::alert(&words::translate(text, language));
                    });
                    return;
                }
            }
        }
        self.arrange();
        self.gaze = Gaze::new(Instant::now());
        let is_center = place == Place::Center;
        if let Some(panel) = &self.panel {
            if !is_center && panel.window.is_focused() {
                // What was in front before gets the keyboard back.
                panel.window.set_visible(false);
            }
            panel.window.set_focusable(is_center);
            // Large, it's a window like any other. Small, it tells what goes on in the app in use.
            panel.window.set_always_on_top(!is_center);
            if !is_center {
                give_way(target);
            }
            panel.window.set_visible(true);
            if is_center {
                take_keyboard(&panel.window);
                let _ = panel.page.focus();
            }
        }
        self.page(json!({ "place": if is_center { "center" } else { "corner" } }));
    }

    /// Size and position: where the user put it, or else on the screen with the mouse.
    fn arrange(&self) {
        let Some(Panel { window, .. }) = &self.panel else { return };
        let is_corner = self.place == Place::Corner;
        if let Some(ball) = self.ball.as_ref().filter(|_| self.is_by_ball && is_corner && !self.is_held) {
            return self.put(window, ball.next_to(NARROW, self.height), ball.scale());
        }
        let own = if is_corner { self.spots.small.filter(|_| !self.is_aside) } else { self.spots.large };
        // In the user's hand it grows and shrinks, and stays there.
        let own = self.is_held.then(|| corner(window)).or(own);
        let Some(screen) = ball::nearest(&ball::screens(), own.unwrap_or_else(ball::mouse)) else { return };
        let (Rect { x, y, w, h }, point) = (screen.area, screen.point);
        let (width, height) = self.size(&screen);
        let (x, y) = own.unwrap_or(match (is_corner, self.is_aside) {
            (false, _) => (x + (w - width) / 2.0, y + h * 0.16),
            (true, false) => (x + w - width - 16.0 * point, y + 12.0 * point),
            (true, true) => (x + 16.0 * point, y + 12.0 * point),
        });
        let mut area = Rect { x, y, w: width, h: height };
        if !self.is_held {
            // It may hang over a side, as other windows do. But what's on it is there to be read to the end.
            let part = 120.0 * point;
            area = Rect { x: x.clamp(screen.area.x - width + part, screen.area.x + w - part), ..ball::within(area, &screen, 0.0) };
        }
        self.put(window, area, point);
    }

    fn size(&self, screen: &ball::Screen) -> (f64, f64) {
        let (Rect { w, h, .. }, point) = (screen.area, screen.point);
        let width = if self.place == Place::Corner { NARROW * point } else { (WIDTH * point).min(w - 20.0 * point) };
        (width, (self.height * point).min(h * 0.85))
    }

    /// `point`: how many of the units it's given in a point is.
    fn put(&self, window: &Window, area: Rect, point: f64) {
        let (width, height) = (area.w / point, area.h / point);
        window.set_inner_size(LogicalSize::new(width, height));
        // GTK never makes a window smaller that the user can't resize, unless it's told what it needs.
        #[cfg(target_os = "linux")]
        gtk::prelude::WidgetExt::set_size_request(tao::platform::unix::WindowExtUnix::gtk_window(window), width as i32, height as i32);
        if !self.is_held || cfg!(target_os = "macos") {
            if cfg!(windows) {
                window.set_outer_position(PhysicalPosition::new(area.x, area.y));
            } else {
                window.set_outer_position(LogicalPosition::new(area.x, area.y));
            }
        }
        self.shared.set_area(Some(ball::to_hands(area)));
    }

    fn set_menus(&mut self) {
        let choices = ball::menu(&choices(self.language));
        match &self.tray {
            Some(tray) => tray.set_menu(Some(Box::new(choices))),
            None => self.tray = tray(choices).ok(),
        }
        #[cfg(target_os = "macos")]
        {
            self.bar = bar(self.language).ok();
            if let Some(bar) = &self.bar {
                bar.init_for_nsapp();
            }
        }
    }

    fn set_ball(&mut self, settings: settings::Ball) {
        if !settings.shows {
            self.ball = None;
        } else if let Some(ball) = &mut self.ball {
            ball.set_walks(settings.walks);
        } else if self.shared.has_ball {
            let own = self.shared.clone();
            self.ball = Ball::new(settings.place, settings.walks, move |touch| own.tell(News::Touched(touch)));
        }
    }

    fn set_shortcut(&mut self, text: &str) {
        #[cfg(target_os = "linux")]
        if !raya_hands::has_mouse_and_keys() {
            let (shared, keys, language) = (self.shared.clone(), text.to_string(), self.language);
            // It waits for as long as the shortcut is used.
            thread::spawn(move || {
                let on_ready = || shared.page(json!({ "shortcut": true }));
                let about = language.say("Raya: зажми и говори", "Raya: hold and speak");
                if raya_hands::watch_shortcut(&keys, about, on_ready, |is_down| shared.tell(News::Key(is_down))).is_err() {
                    shared.page(json!({ "shortcut": false }));
                }
            });
            return;
        }
        let Some(keys) = &self.keys else { return self.page(json!({ "shortcut": false })) };
        let Ok(wanted) = text.parse::<HotKey>() else { return self.page(json!({ "shortcut": false })) };
        if let Some(old) = self.shortcut.take() {
            let _ = keys.unregister(old);
        }
        let works = keys.register(wanted).is_ok();
        if works {
            self.shortcut = Some(wanted);
        }
        self.page(json!({ "shortcut": works }));
    }
}

/// On Linux tao sleeps until something happens, whatever time it was told. So something has to.
#[cfg(target_os = "linux")]
fn wake_at(next: Option<Instant>, alarm: &std::rc::Rc<std::cell::Cell<Option<Instant>>>) {
    let Some(next) = next.filter(|next| alarm.get().is_none_or(|set| *next < set)) else { return };
    alarm.set(Some(next));
    let own = alarm.clone();
    // A little later, never earlier: it would go back to sleep for good.
    let wait = next.saturating_duration_since(Instant::now()) + Duration::from_millis(1);
    gtk::glib::timeout_add_local_once(wait, move || {
        if own.get() == Some(next) {
            own.set(None);
        }
    });
}

/// Where the window is, in what the system counts in: points on a Mac and with GTK, the screen's own dots on Windows.
fn corner(window: &Window) -> Spot {
    let at = window.outer_position().unwrap_or_default();
    let point = if cfg!(windows) { 1.0 } else { window.scale_factor() };
    (f64::from(at.x) / point, f64::from(at.y) / point)
}

#[cfg(not(target_os = "linux"))]
fn take_keyboard(window: &Window) {
    window.set_focus();
}
/// X11 desktops give the keyboard only to who can say when the user asked for it. Without a time it looks like stealing, and what
/// is typed goes on into the other app.
#[cfg(target_os = "linux")]
fn take_keyboard(window: &Window) {
    use gtk::{gdk, prelude::*};
    use tao::platform::unix::WindowExtUnix;
    let window = window.gtk_window();
    window.show_all();
    let Some(own) = window.window().filter(|own| own.is::<gdkx11::X11Window>()) else { return window.present() };
    // The time comes as such an event. If they are off, it would be waited for forever.
    own.set_events(own.events() | gdk::EventMask::PROPERTY_CHANGE_MASK);
    window.present_with_time(own.downcast_ref().map_or(0, gdkx11::x11_get_server_time));
}

/// Lets the app that was used before have the keyboard again, while our window may still be seen.
#[cfg(target_os = "macos")]
fn give_way(target: &EventLoopWindowTarget<News>) {
    use tao::platform::macos::EventLoopWindowTargetExtMacOS;
    target.hide_application();
    if let Some(main) = objc2::MainThreadMarker::new() {
        objc2_app_kit::NSApplication::sharedApplication(main).unhideWithoutActivation();
    }
}
#[cfg(not(target_os = "macos"))]
fn give_way(_: &EventLoopWindowTarget<News>) {}

fn panel(target: &EventLoopWindowTarget<News>, shared: &Shared, language: Language) -> Result<Panel> {
    let builder = WindowBuilder::new()
        .with_title("Raya")
        .with_decorations(false)
        .with_transparent(true)
        .with_window_icon(tao::window::Icon::from_rgba(orb(64), 64, 64).ok())
        .with_resizable(false)
        .with_visible(false)
        .with_visible_on_all_workspaces(true)
        .with_inner_size(LogicalSize::new(WIDTH, 76.0));
    #[cfg(windows)]
    let builder = tao::platform::windows::WindowBuilderExtWindows::with_undecorated_shadow(builder, false);
    let window = builder.build(target).context("The window can't be opened.")?;
    let start = format!("window.WORDS = {};", words::for_page(language));
    let own = shared.clone();
    let view = WebViewBuilder::new()
        .with_transparent(true)
        .with_html(PAGE)
        .with_initialization_script(start)
        .with_accept_first_mouse(true)
        .with_incognito(true)
        // The page is all there is: nothing on it leads anywhere.
        .with_navigation_handler(|address| address.starts_with("about:") || address.starts_with("data:"))
        .with_ipc_handler(move |request| {
            if let Ok(message) = serde_json::from_str(request.body()) {
                own.tell(News::FromPage(message));
            }
        });
    #[cfg(not(target_os = "linux"))]
    let page = view.build(&window)?;
    #[cfg(target_os = "linux")]
    let page = {
        use {tao::platform::unix::WindowExtUnix, wry::WebViewBuilderExtUnix};
        view.build_gtk(window.default_vbox().context("no place for the page")?)?
    };
    Ok(Panel { page, window })
}

/// What there is to choose from on the icon in the tray, and on the ball.
fn choices(language: Language) -> [(&'static str, &'static str); 4] {
    [
        ("open", language.say("Открыть", "Open")),
        ("settings", language.say("Настройки", "Settings")),
        ("", ""),
        ("quit", language.say("Выйти из Raya", "Quit Raya")),
    ]
}

/// The menu every app on a Mac has. Without it not even copying and pasting would work in the window.
#[cfg(target_os = "macos")]
fn bar(language: Language) -> Result<tray_icon::menu::Menu> {
    use tray_icon::menu::{Menu, MenuItem, PredefinedMenuItem as Known, Submenu};
    let line = Known::separator();
    let settings = MenuItem::with_id("settings", language.say("Настройки", "Settings"), true, Some("cmd+Comma".parse()?));
    let quit = MenuItem::with_id("quit", language.say("Выйти из Raya", "Quit Raya"), true, Some("cmd+KeyQ".parse()?));
    let close = MenuItem::with_id("close", language.say("Закрыть", "Close"), true, Some("cmd+KeyW".parse()?));
    let hide = Known::hide(Some(language.say("Скрыть Raya", "Hide Raya")));
    let own = Submenu::with_items("Raya", true, &[&settings, &line, &hide, &line, &quit])?;
    let edit = Submenu::with_items(
        language.say("Правка", "Edit"),
        true,
        &[
            &Known::undo(Some(language.say("Отменить", "Undo"))),
            &Known::redo(Some(language.say("Повторить", "Redo"))),
            &line,
            &Known::cut(Some(language.say("Вырезать", "Cut"))),
            &Known::copy(Some(language.say("Скопировать", "Copy"))),
            &Known::paste(Some(language.say("Вставить", "Paste"))),
            &Known::select_all(Some(language.say("Выбрать все", "Select All"))),
        ],
    )?;
    let window = Submenu::with_items(language.say("Окно", "Window"), true, &[&close])?;
    Ok(Menu::with_items(&[&own, &edit, &window])?)
}

fn tray(menu: tray_icon::menu::Menu) -> Result<TrayIcon> {
    // On Windows a click opens the window, and the other button the menu, as with other icons there.
    let builder = TrayIconBuilder::new().with_menu(Box::new(menu)).with_menu_on_left_click(!cfg!(windows)).with_tooltip("Raya");
    let icon = Icon::from_rgba(orb(64), 64, 64)?;
    // Black or white on a Mac, like everything in its menu bar.
    #[cfg(target_os = "macos")]
    let builder = builder.with_icon_templated(icon);
    #[cfg(not(target_os = "macos"))]
    let builder = builder.with_icon(icon);
    Ok(builder.build()?)
}

/// Raya's mark: a blue disc with a dot that looks up. The dot is a hole, so that it's there in one colour, too.
pub fn orb(size: usize) -> Vec<u8> {
    let half = size as f32 / 2.0;
    let mut pixels = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let (dx, dy) = ((x as f32 + 0.5) / half - 1.0, (y as f32 + 0.5) / half - 1.0);
            // How much of the pixel is inside, for smooth edges.
            let inside = |distance: f32, radius: f32| ((radius - distance) * half + 0.5).clamp(0.0, 1.0);
            let disc = inside(dx.hypot(dy), 0.92) * (1.0 - inside((dx + 0.29).hypot(dy + 0.29), 0.29));
            pixels.extend([31, 99, 255, (disc * 255.0) as u8]);
        }
    }
    pixels
}

/// For starting her from a shortcut that the desktop itself has.
pub fn ask_running(message: &str) -> Result<()> {
    if link::pass_on(&files::home(), message) { Ok(()) } else { anyhow::bail!("Raya isn't running.") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mark_is_round_and_blue() {
        let pixels = orb(64);
        let at = |x: usize, y: usize| &pixels[(y * 64 + x) * 4..][..4];
        assert_eq!((pixels.len(), at(0, 0)[3], at(32, 32)[3]), (64 * 64 * 4, 0, 255));
        assert!(at(32, 32)[2] > at(32, 32)[0]);
    }

    #[test]
    fn shortcuts_can_be_read() {
        // As the page writes them.
        for text in [&raya_core::settings::Settings::default().shortcut[..], "ctrl+alt+KeyR", "super+shift+Digit1", "F5", "alt+Backquote"] {
            assert!(text.parse::<HotKey>().is_ok(), "{text}");
        }
    }
}
