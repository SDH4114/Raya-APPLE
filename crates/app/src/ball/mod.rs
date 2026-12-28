//! Raya as a small ball on the desktop: a click on it, and she listens. It stays where it's put; now and then it rolls a little to
//! the side, and back. No page and no graphics card: a picture of a few thousand points, drawn only when something about it changes.

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod pane;
#[cfg(target_os = "macos")]
#[path = "mac.rs"]
mod pane;
#[cfg(windows)]
#[path = "windows.rs"]
mod pane;

use pane::Pane;
pub use pane::{is_possible, mouse, screens};
use raya_core::screen::Rect;
use serde_json::Value;
use std::{
    f64::consts::{PI, TAU},
    time::{Duration, Instant},
};
use tray_icon::menu::{Menu, MenuItem, PredefinedMenuItem};

/// Half of the ball, in points.
const RADIUS: f64 = 22.0;
/// The side of the picture it's in: there has to be room for a shadow and for what shows that she listens.
const SIDE: f64 = 84.0;
/// At least this much is between the ball and the edge of the screen.
const GAP: f64 = 2.0;
const FRAME: Duration = Duration::from_millis(16);
/// Points in a second, rolling.
const PACE: f64 = 80.0;
/// Points in a second. Slower than this it was put down, not thrown.
const THROWN: f64 = 600.0;
/// It stays where it is while the mouse is this close: a thing that runs away can't be clicked.
const NEAR: f64 = 90.0;
/// From this far away the dot looks at the mouse from the very edge of the ball. Closer, it comes to meet it.
const FAR: f64 = 60.0;
/// Where the dot is when there's nothing to look at: up and to the left, as in the mark.
const AHEAD: Spot = (-std::f64::consts::FRAC_1_SQRT_2, -std::f64::consts::FRAC_1_SQRT_2);
/// How often to see whether a film or a game fills the screen, where the system doesn't tell.
const LOOK: Duration = Duration::from_secs(3);

/// A place on a screen, in whatever the system counts in.
pub type Spot = (f64, f64);

/// A screen without the bars of the system.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    pub area: Rect,
    /// How many of the system's units a point is.
    pub point: f64,
    /// How many dots of the screen a unit is.
    pub fine: f64,
}

/// What the mouse does to it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Touch {
    Down,
    Moved,
    Up,
    Menu,
    Left,
}

/// What came of it.
#[derive(Debug, PartialEq)]
pub enum Wish {
    Listen,
    /// What else can be done, to choose from.
    Choices,
    /// It was put somewhere else.
    Live(Spot),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Mood {
    #[default]
    Idle,
    Listening,
    Thinking,
    /// Using apps. It goes along, and clicks go through it.
    Working,
    Asking,
}

/// What goes on, put together from what the page is told.
#[derive(Debug, Default)]
pub struct Feeling {
    is_listening: bool,
    /// She has just talked with the user, who may go on without her name.
    is_awake: bool,
    is_understanding: bool,
    is_busy: bool,
    is_driving: bool,
    is_asking: bool,
    /// How loud the user speaks, from 0 to 1.
    pub level: f64,
}

impl Feeling {
    pub fn take(&mut self, news: &Value) {
        for (name, is) in [
            ("listening", &mut self.is_listening),
            ("awake", &mut self.is_awake),
            ("understanding", &mut self.is_understanding),
            ("busy", &mut self.is_busy),
        ] {
            *is = news[name].as_bool().unwrap_or(*is);
        }
        if let Some(status) = news["status"].as_str() {
            self.is_driving = status == "driving";
        }
        if let Some(question) = news.get("ask") {
            self.is_asking = !question.is_null();
        }
        self.level = news["level"].as_f64().unwrap_or(if self.is_listening { self.level } else { 0.0 });
    }

