//! The advanced options of a profile that change more than the window itself: the taskbar, the
//! mouse cursor and the sound. All of it is undone when the app is no longer in front, and what
//! is still to undo is kept in a file, so that it also happens after a crash.

use std::collections::HashMap;
use std::fs;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Media::Audio::{
    DEVICE_STATE_ACTIVE, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
    ISimpleAudioVolume, MMDeviceEnumerator, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Interface, PCWSTR, w};

use crate::window::{self, Window};
use crate::zones::Rect;
use crate::{log, store};

const FILE: &str = "undo.txt";
const TASKBAR: &str = "taskbar";
const CURSOR: &str = "cursor";
const MUTED: &str = "muted ";
const DOCKING: &str = "edges";

const SOUND: Duration = Duration::from_millis(900);

/// What the app in front asks for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wanted {
    pub no_taskbar: bool,
    pub no_cursor: bool,
    /// the cursor stays in here
    pub clip: Option<Rect>,
}

#[derive(Default)]
pub struct Extras {
    no_taskbar: bool,
    no_cursor: bool,
    clip: Option<Rect>,
    /// Windows does not snap windows at the edges of the screen, because this app does
    no_docking: bool,
    /// The sound that this app turned off, by the name that Windows remembers it under. Without
    /// a volume it is from an earlier run, or its app has closed.
    muted: HashMap<String, Option<ISimpleAudioVolume>>,
    sound_at: Option<Instant>,
    /// the apps that were quiet the last time
    quiet: Vec<String>,
    /// so that a problem is in the log only once
    failed: bool,
}

struct Sound {
    name: String,
    app: String,
    volume: ISimpleAudioVolume,
}

impl Extras {
    pub fn new() -> Self {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut extras = Self::default();
        let left = fs::read_to_string(store::file(FILE)).unwrap_or_default();
        for line in left.lines() {
            match line {
                TASKBAR => show_taskbar(true),
                CURSOR => show_cursor(),
                DOCKING => window::set_docking(true),
                _ => {
                    if let Some(name) = line.strip_prefix(MUTED) {
                        extras.muted.insert(name.to_owned(), None);
                    }
                }
            }
        }
        if !left.is_empty() {
            log("undone what was left from before");
            extras.remember();
        }
        extras
    }

    /// Called again and again while it is needed, because Windows and other apps can end it too.
    pub fn apply(&mut self, wanted: Wanted) {
        if self.no_taskbar != wanted.no_taskbar || self.no_cursor != wanted.no_cursor {
            log(&format!("in front: {wanted:?}"));
            let was = (self.no_taskbar, self.no_cursor);
            (self.no_taskbar, self.no_cursor) = (wanted.no_taskbar, wanted.no_cursor);
            self.remember();
            if was.0 && !wanted.no_taskbar {
                show_taskbar(true);
            }
            if was.1 && !wanted.no_cursor {
                show_cursor();
            } else if !was.1 && wanted.no_cursor {
                hide_cursor();
            }
        }
        if wanted.no_taskbar {
            show_taskbar(false);
        }
        self.keep_cursor_in(wanted.clip);
    }

    fn keep_cursor_in(&mut self, place: Option<Rect>) {
        let old = self.clip.take();
        let mut now = RECT::default();
        let _ = unsafe { GetClipCursor(&mut now) };
        let now = Rect::new(now.left, now.top, now.right, now.bottom);
        self.clip = place;
        if let Some(place) = place {
            // a game can keep it in a smaller part itself
            let inside = now.left >= place.left
                && now.top >= place.top
                && now.right <= place.right
                && now.bottom <= place.bottom;
            if !inside || old.is_some_and(|old| old != place && old == now) {
                let area = RECT {
                    left: place.left,
                    top: place.top,
                    right: place.right,
                    bottom: place.bottom,
                };
                let _ = unsafe { ClipCursor(Some(&area)) };
            }
        } else if old == Some(now) {
            let _ = unsafe { ClipCursor(None) };
        }
    }

    /// Turns the sound of these apps off, and that of all others on again if it was off by this.
    pub fn mute(&mut self, apps: &[String]) {
        if apps.is_empty() && self.muted.is_empty() {
            return;
        }
        if self.quiet == apps && self.sound_at.is_some_and(|at| at.elapsed() < SOUND) {
            return;
        }
        self.quiet = apps.to_vec();
        self.sound_at = Some(Instant::now());
        let before: Vec<String> = self.muted.keys().cloned().collect();
        let sounds = match sounds() {
            Ok(sounds) => sounds,
            Err(error) => {
                if !self.failed {
                    log(&format!("sound: {error}"));
                }
                self.failed = true;
                return;
            }
        };
        let quiet = |sound: &Sound| apps.iter().any(|app| app.eq_ignore_ascii_case(&sound.app));
        for sound in sounds.iter().filter(|sound| quiet(sound)) {
            let is_muted = unsafe { sound.volume.GetMute() }.is_ok_and(|muted| muted.as_bool());
            if self.muted.contains_key(&sound.name) || !is_muted {
                let volume = Some(sound.volume.clone());
                self.muted.insert(sound.name.clone(), volume);
            }
        }
        self.muted.retain(|name, volume| {
            let mut same = sounds.iter().filter(|sound| sound.name == *name).peekable();
            if same.peek().is_none() {
                // Windows remembers it for the next time that the app opens
                return !volume.take().is_some_and(|volume| set_mute(&volume, false));
            }
            same.any(quiet)
        });
        let mut after: Vec<&String> = self.muted.keys().collect();
        after.sort();
        let mut sorted: Vec<&String> = before.iter().collect();
        sorted.sort();
        if after != sorted {
            log(&format!("sound off for {}", self.muted.len()));
            self.remember();
        }
        for sound in &sounds {
            if self.muted.contains_key(&sound.name) {
                set_mute(&sound.volume, true);
            } else if before.contains(&sound.name) {
                set_mute(&sound.volume, false);
            }
        }
    }

