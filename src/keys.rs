//! The keyboard and mouse hooks. They run in this app, on their own thread, and only post
//! messages, so that they never hold up input.

use std::cell::Cell;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{LazyLock, Mutex};
use std::thread;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::grab::{Button, Grab, Held, Modifier, Series};
use crate::settings::{Action, GRAVE, Keys, Settings};
use crate::window::{self, Window};
use crate::zones::Direction;

/// a shortcut of the user, with the action in wparam
pub const ACTION: u32 = WM_APP + 1;
/// the key is in wparam
pub const SNAP: u32 = WM_APP + 2;
pub const GROW: u32 = WM_APP + 3;
pub const LAYOUT: u32 = WM_APP + 4;
/// the key is in wparam
pub const SWAP: u32 = WM_APP + 15;
/// the key is in wparam
pub const SWITCH: u32 = WM_APP + 5;
pub const CYCLE: u32 = WM_APP + 6;
/// the value is 1 for the next monitor, 0 for the one before
pub const ROTATE: u32 = WM_APP + 10;
/// the window is in wparam
pub const DRAG: u32 = WM_APP + 7;
pub const DROP: u32 = WM_APP + 8;
/// the mouse moved while it drags a window
pub const MOVED: u32 = WM_APP + 51;
pub const SIZE: u32 = WM_APP + 9;
/// Win+Up after Win+Down has minimised a window
pub const RAISE: u32 = WM_APP + 11;
/// Esc, while there is only an outline of the new sizes
pub const CANCEL: u32 = WM_APP + 12;
/// to the thread of the hooks: other shortcuts with the mouse
const WATCH: u32 = WM_APP + 13;
/// the shortcut of an app, with its code in wparam
pub const APP: u32 = WM_APP + 14;
/// how long after it, in milliseconds
const RAISES_FOR: u64 = 5000;

/// A key that no app uses. After it, letting go of Win does not open the Start menu.
const NOTHING: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);
/// left of the 1, whatever the keyboard layout calls it
const GRAVE_SCAN: u32 = 0x29;

const WIN: u32 = mark(Modifier::Win);
const CTRL: u32 = mark(Modifier::Ctrl);
const ALT: u32 = mark(Modifier::Alt);
const SHIFT: u32 = mark(Modifier::Shift);

/// Above the code of a key.
const fn mark(key: Modifier) -> u32 {
    1 << (16 + key as u32)
}

static MAIN: AtomicIsize = AtomicIsize::new(0);
static SHORTCUTS: [AtomicU32; Action::ALL.len()] = [const { AtomicU32::new(0) }; _];
/// those that open an app
static APPS: Mutex<Vec<u32>> = Mutex::new(Vec::new());
/// what is held with the arrow keys or the numbers, as the marks of the keys, or 0 when it is off
static SERIES: [AtomicU32; Series::ALL.len()] = [const { AtomicU32::new(0) }; _];
static SNAPPING: AtomicBool = AtomicBool::new(false);
static ONLY_BORDERLESS: AtomicBool = AtomicBool::new(false);
/// apps that are never moved
static NEVER: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// windows in zones, for the keys that do nothing else
static SNAPPED: LazyLock<Mutex<HashSet<Window>>> = LazyLock::new(Mutex::default);

static TAKEN: AtomicU32 = AtomicU32::new(0);
/// zones show during a drag, so numbers choose a layout
static ZONES_SHOW: AtomicBool = AtomicBool::new(false);
/// Alt+X with an arrow key moves all windows to another monitor
static ROTATES: AtomicBool = AtomicBool::new(false);
/// the X of that is down
static ROTATING: AtomicBool = AtomicBool::new(false);
static OUTLINES: AtomicBool = AtomicBool::new(false);
/// when Win+Down minimised a window, or 0
static LOWERED: AtomicU64 = AtomicU64::new(0);
static MOUSE: AtomicIsize = AtomicIsize::new(0);
static MOVING: AtomicBool = AtomicBool::new(false);
/// the thread of the hooks
static THREAD: AtomicU32 = AtomicU32::new(0);
/// what moves a window and what changes its size, each as the marks of the keys and the button, or
/// 0 when it is off
static GRABS: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
/// the window of the app, while it waits for one of these
static RECORDER: AtomicIsize = AtomicIsize::new(0);

