//! Keeps outlines black. Some apps, such as those made with Electron, ask Windows for its own colour each
//! time that they get or lose the focus. This has a thread of its own, so that no other work holds it up.

use std::cell::RefCell;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::window::Window;

/// to the thread, with the window in wparam
const SOON: u32 = WM_APP + 1;
/// The app does it at some moment after Windows tells about the focus. The colour is set again and again
/// for this long, so that it is right before the next picture of the screen, and then stops.
const CLOSELY: Duration = Duration::from_millis(120);
const LOOSELY: Duration = Duration::from_millis(500);
/// between two times during the first of these, in milliseconds
const CLOSE_WAIT: u32 = 2;

static THREAD: AtomicU32 = AtomicU32::new(0);

#[derive(Default)]
struct Busy {
    front: Option<Window>,
    windows: Vec<(Window, Instant)>,
}

thread_local! {
    static BUSY: RefCell<Busy> = RefCell::default();
}

impl Busy {
    fn add(&mut self, window: Window) {
        self.windows.retain(|known| known.0 != window);
        if window.keep_black_outline() {
            self.windows.push((window, Instant::now()));
        }
    }

    /// How long until the next time, in milliseconds, or nothing when all is done.
    fn go_on(&mut self) -> Option<u32> {
        self.windows
            .retain(|(window, since)| since.elapsed() < LOOSELY && window.keep_black_outline());
        let last = self.windows.iter().map(|known| known.1).max()?;
        Some(if last.elapsed() < CLOSELY {
            CLOSE_WAIT
        } else {
            25
        })
    }
}

unsafe extern "system" fn on_front(
    _: HWINEVENTHOOK,
    _: u32,
    window: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    let window = Window(window.0 as isize);
    BUSY.with_borrow_mut(|busy| {
        // the one that lost the focus changes too
        if let Some(before) = busy.front.replace(window) {
            busy.add(before);
        }
        busy.add(window);
        // this runs inside of GetMessageW, which only comes back for a message
        if !busy.windows.is_empty() {
            let _ =
                unsafe { PostThreadMessageW(GetCurrentThreadId(), WM_NULL, WPARAM(0), LPARAM(0)) };
        }
    });
}

/// For a window whose outline has just become black, as its app can still be starting.
pub fn soon(window: Window) {
    let window = WPARAM(window.0 as usize);
    let _ = unsafe { PostThreadMessageW(THREAD.load(Relaxed), SOON, window, LPARAM(0)) };
}

/// Comes back when it is ready to hear of windows.
pub fn start() {
    let (ready, is_ready) = channel();
    thread::spawn(move || unsafe {
        let event = EVENT_SYSTEM_FOREGROUND;
        let hook = SetWinEventHook(
            event,
            event,
            None,
            Some(on_front),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        if hook.is_invalid() {
            crate::log("outlines: changes of the focus cannot be heard");
        }
        let mut message = MSG::default();
        // this makes the queue
        let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
        THREAD.store(GetCurrentThreadId(), Relaxed);
        let _ = ready.send(());
        BUSY.with_borrow_mut(|busy| busy.front = Window::active());
        loop {
            let wait = BUSY.with_borrow_mut(Busy::go_on);
            if let Some(wait) = wait {
                if wait == CLOSE_WAIT {
                    // this one is exact
                    thread::sleep(Duration::from_millis(wait.into()));
                } else {
                    // a change of the focus does not have to wait for the end of this
                    MsgWaitForMultipleObjectsEx(None, wait, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                }
                if !PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    continue;
                }
            } else if GetMessageW(&mut message, None, 0, 0).0 <= 0 {
                break;
            }
            if message.message == SOON {
                let window = Window(message.wParam.0 as isize);
                BUSY.with_borrow_mut(|busy| busy.add(window));
            }
            DispatchMessageW(&message);
        }
    });
    let _ = is_ready.recv();
}
