//! Tells the window when something that it shows has changed, so that it is only drawn again then. Windows and
//! the background part of the app say when that can be, and it also looks by itself now and then.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant, SystemTime};

use eframe::egui::Context;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
use windows::Win32::UI::Accessibility::{
    HWINEVENTHOOK, NotifyWinEvent, SetWinEventHook, UnhookWinEvent,
};
use windows::Win32::UI::WindowsAndMessaging::*;

use super::{main_window, own_window};
use crate::window::{self, Monitor, Sight, Window};
use crate::zones::Rect;
use crate::{desktop, store};

/// after a click on something that the background part does
pub const SOON: Duration = Duration::from_millis(330);
/// Changes in this time after the first one count as one.
const TOGETHER: Duration = Duration::from_millis(100);
/// It does not look more often than this, as some apps change their title all the time.
const AT_MOST: Duration = Duration::from_millis(500);
/// the same while another app is in front
const AT_MOST_BEHIND: Duration = Duration::from_secs(2);
/// It looks this often without news, in case something was missed.
const AT_LEAST: Duration = Duration::from_secs(4);
/// how often it checks if anybody can see the window
const SIGHT: Duration = Duration::from_secs(1);
/// from the background part, about its main window
const NEWS: u32 = EVENT_OBJECT_VALUECHANGE;

static IS_NEW: AtomicBool = AtomicBool::new(false);

thread_local! {
    static HEARD: Cell<bool> = const { Cell::new(false) };
}

/// If the window has to read everything again. It then counts as read.
pub fn take_news() -> bool {
    IS_NEW.swap(false, Relaxed)
}

/// For the background part: something changed that the window can show. Costs nothing while it is closed.
pub fn tell_window(main: HWND) {
    unsafe { NotifyWinEvent(NEWS, main, OBJID_WINDOW.0, CHILDID_SELF as i32) };
}

/// What the window shows of the world outside of it.
#[derive(PartialEq)]
struct Seen {
    saved: Option<SystemTime>,
    desktop: String,
    screens: Vec<Monitor>,
    windows: Vec<Listed>,
}

#[derive(PartialEq)]
struct Listed {
    window: Window,
    title: String,
    place: Rect,
    minimized: bool,
    borderless: bool,
    on_top: bool,
}

impl Seen {
    fn now() -> Self {
        let listed = |window: Window| Listed {
            window,
            title: window.title(),
            place: window.place(),
            minimized: window.is_minimized(),
            borderless: window.is_borderless(),
            on_top: window.is_topmost(),
        };
        let windows = Window::all().into_iter().filter(|window| window.is_app());
        let mut windows: Vec<Listed> = windows.map(listed).collect();
        // the window does not show their order
        windows.sort_by_key(|listed| listed.window.0);
        Self {
            saved: store::saved(),
            desktop: desktop::now(),
            screens: window::screens(),
            windows,
        }
    }
}

unsafe extern "system" fn on_event(
    _: HWINEVENTHOOK,
    _: u32,
    window: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    // not a button or another part of a window
    if object == OBJID_WINDOW.0
        && child == CHILDID_SELF as i32
        && unsafe { GetAncestor(window, GA_ROOT) } == window
    {
        HEARD.set(true);
    }
}

/// Only there while somebody can see the window.
#[derive(Default)]
struct Hooks {
    hooks: Vec<HWINEVENTHOOK>,
    /// the process of the background part
    main: u32,
}

impl Hooks {
    fn set(&mut self, on: bool) {
        let main = main_window().map_or(0, |main| Window(main.0 as isize).process());
        if on != self.hooks.is_empty() && (!on || main == self.main) {
            return;
        }
        for hook in self.hooks.drain(..) {
            let _ = unsafe { UnhookWinEvent(hook) };
        }
        self.main = main;
        if !on {
            return;
        }
        let mut events = vec![
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, 0),
            (EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND, 0),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND, 0),
            (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE, 0),
            (EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE, 0),
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED, 0),
        ];
        // 0 would mean all apps
        if main != 0 {
            events.push((NEWS, NEWS, main));
        }
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        let hook = |(first, last, app)| unsafe {
            SetWinEventHook(first, last, None, Some(on_event), app, 0, flags)
        };
        self.hooks = events.into_iter().map(hook).collect();
    }
}

/// Handles what Windows has for this thread, until the time is over or there is something.
fn wait(time: Duration) {
    let mut message = MSG::default();
    unsafe {
        let time = time.as_millis() as u32 + 1;
        MsgWaitForMultipleObjectsEx(None, time, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&message);
        }
    }
}

/// Never ends. It only looks at other windows while somebody can see this window.
pub fn run(context: &Context) {
    // without a delay it would draw twice
    let draw = || context.request_repaint_after(Duration::from_millis(1));
    let mut own = None;
    let mut hooks = Hooks::default();
    let mut sight = Sight::Hidden;
    let mut was_gone = false;
    let mut seen = None;
    let mut looked = Instant::now();
    let mut next_sight = Instant::now();
    let mut next_look = None;
    loop {
        let now = Instant::now();
        if now >= next_sight {
            next_sight = now + SIGHT;
            own = own.or_else(own_window);
            let before = std::mem::replace(&mut sight, own.map_or(Sight::Front, Window::sight));
            hooks.set(sight != Sight::Hidden);
            if before != sight && sight != Sight::Hidden {
                next_look = Some(now);
            }
            let has_quit = main_window().is_none();
            if has_quit && was_gone {
                // a minimised window does not draw, and so it does not close itself
                let _ = unsafe { TerminateProcess(GetCurrentProcess(), 0) };
            }
            was_gone = has_quit;
            if has_quit {
                // it closes
                IS_NEW.store(true, Relaxed);
                draw();
            }
        }
        let at_most = if sight == Sight::Front {
            AT_MOST
        } else {
            AT_MOST_BEHIND
        };
        if HEARD.take() && next_look.is_none() {
            next_look = Some((now + TOGETHER).max(looked + at_most));
        }
        let look = next_look.unwrap_or(looked + AT_LEAST);
        if sight == Sight::Hidden {
            next_look = None;
        } else if now >= look {
            next_look = None;
            looked = now;
            let new = Some(Seen::now());
            if new != seen {
                seen = new;
                IS_NEW.store(true, Relaxed);
                draw();
            }
        }
        let next = match next_look.unwrap_or(looked + AT_LEAST) {
            look if sight != Sight::Hidden => look.min(next_sight),
            _ => next_sight,
        };
        wait(next.saturating_duration_since(Instant::now()));
    }
}