    pub fn mood(&self) -> Mood {
        if self.is_listening {
            Mood::Listening
        } else if self.is_asking {
            Mood::Asking
        } else if self.is_busy && self.is_driving {
            Mood::Working
        } else if self.is_busy || self.is_understanding {
            Mood::Thinking
        } else if self.is_awake {
            Mood::Listening
        } else {
            Mood::Idle
        }
    }
}

/// Goes to where it should be like a thing with weight, from wherever it is and however fast it moves.
#[derive(Clone, Copy, Debug)]
struct Spring {
    is: f64,
    goal: f64,
    speed: f64,
    /// Seconds it takes, about.
    time: f64,
    /// Below 1 it goes a little too far first.
    damping: f64,
}

impl Spring {
    fn new(is: f64, time: f64) -> Self {
        Self { is, goal: is, speed: 0.0, time, damping: 1.0 }
    }
    fn pass(&mut self, seconds: f64) {
        let pull = TAU / self.time;
        // In small steps, or a slow computer would throw it off the screen.
        let steps = (seconds / 0.004).ceil().max(1.0);
        let step = seconds / steps;
        for _ in 0..steps as usize {
            self.speed += (pull * pull * (self.goal - self.is) - 2.0 * self.damping * pull * self.speed) * step;
            self.is += self.speed * step;
        }
    }
    fn is_still(&self, enough: f64) -> bool {
        (self.goal - self.is).abs() < enough && self.speed.abs() < enough * 10.0
    }
    fn jump(&mut self, to: f64) {
        (self.is, self.goal, self.speed) = (to, to, 0.0);
    }
}

/// Rolling to the side.
#[derive(Clone, Copy, Debug)]
struct Roll {
    from: Spot,
    /// Where the dot was. It turns with the ball.
    dot: Spot,
    by: f64,
    began: Instant,
    seconds: f64,
}

/// Held by the mouse.
struct Grip {
    /// From the mouse to the middle of the ball.
    offset: Spot,
    start: Spot,
    is_moved: bool,
    trail: Vec<(Instant, Spot)>,
}

/// When there's something to do next. The window's loop comes by several times for each picture.
#[derive(Clone, Copy, Debug)]
struct Pace {
    last: Instant,
    due: Option<Instant>,
}

impl Pace {
    /// Seconds since the last time, if it's time again.
    fn begin(&mut self, now: Instant) -> Option<f64> {
        if self.due.is_none_or(|due| now < due) {
            return None;
        }
        // After a long rest nothing leaps.
        let seconds = (now - self.last).as_secs_f64().min(0.05);
        self.last = now;
        Some(seconds)
    }
    /// Something happened: sooner than planned, but not before the last picture was seen.
    fn hurry(&mut self) {
        let next = self.last + FRAME;
        self.due = Some(self.due.map_or(next, |due| due.min(next)));
    }
}

/// Watches the mouse for whoever looks at it: often while it moves, seldom after that, so that it costs next to nothing.
#[derive(Clone, Copy, Debug)]
pub struct Gaze {
    mouse: Option<Spot>,
    moved: Instant,
    pub next: Instant,
}

impl Gaze {
    pub fn new(now: Instant) -> Self {
        Self { mouse: None, moved: now, next: now }
    }
    /// Where the mouse is, if it's time to look and it's somewhere else than before.
    pub fn look(&mut self, now: Instant, mouse: impl FnOnce() -> Spot) -> Option<Spot> {
        if now < self.next {
            return None;
        }
        // Where the system doesn't tell, it's far beyond any screen.
        let mouse = Some(mouse()).filter(|m| m.0.abs() < 1e6 && m.1.abs() < 1e6);
        let is_new = mouse != self.mouse;
        if is_new {
            (self.mouse, self.moved) = (mouse, now);
        }
        let still = now - self.moved;
        self.next = now
            + match still.as_secs() {
                0 => FRAME * 2,
                1..10 => Duration::from_millis(100),
                _ => Duration::from_millis(250),
            };
        mouse.filter(|_| is_new)
    }
}

/// Where the dot has to be to look from one place at another: from 0 in the middle to 1 at the edge.
fn towards(from: Spot, to: Spot, far: f64) -> Spot {
    let away = distance(from, to).max(far);
    ((to.0 - from.0) / away, (to.1 - from.1) / away)
}

fn turned((x, y): Spot, by: f64) -> Spot {
    let (sin, cos) = by.sin_cos();
    (x * cos - y * sin, x * sin + y * cos)
}

/// What it looks like: all there is to draw.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    /// Where the dot is: from the middle to the edge is 1.
    dot: (f32, f32),
    /// How much larger the dot is than in the mark, from 0 to 1.
    wide: f32,
    /// How far the light around it reaches, from 0 to 1.
    halo: f32,
    size: f32,
}

pub struct Ball {
    pane: Pane,
    screen: Screen,
    walks: bool,
    x: Spring,
    y: Spring,
    /// Where it stays when it has nothing to do.
    rest: Spot,
    /// Where the user put it. After a stroll it comes back here.
    home: Spot,
    roll: Option<Roll>,
    next_roll: Instant,
    grip: Option<Grip>,
    mood: Mood,
    gaze: Gaze,
    /// Where the mouse was seen last.
    mouse: Option<Spot>,
    dot_x: Spring,
    dot_y: Spring,
    wide: Spring,
    halo: Spring,
    size: Spring,
    level: f64,
    /// Out of sight until then, for a picture of the screen.
    hidden_until: Option<Instant>,
    is_in_the_way: bool,
    next_look: Instant,
    is_over: bool,
    drawn: Option<(Look, f64)>,
    placed: Option<Spot>,
    pace: Pace,
    dice: u64,
}

impl Ball {
    /// `place`: where the user left it.
    pub fn new(place: Option<Spot>, walks: bool, tell: impl Fn(Touch) + 'static) -> Option<Self> {
        let screens = pane::screens();
        let first = *screens.first()?;
        let (corner, off) = ((first.area.x + first.area.w, first.area.y + first.area.h), 60.0 * first.point);
        let spot = place.unwrap_or((corner.0 - off, corner.1 - off));
        let screen = nearest(&screens, spot)?;
        let rest = inside(&screen, spot);
        let now = Instant::now();
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
        let mut ball = Self {
            pane: Pane::open(SIDE * screen.point, tell)?,
            screen,
            walks,
            x: Spring::new(rest.0, 0.4),
            y: Spring::new(rest.1, 0.4),
            rest,
            home: rest,
            roll: None,
            next_roll: now,
            grip: None,
            mood: Mood::Idle,
            gaze: Gaze::new(now),
            mouse: None,
            dot_x: Spring::new(AHEAD.0, 0.25),
            dot_y: Spring::new(AHEAD.1, 0.25),
            wide: Spring::new(0.0, 0.35),
            halo: Spring::new(0.0, 0.2),
            // It grows out of nothing, and goes a little too far.
            size: Spring { goal: 1.0, damping: 0.7, ..Spring::new(0.2, 0.4) },
            level: 0.0,
            hidden_until: None,
            is_in_the_way: false,
            next_look: now,
            is_over: false,
            drawn: None,
            placed: None,
            pace: Pace { last: now, due: Some(now) },
            dice: seed | 1,
        };
        ball.next_roll = now + ball.pause();
        ball.tick();
        ball.appear();
        Some(ball)
    }

