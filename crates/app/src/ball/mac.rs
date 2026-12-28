//! The ball on a Mac: a panel that never takes the keyboard from the app in use.

use super::{Screen, Spot, Touch};
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained, runtime::AnyObject};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSEvent, NSFloatingWindowLevel, NSPanel, NSScreen, NSTrackingArea, NSTrackingAreaOptions, NSView,
    NSWindowCollectionBehavior, NSWindowStyleMask, NSWorkspace,
};
use objc2_core_foundation::CFData;
use objc2_core_graphics::{
    CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo, kCGColorSpaceSRGB,
};
use objc2_foundation::{NSObjectProtocol, NSPoint, NSRect, NSSize};
use raya_core::screen::Rect;
use tray_icon::menu::ContextMenu;

pub const HANDS_COUNT_DOTS: bool = false;
/// Here the system itself keeps it out of films and games that fill the screen.
pub const HAS_TO_LOOK: bool = false;

struct Inside {
    tell: Box<dyn Fn(Touch)>,
}

define_class!(
    // SAFETY: NSView may be subclassed, and there is no `Drop`.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Inside]
    struct BallView;

    // SAFETY: nothing that NSObject asks for is left out.
    unsafe impl NSObjectProtocol for BallView {}

    // SAFETY: these have the signatures of NSResponder and NSView.
    impl BallView {
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _: Option<&NSEvent>) -> bool {
            true
        }
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _: &NSEvent) {
            (self.ivars().tell)(Touch::Down);
        }
        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, _: &NSEvent) {
            (self.ivars().tell)(Touch::Moved);
        }
        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, _: &NSEvent) {
            (self.ivars().tell)(Touch::Moved);
        }
        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _: &NSEvent) {
            (self.ivars().tell)(Touch::Up);
        }
        #[unsafe(method(rightMouseUp:))]
        fn right_mouse_up(&self, _: &NSEvent) {
            (self.ivars().tell)(Touch::Menu);
        }
        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _: &NSEvent) {
            (self.ivars().tell)(Touch::Left);
        }
    }
);

pub struct Pane {
    panel: Retained<NSPanel>,
    view: Retained<BallView>,
    side: f64,
}

pub fn is_possible() -> bool {
    true
}

impl Pane {
    pub fn open(side: f64, tell: impl Fn(Touch) + 'static) -> Option<Self> {
        let main = MainThreadMarker::new()?;
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(side, side));
        let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
        let panel =
            NSPanel::initWithContentRect_styleMask_backing_defer(NSPanel::alloc(main), frame, style, NSBackingStoreType::Buffered, false);
        // SAFETY: it's kept for as long as it's shown, and closing it doesn't let go of it a second time.
        unsafe { panel.setReleasedWhenClosed(false) };
        panel.setLevel(NSFloatingWindowLevel);
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setHasShadow(false);
        panel.setHidesOnDeactivate(false);
        // Raya hides herself to give the keyboard back. The ball stays.
        panel.setCanHide(false);
        panel.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        let view = BallView::alloc(main).set_ivars(Inside { tell: Box::new(tell) });
        // SAFETY: the initializer of NSView.
        let view: Retained<BallView> = unsafe { msg_send![super(view), initWithFrame: frame] };
        view.setWantsLayer(true);
        let options = NSTrackingAreaOptions::MouseEnteredAndExited
            | NSTrackingAreaOptions::MouseMoved
            | NSTrackingAreaOptions::ActiveAlways
            | NSTrackingAreaOptions::InVisibleRect;
        // SAFETY: the owner is the view that keeps the area.
        let area =
            unsafe { NSTrackingArea::initWithRect_options_owner_userInfo(NSTrackingArea::alloc(), frame, options, Some(&view), None) };
        view.addTrackingArea(&area);
        panel.setContentView(Some(&view));
        Some(Self { panel, view, side })
    }

    pub fn draw(&self, pixels: &[u8], side: usize) {
        let data = CFData::from_bytes(pixels);
        let provider = CGDataProvider::with_cf_data(Some(&data));
        // SAFETY: a name that the system defines.
        let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }));
        let info = CGBitmapInfo(CGImageAlphaInfo::PremultipliedLast.0);
        // SAFETY: the bytes are as many as the sizes say, and there is no table for `decode`.
        let image = unsafe {
            CGImage::new(
                side,
                side,
                8,
                32,
                side * 4,
                space.as_deref(),
                info,
                provider.as_deref(),
                std::ptr::null(),
                true,
                CGColorRenderingIntent::RenderingIntentDefault,
            )
        };
        let (Some(layer), Some(image)) = (self.view.layer(), image) else { return };
        let image: &AnyObject = (*image).as_ref();
        // SAFETY: a picture is what a layer takes.
        unsafe { layer.setContents(Some(image)) };
    }

    pub fn place(&self, (x, y): Spot) {
        self.panel.setFrameOrigin(NSPoint::new(x, height() - y - self.side));
    }

    pub fn offer(&self, choices: &[(&'static str, &'static str)], _: impl Fn(&'static str) + 'static) {
        // SAFETY: the view outlives the call, which waits until something is chosen.
        unsafe { super::menu(choices).show_context_menu_for_nsview(Retained::as_ptr(&self.view).cast(), None) };
    }

    pub fn let_through(&self, does: bool) {
        self.panel.setIgnoresMouseEvents(does);
    }

    pub fn show(&self, is_shown: bool) {
        if is_shown { self.panel.orderFrontRegardless() } else { self.panel.orderOut(None) }
    }
}

impl Drop for Pane {
    fn drop(&mut self) {
        self.panel.close();
    }
}

/// A Mac counts from the bottom of the first screen, and everything else in Raya from its top.
fn height() -> f64 {
    let main = MainThreadMarker::new();
    main.and_then(|main| NSScreen::screens(main).firstObject()).map_or(0.0, |s| s.frame().size.height)
}

/// Without the menu bar and the Dock.
pub fn screens() -> Vec<Screen> {
    let Some(main) = MainThreadMarker::new() else { return vec![] };
    let whole = height();
    let screen = |s: Retained<NSScreen>| {
        let NSRect { origin, size } = s.visibleFrame();
        let area = Rect { x: origin.x, y: whole - origin.y - size.height, w: size.width, h: size.height };
        Screen { area, point: 1.0, fine: s.backingScaleFactor() }
    };
    NSScreen::screens(main).iter().map(screen).collect()
}

pub fn mouse() -> Spot {
    let at = NSEvent::mouseLocation();
    (at.x, height() - at.y)
}

pub fn is_in_the_way() -> bool {
    false
}

/// Whether the user wants less to move on the screen.
pub fn is_calm() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}
