//! The ball on Linux: a window that no desktop manages, as menus are. On Wayland programs don't choose where their windows are,
//! so there is none.

use super::{Screen, Spot, Touch};
use gtk::{
    cairo::{Context, Format, ImageSurface, Operator, RectangleInt, Region},
    gdk::{self, EventMask},
    glib::Propagation,
    prelude::*,
};
use raya_core::screen::Rect;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

/// X11 counts in the screen's own dots, GTK in points.
pub const HANDS_COUNT_DOTS: bool = true;
pub const HAS_TO_LOOK: bool = true;

pub struct Pane {
    window: gtk::Window,
    picture: Rc<RefCell<Option<ImageSurface>>>,
    side: f64,
    is_through: Cell<bool>,
}

/// Without a compositor it would be in a black square.
pub fn is_possible() -> bool {
    raya_hands::has_mouse_and_keys() && gdk::Screen::default().is_some_and(|s| s.is_composited() && s.rgba_visual().is_some())
}

impl Pane {
    pub fn open(side: f64, tell: impl Fn(Touch) + 'static) -> Option<Self> {
        if !is_possible() {
            return None;
        }
        let window = gtk::Window::new(gtk::WindowType::Popup);
        window.set_visual(gdk::Screen::default()?.rgba_visual().as_ref());
        window.set_app_paintable(true);
        window.set_accept_focus(false);
        window.set_default_size(side as i32, side as i32);
        window.add_events(
            EventMask::BUTTON_PRESS_MASK | EventMask::BUTTON_RELEASE_MASK | EventMask::POINTER_MOTION_MASK | EventMask::LEAVE_NOTIFY_MASK,
        );
        let tell = Rc::new(tell);
        let own = tell.clone();
        window.connect_button_press_event(move |_, event| {
            if event.button() == 1 {
                own(Touch::Down);
            }
            Propagation::Stop
        });
        let own = tell.clone();
        window.connect_button_release_event(move |_, event| {
            match event.button() {
                1 => own(Touch::Up),
                3 => own(Touch::Menu),
                _ => (),
            }
            Propagation::Stop
        });
        let own = tell.clone();
        window.connect_motion_notify_event(move |_, _| {
            own(Touch::Moved);
            Propagation::Stop
        });
        window.connect_leave_notify_event(move |_, _| {
            tell(Touch::Left);
            Propagation::Stop
        });
        let picture = Rc::new(RefCell::new(None));
        let own = picture.clone();
        window.connect_draw(move |_, to: &Context| {
            to.set_operator(Operator::Source);
            if let Some(picture) = &*own.borrow() {
                let _ = to.set_source_surface(picture, 0.0, 0.0).and_then(|()| to.paint());
            }
            Propagation::Stop
        });
        Some(Self { window, picture, side, is_through: Cell::new(false) })
    }

    pub fn draw(&self, pixels: &[u8], side: usize) {
        // Cairo wants whole numbers, the solid part first: on every processor Raya runs on that is blue, green, red, solid.
        let turned = pixels.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0], p[3]]).collect::<Vec<u8>>();
        let Ok(picture) = ImageSurface::create_for_data(turned, Format::ARgb32, side as i32, side as i32, side as i32 * 4) else { return };
        let fine = side as f64 / self.side;
        picture.set_device_scale(fine, fine);
        self.picture.replace(Some(picture));
        self.window.queue_draw();
    }

    pub fn place(&self, (x, y): Spot) {
        self.window.move_(x.round() as i32, y.round() as i32);
    }

    pub fn offer(&self, choices: &[(&'static str, &'static str)], tell: impl Fn(&'static str) + 'static) {
        // Belongs to the ball, so that it lives for as long as it's shown.
        let (menu, tell) = (gtk::Menu::builder().attach_widget(&self.window).build(), Rc::new(tell));
        for &(name, text) in choices {
            if name.is_empty() {
                menu.append(&gtk::SeparatorMenuItem::new());
                continue;
            }
            let (item, tell) = (gtk::MenuItem::with_label(text), tell.clone());
            item.connect_activate(move |_| tell(name));
            menu.append(&item);
        }
        menu.show_all();
        // The click is over by now, so there's nothing to tell GTK where but the pointer itself.
        menu.popup_easy(0, gtk::current_event_time());
    }

    pub fn let_through(&self, does: bool) {
        self.is_through.set(does);
        self.shape();
    }

    /// Only the ball itself takes clicks, or not even that.
    fn shape(&self) {
        let (half, radius) = (self.side / 2.0, super::RADIUS + 2.0);
        let rows = (0..self.side as i32).filter_map(|row| {
            let up = f64::from(row) + 0.5 - half;
            let wide = (radius * radius - up * up).max(0.0).sqrt();
            (wide > 0.5).then(|| RectangleInt::new((half - wide) as i32, row, (wide * 2.0) as i32, 1))
        });
        let rows: Vec<RectangleInt> = if self.is_through.get() { vec![] } else { rows.collect() };
        self.window.input_shape_combine_region(Some(&Region::create_rectangles(&rows)));
    }

    pub fn show(&self, is_shown: bool) {
        if is_shown {
            self.window.show_all();
            self.shape();
            if let Some(own) = self.window.window() {
                own.raise();
            }
        } else {
            self.window.hide();
        }
    }
}

impl Drop for Pane {
    fn drop(&mut self) {
        // SAFETY: nothing else has it, and it isn't used any more.
        unsafe { self.window.destroy() };
    }
}

pub fn screens() -> Vec<Screen> {
    let Some(display) = gdk::Display::default() else { return vec![] };
    let first = display.primary_monitor();
    let mut all: Vec<gdk::Monitor> = (0..display.n_monitors()).filter_map(|n| display.monitor(n)).collect();
    all.sort_by_key(|m| Some(m) != first.as_ref());
    let screen = |m: gdk::Monitor| {
        let area = m.workarea();
        let area = Rect { x: area.x().into(), y: area.y().into(), w: area.width().into(), h: area.height().into() };
        Screen { area, point: 1.0, fine: m.scale_factor().into() }
    };
    all.into_iter().map(screen).collect()
}

pub fn mouse() -> Spot {
    let pointer = gdk::Display::default().and_then(|d| d.default_seat()).and_then(|s| s.pointer());
    pointer.map_or((f64::MIN / 4.0, 0.0), |p| {
        let (_, x, y) = p.position();
        (x.into(), y.into())
    })
}

/// Something fills the whole screen: a film, a game, a talk.
pub fn is_in_the_way() -> bool {
    raya_hands::is_full_screen()
}

pub fn is_calm() -> bool {
    gtk::Settings::default().is_some_and(|s| !s.is_gtk_enable_animations())
}
