//! Mouse and keyboard.

use crate::system;
use anyhow::{Result, anyhow, bail};
use enigo::{Axis, Button, Coordinate, Direction, Enigo, Key, Keyboard, Mouse, Settings};
use raya_core::{instant::MediaKey, steps::Click};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicI64, Ordering::Relaxed},
    },
    thread,
    time::{Duration, Instant},
};

/// How far the mouse may be from where Raya left it before it counts as taken.
const NUDGE: i32 = 40;

pub struct Hands {
    enigo: Enigo,
    watch: Option<Watch>,
}

impl Hands {
    pub fn new() -> Result<Self> {
        let settings = Settings { open_prompt_to_get_permissions: false, ..Default::default() };
        let enigo = Enigo::new(&settings).map_err(|e| anyhow!("Raya isn't allowed to use the mouse and keyboard: {e}"))?;
        Ok(Self { enigo, watch: None })
    }

    /// From now on the user can stop everything with Esc twice, or by taking the mouse.
    pub fn watch(&mut self) -> Watch {
        let watch = Watch::start();
        self.watch = Some(watch.clone());
        watch
    }

    fn check(&self) -> Result<()> {
        if self.watch.as_ref().is_some_and(Watch::is_stopped) { bail!("The user stopped it.") } else { Ok(()) }
    }

    pub fn click(&mut self, (x, y): (f64, f64), how: Click) -> Result<()> {
        self.check()?;
        let (x, y) = (x.round() as i32, y.round() as i32);
        self.move_to(x, y)?;
        let (button, times) = match how {
            Click::Once => (Button::Left, 1),
            Click::Double => (Button::Left, 2),
            Click::Right => (Button::Right, 1),
        };
        for _ in 0..times {
            self.enigo.button(button, Direction::Click)?;
        }
        Ok(())
    }

    /// Quickly, but not at once: one sees where it goes, and apps that wait for the mouse to come notice it.
    fn move_to(&mut self, x: i32, y: i32) -> Result<()> {
        let (from_x, from_y) = self.enigo.location().unwrap_or((x, y));
        const STEPS: i32 = 12;
        for step in 1..=STEPS {
            self.check()?;
            // Slower towards the end.
            let part = 1.0 - (1.0 - f64::from(step) / f64::from(STEPS)).powi(3);
            let at = |from: i32, to: i32| from + (f64::from(to - from) * part).round() as i32;
            let (x, y) = (at(from_x, x), at(from_y, y));
            if let Some(watch) = &self.watch {
                watch.expect(x, y);
            }
            self.enigo.move_mouse(x, y, Coordinate::Abs)?;
            thread::sleep(Duration::from_millis(10));
        }
        Ok(())
    }

    pub fn type_text(&mut self, text: &str) -> Result<()> {
        // In short pieces, so that a long text can be stopped.
        let letters: Vec<char> = text.chars().collect();
        for piece in letters.chunks(16) {
            self.check()?;
            self.enigo.text(&piece.iter().collect::<String>())?;
            thread::sleep(Duration::from_millis(5));
        }
        Ok(())
    }

    /// `cmd+shift+t`, as `Step::Press` has it.
    pub fn press(&mut self, keys: &str) -> Result<()> {
        self.check()?;
        let keys: Vec<Key> = keys.split('+').map(|k| key(k).ok_or_else(|| anyhow!("There is no key “{k}”."))).collect::<Result<_>>()?;
        let Some((last, held)) = keys.split_last() else { return Ok(()) };
        if *last == Key::Escape && let Some(watch) = &self.watch {
            watch.own_escape();
        }
        for key in held {
            self.enigo.key(*key, Direction::Press)?;
        }
        let result = self.enigo.key(*last, Direction::Click);
        // Never leaves a key held down, whatever happened.
        for key in held.iter().rev() {
            let _ = self.enigo.key(*key, Direction::Release);
        }
        Ok(result?)
    }

    pub fn scroll(&mut self, is_down: bool) -> Result<()> {
        self.check()?;
        Ok(self.enigo.scroll(if is_down { 8 } else { -8 }, Axis::Vertical)?)
    }

    pub fn media(&mut self, key: MediaKey) -> Result<()> {
        let key = match key {
            MediaKey::PlayPause => Key::MediaPlayPause,
            MediaKey::Next => Key::MediaNextTrack,
            MediaKey::Previous => Key::MediaPrevTrack,
        };
        Ok(self.enigo.key(key, Direction::Click)?)
    }
}

