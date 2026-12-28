//! The ball on Windows: a layered window, whose picture says for each point how much of it can be seen.

use super::{Screen, Spot, Touch};
use raya_core::screen::Rect;
use std::{cell::Cell, ffi::c_void, sync::Once};
use tray_icon::menu::ContextMenu;
use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM},
        Graphics::Gdi::{
            AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, CreateCompatibleDC, CreateDIBSection,
            DIB_RGB_COLORS, DeleteDC, DeleteObject, EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, SelectObject,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::WM_MOUSELEAVE,
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent},
            Shell::{QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, GWL_EXSTYLE, GWLP_USERDATA, GetCursorPos, GetWindowLongPtrW, HWND_TOPMOST,
                IDC_HAND, LoadCursorW, MA_NOACTIVATE, RegisterClassW, SPI_GETCLIENTAREAANIMATION, SW_HIDE, SW_SHOWNOACTIVATE,
                SWP_NOACTIVATE, SWP_NOSIZE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetWindowLongPtrW, SetWindowPos, ShowWindow,
                SystemParametersInfoW, ULW_ALPHA, UpdateLayeredWindow, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE,
                WM_RBUTTONUP, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
            },
        },
    },
    core::{BOOL, w},
};

/// So does everything else on Windows.
pub const HANDS_COUNT_DOTS: bool = false;
pub const HAS_TO_LOOK: bool = true;

type Tell = Box<dyn Fn(Touch)>;

pub struct Pane {
    window: HWND,
    /// The window's messages have its address.
    tell: *mut Tell,
    at: Cell<POINT>,
}

pub fn is_possible() -> bool {
    true
}

extern "system" fn heed(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let touch = match message {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONDOWN => {
            // SAFETY: the window is ours, and its messages come in its own thread.
            unsafe { SetCapture(window) };
            Touch::Down
        }
        WM_LBUTTONUP => {
            // SAFETY: as above.
            let _ = unsafe { ReleaseCapture() };
            Touch::Up
        }
        WM_MOUSEMOVE => {
            let mut leave =
                TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: window, dwHoverTime: 0 };
            // SAFETY: the structure lives until the call is over.
            let _ = unsafe { TrackMouseEvent(&mut leave) };
            Touch::Moved
        }
        WM_MOUSELEAVE => Touch::Left,
        WM_RBUTTONUP => Touch::Menu,
        // SAFETY: passes on what came.
        _ => return unsafe { DefWindowProcW(window, message, w, l) },
    };
    // SAFETY: either nothing, or what `open` put there, which `drop` takes away before letting go of it.
    if let Some(tell) = unsafe { (GetWindowLongPtrW(window, GWLP_USERDATA) as *const Tell).as_ref() } {
        tell(touch);
    }
    LRESULT(0)
}

impl Pane {
    pub fn open(side: f64, tell: impl Fn(Touch) + 'static) -> Option<Self> {
        static CLASS: Once = Once::new();
        let name = w!("Raya ball");
        // SAFETY: the texts are constants, and the class is there before the window.
        unsafe {
            let own = GetModuleHandleW(None).ok()?;
            CLASS.call_once(|| {
                let cursor = LoadCursorW(None, IDC_HAND).unwrap_or_default();
                let class = WNDCLASSW {
                    lpfnWndProc: Some(heed),
                    hInstance: own.into(),
                    lpszClassName: name,
                    hCursor: cursor,
                    ..Default::default()
                };
                RegisterClassW(&class);
            });
            let style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let side = side.round() as i32;
            let window = CreateWindowExW(style, name, w!("Raya"), WS_POPUP, 0, 0, side, side, None, None, Some(own.into()), None).ok()?;
            let tell: *mut Tell = Box::into_raw(Box::new(Box::new(tell)));
            SetWindowLongPtrW(window, GWLP_USERDATA, tell as isize);
            Some(Self { window, tell, at: Cell::default() })
        }
    }