/// Win and Alt, from when they did something with the mouse until they are let go
static SPENT: AtomicU32 = AtomicU32::new(0);

/// marks the clicks of this app
const OURS: usize = 0x425A;
/// how far the mouse goes before a press is a drag
const DRAG_FROM: i32 = 4;

#[derive(Clone, Copy)]
struct Press {
    window: Window,
    resizes: bool,
    button: Button,
    at: POINT,
    drags: bool,
}

thread_local! {
    /// both hooks run on the same thread
    static PRESS: Cell<Option<Press>> = const { Cell::new(None) };
}

pub fn apply(settings: &Settings) {
    for (to, keys) in SHORTCUTS.iter().zip(settings.shortcuts) {
        to.store(keys.map_or(0, code_of), Relaxed);
    }
    if let Ok(mut apps) = APPS.lock() {
        let keys = settings.openers().filter_map(|(_, profile)| profile.keys);
        let setups = settings.setups.iter().filter_map(|setup| setup.keys);
        *apps = keys.chain(setups).map(code_of).collect();
    }
    for (to, held) in SERIES.iter().zip(settings.series) {
        to.store(held.map_or(0, marks), Relaxed);
    }
    SNAPPING.store(settings.snapping, Relaxed);
    ONLY_BORDERLESS.store(settings.only_borderless, Relaxed);
    for (to, grab) in GRABS.iter().zip([settings.drag, settings.size]) {
        to.store(grab.map_or(0, written), Relaxed);
    }
    // a hook belongs to its thread
    let _ = unsafe { PostThreadMessageW(THREAD.load(Relaxed), WATCH, WPARAM(0), LPARAM(0)) };
    // else it stays free for other apps
    ROTATES.store(settings.rotate && window::screens().len() > 1, Relaxed);
    if let Ok(mut never) = NEVER.lock() {
        never.clone_from(&settings.never);
    }
}

/// The key and the marks of the ones that are held with it.
pub fn code_of(keys: Keys) -> u32 {
    let held = [
        (keys.win, WIN),
        (keys.ctrl, CTRL),
        (keys.alt, ALT),
        (keys.shift, SHIFT),
    ];
    let held = held.iter().filter(|key| key.0).map(|key| key.1);
    keys.key | held.sum::<u32>()
}

fn marks(held: Held) -> u32 {
    held.keys().map(mark).sum()
}

fn written(grab: Grab) -> u32 {
    marks(grab.held) | (grab.button as u32 + 1)
}

/// For as long as this window is in front, the shortcuts with the mouse are left to it.
pub fn leave_to(window: Window) {
    RECORDER.store(window.0, Relaxed);
}

pub fn set_zones_show(on: bool) {
    ZONES_SHOW.store(on, Relaxed);
}

pub fn set_outlines(on: bool) {
    OUTLINES.store(on, Relaxed);
}

/// If Win+Down has just minimised a window, and nothing else happened since.
pub fn set_lowered(on: bool) {
    let now = unsafe { GetTickCount64() };
    LOWERED.store(if on { now } else { 0 }, Relaxed);
}

fn is_lowered() -> bool {
    let at = LOWERED.load(Relaxed);
    at != 0 && unsafe { GetTickCount64() } < at + RAISES_FOR
}

pub fn set_snapped(windows: HashSet<Window>) {
    if let Ok(mut snapped) = SNAPPED.lock() {
        *snapped = windows;
    }
}

pub fn direction(key: u32) -> Option<Direction> {
    match VIRTUAL_KEY(key as u16) {
        VK_LEFT => Some(Direction::Left),
        VK_UP => Some(Direction::Up),
        VK_RIGHT => Some(Direction::Right),
        VK_DOWN => Some(Direction::Down),
        _ => None,
    }
}

/// For the next move of the mouse.
pub fn seen() {
    MOVING.store(false, Relaxed);
}

pub fn is_held(key: Modifier) -> bool {
    held() & mark(key) != 0
}