fn key(name: &str) -> Option<Key> {
    Some(match name {
        // Models trained on one system write its keys on another.
        "cmd" if cfg!(target_os = "macos") => Key::Meta,
        "cmd" | "ctrl" => Key::Control,
        "alt" => Key::Alt,
        "shift" => Key::Shift,
        "enter" => Key::Return,
        "escape" => Key::Escape,
        "tab" => Key::Tab,
        "space" => Key::Space,
        "backspace" => Key::Backspace,
        "delete" => Key::Delete,
        "up" => Key::UpArrow,
        "down" => Key::DownArrow,
        "left" => Key::LeftArrow,
        "right" => Key::RightArrow,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" => Key::PageUp,
        "pagedown" => Key::PageDown,
        "f1" => Key::F1,
        "f2" => Key::F2,
        "f3" => Key::F3,
        "f4" => Key::F4,
        "f5" => Key::F5,
        "f6" => Key::F6,
        "f7" => Key::F7,
        "f8" => Key::F8,
        "f9" => Key::F9,
        "f10" => Key::F10,
        "f11" => Key::F11,
        "f12" => Key::F12,
        one => {
            let mut letters = one.chars();
            return letters.next().filter(|_| letters.next().is_none()).map(Key::Unicode);
        }
    })
}

/// Notices when the user wants the computer back. It looks only while this value is alive.
#[derive(Clone)]
pub struct Watch(Arc<Watched>);

struct Watched {
    is_stopped: AtomicBool,
    /// Where Raya put the mouse: x and y in one number. -1 before she has.
    place: AtomicI64,
    /// Until then a pressed Esc is her own, in milliseconds since the start.
    own_escape: AtomicI64,
    start: Instant,
}

impl Watch {
    fn start() -> Self {
        let watched = Arc::new(Watched { is_stopped: false.into(), place: (-1).into(), own_escape: 0.into(), start: Instant::now() });
        let weak = Arc::downgrade(&watched);
        thread::spawn(move || {
            let mut mouse = Enigo::new(&Settings { open_prompt_to_get_permissions: false, ..Default::default() }).ok();
            let (mut was_down, mut last) = (false, None::<Instant>);
            while let Some(watched) = weak.upgrade() {
                let is_down = system::is_escape_down();
                if is_down && !was_down && watched.start.elapsed().as_millis() as i64 > watched.own_escape.load(Relaxed) {
                    if last.is_some_and(|l| l.elapsed() < Duration::from_millis(900)) {
                        watched.is_stopped.store(true, Relaxed);
                    }
                    last = Some(Instant::now());
                }
                was_down = is_down;
                let place = watched.place.load(Relaxed);
                if let Some((x, y)) = mouse.as_mut().and_then(|m| m.location().ok()).filter(|_| place >= 0) {
                    let (own_x, own_y) = ((place >> 32) as i32 - OFFSET, (place & 0xffff_ffff) as i32 - OFFSET);
                    // She may have moved on since the place was read.
                    if ((x - own_x).abs() > NUDGE || (y - own_y).abs() > NUDGE) && watched.place.load(Relaxed) == place {
                        watched.is_stopped.store(true, Relaxed);
                    }
                }
                drop(watched);
                thread::sleep(Duration::from_millis(30));
            }
        });
        Self(watched)
    }

    pub fn is_stopped(&self) -> bool {
        self.0.is_stopped.load(Relaxed)
    }
    pub fn stop(&self) {
        self.0.is_stopped.store(true, Relaxed);
    }
    fn expect(&self, x: i32, y: i32) {
        self.0.place.store(i64::from(x + OFFSET) << 32 | i64::from(y + OFFSET), Relaxed);
    }
    fn own_escape(&self) {
        self.0.own_escape.store(self.0.start.elapsed().as_millis() as i64 + 200, Relaxed);
    }
}

/// A second screen can be left of the first or above it, where places are negative.
const OFFSET: i32 = 1 << 20;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_of_the_step_language_exists() {
        for name in ["cmd", "ctrl", "alt", "shift", "enter", "escape", "tab", "space", "backspace", "delete", "up", "home", "pagedown", "f12", "t", "ы", "="] {
            assert!(key(name).is_some(), "{name}");
        }
        assert!(key("nonsense").is_none() && key("").is_none());
    }

    #[test]
    fn a_place_survives_being_packed() {
        for (x, y) in [(0, 0), (-1920, -300), (3840, 2160)] {
            let place = i64::from(x + OFFSET) << 32 | i64::from(y + OFFSET);
            assert_eq!(((place >> 32) as i32 - OFFSET, (place & 0xffff_ffff) as i32 - OFFSET), (x, y));
        }
    }
}