    pub fn set_walks(&mut self, walks: bool) {
        self.walks = walks;
        self.next_roll = Instant::now() + self.pause();
        self.pace.hurry();
    }

    pub fn set_mood(&mut self, mood: Mood) {
        let before = std::mem::replace(&mut self.mood, mood);
        if before == mood {
            return;
        }
        self.pace.hurry();
        self.stop();
        self.pane.let_through(mood == Mood::Working);
        self.wide.goal = f64::from(u8::from(matches!(mood, Mood::Listening | Mood::Asking)));
        if before == Mood::Working {
            self.fly(self.rest);
        }
        if mood != Mood::Listening {
            self.level = 0.0;
        }
    }

    /// How loud the user speaks, from 0 to 1.
    pub fn set_level(&mut self, level: f64) {
        self.level = level.clamp(0.0, 1.0);
    }

    /// Something is about to be clicked there: it flies along, next to it.
    pub fn go_along(&mut self, place: Spot) {
        if self.mood != Mood::Working || self.grip.is_some() {
            return;
        }
        let place = from_hands(place);
        let screen = nearest(&pane::screens(), place).unwrap_or(self.screen);
        self.fly(beside(&screen, place));
    }

    /// How many of the system's units a point is where it lives.
    pub fn scale(&self) -> f64 {
        self.screen.point
    }

    /// A picture of the screen is about to be taken.
    pub fn hide_for(&mut self, time: Duration) {
        self.hidden_until = Some(Instant::now() + time);
        self.pace.hurry();
        self.appear();
    }

    fn appear(&self) {
        self.pane.show(self.hidden_until.is_none() && !self.is_in_the_way);
    }

    /// Where a window of this size, in points, goes next to it: the corner at the top left, and the size in the system's units.
    pub fn next_to(&self, width: f64, height: f64) -> Rect {
        next_to(&self.screen, self.rest, width, height)
    }

