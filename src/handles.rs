//! The edges between snapped windows, which can be dragged.
//!
//! Windows without a border have nothing to grab, so there is a window of this app over each
//! edge. It cannot be seen until the mouse is over it, and then it is a bar with a grip, like the
//! one that Windows has between its own snapped windows.

use std::cell::Cell;

use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, FillRect, InvalidateRect, PAINTSTRUCT,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

use crate::theme;
use crate::window::{self, Window};
use crate::zones::Rect;

/// to the main window, with the handle in wparam
pub const GRAB: u32 = WM_APP + 41;
pub const LET_GO: u32 = WM_APP + 42;
pub const RESET: u32 = WM_APP + 43;
pub const MOVED: u32 = WM_APP + 44;

/// With an opacity of 0 the mouse would go through it.
const UNSEEN: u8 = 1;
/// Long enough that it does not flash when the mouse only crosses it.
const HOVER: u32 = 70;
const HOVER_TIMER: usize = 1;

/// the grip in the middle of the bar, in pixels
const GRIP: (i32, i32) = (3, 32);

pub struct Handles {
    main: HWND,
    instance: HINSTANCE,
    windows: Vec<HWND>,
    shown: Vec<Rect>,
}

impl Handles {
    pub fn new(main: HWND) -> Self {
        let instance = unsafe { GetWindowLongPtrW(main, GWLP_HINSTANCE) };
        let instance = HINSTANCE(instance as *mut _);
        let class = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(on_message),
            hInstance: instance,
            lpszClassName: w!("BorderlessZones_Handle"),
            ..Default::default()
        };
        unsafe { RegisterClassW(&class) };
        Self {
            main,
            instance,
            windows: Vec::new(),
            shown: Vec::new(),
        }
    }

    fn add(&mut self) -> windows::core::Result<()> {
        let style = WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
        let name = w!("BorderlessZones_Handle");
        unsafe {
            // with an owner it is never in the taskbar
            let (owner, instance) = (Some(self.main), Some(self.instance));
            let window = CreateWindowExW(
                style, name, None, WS_POPUP, 0, 0, 0, 0, owner, None, instance, None,
            )?;
            SetLayeredWindowAttributes(window, COLORREF(0), UNSEEN, LWA_ALPHA)?;
            SetWindowLongPtrW(window, GWLP_USERDATA, self.main.0 as isize);
            self.windows.push(window);
        }
        Ok(())
    }

    /// Each handle goes right over the highest window next to it, so that windows in front of
    /// that one also cover the handle.
    pub fn show(&mut self, places: &[(Rect, Window)]) {
        while self.windows.len() < places.len() {
            if let Err(error) = self.add() {
                crate::log(&format!("handle: {error}"));
                return;
            }
        }
        for (index, (place, below)) in places.iter().enumerate() {
            let window = self.windows[index];
            let mut above = below.above();
            let mut is_over = false;
            while let Some(own) = above.filter(|above| self.windows.contains(&above.hwnd())) {
                is_over |= own.hwnd() == window;
                above = own.above();
            }
            let orders = match above {
                _ if is_over && self.shown.get(index) == Some(place) => continue,
                _ if is_over => vec![None],
                Some(above) if above.is_topmost() == below.is_topmost() => {
                    vec![Some(above.hwnd())]
                }
                _ if below.is_topmost() => vec![Some(HWND_TOPMOST)],
                // an app that is not active can only get to the front in this way
                _ => vec![Some(HWND_TOPMOST), Some(HWND_NOTOPMOST)],
            };
            let (width, height) = (place.width(), place.height());
            let is_hidden = !unsafe { IsWindowVisible(window) }.as_bool();
            if is_hidden {
                // it can have been hidden while the mouse was over it
                show_bar(window, false);
            }
            // a window that shows up can come to the front, so its place in the order is set after
            let orders = is_hidden.then_some(None).into_iter().chain(orders);
            for after in orders {
                let mut flags = SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER;
                if after.is_none() {
                    flags |= SWP_NOZORDER;
                }
                let _ = unsafe {
                    SetWindowPos(window, after, place.left, place.top, width, height, flags)
                };
            }
        }
        for window in &self.windows[places.len()..] {
            let _ = unsafe { ShowWindow(*window, SW_HIDE) };
        }
        self.shown = places.iter().map(|place| place.0).collect();
    }

    /// Moves the handle that is dragged.
    pub fn follow(&mut self, index: usize, place: Rect) {
        let Some(window) = self.windows.get(index) else {
            return;
        };
        let flags = SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER;
        let (width, height) = (place.width(), place.height());
        let _ = unsafe { SetWindowPos(*window, None, place.left, place.top, width, height, flags) };
        // the next look at the edges puts it in its place again
        self.shown.clear();
    }

    pub fn index(&self, handle: usize) -> Option<usize> {
        self.windows
            .iter()
            .position(|window| window.0 as usize == handle)
    }
}

