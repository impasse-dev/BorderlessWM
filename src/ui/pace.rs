//! Limits how often this window is drawn while the mouse only moves over it. The toolkit draws the whole window
//! about three times for each move, so as often as the screen can show. The colours under the mouse need far less.

use std::cell::Cell;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    RDW_INTERNALPAINT, RDW_NOINTERNALPAINT, RDW_VALIDATE, REDRAW_WINDOW_FLAGS, RedrawWindow,
};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    KillTimer, SetTimer, WM_CHAR, WM_KEYDOWN, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_NCDESTROY, WM_PAINT,
    WM_SIZE, WM_TIMER,
};

/// between two pictures
const EVERY: Duration = Duration::from_millis(33);
/// After a click, a key or the wheel, and during a drag, there is no limit for this long, so that everything
/// that moves is smooth.
const FREE: Duration = Duration::from_secs(1);
/// the buttons of the mouse in a message about it
const BUTTONS: usize = 0x73;
/// names both the change here and its timer
const OWN: usize = 0x5041_4345;

thread_local! {
    static DRAWN: Cell<Option<Instant>> = const { Cell::new(None) };
    static USED: Cell<Option<Instant>> = const { Cell::new(None) };
    /// a picture was put off
    static WAITS: Cell<bool> = const { Cell::new(false) };
}

/// Must be called from the thread of the window.
pub fn keep(window: HWND) {
    let _ = unsafe { SetWindowSubclass(window, Some(on_message), OWN, 0) };
}

fn redraw(window: HWND, flags: REDRAW_WINDOW_FLAGS) {
    let _ = unsafe { RedrawWindow(Some(window), None, None, flags) };
}

unsafe extern "system" fn on_message(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    match message {
        WM_PAINT => {
            let is_free = USED.get().is_some_and(|used| used.elapsed() < FREE);
            let since = DRAWN.get().map_or(EVERY, |drawn| drawn.elapsed());
            let left = EVERY.saturating_sub(since);
            if !is_free && !left.is_zero() {
                redraw(window, RDW_VALIDATE | RDW_NOINTERNALPAINT);
                if !WAITS.replace(true) {
                    let left = left.as_millis() as u32 + 1;
                    unsafe { SetTimer(Some(window), OWN, left, None) };
                }
                return LRESULT(0);
            }
            DRAWN.set(Some(Instant::now()));
        }
        WM_TIMER if wparam.0 == OWN => {
            let _ = unsafe { KillTimer(Some(window), OWN) };
            WAITS.set(false);
            redraw(window, RDW_INTERNALPAINT);
            return LRESULT(0);
        }
        WM_MOUSEMOVE if wparam.0 & BUTTONS == 0 => {}
        WM_MOUSEMOVE..=WM_MOUSEHWHEEL | WM_KEYDOWN..=WM_CHAR | WM_SIZE => {
            USED.set(Some(Instant::now()));
        }
        WM_NCDESTROY => {
            let _ = unsafe { RemoveWindowSubclass(window, Some(on_message), OWN) };
        }
        _ => {}
    }
    unsafe { DefSubclassProc(window, message, wparam, lparam) }
}