    pub fn draw(&self, pixels: &[u8], side: usize) {
        let header = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: side as i32,
            // Below zero: the first row is the top one.
            biHeight: -(side as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };
        let info = BITMAPINFO { bmiHeader: header, ..Default::default() };
        let mut bits: *mut c_void = std::ptr::null_mut();
        // SAFETY: the picture has as many bytes as the header says, and everything made here is given back here.
        unsafe {
            let from = CreateCompatibleDC(None);
            if let Ok(picture) = CreateDIBSection(Some(from), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
                let to = std::slice::from_raw_parts_mut(bits.cast::<u8>(), side * side * 4);
                for (to, p) in to.as_chunks_mut::<4>().0.iter_mut().zip(pixels.as_chunks::<4>().0) {
                    *to = [p[2], p[1], p[0], p[3]];
                }
                let before = SelectObject(from, picture.into());
                let size = SIZE { cx: side as i32, cy: side as i32 };
                let blend =
                    BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, BlendFlags: 0 };
                let (at, start) = (self.at.get(), POINT::default());
                let _ = UpdateLayeredWindow(
                    self.window,
                    None,
                    Some(&at),
                    Some(&size),
                    Some(from),
                    Some(&start),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                );
                SelectObject(from, before);
                let _ = DeleteObject(picture.into());
            }
            let _ = DeleteDC(from);
        }
    }

    pub fn place(&self, (x, y): Spot) {
        let at = POINT { x: x.round() as i32, y: y.round() as i32 };
        self.at.set(at);
        // SAFETY: the window is there until `drop`.
        let _ = unsafe { SetWindowPos(self.window, Some(HWND_TOPMOST), at.x, at.y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE) };
    }

    pub fn offer(&self, choices: &[(&'static str, &'static str)], _: impl Fn(&'static str) + 'static) {
        // SAFETY: the window outlives the call, which waits until something is chosen.
        unsafe { super::menu(choices).show_context_menu_for_hwnd(self.window.0 as isize, None) };
    }

    pub fn let_through(&self, does: bool) {
        // SAFETY: as above.
        unsafe {
            let style = GetWindowLongPtrW(self.window, GWL_EXSTYLE);
            let through = WS_EX_TRANSPARENT.0 as isize;
            SetWindowLongPtrW(self.window, GWL_EXSTYLE, if does { style | through } else { style & !through });
        }
    }

    pub fn show(&self, is_shown: bool) {
        // SAFETY: as above.
        let _ = unsafe { ShowWindow(self.window, if is_shown { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
    }
}

impl Drop for Pane {
    fn drop(&mut self) {
        // SAFETY: from now on no message finds the way to `tell`, so it can go. It came from a box.
        unsafe {
            SetWindowLongPtrW(self.window, GWLP_USERDATA, 0);
            let _ = DestroyWindow(self.window);
            drop(Box::from_raw(self.tell));
        }
    }
}

extern "system" fn found(monitor: HMONITOR, _: HDC, _: *mut RECT, to: LPARAM) -> BOOL {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let (mut dots, mut same) = (96, 96);
    // SAFETY: `to` is the list in `screens`, which waits for all of these calls.
    unsafe {
        if GetMonitorInfoW(monitor, &mut info).as_bool() {
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dots, &mut same);
            let r = info.rcWork;
            let area = Rect { x: r.left.into(), y: r.top.into(), w: (r.right - r.left).into(), h: (r.bottom - r.top).into() };
            // The lowest bit: this is the first screen.
            (*(to.0 as *mut Vec<(bool, Screen)>)).push((info.dwFlags & 1 == 0, Screen { area, point: f64::from(dots) / 96.0, fine: 1.0 }));
        }
    }
    true.into()
}

/// Without the taskbar.
pub fn screens() -> Vec<Screen> {
    let mut all: Vec<(bool, Screen)> = vec![];
    // SAFETY: the list lives until the call is over.
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(found), LPARAM(&raw mut all as isize)) };
    all.sort_by_key(|(is_other, _)| *is_other);
    all.into_iter().map(|(_, screen)| screen).collect()
}

pub fn mouse() -> Spot {
    let mut at = POINT::default();
    // SAFETY: the place for the answer lives until the call is over.
    match unsafe { GetCursorPos(&mut at) } {
        Ok(()) => (at.x.into(), at.y.into()),
        Err(_) => (f64::MIN / 4.0, 0.0),
    }
}

/// Something fills the whole screen: a film, a game, a talk.
pub fn is_in_the_way() -> bool {
    // SAFETY: takes nothing.
    let state = unsafe { SHQueryUserNotificationState() };
    state.is_ok_and(|s| [QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN, QUNS_PRESENTATION_MODE].contains(&s))
}

pub fn is_calm() -> bool {
    let mut has_motion = BOOL(1);
    // SAFETY: this question is answered with such a number.
    let _ = unsafe {
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut has_motion).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0))
    };
    !has_motion.as_bool()
}