thread_local! {
    static LIGHT: Cell<Option<bool>> = const { Cell::new(None) };
    /// the handle under the mouse
    static HOVERED: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
}

fn show_bar(window: HWND, on: bool) {
    let opacity = if on { 255 } else { UNSEEN };
    unsafe {
        let _ = SetLayeredWindowAttributes(window, COLORREF(0), opacity, LWA_ALPHA);
    }
}

fn is_wanted(window: HWND) -> bool {
    unsafe { GetCapture() == window || WindowFromPoint(window::cursor()) == window }
}

/// The mode that the user picked, or else the one of Windows.
pub fn set_light(light: Option<bool>) {
    LIGHT.set(light);
}

fn paint(window: HWND) {
    let (bar, grip) = if LIGHT.get().unwrap_or_else(theme::is_light) {
        (COLORREF(0xF3F3F3), COLORREF(0x1A1A1A))
    } else {
        (COLORREF(0x202020), COLORREF(0xE0E0E0))
    };
    unsafe {
        let mut area = RECT::default();
        let _ = GetClientRect(window, &mut area);
        let (width, height) = if area.bottom > area.right {
            GRIP
        } else {
            (GRIP.1, GRIP.0)
        };
        let (left, top) = ((area.right - width) / 2, (area.bottom - height) / 2);
        let middle = RECT {
            left,
            top,
            right: left + width,
            bottom: top + height,
        };
        let mut paint = PAINTSTRUCT::default();
        let screen = BeginPaint(window, &mut paint);
        for (area, color) in [(area, bar), (middle, grip)] {
            let brush = CreateSolidBrush(color);
            FillRect(screen, &area, brush);
            let _ = DeleteObject(brush.into());
        }
        let _ = EndPaint(window, &paint);
    }
}

unsafe extern "system" fn on_message(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let tell = |message| unsafe {
        let main = HWND(GetWindowLongPtrW(window, GWLP_USERDATA) as *mut _);
        let _ = PostMessageW(Some(main), message, WPARAM(window.0 as usize), LPARAM(0));
    };
    match message {
        WM_SETCURSOR => unsafe {
            let mut area = RECT::default();
            let _ = GetWindowRect(window, &mut area);
            let upright = area.bottom - area.top > area.right - area.left;
            let cursor = if upright { IDC_SIZEWE } else { IDC_SIZENS };
            SetCursor(LoadCursorW(None, cursor).ok());
            return LRESULT(1);
        },
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE if unsafe { GetCapture() } == window => tell(MOVED),
        // another move must not start the time again
        WM_MOUSEMOVE if HOVERED.get() != window => {
            HOVERED.set(window);
            unsafe { SetTimer(Some(window), HOVER_TIMER, HOVER, None) };
        }
        WM_TIMER => {
            let on = is_wanted(window);
            show_bar(window, on);
            if !on {
                if HOVERED.get() == window {
                    HOVERED.set(HWND::default());
                }
                let _ = unsafe { KillTimer(Some(window), HOVER_TIMER) };
            }
        }
        WM_PAINT => paint(window),
        WM_SIZE => {
            // the grip moves
            let _ = unsafe { InvalidateRect(Some(window), None, false) };
        }
        WM_LBUTTONDOWN => {
            unsafe {
                SetCapture(window);
                SetTimer(Some(window), HOVER_TIMER, HOVER, None);
            }
            show_bar(window, true);
            tell(GRAB);
        }
        WM_LBUTTONUP => {
            let _ = unsafe { ReleaseCapture() };
        }
        WM_CAPTURECHANGED => tell(LET_GO),
        WM_LBUTTONDBLCLK => tell(RESET),
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}
