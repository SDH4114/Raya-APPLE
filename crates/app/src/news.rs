//! What the threads tell each other: the window's, the one that thinks, and the one that listens.

use crate::ball::Touch;
use raya_core::{language::Language, screen::Rect, settings::Ball};
use serde_json::Value;
use std::sync::{
    Arc, Mutex, PoisonError,
    atomic::{AtomicBool, Ordering::Relaxed},
    mpsc,
};
use tao::event_loop::EventLoopProxy;

/// For the window.
#[derive(Debug)]
pub enum News {
    /// Goes on to the page as it is.
    Page(Value),
    FromPage(Value),
    Place(Place),
    /// A model on this computer is to be chosen, in the system's own window for files: for thinking ("own"), or for speech ("speech").
    Choose(String),
    /// The shortcut went down, or up.
    Key(bool),
    Menu(String),
    Tray,
    Shortcut(String),
    /// Another one was chosen, in the settings or the welcome.
    Language(Language, String),
    /// Her name was heard. She shows herself, out of the way of the app in use.
    Called,
    /// Something is about to be clicked there: the window makes room, and the ball goes along.
    Near((f64, f64)),
    /// A picture of the screen is about to be taken.
    Unseen,
    /// The mouse did something to the ball.
    Touched(Touch),
    /// The ball is to be shown, or not any more.
    Ball(Ball),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    Hidden,
    /// In the middle, with the keyboard.
    Center,
    /// Small and out of the way, while the keyboard belongs to another app.
    Corner,
}

/// For the thread that thinks.
pub enum Work {
    Say {
        text: String,
        aloud: bool,
    },
    /// Something on the page was changed.
    Page(Value),
    /// Settings or files changed: show the new state.
    Refresh,
}

/// For the thread that listens and speaks.
pub enum Sound {
    Down,
    Up,
    /// The microphone on the page: listens until a pause.
    Click,
    Cancel,
    Speak(String),
    /// The answer to something that was said aloud, whole or as much of it as is written.
    Answer {
        text: String,
        begins: bool,
        /// What's said next needs no name.
        ends: bool,
    },
    /// A question that a spoken yes or no answers.
    Ask(String),
    /// Somebody speaks in the room.
    Overheard,
    Settings(Box<raya_core::settings::Settings>),
}

#[derive(Clone)]
pub struct Shared {
    news: EventLoopProxy<News>,
    pub work: mpsc::Sender<Work>,
    pub sound: mpsc::Sender<Sound>,
    is_stopped: Arc<AtomicBool>,
    is_busy: Arc<AtomicBool>,
    /// Waits for a yes or a no.
    question: Arc<Mutex<Option<mpsc::Sender<bool>>>>,
    /// Where on the screen the window is, while it can be seen.
    area: Arc<Mutex<Option<Rect>>>,
    /// Whether there can be a ball on this desktop.
    pub has_ball: bool,
}

impl Shared {
    pub fn new(news: EventLoopProxy<News>, has_ball: bool) -> (Self, mpsc::Receiver<Work>, mpsc::Receiver<Sound>) {
        let (work, works) = mpsc::channel();
        let (sound, sounds) = mpsc::channel();
        (
            Self {
                news,
                work,
                sound,
                is_stopped: Arc::default(),
                is_busy: Arc::default(),
                question: Arc::default(),
                area: Arc::default(),
                has_ball,
            },
            works,
            sounds,
        )
    }

    /// Nobody listens any more only when the program is ending.
    pub fn tell(&self, news: News) {
        let _ = self.news.send_event(news);
    }
    pub fn page(&self, value: Value) {
        self.tell(News::Page(value));
    }
    pub fn work(&self, work: Work) {
        let _ = self.work.send(work);
    }
    pub fn sound(&self, sound: Sound) {
        let _ = self.sound.send(sound);
    }

    pub fn set_area(&self, area: Option<Rect>) {
        *self.area.lock().unwrap_or_else(PoisonError::into_inner) = area;
    }
    pub fn covers(&self, (x, y): (f64, f64)) -> bool {
        let area = *self.area.lock().unwrap_or_else(PoisonError::into_inner);
        area.is_some_and(|a| x >= a.x && y >= a.y && x <= a.x + a.w && y <= a.y + a.h)
    }

    pub fn stop(&self) {
        self.is_stopped.store(true, Relaxed);
        self.answer(false);
    }
    pub fn is_stopped(&self) -> bool {
        self.is_stopped.load(Relaxed)
    }
    /// Whether a request is being worked on.
    pub fn is_busy(&self) -> bool {
        self.is_busy.load(Relaxed)
    }
    pub fn begin(&self) {
        self.is_stopped.store(false, Relaxed);
        self.is_busy.store(true, Relaxed);
    }
    pub fn end(&self) {
        self.is_busy.store(false, Relaxed);
    }

    pub fn ask(&self) -> mpsc::Receiver<bool> {
        let (answer, wait) = mpsc::channel();
        *self.question.lock().unwrap_or_else(PoisonError::into_inner) = Some(answer);
        wait
    }
    /// Whether there was a question.
    pub fn answer(&self, yes: bool) -> bool {
        self.question.lock().unwrap_or_else(PoisonError::into_inner).take().is_some_and(|q| q.send(yes).is_ok())
    }
    pub fn is_asking(&self) -> bool {
        self.question.lock().unwrap_or_else(PoisonError::into_inner).is_some()
    }
}