fn is_down(key: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(i32::from(key.0)) < 0 }
}

fn held() -> u32 {
    let mut held = 0;
    for (key, mark) in [
        (VK_LWIN, WIN),
        (VK_RWIN, WIN),
        (VK_CONTROL, CTRL),
        (VK_MENU, ALT),
        (VK_SHIFT, SHIFT),
    ] {
        if is_down(key) {
            held |= mark;
        }
    }
    held
}

/// So that a key that did something else does not open the Start menu or a menu bar.
pub fn tap_nothing() {
    let input = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: NOTHING,
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let inputs = [input(KEYBD_EVENT_FLAGS(0)), input(KEYEVENTF_KEYUP)];
    unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
}

/// The same for as long as Win or Alt is down. A tap is not enough with the mouse: the keyboard goes
/// on to repeat the key, and Windows takes that for a new press of it alone.
pub fn spend() {
    SPENT.fetch_or(held() & (WIN | ALT), Relaxed);
    tap_nothing();
}

fn post(message: u32, value: usize) {
    let main = HWND(MAIN.load(Relaxed) as *mut _);
    let _ = unsafe { PostMessageW(Some(main), message, WPARAM(value), LPARAM(0)) };
}

fn is_never(window: Window) -> bool {
    let never = NEVER.lock().map(|never| never.clone()).unwrap_or_default();
    !never.is_empty()
        && window
            .app()
            .is_some_and(|app| never.iter().any(|name| name.eq_ignore_ascii_case(&app)))
}

fn code(key: &KBDLLHOOKSTRUCT) -> u32 {
    match key.vkCode {
        _ if key.scanCode == GRAVE_SCAN => GRAVE,
        // some other key, on keyboards where it is not left of the 1
        GRAVE => 0,
        code => code,
    }
}

fn wanted(key: &KBDLLHOOKSTRUCT) -> Option<(u32, usize)> {
    let (code, held) = (code(key), held());
    if code == 0 {
        // it would be the same as a shortcut that is not set
        return None;
    }
    let digit = match code {
        0x30..=0x39 => Some(code - 0x30),
        0x60..=0x69 => Some(code - 0x60),
        _ => None,
    };
    if let Some(digit) = digit.filter(|_| ZONES_SHOW.load(Relaxed)) {
        return Some((LAYOUT, digit as usize));
    }
    if VIRTUAL_KEY(code as u16) == VK_ESCAPE && OUTLINES.load(Relaxed) {
        return Some((CANCEL, 0));
    }
    let same = |keys: &AtomicU32| keys.load(Relaxed) == code | held;
    if let Some(action) = SHORTCUTS.iter().position(same) {
        return Some((ACTION, action));
    }
    if APPS.lock().is_ok_and(|apps| apps.contains(&(code | held))) {
        return Some((APP, (code | held) as usize));
    }
    let is = |series: Series| {
        held != 0 && series.has(code) && held == SERIES[series as usize].load(Relaxed)
    };
    // it changes nothing about a window, so it is also there for excluded apps and without snapping
    if is(Series::Switch) {
        return Some((SWITCH, code as usize));
    }
    let message = match direction(code) {
        Some(_) if held == WIN => Some(SNAP),
        _ if is(Series::Swap) => Some(SWAP),
        _ if is(Series::Stretch) => Some(GROW),
        _ => None,
    };
    if let Some(message) = message {
        // the window that is active now can be the desktop, or of an excluded app
        let up = VIRTUAL_KEY(code as u16) == VK_UP;
        if up && held == WIN && SNAPPING.load(Relaxed) && is_lowered() {
            return Some((RAISE, 0));
        }
        let window = Window::active()?;
        let ours = SNAPPING.load(Relaxed)
            && window.is_app()
            && (window.is_borderless() || !ONLY_BORDERLESS.load(Relaxed))
            && !is_never(window);
        return ours.then_some((message, code as usize));
    }
    if let Some(digit) = digit.filter(|_| is(Series::Layout)) {
        return Some((LAYOUT, digit as usize));
    }
    if held != WIN {
        return None;
    }
    let page = VIRTUAL_KEY(code as u16);
    if page != VK_PRIOR && page != VK_NEXT {
        return None;
    }
    let window = Window::active()?;
    let snapped = SNAPPED.lock().ok()?.contains(&window);
    snapped.then_some((CYCLE, usize::from(page == VK_NEXT)))
}