    /// Shows what there is to choose from, next to the mouse. What is chosen comes as from any other menu.
    pub fn offer(&self, choices: &[(&'static str, &'static str)], tell: impl Fn(&'static str) + 'static) {
        self.pane.offer(choices, tell);
    }

    pub fn touch(&mut self, touch: Touch) -> Option<Wish> {
        let (now, mouse) = (Instant::now(), pane::mouse());
        self.pace.hurry();
        match touch {
            Touch::Down => {
                self.stop();
                self.grip = Some(Grip { offset: (self.x.is - mouse.0, self.y.is - mouse.1), start: mouse, is_moved: false, trail: vec![] });
                self.size.goal = 0.92;
            }
            Touch::Moved => {
                self.is_over = true;
                let point = self.screen.point;
                let Some(grip) = &mut self.grip else {
                    if self.mood == Mood::Idle {
                        self.size.goal = 1.06;
                    }
                    return None;
                };
                grip.is_moved |= distance(grip.start, mouse) > 4.0 * point;
                if grip.is_moved {
                    let to = (mouse.0 + grip.offset.0, mouse.1 + grip.offset.1);
                    grip.trail.push((now, to));
                    grip.trail.retain(|(then, _)| now - *then < Duration::from_millis(90));
                    self.size.goal = 1.06;
                    (self.x.is, self.y.is) = to;
                    (self.x.goal, self.y.goal) = to;
                    (self.x.speed, self.y.speed) = (0.0, 0.0);
                }
            }
            Touch::Up => {
                let grip = self.grip.take()?;
                self.size.goal = 1.0;
                if !grip.is_moved {
                    return Some(Wish::Listen);
                }
                let speed = speed(&grip.trail, now);
                let to = landing((self.x.is, self.y.is), speed, self.screen.point);
                let is_thrown = to != (self.x.is, self.y.is);
                self.screen = nearest(&pane::screens(), to).unwrap_or(self.screen);
                self.rest = inside(&self.screen, to);
                self.home = self.rest;
                self.fly(self.rest);
                if is_thrown {
                    (self.x.speed, self.y.speed) = speed;
                    (self.x.damping, self.y.damping) = (0.8, 0.8);
                }
                return Some(Wish::Live(self.rest));
            }
            Touch::Menu => return Some(Wish::Choices),
            Touch::Left => {
                self.is_over = false;
                if self.grip.is_none() {
                    self.size.goal = 1.0;
                }
            }
        }
        None
    }

    /// Moves and draws what there is to. Returns when to come again.
    pub fn tick(&mut self) -> Option<Instant> {
        let now = Instant::now();
        let Some(seconds) = self.pace.begin(now) else { return self.pace.due };
        if self.hidden_until.is_some_and(|until| now >= until) {
            self.hidden_until = None;
            self.appear();
        }
        if pane::HAS_TO_LOOK && now >= self.next_look {
            self.next_look = now + LOOK;
            self.is_in_the_way = pane::is_in_the_way();
            // Also puts it in front again of whatever came after it.
            self.appear();
        }
        self.mouse = self.gaze.look(now, pane::mouse).or(self.mouse);
        let is_idle = self.mood == Mood::Idle && self.grip.is_none();
        if is_idle && self.walks && self.roll.is_none() && now >= self.next_roll {
            self.begin_roll(now);
        }
        if let Some(roll) = self.roll {
            let (spot, turn, is_over) = roll.at(now, self.screen.point);
            self.x.jump(spot.0);
            self.y.jump(spot.1);
            let dot = turned(roll.dot, turn);
            self.dot_x.jump(dot.0);
            self.dot_y.jump(dot.1);
            self.rest = spot;
            if is_over || distance(pane::mouse(), spot) < NEAR * self.screen.point {
                self.stop();
            }
        } else if self.grip.is_none() {
            self.x.pass(seconds);
            self.y.pass(seconds);
        }
        if self.roll.is_none() {
            (self.dot_x.goal, self.dot_y.goal) = self.wanted_dot(seconds);
            self.dot_x.pass(seconds);
            self.dot_y.pass(seconds);
        }
        self.halo.goal = match self.mood {
            Mood::Listening => 0.3 + 0.7 * self.level,
            // Slowly in and out, about as one breathes.
            Mood::Asking => 0.5 + 0.35 * (now.duration_since(self.next_roll.min(now)).as_secs_f64() * TAU / 1.8).sin(),
            _ => 0.0,
        };
        for spring in [&mut self.wide, &mut self.halo, &mut self.size] {
            spring.pass(seconds);
        }
        self.show();

        let point = self.screen.point;
        let is_moving = self.roll.is_some() || !self.x.is_still(0.3 * point) || !self.y.is_still(0.3 * point);
        let is_changing = [self.dot_x, self.dot_y].iter().any(|s| !s.is_still(0.01))
            || [self.wide, self.halo, self.size].iter().any(|s| !s.is_still(0.004));
        let next = if self.grip.is_none() && is_moving || is_changing || self.mood != Mood::Idle {
            Some(now + FRAME)
        } else if self.walks && self.grip.is_none() {
            Some(self.next_roll)
        } else {
            None
        };
        self.pace.due =
            next.into_iter().chain([self.gaze.next]).chain(self.hidden_until).chain(pane::HAS_TO_LOOK.then_some(self.next_look)).min();
        self.pace.due
    }

    /// The dot goes round while she's busy. Otherwise it looks at the mouse, from closer to the middle while she's all ears.
    fn wanted_dot(&self, seconds: f64) -> Spot {
        if matches!(self.mood, Mood::Thinking | Mood::Working) {
            let ahead = seconds + self.dot_x.time / 4.0;
            let (x, y) = (self.dot_x.is, self.dot_y.is);
            let away = x.hypot(y);
            let from = if away < 0.05 { AHEAD } else { (x / away, y / away) };
            return turned(from, ahead * TAU / 1.3);
        }
        let (x, y) = self.mouse.map_or(AHEAD, |mouse| towards((self.x.is, self.y.is), mouse, FAR * self.screen.point));
        let share = 1.0 - 0.6 * self.wide.goal;
        (x * share, y * share)
    }

    fn show(&mut self) {
        let look = Look {
            dot: ((self.dot_x.is * 50.0).round() as f32 / 50.0, (self.dot_y.is * 50.0).round() as f32 / 50.0),
            wide: (self.wide.is * 100.0).round() as f32 / 100.0,
            halo: (self.halo.is.clamp(0.0, 1.0) * 100.0).round() as f32 / 100.0,
            size: (self.size.is * 200.0).round() as f32 / 200.0,
        };
        let dots = self.screen.point * self.screen.fine;
        if self.drawn != Some((look, dots)) {
            self.drawn = Some((look, dots));
            let side = (SIDE * dots).round() as usize;
            self.pane.draw(&draw(look, side), side);
        }
        let half = SIDE * self.screen.point / 2.0;
        let place = (self.x.is - half, self.y.is - half);
        if self.placed.is_none_or(|before| distance(before, place) >= 0.5 / self.screen.fine) {
            self.placed = Some(place);
            self.pane.place(place);
        }
    }

    /// Some time between 25 and 60 seconds.
    fn pause(&mut self) -> Duration {
        Duration::from_millis(25_000 + self.roll_dice() % 35_000)
    }

    fn roll_dice(&mut self) -> u64 {
        self.dice ^= self.dice << 13;
        self.dice ^= self.dice >> 7;
        self.dice ^= self.dice << 17;
        self.dice >> 8
    }

    fn begin_roll(&mut self, now: Instant) {
        self.next_roll = now + self.pause();
        // Screens come and go, and so do the system's bars.
        self.screen = nearest(&pane::screens(), self.rest).unwrap_or(self.screen);
        let spot = inside(&self.screen, self.rest);
        self.rest = spot;
        if pane::is_calm() || self.is_over || distance(pane::mouse(), spot) < NEAR * self.screen.point {
            return self.fly(spot);
        }
        let dice = self.roll_dice();
        let Some(by) = way(&self.screen, spot, inside(&self.screen, self.home), dice) else { return self.fly(spot) };
        let dot = (self.dot_x.is, self.dot_y.is);
        self.roll = Some(Roll { from: spot, dot, by, began: now, seconds: by.abs() / (PACE * self.screen.point) });
    }

    fn stop(&mut self) {
        if self.roll.take().is_some() {
            self.x.jump(self.x.is);
            self.y.jump(self.y.is);
        }
        // Away from its place it only looks around for a moment.
        let pause = if distance(self.rest, self.home) < 1.0 { self.pause() } else { Duration::from_secs(5) };
        self.next_roll = Instant::now() + pause;
    }

    fn fly(&mut self, to: Spot) {
        (self.x.goal, self.y.goal) = to;
        (self.x.damping, self.y.damping) = (1.0, 1.0);
    }
}

impl Roll {
    /// Where it is, how far it has turned, and whether that's the end.
    fn at(&self, now: Instant, point: f64) -> (Spot, f64, bool) {
        let share = ((now - self.began).as_secs_f64() / self.seconds.max(0.001)).min(1.0);
        // It starts and ends softly.
        let far = self.by * (0.5 - 0.5 * (share * PI).cos());
        ((self.from.0 + far, self.from.1), far / (RADIUS * point), share >= 1.0)
    }
}

/// How far to roll to the side. Always in whole turns, so that the dot is back in its place in the end. Whoever is away goes home.
fn way(screen: &Screen, spot: Spot, home: Spot, dice: u64) -> Option<f64> {
    let away = spot.0 - home.0;
    if away.abs() >= 1.0 {
        return Some(-away);
    }
    let margin = (RADIUS + GAP) * screen.point;
    let turn = TAU * RADIUS * screen.point;
    let room = [spot.0 - screen.area.x - margin, screen.area.x + screen.area.w - margin - spot.0].map(|far| (far / turn).floor().max(0.0));
    let is_right = if room[0] < 1.0 || room[1] < 1.0 { room[1] >= 1.0 } else { dice.is_multiple_of(2) };
    let most = room[usize::from(is_right)].min(4.0);
    let turns = 1.0 + ((dice / 2) % (most as u64).max(1)) as f64;
    (most >= 1.0).then_some(if is_right { turns * turn } else { -turns * turn })
}

/// Put down, it stays right there. Thrown, it lands where it was going, not where it was let go.
fn landing(at: Spot, speed: Spot, point: f64) -> Spot {
    if speed.0.hypot(speed.1) < THROWN * point {
        return at;
    }
    (at.0 + speed.0 * 0.2, at.1 + speed.1 * 0.2)
}

/// A menu of names and what is shown for them. No name: a line between.
pub fn menu(choices: &[(&str, &str)]) -> Menu {
    let menu = Menu::new();
    for (name, text) in choices {
        let _ = if name.is_empty() {
            menu.append(&PredefinedMenuItem::separator())
        } else {
            menu.append(&MenuItem::with_id(*name, text, true, None))
        };
    }
    menu
}

/// The same area as the hands count it, that move the mouse.
pub fn to_hands(area: Rect) -> Rect {
    let fine = pane::HANDS_COUNT_DOTS.then(|| pane::screens().first().map(|s| s.fine)).flatten().unwrap_or(1.0);
    Rect { x: area.x * fine, y: area.y * fine, w: area.w * fine, h: area.h * fine }
}

fn from_hands((x, y): Spot) -> Spot {
    let fine = to_hands(Rect { x: 1.0, ..Rect::default() }).x;
    (x / fine, y / fine)
}

fn distance(a: Spot, b: Spot) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn speed(trail: &[(Instant, Spot)], now: Instant) -> Spot {
    match trail {
        // Held still before it was let go.
        [.., (last, _)] if now - *last > Duration::from_millis(60) => (0.0, 0.0),
        [(first, a), .., (last, b)] if last > first => {
            let seconds = (*last - *first).as_secs_f64().max(0.008);
            ((b.0 - a.0) / seconds, (b.1 - a.1) / seconds)
        }
        _ => (0.0, 0.0),
    }
}

/// The screen a place is on, or the closest one.
pub fn nearest(screens: &[Screen], (x, y): Spot) -> Option<Screen> {
    let far = |s: &Screen| {
        let out = |at: f64, start: f64, size: f64| (start - at).max(at - start - size).max(0.0);
        out(x, s.area.x, s.area.w).hypot(out(y, s.area.y, s.area.h))
    };
    screens.iter().copied().min_by(|a, b| far(a).total_cmp(&far(b)))
}

/// The closest place where all of the ball can be seen.
fn inside(screen: &Screen, (x, y): Spot) -> Spot {
    let half = RADIUS * screen.point;
    let area = within(Rect { x: x - half, y: y - half, w: half * 2.0, h: half * 2.0 }, screen, GAP);
    (area.x + half, area.y + half)
}

/// Moved just so far that all of it is on the screen, with a gap in points.
pub fn within(area: Rect, screen: &Screen, gap: f64) -> Rect {
    let gap = gap * screen.point;
    let keep = |at: f64, size: f64, start: f64, room: f64| at.min(start + room - size - gap).max(start + gap);
    let Rect { x, y, w, h } = screen.area;
    Rect { x: keep(area.x, area.w, x, w), y: keep(area.y, area.h, y, h), ..area }
}

/// A window beside the ball, on the side with more room. It begins at the ball's height and grows downwards.
fn next_to(screen: &Screen, (x, y): Spot, width: f64, height: f64) -> Rect {
    let point = screen.point;
    let (width, height, far) = (width * point, height * point, (RADIUS + 10.0) * point);
    let is_left = x > screen.area.x + screen.area.w / 2.0;
    let left = if is_left { x - far - width } else { x + far };
    within(Rect { x: left, y: y - (RADIUS + 5.0) * point, w: width, h: height }, screen, 8.0)
}

/// Close to a place, but not over it.
fn beside(screen: &Screen, (x, y): Spot) -> Spot {
    let area = screen.area;
    let far = (RADIUS + 16.0) * screen.point;
    let margin = (RADIUS + GAP) * screen.point;
    let side = |at: f64, start: f64, size: f64| if at + far + margin > start + size { at - far } else { at + far };
    (side(x, area.x, area.w), side(y, area.y, area.h))
}

/// The picture: red, green, blue and how solid, a byte each, the colours already dimmed by the last.
fn draw(look: Look, side: usize) -> Vec<u8> {
    const BLUE: [f32; 3] = [31.0, 99.0, 255.0];
    let dots = side as f32 / SIDE as f32;
    let half = side as f32 / 2.0;
    let radius = RADIUS as f32 * look.size;
    let off = radius * 0.41 * 1.09;
    let (dot_x, dot_y) = (look.dot.0 * off, look.dot.1 * off);
    let dot = radius * (0.29 + 0.07 * look.wide);
    let reach = radius + 17.0 * look.halo;
    // How much of a point is inside, for smooth edges.
    let inside = |distance: f32, radius: f32| ((radius - distance) * dots + 0.5).clamp(0.0, 1.0);
    let length = |x: f32, y: f32| (x * x + y * y).sqrt();
    let end = reach.max(radius + 10.0) + 1.0;
    let mut pixels = vec![0; side * side * 4];
    let mut place = pixels.as_chunks_mut::<4>().0.iter_mut();
    for row in 0..side {
        for column in 0..side {
            let (x, y) = ((column as f32 + 0.5 - half) / dots, (row as f32 + 0.5 - half) / dots);
            let Some(pixel) = place.next() else { return pixels };
            let away = length(x, y);
            if away > end {
                continue;
            }
            let white = inside(length(x - dot_x, y - dot_y), dot);
            // Most of it is plain blue, or the dot. The rest is drawn from below: a shadow, the light, the ball.
            let (mut color, mut solid) = (BLUE, 1.0);
            if away > radius - 1.5 {
                let fall = (1.0 - ((length(x, y - 2.0) - radius + 3.0) / 11.0).clamp(0.0, 1.0)).powi(2);
                let light = if look.halo > 0.0 { 0.28 * inside(away, reach) } else { 0.0 };
                let ball = inside(away, radius);
                // A fine light line: on a blue desktop it would be lost.
                let line = 0.3 * (ball - inside(away, radius - 1.0));
                let blue = light * (1.0 - ball) + ball;
                solid = 0.3 * fall * look.size.min(1.0) * (1.0 - light) * (1.0 - ball) + blue;
                color = BLUE.map(|c| c * blue * (1.0 - line) + 255.0 * line);
                solid = solid * (1.0 - line) + line;
            }
            let [r, g, b] = color.map(|c| (c * (1.0 - white) + 255.0 * white + 0.5) as u8);
            solid = solid * (1.0 - white) + white;
            *pixel = [r, g, b, (solid * 255.0 + 0.5) as u8];
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SCREEN: Screen = Screen { area: Rect { x: 0.0, y: 30.0, w: 1200.0, h: 700.0 }, point: 1.0, fine: 2.0 };
    const REST: Look = Look { dot: (AHEAD.0 as f32, AHEAD.1 as f32), wide: 0.0, halo: 0.0, size: 1.0 };

    fn at(pixels: &[u8], side: usize, x: f64, y: f64) -> [u8; 4] {
        let dot = |v: f64| ((v + SIDE / 2.0) * side as f64 / SIDE) as usize;
        pixels[(dot(y) * side + dot(x)) * 4..][..4].try_into().unwrap()
    }

    #[test]
    fn a_blue_ball_with_a_white_dot() {
        let side = 168;
        let pixels = draw(REST, side);
        assert_eq!(pixels.len(), side * side * 4);
        assert_eq!(at(&pixels, side, 8.0, 8.0), [31, 99, 255, 255]);
        assert_eq!(at(&pixels, side, -6.5, -6.5), [255; 4], "the dot is up and to the left, as in the mark");
        assert_eq!(at(&pixels, side, -40.0, -40.0), [0; 4], "clicks go past the corners");
        // Looking up and to the right.
        let other = draw(Look { dot: (0.7, -0.7), ..REST }, side);
        assert_eq!((at(&other, side, 6.5, -6.5), at(&other, side, -6.5, -6.5)), ([255; 4], [31, 99, 255, 255]));
        // Colours are never lighter than they are solid, or the system would draw nonsense.
        for look in [REST, Look { halo: 1.0, wide: 1.0, ..REST }, Look { size: 0.2, ..REST }, Look { size: 1.1, halo: 0.4, ..REST }] {
            assert!(draw(look, 84).chunks(4).all(|p| p[..3].iter().all(|c| *c <= p[3])), "{look:?}");
        }
    }

    #[test]
    fn the_dot_looks_at_the_mouse() {
        let near = |a: Spot, b: Spot| distance(a, b) < 1e-9;
        let at = (500.0, 500.0);
        assert!(near(towards(at, (900.0, 500.0), 60.0), (1.0, 0.0)) && near(towards(at, (500.0, 90.0), 60.0), (0.0, -1.0)));
        // Never out of the ball, whatever the way; and right under the mouse when it's over it.
        assert!((0..50).all(|n| {
            let (x, y) = towards(at, (n as f64 * 31.0, n as f64 * 17.0), 60.0);
            x.hypot(y) <= 1.0 + 1e-9
        }));
        assert!(near(towards(at, (530.0, 500.0), 60.0), (0.5, 0.0)) && near(towards(at, at, 60.0), (0.0, 0.0)));
        // A quarter of a turn to the right.
        assert!(near(turned((-1.0, 0.0), PI / 2.0), (0.0, -1.0)));
    }

    #[test]
    fn a_mouse_at_rest_costs_nothing() {
        let start = Instant::now();
        let mut gaze = Gaze::new(start);
        let after = |ms| start + Duration::from_millis(ms);
        assert_eq!(gaze.look(start, || (5.0, 5.0)), Some((5.0, 5.0)));
        assert_eq!(gaze.look(after(1), || unreachable!()), None, "not yet");
        assert_eq!(gaze.look(after(40), || (9.0, 5.0)), Some((9.0, 5.0)));
        // How often it's looked for in a minute of quiet.
        let mut looks = 0;
        for ms in 41..60_000 {
            gaze.look(after(ms), || {
                looks += 1;
                (9.0, 5.0)
            });
        }
        assert!((200..330).contains(&looks), "{looks}");
        assert_eq!(gaze.look(after(70_000), || (f64::MIN / 4.0, 0.0)), None, "the system doesn't tell");
        assert_eq!(gaze.look(after(80_000), || (9.0, 5.0)), Some((9.0, 5.0)));
    }

    #[test]
    fn it_shows_that_she_listens() {
        let light = |halo| at(&draw(Look { halo, ..REST }, 168), 168, 0.0, -32.0)[3];
        assert!(light(0.0) < 20 && light(1.0) > 60, "{} {}", light(0.0), light(1.0));
    }

    #[test]
    fn it_shows_what_goes_on() {
        let mut feeling = Feeling::default();
        let mut after = |news: Value| {
            feeling.take(&news);
            (feeling.mood(), feeling.level)
        };
        assert_eq!(after(json!({ "state": {} })), (Mood::Idle, 0.0));
        assert_eq!(after(json!({ "listening": true })), (Mood::Listening, 0.0));
        assert_eq!(after(json!({ "level": 0.5 })), (Mood::Listening, 0.5));
        assert_eq!(after(json!({ "listening": false, "understanding": true })), (Mood::Thinking, 0.0));
        assert_eq!(after(json!({ "understanding": false })).0, Mood::Idle);
        assert_eq!(after(json!({ "busy": true })).0, Mood::Thinking);
        assert_eq!(after(json!({ "status": "driving" })).0, Mood::Working);
        assert_eq!(after(json!({ "ask": "Send it?" })).0, Mood::Asking);
        assert_eq!(after(json!({ "listening": true })).0, Mood::Listening, "the answer is said aloud");
        assert_eq!(after(json!({ "listening": false })).0, Mood::Asking);
        assert_eq!(after(json!({ "ask": null })).0, Mood::Working);
        assert_eq!(after(json!({ "status": "thinking" })).0, Mood::Thinking);
        assert_eq!(after(json!({ "busy": false, "done": "Done." })).0, Mood::Idle);
        assert_eq!(after(json!({ "awake": true })).0, Mood::Listening);
        assert_eq!(after(json!({ "awake": false })).0, Mood::Idle);
    }

    #[test]
    fn it_stays_where_it_is_put() {
        // In the middle, near an edge, near a corner: nothing pulls it anywhere.
        for place in [(600.0, 300.0), (1100.0, 300.0), (600.0, 80.0), (60.0, 90.0), (1150.0, 690.0)] {
            assert_eq!(inside(&SCREEN, place), place);
            assert_eq!(landing(place, (150.0, -200.0), 1.0), place, "the hand still moved a little");
        }
        // All of it can be seen, also when the screen it was on is gone.
        assert_eq!(inside(&SCREEN, (1199.0, 300.0)), (1176.0, 300.0));
        assert_eq!(inside(&SCREEN, (3000.0, -2000.0)), (1176.0, 54.0));
        assert_eq!(landing((600.0, 300.0), (1000.0, 0.0), 1.0), (800.0, 300.0), "it was thrown");
        let second = Screen { area: Rect { x: 1200.0, y: 0.0, w: 800.0, h: 600.0 }, ..SCREEN };
        assert_eq!(nearest(&[SCREEN, second], (1300.0, 10.0)), Some(second));
        assert_eq!(nearest(&[SCREEN, second], (900.0, -50.0)), Some(SCREEN));
        assert_eq!(nearest(&[], (0.0, 0.0)), None);
    }

    #[test]
    fn it_rolls_in_whole_turns_and_comes_back() {
        let turn = TAU * RADIUS;
        for point in [1.0, 1.5] {
            let screen = Screen { point, ..SCREEN };
            for (place, dice) in (0..60).flat_map(|n| (0..12).map(move |dice| ((n as f64 * 20.0, 30.0 + n as f64 * 12.0), dice))) {
                let home = inside(&screen, place);
                let by = way(&screen, home, home, dice).unwrap();
                let turns = by / (turn * point);
                assert!((turns - turns.round()).abs() < 1e-9 && (1.0..=4.0).contains(&turns.abs()), "{turns}");
                let roll = Roll { from: home, dot: AHEAD, by, began: Instant::now(), seconds: 2.0 };
                let (end, turned, is_over) = roll.at(roll.began + Duration::from_secs(3), point);
                assert!(is_over && ((turned / TAU) - (turned / TAU).round()).abs() < 1e-9);
                assert!(distance(inside(&screen, end), end) < 1e-9 && end.1 == home.1, "{place:?} {dice}");
                let back = way(&screen, end, home, dice).unwrap();
                assert!((end.0 + back - home.0).abs() < 1e-9);
            }
        }
        // No room at all.
        let narrow = Screen { area: Rect { x: 0.0, y: 0.0, w: 90.0, h: 90.0 }, ..SCREEN };
        assert_eq!(way(&narrow, (45.0, 60.0), (45.0, 60.0), 3), None);
    }

    #[test]
    fn it_rolls_like_a_ball() {
        let began = Instant::now();
        let turned = |by| Roll { from: (0.0, 0.0), dot: AHEAD, by, began, seconds: 1.0 }.at(began + Duration::from_secs(1), 1.0).1;
        // To the right: clockwise.
        assert!((turned(50.0) - 50.0 / RADIUS).abs() < 1e-9 && turned(-50.0) < 0.0);
    }

    #[test]
    fn the_window_is_beside_the_ball_and_never_over_it() {
        for place in [(26.0, 56.0), (300.0, 400.0), (600.0, 300.0), (601.0, 700.0), (1174.0, 704.0)] {
            for height in [54.0, 300.0, 680.0] {
                let Rect { x, y, w, h } = next_to(&SCREEN, place, 380.0, height);
                assert!(x + w < place.0 - RADIUS || x > place.0 + RADIUS, "{place:?} {height}: {x}");
                assert!(x >= 0.0 && x + w <= 1200.0 && y >= 30.0 && y + h <= 730.0, "{place:?} {height}: {x} {y}");
            }
        }
        assert_eq!(next_to(&SCREEN, (300.0, 400.0), 380.0, 54.0).y, 373.0, "as high as the ball");
    }

    #[test]
    fn a_window_is_moved_no_further_than_needed() {
        let at = |x, y| within(Rect { x, y, w: 640.0, h: 500.0 }, &SCREEN, 0.0);
        assert_eq!((at(200.0, 100.0).x, at(200.0, 100.0).y), (200.0, 100.0));
        assert_eq!((at(900.0, 600.0).x, at(900.0, 600.0).y), (560.0, 230.0));
        assert_eq!((at(-50.0, 0.0).x, at(-50.0, 0.0).y), (0.0, 30.0));
        // Larger than the screen: the top is what counts.
        assert_eq!(within(Rect { x: 0.0, y: 100.0, w: 640.0, h: 900.0 }, &SCREEN, 0.0).y, 30.0);
    }

    #[test]
    fn next_to_a_click_and_never_over_it() {
        for place in [(10.0, 40.0), (600.0, 300.0), (1195.0, 725.0), (1195.0, 40.0)] {
            let (x, y) = beside(&SCREEN, place);
            assert!(distance((x, y), place) > RADIUS + 8.0, "{place:?}");
            assert!(x > 20.0 && x < 1180.0 && y > 50.0 && y < 710.0, "{place:?}: {x} {y}");
        }
    }

    #[test]
    fn springs_arrive() {
        for (time, damping) in [(0.4, 1.0), (0.4, 0.7), (0.2, 1.0)] {
            let mut spring = Spring { goal: 100.0, damping, speed: 4000.0, ..Spring::new(0.0, time) };
            for _ in 0..150 {
                spring.pass(0.016);
            }
            assert!(spring.is_still(0.1), "{spring:?}");
        }
    }

    #[test]
    fn one_picture_at_a_time() {
        let start = Instant::now();
        let after = |ms| start + Duration::from_millis(ms);
        let mut pace = Pace { last: start, due: Some(start) };
        assert_eq!(pace.begin(start), Some(0.0));
        pace.due = Some(after(16));
        // The loop comes by for other reasons, and the mouse moves a thousand times a second.
        assert_eq!((pace.begin(after(1)), pace.begin(after(9))), (None, None));
        pace.hurry();
        assert_eq!(pace.begin(after(15)), None);
        assert_eq!(pace.begin(after(16)), Some(0.016));
        // At rest nothing is due, until something happens.
        pace.due = None;
        assert_eq!(pace.begin(after(9000)), None);
        pace.hurry();
        assert_eq!(pace.begin(after(9000)), Some(0.05), "nothing leaps after a long rest");
        // Nor is it put off.
        pace.due = Some(after(9001));
        pace.hurry();
        assert_eq!(pace.due, Some(after(9001)));
    }

    #[test]
    fn how_fast_it_was_thrown() {
        let start = Instant::now();
        let after = |ms| start + Duration::from_millis(ms);
        let trail = [(start, (0.0, 0.0)), (after(20), (10.0, 0.0)), (after(40), (20.0, -10.0))];
        assert_eq!(speed(&trail, after(45)), (500.0, -250.0));
        assert_eq!(speed(&trail, after(200)), (0.0, 0.0), "it was held still first");
        assert_eq!(speed(&trail[..1], after(5)), (0.0, 0.0));
    }
}