    /// Windows has its own snapping at the edges. It is only off until the user signs out, and
    /// stays off if the user has turned it off.
    pub fn pause_docking(&mut self, on: bool) {
        if on && window::is_docking() {
            self.no_docking = true;
            self.remember();
            window::set_docking(false);
            let done = !window::is_docking();
            log(&format!("the edges of Windows are paused: {done}"));
        } else if !on && std::mem::take(&mut self.no_docking) {
            window::set_docking(true);
            self.remember();
            log("the edges of Windows are back");
        }
    }

    pub fn has_muted(&self) -> bool {
        self.muted.values().any(Option::is_some)
    }

    pub fn undo(&mut self) {
        self.pause_docking(false);
        self.apply(Wanted::default());
        self.sound_at = None;
        self.mute(&[]);
    }

    fn remember(&self) {
        let mut lines = Vec::new();
        if self.no_taskbar {
            lines.push(TASKBAR.to_owned());
        }
        if self.no_cursor {
            lines.push(CURSOR.to_owned());
        }
        if self.no_docking {
            lines.push(DOCKING.to_owned());
        }
        lines.extend(self.muted.keys().map(|name| format!("{MUTED}{name}")));
        let path = store::file(FILE);
        let done = if lines.is_empty() {
            fs::remove_file(path)
        } else {
            fs::write(path, lines.join("\n"))
        };
        if let Err(error) = done {
            log(&format!("{FILE}: {error}"));
        }
    }
}

fn set_mute(volume: &ISimpleAudioVolume, on: bool) -> bool {
    unsafe { volume.SetMute(on, std::ptr::null()) }.is_ok()
}

/// The sound of every app, on every device.
fn sounds() -> windows::core::Result<Vec<Sound>> {
    let mut found = Vec::new();
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let devices = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        for device in 0..devices.GetCount()? {
            let device = devices.Item(device)?;
            let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
            let sessions = manager.GetSessionEnumerator()?;
            for session in 0..sessions.GetCount()? {
                let sound = || {
                    let session: IAudioSessionControl2 =
                        sessions.GetSession(session).ok()?.cast().ok()?;
                    let app = window::app_of(session.GetProcessId().ok()?)?;
                    let text = session.GetSessionIdentifier().ok()?;
                    let name = text.to_string();
                    CoTaskMemFree(Some(text.0.cast()));
                    Some(Sound {
                        name: name.ok()?,
                        app,
                        volume: session.cast().ok()?,
                    })
                };
                found.extend(sound());
            }
        }
    }
    Ok(found)
}

fn show_taskbar(on: bool) {
    let show = |bar: HWND| unsafe {
        if IsWindowVisible(bar).as_bool() != on {
            // does not wait for Explorer
            let _ = ShowWindowAsync(bar, if on { SW_SHOWNA } else { SW_HIDE });
        }
    };
    unsafe {
        if let Ok(bar) = FindWindowW(w!("Shell_TrayWnd"), None) {
            show(bar);
        }
        // on the other monitors
        let mut last = None;
        while let Ok(bar) = FindWindowExW(None, last, w!("Shell_SecondaryTrayWnd"), None) {
            show(bar);
            last = Some(bar);
        }
    }
}

const CURSORS: [PCWSTR; 14] = [
    IDC_ARROW,
    IDC_IBEAM,
    IDC_WAIT,
    IDC_CROSS,
    IDC_UPARROW,
    IDC_SIZENWSE,
    IDC_SIZENESW,
    IDC_SIZEWE,
    IDC_SIZENS,
    IDC_SIZEALL,
    IDC_NO,
    IDC_HAND,
    IDC_APPSTARTING,
    IDC_HELP,
];

/// Another app can only do this by making the cursors of Windows empty for a while. A cursor
/// that an app has made itself stays.
fn hide_cursor() {
    // no bits are drawn, and all bits keep what is on the screen
    let (keep, draw) = ([0xFFu8; 128], [0u8; 128]);
    for cursor in CURSORS {
        unsafe {
            let empty = CreateCursor(
                None,
                0,
                0,
                32,
                32,
                keep.as_ptr().cast(),
                draw.as_ptr().cast(),
            );
            if let Ok(empty) = empty {
                let _ = SetSystemCursor(empty, SYSTEM_CURSOR_ID(cursor.0.addr() as u32));
            }
        }
    }
}

/// The cursors that the user has chosen in Windows. Also called when this app crashes.
pub fn show_cursor() {
    let no = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);
    let _ = unsafe { SystemParametersInfoW(SPI_SETCURSORS, 0, None, no) };
}

/// For a crash, when nothing else can be trusted.
pub fn rescue() {
    let left = fs::read_to_string(store::file(FILE)).unwrap_or_default();
    if left.lines().any(|line| line == CURSOR) {
        show_cursor();
    }
    if left.lines().any(|line| line == TASKBAR) {
        show_taskbar(true);
    }
    if left.lines().any(|line| line == DOCKING) {
        window::set_docking(true);
    }
    for window in Window::all() {
        window.set_see_through(false);
        if window.has_black_outline() {
            window.set_black_outline(false);
        }
    }
}