/// If the key is a part of Alt+X with the left or right arrow key.
fn rotates(code: u32, down: bool) -> bool {
    const X: u32 = b'X' as u32;
    if !ROTATES.load(Relaxed) {
        return false;
    }
    let is_alt = held() == ALT;
    if code == X {
        if down && is_alt && !ROTATING.swap(true, Relaxed) {
            tap_nothing();
        }
        return if down {
            ROTATING.load(Relaxed)
        } else {
            ROTATING.swap(false, Relaxed)
        };
    }
    let forward = match VIRTUAL_KEY(code as u16) {
        VK_LEFT => false,
        VK_RIGHT => true,
        _ => return false,
    };
    // the repeats and the end of the key are taken with those of the other keys
    if !down || !is_alt || !ROTATING.load(Relaxed) || TAKEN.load(Relaxed) == code {
        return false;
    }
    TAKEN.store(code, Relaxed);
    post(ROTATE, usize::from(forward));
    true
}

unsafe extern "system" fn on_key(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: windows gives this struct with HC_ACTION
        let key = unsafe { &*(data.0 as *const KBDLLHOOKSTRUCT) };
        let down = matches!(message.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        let modifier = match VIRTUAL_KEY(key.vkCode as u16) {
            VK_LWIN | VK_RWIN => WIN,
            VK_LCONTROL | VK_RCONTROL => CTRL,
            VK_LMENU | VK_RMENU => ALT,
            VK_LSHIFT | VK_RSHIFT => SHIFT,
            _ => 0,
        };
        if modifier != 0 {
            let is_spent = SPENT.load(Relaxed) & modifier != 0;
            let repeats = down && is_down(VIRTUAL_KEY(key.vkCode as u16));
            if is_spent && repeats {
                return LRESULT(1);
            }
            if is_spent {
                SPENT.fetch_and(!modifier, Relaxed);
                if !down {
                    // just before the end of the key
                    tap_nothing();
                }
            }
            // Windows counts this key only after the hook
            let held = held() & !modifier;
            watch_mouse(if down { held | modifier } else { held });
        } else if rotates(key.vkCode, down) {
            return LRESULT(1);
        } else if TAKEN.load(Relaxed) == key.vkCode {
            // the repeats and the end of a key that no app saw
            if !down {
                TAKEN.store(0, Relaxed);
            }
            return LRESULT(1);
        } else if down && let Some((message, value)) = wanted(key) {
            TAKEN.store(key.vkCode, Relaxed);
            tap_nothing();
            post(message, value);
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, message, data) }
}

/// Puts back a click that turned out not to be a drag.
fn click(button: Button) {
    // the hook is told what the button does, and this asks for the one that is pressed
    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    let button = match button {
        Button::Left if swapped => Button::Right,
        Button::Right if swapped => Button::Left,
        button => button,
    };
    let (down, up, side) = match button {
        Button::Left => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0),
        Button::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0),
        Button::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0),
        Button::Fourth => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, XBUTTON1),
        Button::Fifth => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, XBUTTON2),
    };
    let input = |flags| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dwFlags: flags,
                mouseData: u32::from(side),
                dwExtraInfo: OURS,
                ..Default::default()
            },
        },
    };
    unsafe { SendInput(&[input(down), input(up)], size_of::<INPUT>() as i32) };
}

/// The button that this is about, and if it goes down.
fn button(message: u32, mouse: &MSLLHOOKSTRUCT) -> Option<(Button, bool)> {
    let side = || {
        if (mouse.mouseData >> 16) as u16 == XBUTTON1 {
            Button::Fourth
        } else {
            Button::Fifth
        }
    };
    Some(match message {
        WM_LBUTTONDOWN => (Button::Left, true),
        WM_LBUTTONUP => (Button::Left, false),
        WM_MBUTTONDOWN => (Button::Middle, true),
        WM_MBUTTONUP => (Button::Middle, false),
        WM_RBUTTONDOWN => (Button::Right, true),
        WM_RBUTTONUP => (Button::Right, false),
        WM_XBUTTONDOWN => (side(), true),
        WM_XBUTTONUP => (side(), false),
        _ => return None,
    })
}

