//! Hears when windows in zones change their place or size. Windows tells it only about the apps that
//! these windows are from, so that all others cost nothing.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    EVENT_OBJECT_LOCATIONCHANGE, OBJID_WINDOW, PostMessageW, WINEVENT_OUTOFCONTEXT, WM_APP,
};

use crate::window::Window;

/// to the main window, with the window that changed in lparam
pub const PLACED: u32 = WM_APP + 52;

thread_local! {
    static MAIN: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    static WATCHED: RefCell<HashSet<Window>> = RefCell::default();
    /// Their message is on its way. A window that moves sends far more than are of use.
    static TOLD: RefCell<HashSet<Window>> = RefCell::default();
}

#[derive(Default)]
pub struct Watch {
    /// by the process of the app
    hooks: HashMap<u32, HWINEVENTHOOK>,
}

impl Watch {
    pub fn new(main: HWND) -> Self {
        MAIN.set(main);
        Self::default()
    }

    /// Only these windows from now on.
    pub fn set(&mut self, windows: HashSet<Window>) {
        let apps: HashSet<u32> = windows.iter().map(|window| window.process()).collect();
        self.hooks.retain(|app, hook| {
            let stays = apps.contains(app);
            if !stays {
                let _ = unsafe { UnhookWinEvent(*hook) };
            }
            stays
        });
        // 0 is a window that is gone, and would mean all apps
        for app in apps.into_iter().filter(|app| *app != 0) {
            self.hooks.entry(app).or_insert_with(|| {
                let event = EVENT_OBJECT_LOCATIONCHANGE;
                let flags = WINEVENT_OUTOFCONTEXT;
                let hook =
                    unsafe { SetWinEventHook(event, event, None, Some(on_place), app, 0, flags) };
                if hook.is_invalid() {
                    crate::log(&format!("sizes of {app} cannot be heard"));
                }
                hook
            });
        }
        TOLD.with_borrow_mut(|told| told.retain(|window| windows.contains(window)));
        WATCHED.set(windows);
    }
}

/// The message of this window arrived.
pub fn heard(window: Window) {
    TOLD.with_borrow_mut(|told| told.remove(&window));
}

unsafe extern "system" fn on_place(
    _: HWINEVENTHOOK,
    _: u32,
    window: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    let window = Window(window.0 as isize);
    if object == OBJID_WINDOW.0
        && child == 0
        && WATCHED.with_borrow(|watched| watched.contains(&window))
        && TOLD.with_borrow_mut(|told| told.insert(window))
    {
        let main = Some(MAIN.get());
        if unsafe { PostMessageW(main, PLACED, WPARAM(0), LPARAM(window.0)) }.is_err() {
            heard(window);
        }
    }
}