/// The window that a press of this button takes, if any, and if it is to change its size.
fn grabbed(button: Button, point: POINT) -> Option<(Window, bool)> {
    let press = held() | (button as u32 + 1);
    let grab = GRABS.iter().position(|grab| grab.load(Relaxed) == press)?;
    // a game with the whole screen for itself uses these keys too
    let state = unsafe { SHQueryUserNotificationState() };
    if state == Ok(QUNS_RUNNING_D3D_FULL_SCREEN) {
        return None;
    }
    let recorder = RECORDER.load(Relaxed);
    if recorder != 0 && Window::active() == Some(Window(recorder)) {
        return None;
    }
    // also for a click that takes no window
    spend();
    let window = Window::at(point).filter(|window| window.is_app() && !is_never(*window));
    window.map(|window| (window, grab == 1))
}

/// Hold the keys and drag anywhere in a window to move it, or to change its size. Until the mouse
/// has moved a little, it can still be a normal click.
unsafe extern "system" fn on_mouse(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: windows gives this struct with HC_ACTION
        let mouse = unsafe { &*(data.0 as *const MSLLHOOKSTRUCT) };
        let message = message.0 as u32;
        let mut press = PRESS.get();
        match button(message, mouse) {
            _ if mouse.dwExtraInfo == OURS => {}
            Some((button, true)) if press.is_none() => {
                if let Some((window, resizes)) = grabbed(button, mouse.pt) {
                    PRESS.set(Some(Press {
                        window,
                        resizes,
                        button,
                        at: mouse.pt,
                        drags: false,
                    }));
                    return LRESULT(1);
                }
            }
            None if message == WM_MOUSEMOVE => {
                if let Some(press) = press.as_mut().filter(|press| !press.drags) {
                    let (x, y) = (mouse.pt.x - press.at.x, mouse.pt.y - press.at.y);
                    if x.abs().max(y.abs()) >= DRAG_FROM {
                        press.drags = true;
                        PRESS.set(Some(*press));
                        let message = if press.resizes { SIZE } else { DRAG };
                        post(message, press.window.0 as usize);
                    }
                } else if press.is_some() && !MOVING.swap(true, Relaxed) {
                    // one is enough until the app has seen it
                    post(MOVED, 0);
                }
            }
            Some((button, false)) => {
                if let Some(press) = press.filter(|press| press.button == button) {
                    PRESS.set(None);
                    if press.drags {
                        post(DROP, 0);
                    } else {
                        click(button);
                    }
                    watch_mouse(held());
                    return LRESULT(1);
                }
            }
            _ => {}
        }
    }
    unsafe { CallNextHookEx(None, code, message, data) }
}

/// Only while the keys of a shortcut are down, so that the mouse is untouched during a game. There
/// can also be none, for a button at the side of the mouse.
fn watch_mouse(held: u32) {
    const KEYS: u32 = WIN | CTRL | ALT | SHIFT;
    let hook = HHOOK(MOUSE.load(Relaxed) as *mut _);
    let on = GRABS.iter().any(|grab| {
        let grab = grab.load(Relaxed);
        grab != 0 && grab & KEYS & !held == 0
    });
    if on && hook.is_invalid() {
        if let Ok(hook) = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), None, 0) } {
            MOUSE.store(hook.0 as isize, Relaxed);
        }
    } else if !on && !hook.is_invalid() && PRESS.get().is_none() {
        let _ = unsafe { UnhookWindowsHookEx(hook) };
        MOUSE.store(0, Relaxed);
    }
}

pub fn start(main: HWND) {
    MAIN.store(main.0 as isize, Relaxed);
    thread::spawn(|| unsafe {
        let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), None, 0);
        crate::log(&format!("keyboard hook: {}", hook.is_ok()));
        let mut message = MSG::default();
        // this makes the queue, so that nothing is lost from here on
        let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
        THREAD.store(GetCurrentThreadId(), Relaxed);
        watch_mouse(held());
        while hook.is_ok() && GetMessageW(&mut message, None, 0, 0).0 > 0 {
            if message.message == WATCH {
                watch_mouse(held());
            }
            DispatchMessageW(&message);
        }
    });
}

/// The next shortcut that the user presses, for the settings: keys, or keys and a mouse button.
/// Works in the process of the window.
pub mod record {
    use super::*;

    static ON: AtomicBool = AtomicBool::new(false);
    static FOUND: Mutex<Option<Keys>> = Mutex::new(None);
    static FOUND_GRAB: Mutex<Option<Grab>> = Mutex::new(None);
    static THREAD: AtomicU32 = AtomicU32::new(0);

    unsafe extern "system" fn on_key(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
        if code == HC_ACTION as i32 && ON.load(Relaxed) {
            // SAFETY: windows gives this struct with HC_ACTION
            let key = unsafe { &*(data.0 as *const KBDLLHOOKSTRUCT) };
            let modifier = matches!(key.vkCode, 0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5);
            if !modifier && VIRTUAL_KEY(key.vkCode as u16) != NOTHING {
                if matches!(message.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN) {
                    let held = held();
                    let keys = Keys {
                        win: held & WIN != 0,
                        ctrl: held & CTRL != 0,
                        alt: held & ALT != 0,
                        shift: held & SHIFT != 0,
                        key: super::code(key),
                    };
                    tap_nothing();
                    if let Ok(mut found) = FOUND.lock() {
                        *found = Some(keys);
                    }
                }
                return LRESULT(1);
            }
        }
        unsafe { CallNextHookEx(None, code, message, data) }
    }

    thread_local! {
        /// until the button goes up again
        static PRESSED: Cell<Option<Grab>> = const { Cell::new(None) };
    }

    unsafe extern "system" fn on_mouse(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
        if code == HC_ACTION as i32 && ON.load(Relaxed) {
            // SAFETY: windows gives this struct with HC_ACTION
            let mouse = unsafe { &*(data.0 as *const MSLLHOOKSTRUCT) };
            match button(message.0 as u32, mouse) {
                Some((button, true)) => {
                    let held = held();
                    let held = Held(Modifier::ALL.map(|key| held & mark(key) != 0));
                    // a normal click is for the window, also to stop this
                    if !held.is_empty() || button != Button::Left {
                        PRESSED.set(Some(Grab { held, button }));
                        tap_nothing();
                        return LRESULT(1);
                    }
                }
                Some((button, false)) => {
                    let pressed = PRESSED.get().filter(|grab| grab.button == button);
                    if pressed.is_some() {
                        PRESSED.set(None);
                        if let Ok(mut found) = FOUND_GRAB.lock() {
                            *found = pressed;
                        }
                        return LRESULT(1);
                    }
                }
                None => {}
            }
        }
        unsafe { CallNextHookEx(None, code, message, data) }
    }

    /// One of the two kinds at a time.
    pub fn start(with_mouse: bool) {
        stop();
        found();
        found_grab();
        if ON.swap(true, Relaxed) {
            return;
        }
        // last in, so before the hook that takes the shortcuts
        thread::spawn(move || unsafe {
            THREAD.store(GetCurrentThreadId(), Relaxed);
            let hook = if with_mouse {
                SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), None, 0)
            } else {
                SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), None, 0)
            };
            let mut message = MSG::default();
            while ON.load(Relaxed) && hook.is_ok() && GetMessageW(&mut message, None, 0, 0).0 > 0 {
                DispatchMessageW(&message);
            }
            if let Ok(hook) = hook {
                let _ = UnhookWindowsHookEx(hook);
            }
        });
    }

    pub fn stop() {
        if ON.swap(false, Relaxed) {
            let thread = THREAD.load(Relaxed);
            let _ = unsafe { PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
        }
    }

    pub fn found() -> Option<Keys> {
        FOUND.lock().ok()?.take()
    }

    pub fn found_grab() -> Option<Grab> {
        FOUND_GRAB.lock().ok()?.take()
    }
}
