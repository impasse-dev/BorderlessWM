//! Other apps' windows: what they are, where they are, and their border.

use std::collections::HashMap;
use std::ffi::c_void;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::Duration;

use windows::Win32::Foundation::{
    COLORREF, CloseHandle, ERROR_TIMEOUT, GetLastError, HANDLE, HWND, LPARAM, MAX_PATH, POINT,
    RECT, SetLastError, WIN32_ERROR, WPARAM,
};
use windows::Win32::Graphics::Dwm::{
    DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_CLOAKED, DWMWA_COLOR_DEFAULT,
    DWMWA_EXTENDED_FRAME_BOUNDS, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DEFAULT, DWMWCP_DONOTROUND, DWMWINDOWATTRIBUTE,
    DwmGetWindowAttribute, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    BITMAP, BITMAPINFO, BITMAPINFOHEADER, ClientToScreen, CreateRectRgn, DIB_RGB_COLORS,
    DeleteObject, EnumDisplayMonitors, GetDC, GetDIBits, GetMonitorInfoW, GetObjectW, HBITMAP, HDC,
    HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFOEXW, MonitorFromPoint, MonitorFromWindow,
    RDW_ALLCHILDREN, RDW_ERASE, RDW_FRAME, RDW_INVALIDATE, RedrawWindow, ReleaseDC, SetWindowRgn,
};
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::HiDpi::{
    GetDpiForMonitor, GetDpiForWindow, GetSystemMetricsForDpi, MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetLastInputInfo, INPUT, LASTINPUTINFO, SendInput,
};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::{
    QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHFILEINFOW, SHGFI_ICON,
    SHGFI_LARGEICON, SHGetFileInfoW, SHQueryUserNotificationState,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, PCWSTR, PWSTR, w};

use crate::outline;
use crate::shortcut::{STORE, STORE_FRAME, name_of};
use crate::zones::{self, Rect};

/// Holds the styles from before the border went, also for a later run after a crash.
const STYLE: PCWSTR = w!("BorderlessZones_Style");
const EX_STYLE: PCWSTR = w!("BorderlessZones_ExStyle");
const SEE_THROUGH: PCWSTR = w!("BorderlessZones_SeeThrough");
/// how far the invisible border went
const ROOM: PCWSTR = w!("BorderlessZones_Room");
/// the place outside of being maximized, on a window that was
const NORMAL: PCWSTR = w!("BorderlessZones_Normal");
/// what is cut off its sides
const TRIM: PCWSTR = w!("BorderlessZones_Trim");
/// its title bar and frame are black: 1, or 2 if it was dark before
const BLACK: PCWSTR = w!("BorderlessZones_Black");
/// the menu that was taken off
const MENU: PCWSTR = w!("BorderlessZones_Menu");
/// on a window that draws its own title bar, and has its frame back because it leaves room for that
const FRAME: PCWSTR = w!("BorderlessZones_Frame");
/// its outline is black
const OUTLINE: PCWSTR = w!("BorderlessZones_Outline");
const BLACK_LINE: u32 = 0;
/// So that no thread makes one black again while another one gives it back its colour.
static OUTLINES: Mutex<()> = Mutex::new(());
/// on a window that was put on top of the others
const ON_TOP: PCWSTR = w!("BorderlessZones_OnTop");
/// For the next version of the app: what this one knows about the window, and its zones.
const KEPT: PCWSTR = w!("BorderlessZones_Kept");
const ZONES: PCWSTR = w!("BorderlessZones_Zones");
const SIZE: PCWSTR = w!("BorderlessZones_Size");
/// marks a stored style, so that it is never zero
const STORED: usize = 1 << 32;

const BORDER: u32 = WS_CAPTION.0 | WS_THICKFRAME.0;
const EX_BORDER: u32 =
    WS_EX_DLGMODALFRAME.0 | WS_EX_WINDOWEDGE.0 | WS_EX_CLIENTEDGE.0 | WS_EX_STATICEDGE.0;

/// What stays with a window while a new version of the app takes over.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Kept {
    pub met: bool,
    pub by_all: bool,
    pub excluded: bool,
    pub refused: bool,
    pub zones: Vec<usize>,
    /// the width and height from before the zones
    pub size: Option<(i32, i32)>,
}

/// Four numbers in one, each with this many bits.
fn pack(parts: [i32; 4], bits: usize) -> usize {
    let part = |(at, part): (usize, i32)| (part as usize & ((1 << bits) - 1)) << (at * bits);
    parts.into_iter().enumerate().map(part).sum()
}

fn placement() -> WINDOWPLACEMENT {
    WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Window(pub isize);

#[derive(Clone, PartialEq)]
pub struct Monitor {
    pub name: String,
    /// without the taskbar
    pub area: Rect,
    pub full: Rect,
    pub dpi: u32,
}

fn rect(rect: RECT) -> Rect {
    Rect::new(rect.left, rect.top, rect.right, rect.bottom)
}

fn monitor(monitor: HMONITOR) -> Option<Monitor> {
    let (mut dpi, mut same) = (96, 96);
    let _ = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same) };
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let found = unsafe { GetMonitorInfoW(monitor, (&raw mut info).cast()) };
    found.as_bool().then(|| {
        let end = info.szDevice.iter().position(|c| *c == 0);
        let name = String::from_utf16_lossy(&info.szDevice[..end.unwrap_or(0)]);
        Monitor {
            name: name.trim_start_matches(['\\', '.']).to_owned(),
            area: rect(info.monitorInfo.rcWork),
            full: rect(info.monitorInfo.rcMonitor),
            dpi,
        }
    })
}

/// all monitors have one layout together
static SPAN: AtomicBool = AtomicBool::new(false);
/// what they are called together
const TOGETHER: &str = "ALL";

pub fn set_span(on: bool) {
    SPAN.store(on, Relaxed);
}

/// Only with the same scaling, because a window in between would have two sizes.
pub fn can_span(screens: &[Monitor]) -> bool {
    screens.len() > 1 && screens.iter().all(|screen| screen.dpi == screens[0].dpi)
}

fn together(screens: &[Monitor]) -> Option<Monitor> {
    if !SPAN.load(Relaxed) || !can_span(screens) {
        return None;
    }
    let around = |of: fn(&Monitor) -> Rect| {
        let all = screens.iter().map(of);
        all.reduce(|a, b| {
            Rect::new(
                a.left.min(b.left),
                a.top.min(b.top),
                a.right.max(b.right),
                a.bottom.max(b.bottom),
            )
        })
    };
    Some(Monitor {
        name: TOGETHER.into(),
        area: around(|screen| screen.area)?,
        full: around(|screen| screen.full)?,
        dpi: screens[0].dpi,
    })
}

/// Monitors to test with, such as "0,0,860,1000;860,0,1720,1000". Never in the app that people get.
fn pretended() -> Option<Vec<Monitor>> {
    if !cfg!(debug_assertions) {
        return None;
    }
    let text = std::env::var("BZ_MONITORS").ok()?;
    let screen = |(index, text): (usize, &str)| {
        let sides: Vec<i32> = text.split(',').filter_map(|n| n.parse().ok()).collect();
        let area = Rect::new(sides[0], sides[1], sides[2], sides[3]);
        Monitor {
            name: format!("DISPLAY{}", index + 1),
            area,
            full: area,
            dpi: 96,
        }
    };
    Some(text.split(';').enumerate().map(screen).collect())
}

fn pretended_at(point: POINT) -> Option<Monitor> {
    let far = |screen: &Monitor| {
        let across = point.x - point.x.clamp(screen.full.left, screen.full.right - 1);
        let down = point.y - point.y.clamp(screen.full.top, screen.full.bottom - 1);
        across.abs() + down.abs()
    };
    pretended()?.into_iter().min_by_key(far)
}

/// The monitors themselves, from left to right.
pub fn screens() -> Vec<Monitor> {
    unsafe extern "system" fn add(found: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        // SAFETY: this is the list below, and EnumDisplayMonitors calls only while it runs
        let list = unsafe { &mut *(list.0 as *mut Vec<Monitor>) };
        list.extend(monitor(found));
        true.into()
    }
    if let Some(screens) = pretended() {
        return screens;
    }
    let mut list: Vec<Monitor> = Vec::new();
    let to = LPARAM(&raw mut list as isize);
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(add), to) };
    list.sort_by_key(|monitor| (monitor.area.left, monitor.area.top));
    list
}

/// What has a layout: each monitor, or all of them together.
pub fn monitors() -> Vec<Monitor> {
    let screens = screens();
    match together(&screens) {
        Some(all) => vec![all],
        None => screens,
    }
}

/// Asks the apps of these windows to move them, without waiting for one after the other. So all of them do it at
/// about the same time. Gives the ones that still have to be cut when they are there.
pub fn move_at_once(places: &[(Window, Rect)]) -> Vec<Window> {
    let mut sized = Vec::new();
    for (window, place) in places {
        // this one has to wait, but only the first time
        if window.is_maximized() {
            window.move_to(*place);
            continue;
        }
        let (to, flags) = window.outer(*place);
        let (width, height) = (to.width(), to.height());
        let how = flags | SWP_ASYNCWINDOWPOS;
        let hwnd = window.hwnd();
        let done = unsafe { SetWindowPos(hwnd, None, to.left, to.top, width, height, how) };
        if done.is_ok() && !flags.contains(SWP_NOSIZE) {
            sized.push(*window);
        }
    }
    sized
}

pub fn cursor() -> POINT {
    let mut point = POINT::default();
    let _ = unsafe { GetCursorPos(&mut point) };
    point
}

pub fn cursor_screen() -> Option<Monitor> {
    pretended_at(cursor())
        .or_else(|| monitor(unsafe { MonitorFromPoint(cursor(), MONITOR_DEFAULTTONEAREST) }))
}

pub fn cursor_monitor() -> Option<Monitor> {
    together(&screens()).or_else(cursor_screen)
}

/// If Windows itself snaps windows that are dragged to an edge of the screen.
pub fn is_docking() -> bool {
    is_on(SPI_GETWINARRANGING) && is_on(SPI_GETDOCKMOVING)
}

/// One of the settings of Windows.
pub fn is_on(setting: SYSTEM_PARAMETERS_INFO_ACTION) -> bool {
    let mut on = BOOL(0);
    let to = Some((&raw mut on).cast());
    let no = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);
    unsafe { SystemParametersInfoW(setting, 0, to, no) }.is_ok() && on.as_bool()
}

/// Not saved, so it is as the user chose it again after signing in. Settings of this kind differ
/// in which of the two parameters holds the value, so both do.
pub fn set_docking(on: bool) {
    set_on(SPI_SETDOCKMOVING, on);
}

fn set_on(setting: SYSTEM_PARAMETERS_INFO_ACTION, on: bool) {
    let value = std::ptr::without_provenance_mut(usize::from(on));
    let no = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);
    let _ = unsafe { SystemParametersInfoW(setting, u32::from(on), Some(value), no) };
}

/// The file name of this app.
pub fn own_app() -> Option<String> {
    let app = std::env::current_exe().ok()?;
    Some(app.file_name()?.to_string_lossy().into_owned())
}

/// The file name of the app of a process.
pub fn app_of(process: u32) -> Option<String> {
    let name = Path::new(&path_of(process)?).file_name()?.to_owned();
    Some(name.to_string_lossy().into_owned())
}

/// None if it is not from the Store.
fn store_name_of(process: u32) -> Option<String> {
    let mut name = [0; 256];
    let mut length = name.len() as u32;
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
        let to = Some(PWSTR(name.as_mut_ptr()));
        let found = GetApplicationUserModelId(process, &mut length, to);
        let _ = CloseHandle(process);
        found.ok().ok()?;
    }
    // with the zero at its end
    let end = length.checked_sub(1)? as usize;
    Some(String::from_utf16_lossy(name.get(..end)?))
}

/// The apps of windows by their names, as these cannot change while a window is open. Windows can give the
/// number of a closed window to another one, so the process and the thread of the window are part of it.
static APPS: LazyLock<Mutex<HashMap<Window, Named>>> = LazyLock::new(Mutex::default);

struct Named {
    process: u32,
    thread: u32,
    app: String,
}

fn path_of(process: u32) -> Option<String> {
    let mut path = [0; MAX_PATH as usize * 4];
    let mut length = path.len() as u32;
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
        let name = PWSTR(path.as_mut_ptr());
        let found = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, name, &mut length);
        let _ = CloseHandle(process);
        found.ok()?;
    }
    Some(String::from_utf16_lossy(&path[..length as usize]))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sight {
    Front,
    /// it shows, but the user does something else
    Behind,
    /// minimised, on another desktop or behind one other window
    Hidden,
}

/// If the user has not touched the keyboard and mouse for this long, and Windows does not say that
/// something covers the screen.
pub fn is_idle(time: Duration) -> bool {
    let mut last = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let known = GetLastInputInfo(&mut last).as_bool();
        // both start again after 49 days
        let since = GetTickCount().wrapping_sub(last.dwTime);
        let is_busy = SHQueryUserNotificationState().is_ok_and(|state| {
            [
                QUNS_BUSY,
                QUNS_RUNNING_D3D_FULL_SCREEN,
                QUNS_PRESENTATION_MODE,
            ]
            .contains(&state)
        });
        known && u128::from(since) >= time.as_millis() && !is_busy
    }
}

impl Window {
    pub fn hwnd(self) -> HWND {
        HWND(self.0 as *mut c_void)
    }

    pub fn active() -> Option<Self> {
        Self::some(unsafe { GetForegroundWindow() })
    }

    /// The active window for the shortcuts that minimise and close. More than is_app, as also an app
    /// that draws everything itself can be closed, but never the desktop or a part of the taskbar.
    pub fn to_leave() -> Option<Self> {
        const SHELL: [&str; 9] = [
            // the desktop under all others
            "#32769",
            "Progman",
            "WorkerW",
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
            "XamlExplorerHostIslandWindow",
            "MultitaskingViewFrame",
            "ForegroundStaging",
            "Windows.UI.Core.CoreWindow",
        ];
        Self::active().filter(|window| {
            unsafe { IsWindowVisible(window.hwnd()) }.as_bool()
                // a disabled one waits for its dialog
                && window.style() & (WS_CHILD.0 | WS_DISABLED.0) == 0
                && !window.is_minimized()
                && window.is_here()
                && !SHELL.contains(&window.class().as_str())
                && !window.is_shell()
        })
    }

    /// As its own button does. Gives false for windows that cannot be minimised, such as dialogs.
    pub fn minimise(self) -> bool {
        if self.style() & WS_MINIMIZEBOX.0 != 0 {
            self.command(SC_MINIMIZE)
        } else {
            !self.is_owned() && unsafe { ShowWindowAsync(self.hwnd(), SW_MINIMIZE) }.as_bool()
        }
    }

    /// As its own button does, so that the app can still ask to save something.
    pub fn close(self) {
        self.command(SC_CLOSE);
    }

    /// Does not wait for the app.
    fn command(self, command: u32) -> bool {
        let command = WPARAM(command as usize);
        unsafe { PostMessageW(Some(self.hwnd()), WM_SYSCOMMAND, command, LPARAM(0)) }.is_ok()
    }

    pub fn some(window: HWND) -> Option<Self> {
        (!window.is_invalid()).then_some(Self(window.0 as isize))
    }

    pub fn at(point: POINT) -> Option<Self> {
        Self::some(unsafe { GetAncestor(WindowFromPoint(point), GA_ROOT) })
    }

    /// from front to back
    pub fn all() -> Vec<Self> {
        unsafe extern "system" fn add(window: HWND, list: LPARAM) -> BOOL {
            // SAFETY: this is the list below, and EnumWindows calls only while it runs
            let list = unsafe { &mut *(list.0 as *mut Vec<Window>) };
            list.push(Window(window.0 as isize));
            true.into()
        }
        let mut list: Vec<Self> = Vec::new();
        let _ = unsafe { EnumWindows(Some(add), LPARAM(&raw mut list as isize)) };
        list
    }

    pub fn exists(self) -> bool {
        unsafe { IsWindow(Some(self.hwnd())) }.as_bool()
    }

    fn style(self) -> u32 {
        unsafe { GetWindowLongPtrW(self.hwnd(), GWL_STYLE) as u32 }
    }

    fn ex_style(self) -> u32 {
        unsafe { GetWindowLongPtrW(self.hwnd(), GWL_EXSTYLE) as u32 }
    }

    pub fn is_borderless(self) -> bool {
        !unsafe { GetPropW(self.hwnd(), STYLE) }.is_invalid()
    }

    pub fn has_caption(self) -> bool {
        self.style() & WS_CAPTION.0 == WS_CAPTION.0
    }

    fn class(self) -> String {
        let mut name = [0; 64];
        let length = unsafe { GetClassNameW(self.hwnd(), &mut name) };
        String::from_utf16_lossy(&name[..length as usize])
    }

    /// The taskbar, or something that opens from it: the Start menu, the search, the sound and
    /// network panel, the notifications, and the panel of this app.
    pub fn is_shell(self) -> bool {
        const CLASSES: [&str; 5] = [
            "NotifyIconOverflowWindow",
            "TopLevelWindowForOverflowXamlIsland",
            "ControlCenterWindow",
            "Xaml_WindowedPopupClass",
            "BorderlessZones_Panel",
        ];
        const APPS: [&str; 7] = [
            "StartMenuExperienceHost.exe",
            "SearchHost.exe",
            "SearchApp.exe",
            "ShellExperienceHost.exe",
            "ShellHost.exe",
            "Widgets.exe",
            "WidgetBoard.exe",
        ];
        let class = self.class();
        if ["Shell_TrayWnd", "Shell_SecondaryTrayWnd"].contains(&class.as_str()) {
            // Windows can also go there by itself, when another window closes
            let (place, mouse) = (self.outside(), cursor());
            return (place.left..place.right).contains(&mouse.x)
                && (place.top..place.bottom).contains(&mouse.y);
        }
        CLASSES.contains(&class.as_str())
            || self
                .app()
                .is_some_and(|app| APPS.iter().any(|name| name.eq_ignore_ascii_case(&app)))
    }

    /// A normal app window, not a menu, the desktop or the taskbar.
    pub fn is_app(self) -> bool {
        self.is_app_window() && self.is_here()
    }

    /// The same for one on another virtual desktop. Apps from the Store also hide windows this way,
    /// and those are not on a desktop.
    pub fn is_app_elsewhere(self) -> bool {
        self.is_app_window() && !self.is_here() && self.class() != "ApplicationFrameWindow"
    }

    fn is_app_window(self) -> bool {
        let style = self.style();
        let window = self.hwnd();
        unsafe {
            if !IsWindowVisible(window).as_bool()
                || style & (WS_CHILD.0 | WS_DISABLED.0) != 0
                || self.ex_style() & WS_EX_TOOLWINDOW.0 != 0
                || !(self.has_caption() || self.is_borderless())
            {
                return false;
            }
            !matches!(
                self.class().as_str(),
                "Progman" | "WorkerW" | "Shell_TrayWnd" | "XamlExplorerHostIslandWindow"
            )
        }
    }

    /// Not on another virtual desktop.
    pub fn is_here(self) -> bool {
        let mut cloaked = 0u32;
        let _ = unsafe {
            DwmGetWindowAttribute(
                self.hwnd(),
                DWMWA_CLOAKED,
                (&raw mut cloaked).cast(),
                size_of::<u32>() as u32,
            )
        };
        // for tests, as there is no other desktop then
        let pretends = cfg!(debug_assertions) && self.has(w!("BZ_Elsewhere"));
        cloaked == 0 && !pretends
    }

    /// A window that a border can be taken off without being asked for this one. Not a dialog, and
    /// not an app from the Store, which draws its title bar in another way.
    pub fn is_normal(self) -> bool {
        let own = self.app().is_none_or(|app| Some(app) == own_app());
        self.is_app()
            && !self.is_owned()
            && !own
            && self.style() & (WS_THICKFRAME.0 | WS_MINIMIZEBOX.0) != 0
            && self.class() != "ApplicationFrameWindow"
    }

    /// Belongs to another window, as a dialog does.
    pub fn is_owned(self) -> bool {
        unsafe { GetWindow(self.hwnd(), GW_OWNER) }.is_ok_and(|owner| !owner.is_invalid())
    }

    pub fn title(self) -> String {
        let mut title = [0; 200];
        // does not wait for the other app
        let length = unsafe { InternalGetWindowText(self.hwnd(), &mut title) };
        String::from_utf16_lossy(&title[..length as usize])
    }

    /// The file name of its app, such as RuneLite.exe.
    pub fn app(self) -> Option<String> {
        let mut process = 0;
        let thread = unsafe { GetWindowThreadProcessId(self.hwnd(), Some(&mut process)) };
        let mut apps = APPS.lock().unwrap_or_else(PoisonError::into_inner);
        let is_same = |known: &&Named| (known.process, known.thread) == (process, thread);
        if let Some(known) = apps.get(&self).filter(is_same) {
            return Some(known.app.clone());
        }
        let app = app_of(process)?;
        if apps.len() % 64 == 63 {
            apps.retain(|window, _| window.exists());
        }
        let named = Named {
            process,
            thread,
            app: app.clone(),
        };
        apps.insert(self, named);
        Some(app)
    }

    /// The thread of its app that does what this window is asked for.
    pub fn thread(self) -> u32 {
        unsafe { GetWindowThreadProcessId(self.hwnd(), None) }
    }

    pub fn process(self) -> u32 {
        let mut process = 0;
        unsafe { GetWindowThreadProcessId(self.hwnd(), Some(&mut process)) };
        process
    }

    pub fn path(self) -> Option<String> {
        path_of(self.process())
    }

    /// What starts its app: the file, or the name of an app from the Store.
    pub fn starts_with(self) -> Option<String> {
        let path = self.path()?;
        let store = if name_of(&path).eq_ignore_ascii_case(STORE_FRAME) {
            self.store_name()
        } else if path.contains(r"\WindowsApps\") {
            store_name_of(self.process())
        } else {
            None
        };
        Some(store.map_or(path, |name| format!("{STORE}{name}")))
    }

    fn store_name(self) -> Option<String> {
        unsafe {
            let store: IPropertyStore = SHGetPropertyStoreForWindow(self.hwnd()).ok()?;
            let name = store.GetValue(&PKEY_AppUserModel_ID).ok()?.to_string();
            Some(name).filter(|name| !name.is_empty())
        }
    }

    /// The one with a layout, see monitors.
    pub fn monitor(self) -> Option<Monitor> {
        together(&screens()).or_else(|| self.screen())
    }

    pub fn screen(self) -> Option<Monitor> {
        let (x, y) = self.outside().center();
        let center = POINT {
            x: x as i32,
            y: y as i32,
        };
        pretended_at(center).or_else(|| {
            monitor(unsafe { MonitorFromWindow(self.hwnd(), MONITOR_DEFAULTTONEAREST) })
        })
    }

    pub fn is_minimized(self) -> bool {
        unsafe { IsIconic(self.hwnd()) }.as_bool()
    }

    pub fn outside(self) -> Rect {
        let mut area = RECT::default();
        let _ = unsafe { GetWindowRect(self.hwnd(), &mut area) };
        rect(area)
    }

    /// What one sees of the window. Around a normal window there is an invisible border.
    pub fn place(self) -> Rect {
        // fullscreen it has no frame
        if self.keeps_frame() && !self.is_maximized() && self.style() & WS_THICKFRAME.0 != 0 {
            let (outside, [left, top, right, bottom]) = (self.outside(), self.room());
            return Rect::new(
                outside.left + left,
                outside.top + top,
                outside.right - right,
                outside.bottom - bottom,
            );
        }
        if self.is_borderless() && !self.keeps_frame() {
            let (outside, [left, top, right, bottom]) = (self.outside(), self.trim());
            return Rect::new(
                outside.left + left,
                outside.top + top,
                outside.right - right,
                outside.bottom - bottom,
            );
        }
        let mut area = RECT::default();
        let found = unsafe {
            DwmGetWindowAttribute(
                self.hwnd(),
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&raw mut area).cast(),
                size_of::<RECT>() as u32,
            )
        };
        match found {
            Ok(()) if rect(area).width() > 0 => rect(area),
            _ => self.outside(),
        }
    }

    fn trim(self) -> [i32; 4] {
        let trim = unsafe { GetPropW(self.hwnd(), TRIM) }.0 as usize;
        [0, 16, 32, 48].map(|at| (trim >> at & 0xFFFF) as i32)
    }

    /// If something else is cut off now.
    pub fn has_other_trim(self, trim: [i32; 4]) -> bool {
        trim != self.trim()
    }

    /// Cuts off the sides of a window without a border. What is left keeps its place, so the
    /// window itself gets larger.
    pub fn set_trim(self, trim: [i32; 4]) {
        if !self.is_borderless() || self.keeps_frame() || self.is_minimized() || trim == self.trim()
        {
            return;
        }
        let (window, place) = (self.hwnd(), self.place());
        if trim == [0; 4] {
            let _ = unsafe { RemovePropW(window, TRIM) };
            let _ = unsafe { SetWindowRgn(window, None, true) };
        } else {
            let trim = HANDLE(std::ptr::without_provenance_mut(pack(trim, 16)));
            if unsafe { SetPropW(window, TRIM, Some(trim)) }.is_err() {
                return;
            }
        }
        self.move_to(place);
        self.cut();
    }

    /// Windows does not change the part that shows when the size changes.
    pub fn cut(self) {
        let trim @ [left, top, right, bottom] = self.trim();
        if trim == [0; 4] {
            return;
        }
        let now = self.outside();
        unsafe {
            let shows = CreateRectRgn(left, top, now.width() - right, now.height() - bottom);
            // else it belongs to the window
            if SetWindowRgn(self.hwnd(), Some(shows), true) == 0 {
                let _ = DeleteObject(shows.into());
            }
        }
    }

    /// If Windows itself snaps this window when it is dragged to an edge of the screen.
    pub fn docks(self) -> bool {
        self.style() & WS_THICKFRAME.0 != 0 && is_docking()
    }

    pub fn is_maximized(self) -> bool {
        unsafe { IsZoomed(self.hwnd()) }.as_bool()
    }

    pub fn has_sizes(self) -> bool {
        self.is_borderless() || self.style() & WS_THICKFRAME.0 != 0
    }

    /// Also for a minimized window. One in the background stays there.
    pub fn leave_maximized(self) {
        let active = unsafe { GetForegroundWindow() } == self.hwnd();
        let how = if active || self.is_minimized() {
            SW_RESTORE
        } else {
            SW_SHOWNOACTIVATE
        };
        let _ = unsafe { ShowWindow(self.hwnd(), how) };
    }

    /// The same, but it goes straight to the whole area of the screen, and not through its smaller place.
    fn leave_maximized_to(self, screen: &Monitor) {
        let [left, top, right, bottom] = self.room();
        let (area, full) = (screen.area, screen.full);
        // Windows counts this place from the corner of the area without the taskbar
        let (across, down) = (area.left - full.left, area.top - full.top);
        let active = unsafe { GetForegroundWindow() } == self.hwnd();
        let mut how = placement();
        how.showCmd = if active {
            SW_SHOWNORMAL
        } else {
            SW_SHOWNOACTIVATE
        }
        .0 as u32;
        how.rcNormalPosition = RECT {
            left: area.left - left - across,
            top: area.top - top - down,
            right: area.right + right - across,
            bottom: area.bottom + bottom - down,
        };
        let _ = unsafe { SetWindowPlacement(self.hwnd(), &how) };
        if self.is_maximized() {
            self.leave_maximized();
        }
    }

    /// The place that it gets in a zone. A dialog with a fixed size only moves.
    pub fn in_zone(self, zone: Rect) -> Rect {
        if self.has_sizes() {
            return zone;
        }
        let now = self.place();
        let (right, bottom) = (zone.left + now.width(), zone.top + now.height());
        Rect::new(zone.left, zone.top, right, bottom)
    }

    pub fn is_visible(self) -> bool {
        unsafe { IsWindowVisible(self.hwnd()) }.as_bool()
    }

    /// How much of a window of this app the user can see.
    pub fn sight(self) -> Sight {
        let front = Self::active().is_some_and(|active| active.process() == self.process());
        if self.is_minimized() || !self.is_here() {
            return Sight::Hidden;
        }
        if front {
            return Sight::Front;
        }
        let place = self.place();
        let mut above = self.above();
        while let Some(window) = above {
            if window.is_visible()
                && !window.is_minimized()
                && window.hides_others()
                && window.is_here()
                && window.place().covers(place)
            {
                return Sight::Hidden;
            }
            above = window.above();
        }
        Sight::Behind
    }

    /// If what is behind it cannot show through.
    pub fn hides_others(self) -> bool {
        self.ex_style() & WS_EX_LAYERED.0 == 0
    }

    /// The next one up in the order of windows.
    pub fn above(self) -> Option<Self> {
        let above = unsafe { GetWindow(self.hwnd(), GW_HWNDPREV) };
        above.ok().and_then(Self::some)
    }

    pub fn highest(windows: &[Self]) -> Option<Self> {
        let mut highest = *windows.first()?;
        let mut next = highest.above();
        // the order can change while this looks at it
        for _ in 0..5000 {
            let Some(window) = next else {
                break;
            };
            if windows.contains(&window) {
                highest = window;
            }
            next = window.above();
        }
        Some(highest)
    }

    pub fn is_topmost(self) -> bool {
        self.ex_style() & WS_EX_TOPMOST.0 != 0
    }

    /// The smallest width and height that the app allows, of what one sees. None if it does not answer in
    /// this time. Without one, this waits for as long as it takes.
    pub fn least(self, most: Option<Duration>) -> Option<(i32, i32)> {
        let mut info = MINMAXINFO::default();
        let to = LPARAM(&raw mut info as isize);
        let window = self.hwnd();
        let (flags, most) = match most {
            Some(most) => (SMTO_ABORTIFHUNG, most.as_millis() as u32),
            None => (SMTO_NORMAL, i32::MAX as u32),
        };
        // SAFETY: Windows copies this between the processes, as it does for all of its own messages
        unsafe {
            SetLastError(WIN32_ERROR(0));
            let done =
                SendMessageTimeoutW(window, WM_GETMINMAXINFO, WPARAM(0), to, flags, most, None);
            if done.0 == 0 && GetLastError() == ERROR_TIMEOUT {
                return None;
            }
        }
        let (outside, inside) = (self.outside(), self.place());
        Some((
            info.ptMinTrackSize.x - outside.width() + inside.width(),
            info.ptMinTrackSize.y - outside.height() + inside.height(),
        ))
    }

    /// The scaling of the window. Its app can have another smallest size with another one.
    pub fn dpi(self) -> u32 {
        unsafe { GetDpiForWindow(self.hwnd()) }
    }

    /// If its app does something with messages. Waits up to this many milliseconds for it.
    pub fn answers(self, most: u32) -> bool {
        let (none, flags) = (LPARAM(0), SMTO_ABORTIFHUNG);
        let window = self.hwnd();
        unsafe { SendMessageTimeoutW(window, WM_NULL, WPARAM(0), none, flags, most, None) }.0 != 0
    }

    /// If this app changed something about it that has to be undone, which needs its app.
    pub fn is_changed(self) -> bool {
        self.is_borderless() || self.has(MENU) || self.has(ON_TOP)
    }

    /// Where Windows has to put the window, so that what one sees of it fills this place.
    pub fn outer(self, place: Rect) -> (Rect, SET_WINDOW_POS_FLAGS) {
        let (outside, inside) = (self.outside(), self.place());
        let outer = Rect::new(
            place.left + outside.left - inside.left,
            place.top + outside.top - inside.top,
            place.right + outside.right - inside.right,
            place.bottom + outside.bottom - inside.bottom,
        );
        let mut flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
        if (outer.width(), outer.height()) == (outside.width(), outside.height()) {
            // the app does not have to draw anything again
            flags |= SWP_NOSIZE;
        }
        (outer, flags)
    }

    /// Moves the window so that what one sees of it fills this place.
    pub fn move_to(self, place: Rect) -> bool {
        let window = self.hwnd();
        if unsafe { IsHungAppWindow(window) }.as_bool() {
            return false;
        }
        if self.is_maximized() {
            self.leave_maximized();
        }
        let (to, flags) = self.outer(place);
        let (width, height) = (to.width(), to.height());
        let done = unsafe { SetWindowPos(window, None, to.left, to.top, width, height, flags) };
        if !flags.contains(SWP_NOSIZE) {
            self.cut();
        }
        done.is_ok()
    }

    /// Windows shows this only after the frame is said to have changed.
    fn write_style(self, style: u32, ex_style: u32) {
        let window = self.hwnd();
        unsafe {
            SetLastError(WIN32_ERROR(0));
            SetWindowLongPtrW(window, GWL_STYLE, style as isize);
            SetWindowLongPtrW(window, GWL_EXSTYLE, ex_style as isize);
        }
    }

    fn set_style(self, style: u32, ex_style: u32) {
        self.write_style(style, ex_style);
        let flags = SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE;
        let flags = flags | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
        let _ = unsafe { SetWindowPos(self.hwnd(), None, 0, 0, 0, 0, flags) };
        self.draw_again();
    }

    /// Else a busy app leaves the old title bar in the picture of its window for a while.
    fn draw_again(self) {
        let flags = RDW_ERASE | RDW_INVALIDATE | RDW_FRAME | RDW_ALLCHILDREN;
        let _ = unsafe { RedrawWindow(Some(self.hwnd()), None, None, flags) };
    }

    /// Only while it is in a zone. Without a border it has none anyway.
    pub fn set_square(self, on: bool) {
        if !self.is_borderless() {
            self.round(if on {
                DWMWCP_DONOTROUND.0
            } else {
                DWMWCP_DEFAULT.0
            });
        }
    }

    pub fn is_see_through(self) -> bool {
        self.has(SEE_THROUGH)
    }

    /// Lets what is behind it show through, for a drag. How it was is kept with the window, so
    /// that it can also be undone after a crash.
    pub fn set_see_through(self, on: bool) {
        const LAYERED: u32 = WS_EX_LAYERED.0;
        /// from 0 to 255
        const OPACITY: u8 = 150;
        let window = self.hwnd();
        unsafe {
            let known = GetPropW(window, SEE_THROUGH);
            if on != known.is_invalid() || IsHungAppWindow(window).as_bool() {
                return;
            }
            let (mut key, mut opacity, mut flags) = (COLORREF(0), 255u8, LWA_ALPHA);
            let was_layered = self.ex_style() & LAYERED != 0;
            let read = GetLayeredWindowAttributes(
                window,
                Some(&mut key),
                Some(&mut opacity),
                Some(&mut flags),
            );
            if !on {
                let _ = RemovePropW(window, SEE_THROUGH);
                let known = known.0 as usize;
                if known & 2 != 0 {
                    let flags = LAYERED_WINDOW_ATTRIBUTES_FLAGS((known >> 16) as u32);
                    let opacity = (known >> 8) as u8;
                    let _ = SetLayeredWindowAttributes(window, key, opacity, flags);
                } else {
                    SetWindowLongPtrW(window, GWL_EXSTYLE, (self.ex_style() & !LAYERED) as isize);
                    let flags = RDW_ERASE | RDW_INVALIDATE | RDW_FRAME | RDW_ALLCHILDREN;
                    let _ = RedrawWindow(Some(window), None, None, flags);
                }
                return;
            }
            if was_layered && read.is_err() {
                // it draws its own opacity
                return;
            }
            let known = if was_layered {
                3 | usize::from(opacity) << 8 | (flags.0 as usize) << 16
            } else {
                1
            };
            let known = HANDLE(std::ptr::without_provenance_mut(known));
            if SetPropW(window, SEE_THROUGH, Some(known)).is_err() {
                return;
            }
            if !was_layered {
                SetWindowLongPtrW(window, GWL_EXSTYLE, (self.ex_style() | LAYERED) as isize);
            }
            let _ = SetLayeredWindowAttributes(window, key, OPACITY, flags | LWA_ALPHA);
        }
    }

    fn round(self, corners: i32) {
        let _ = unsafe {
            DwmSetWindowAttribute(
                self.hwnd(),
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&raw const corners).cast(),
                size_of::<i32>() as u32,
            )
        };
    }

    /// How far the invisible border of a normal window goes: left, top, right and bottom. It is
    /// measured once, because Windows is a moment late with it after a change.
    fn room(self) -> [i32; 4] {
        let window = self.hwnd();
        let dpi = unsafe { GetDpiForWindow(window) };
        let known = unsafe { GetPropW(window, ROOM) }.0 as usize;
        if known & STORED != 0 && known >> 33 == dpi as usize {
            return [0, 8, 16, 24].map(|at| (known >> at & 0xFF) as i32);
        }
        let mut room = [0; 4];
        if self.is_borderless() || self.is_maximized() {
            if self.style() & WS_THICKFRAME.0 != 0 || self.is_borderless() {
                let size = |part| unsafe { GetSystemMetricsForDpi(part, dpi) };
                // a line of the border can be seen
                let side = size(SM_CXSIZEFRAME) + size(SM_CXPADDEDBORDER) - 1;
                room = [side, 0, side, side];
            }
            return room;
        }
        let (outside, place) = (self.outside(), self.place());
        let found = [
            place.left - outside.left,
            place.top - outside.top,
            outside.right - place.right,
            outside.bottom - place.bottom,
        ];
        if found.iter().all(|side| (0..100).contains(side)) {
            room = found;
        }
        let known = pack(room, 8) | STORED | (dpi as usize) << 33;
        let known = HANDLE(std::ptr::without_provenance_mut(known));
        let _ = unsafe { SetPropW(window, ROOM, Some(known)) };
        room
    }

    /// How far the content is from the sides of the window: left, top, right and bottom.
    fn sides(self) -> Option<[i32; 4]> {
        let (mut inside, mut corner) = (RECT::default(), POINT::default());
        unsafe {
            GetClientRect(self.hwnd(), &mut inside).ok()?;
            ClientToScreen(self.hwnd(), &mut corner).ok().ok()?;
        }
        let outside = self.outside();
        let (left, top) = (corner.x - outside.left, corner.y - outside.top);
        let right = outside.width() - left - inside.right;
        let bottom = outside.height() - top - inside.bottom;
        Some([left, top, right, bottom])
    }

    /// If the app draws a title bar of its own, in the place of the one of Windows.
    fn draws_title(self) -> bool {
        let title = unsafe { GetSystemMetricsForDpi(SM_CYCAPTION, self.dpi()) };
        self.has_caption() && self.sides().is_some_and(|sides| sides[1] < title)
    }

    /// The same, with room around it for the frame of Windows, which can stay after the frame is gone.
    pub fn has_own_title(self) -> bool {
        self.draws_title() && self.sides().is_some_and(|sides| sides[0] > 0)
    }

    /// If its app is made with Chromium, such as browsers and apps with Electron. These always leave that room.
    pub fn is_chromium(self) -> bool {
        self.class().starts_with("Chrome_WidgetWin_")
    }

    /// Takes the marks of a kept frame off a window that shows the title bar of Windows by now, so that it
    /// loses its border as others do. Gives if it did.
    pub fn stop_keeping(self) -> bool {
        if !self.keeps_frame()
            || !self.has_caption()
            || self.is_maximized()
            || self.is_minimized()
            || self.draws_title()
        {
            return false;
        }
        let _ = unsafe { RemovePropW(self.hwnd(), FRAME) };
        self.set_black_outline(false);
        self.keep_borderless();
        true
    }

    /// The place that it keeps without its border, as remove_border gives it. This does not wait for its app.
    pub fn place_without_border(self) -> Option<Rect> {
        if self.is_minimized() {
            return None;
        }
        if self.is_maximized() {
            return Some(self.screen()?.area);
        }
        let (outside, [left, top, right, bottom]) = (self.outside(), self.room());
        Some(Rect::new(
            outside.left + left,
            outside.top + top,
            outside.right - right,
            outside.bottom - bottom,
        ))
    }

    /// Gives the place that it keeps. A maximized window still takes the whole screen. Fails for
    /// an app that runs as administrator, unless this one does too. One that keeps its frame is only marked.
    /// For any other, Windows shows it after show_borderless.
    pub fn remove_border(self, keeps_frame: bool, black_outline: bool) -> Option<Rect> {
        let window = self.hwnd();
        if unsafe { IsHungAppWindow(window) }.as_bool() {
            return None;
        }
        if self.is_minimized() {
            self.leave_maximized();
        }
        let (mut normal, mut place) = (None, self.outside());
        if self.is_maximized() {
            let mut before = placement();
            if unsafe { GetWindowPlacement(window, &mut before) }.is_ok() {
                normal = Some(rect(before.rcNormalPosition));
            }
            if let Some(screen) = self.screen() {
                place = screen.area;
                self.leave_maximized_to(&screen);
            } else {
                self.leave_maximized();
            }
        } else {
            let [left, top, right, bottom] = self.room();
            place = Rect::new(
                place.left + left,
                place.top + top,
                place.right - right,
                place.bottom - bottom,
            );
        }
        let (style, ex_style) = (self.style(), self.ex_style());
        let store = |name, value: usize| {
            let value = HANDLE(std::ptr::without_provenance_mut(value));
            unsafe { SetPropW(window, name, Some(value)) }
        };
        let marked = store(EX_STYLE, ex_style as usize | STORED)
            .and_then(|()| match normal {
                Some(normal) => {
                    let sides = [normal.left, normal.top, normal.right, normal.bottom];
                    store(NORMAL, pack(sides, 16))
                }
                None => Ok(()),
            })
            .and_then(|()| store(STYLE, style as usize | STORED));
        if marked.is_err() {
            self.unmark();
            return None;
        }
        if keeps_frame {
            self.mark_frame(black_outline);
            if normal.is_some() {
                self.move_to(place);
            }
        } else {
            self.write_style(style & !BORDER, ex_style & !EX_BORDER);
            // Java can have put a part of it back already, which show_borderless takes off again
            if self.has_caption() {
                self.write_style(style, ex_style);
                self.unmark();
                return None;
            }
        }
        self.round(DWMWCP_DONOTROUND.0);
        Some(place)
    }

    /// The second half of remove_border: Windows takes the border away and moves the window in one step. This
    /// waits for the app.
    pub fn show_borderless(self, place: Rect, black_outline: bool) {
        let window = self.hwnd();
        let flags = SWP_FRAMECHANGED | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
        let (width, height) = (place.width(), place.height());
        unsafe {
            let _ = SetWindowPos(window, None, place.left, place.top, width, height, flags);
        }
        self.draw_again();
        if self.own_frame() {
            self.give_frame_back(black_outline);
            self.move_to(place);
        }
        self.keep_borderless();
    }

    /// It is one of the windows that never showed a title bar or a frame of Windows, but still have it.
    pub fn keeps_frame(self) -> bool {
        self.has(FRAME)
    }

    /// If the app leaves room for a frame around its content after that is gone. Windows fills it with grey
    /// then. Apps made with Chromium do this, such as browsers.
    fn own_frame(self) -> bool {
        let window = self.hwnd();
        let bars = WS_HSCROLL.0 | WS_VSCROLL.0;
        if !self.is_borderless()
            || self.keeps_frame()
            || self.is_minimized()
            || self.style() & (BORDER | bars) != 0
            || !unsafe { GetMenu(window) }.is_invalid()
        {
            return false;
        }
        self.sides().is_some_and(zones::is_frame)
    }

    /// With the frame of Windows, that room cannot be seen, and the content goes to the edges.
    fn give_frame_back(self, black_outline: bool) {
        let known = |name| unsafe { GetPropW(self.hwnd(), name) }.0 as usize as u32;
        let (style, ex_style) = (known(STYLE), known(EX_STYLE));
        if self.mark_frame(black_outline) {
            self.set_style(
                self.style() | style & BORDER,
                self.ex_style() | ex_style & EX_BORDER,
            );
        }
    }

    fn mark_frame(self, black_outline: bool) -> bool {
        let mark = HANDLE(std::ptr::without_provenance_mut(1));
        let done = unsafe { SetPropW(self.hwnd(), FRAME, Some(mark)) }.is_ok();
        if done && black_outline {
            // before Windows draws it
            self.set_black_outline(true);
        }
        done
    }

    /// If check_own_frame has something to do. This does not wait for its app.
    pub fn needs_frame(self) -> bool {
        self.own_frame() && !self.is_maximized()
    }

    /// An app can leave that room later. Gives if it did.
    pub fn check_own_frame(self, black_outline: bool) -> bool {
        if !self.own_frame()
            || self.is_maximized()
            || unsafe { IsHungAppWindow(self.hwnd()) }.as_bool()
        {
            return false;
        }
        let place = self.place();
        self.set_trim([0; 4]);
        self.give_frame_back(black_outline);
        self.move_to(place);
        true
    }

    fn unmark(self) {
        for name in [EX_STYLE, NORMAL, STYLE, FRAME] {
            let _ = unsafe { RemovePropW(self.hwnd(), name) };
        }
    }

    /// Some apps put their border back themselves. Gives if this one did, and it is gone again.
    pub fn keep_borderless(self) -> bool {
        let was_back = self.has_frame() && !unsafe { IsHungAppWindow(self.hwnd()) }.as_bool();
        if was_back {
            // the app can have added what the window did not have before, such as the frame to resize it
            let known = unsafe { GetPropW(self.hwnd(), STYLE) }.0 as usize;
            let known = known | (self.style() & BORDER) as usize;
            let known = HANDLE(std::ptr::without_provenance_mut(known));
            let _ = unsafe { SetPropW(self.hwnd(), STYLE, Some(known)) };
            self.set_style(self.style() & !BORDER, self.ex_style() & !EX_BORDER);
        }
        was_back
    }

    /// If the app put its border back, or a part of it. Java does that when a window can be resized
    /// from now on.
    pub fn has_frame(self) -> bool {
        self.is_borderless() && !self.keeps_frame() && self.style() & BORDER != 0
    }

    /// Asks Windows to draw the title bar and the frame in black, or in its own colours again. Before
    /// Windows 11 there is no such choice. Gives if Windows did it.
    pub fn set_black(self, on: bool) -> bool {
        let window = self.hwnd();
        let set = |part, value| self.set_look(part, value);
        // the buttons are light in the dark mode, which an app can also have by itself
        let mut dark = 0u32;
        if on {
            let size = size_of::<u32>() as u32;
            let part = DWMWA_USE_IMMERSIVE_DARK_MODE;
            let _ = unsafe { DwmGetWindowAttribute(window, part, (&raw mut dark).cast(), size) };
            let mark = HANDLE(std::ptr::without_provenance_mut(1 + usize::from(dark != 0)));
            let _ = unsafe { SetPropW(window, BLACK, Some(mark)) };
        } else if let Ok(mark) = unsafe { RemovePropW(window, BLACK) } {
            dark = u32::from(mark.0 as usize > 1);
        }
        let (back, text) = if on {
            (0, 0x00FF_FFFF)
        } else {
            (DWMWA_COLOR_DEFAULT, DWMWA_COLOR_DEFAULT)
        };
        let _ = set(DWMWA_USE_IMMERSIVE_DARK_MODE, u32::from(on) | dark);
        let _ = set(DWMWA_TEXT_COLOR, text);
        let _ = set(DWMWA_BORDER_COLOR, back);
        set(DWMWA_CAPTION_COLOR, back).is_ok()
    }

    pub fn is_black(self) -> bool {
        self.has(BLACK)
    }

    /// The thin line that Windows 11 draws around a window with a frame, also if the rest of the frame
    /// cannot be seen. In black, or in the colour of Windows again.
    pub fn set_black_outline(self, on: bool) {
        let _one = OUTLINES.lock();
        let was = self.has_black_outline();
        let color = if on {
            let mark = HANDLE(std::ptr::without_provenance_mut(1));
            let _ = unsafe { SetPropW(self.hwnd(), OUTLINE, Some(mark)) };
            BLACK_LINE
        } else {
            let _ = unsafe { RemovePropW(self.hwnd(), OUTLINE) };
            DWMWA_COLOR_DEFAULT
        };
        let done = self.set_look(DWMWA_BORDER_COLOR, color).is_ok();
        if on != was {
            let how = if on { "black" } else { "normal" };
            crate::log(&format!("{:x}: {how} outline: {done}", self.0));
        }
        if on && !was {
            outline::soon(self);
        }
    }

    /// Asks for it again, if it should be black. Gives if it should, and Windows can do it.
    pub fn keep_black_outline(self) -> bool {
        let _one = OUTLINES.lock();
        self.has_black_outline() && self.set_look(DWMWA_BORDER_COLOR, BLACK_LINE).is_ok()
    }

    pub fn has_black_outline(self) -> bool {
        self.has(OUTLINE)
    }

    fn set_look(self, part: DWMWINDOWATTRIBUTE, value: u32) -> windows::core::Result<()> {
        let size = size_of::<u32>() as u32;
        unsafe { DwmSetWindowAttribute(self.hwnd(), part, (&raw const value).cast(), size) }
    }

    /// Gives where Windows puts the window with its invisible border. That is known from before,
    /// as Windows itself is a moment late with it. None for a window that is maximized again, which is
    /// one that still has that size, or that is said to have been maximized.
    pub fn restore_border(self, was_maximized: bool) -> Option<Rect> {
        let window = self.hwnd();
        let (place, room) = (self.place(), self.room());
        if self.trim() != [0; 4] {
            unsafe {
                let _ = RemovePropW(window, TRIM);
                let _ = SetWindowRgn(window, None, true);
            }
        }
        let take = |name| {
            let value = unsafe { RemovePropW(window, name) };
            value
                .ok()
                .map(|value| value.0 as usize)
                .filter(|value| *value != 0)
        };
        let (ex_style, style) = (take(EX_STYLE), take(STYLE));
        let normal = take(NORMAL);
        let _ = take(FRAME);
        if self.has_black_outline() {
            self.set_black_outline(false);
        }
        // only the border, the rest can have changed since
        self.set_style(
            self.style() & !BORDER | style.unwrap_or(0) as u32 & BORDER,
            self.ex_style() & !EX_BORDER | ex_style.unwrap_or(0) as u32 & EX_BORDER,
        );
        self.round(DWMWCP_DEFAULT.0);
        if self.is_minimized() {
            return None;
        }
        if let Some(normal) = normal
            && (was_maximized || self.screen().is_some_and(|screen| screen.area == place))
            // else Windows goes to its desktop
            && self.is_here()
        {
            let part = |number: usize| i32::from((normal >> (16 * number)) as i16);
            self.maximize(Rect::new(part(0), part(1), part(2), part(3)));
            return None;
        }
        let [left, top, right, bottom] = room;
        let outside = Rect::new(
            place.left - left,
            place.top - top,
            place.right + right,
            place.bottom + bottom,
        );
        self.move_outside(outside);
        Some(outside)
    }

    pub fn move_outside(self, place: Rect) {
        let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
        let (width, height) = (place.width(), place.height());
        let window = self.hwnd();
        unsafe {
            if !IsHungAppWindow(window).as_bool() {
                let _ = SetWindowPos(window, None, place.left, place.top, width, height, flags);
            }
        }
    }

    /// To the same place on another monitor. A maximized window is maximized there.
    pub fn move_between(self, from: &Monitor, to: &Monitor, keeps_size: bool) {
        let keeps_size = keeps_size || !self.has_sizes();
        if !self.is_maximized() {
            self.move_to(zones::between(self.place(), from.area, to.area, keeps_size));
            return;
        }
        let mut before = placement();
        let _ = unsafe { GetWindowPlacement(self.hwnd(), &mut before) };
        let normal = zones::between(
            rect(before.rcNormalPosition),
            from.area,
            to.area,
            keeps_size,
        );
        self.leave_maximized();
        self.move_outside(normal);
        self.maximize(normal);
    }

    /// A window in the background stays behind the others.
    fn maximize(self, normal: Rect) {
        let active = Self::active();
        // hidden windows can belong to this one, and move with it
        let mut above = self.above();
        while let Some(hidden) = above.filter(|above| !above.is_visible()) {
            above = hidden.above();
        }
        let mut how = placement();
        how.showCmd = SW_SHOWMAXIMIZED.0 as u32;
        how.rcNormalPosition = RECT {
            left: normal.left,
            top: normal.top,
            right: normal.right,
            bottom: normal.bottom,
        };
        let _ = unsafe { SetWindowPlacement(self.hwnd(), &how) };
        if !self.is_maximized() {
            self.move_outside(normal);
            let _ = unsafe { ShowWindow(self.hwnd(), SW_SHOWMAXIMIZED) };
        }
        if let Some(active) = active.filter(|active| *active != self) {
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            let above = above.filter(|above| !above.is_topmost());
            let above = above.map_or(HWND_TOP, Self::hwnd);
            let _ = unsafe { SetWindowPos(self.hwnd(), Some(above), 0, 0, 0, 0, flags) };
            if Self::active() != Some(active) {
                active.activate();
            }
        }
    }

    /// If it was maximized when its border went.
    pub fn was_maximized(self) -> bool {
        self.has(NORMAL)
    }

    fn has(self, mark: PCWSTR) -> bool {
        !unsafe { GetPropW(self.hwnd(), mark) }.is_invalid()
    }

    /// What an older version left, which can only be taken once.
    pub fn take_kept(self) -> Option<Kept> {
        let take = |name| unsafe { RemovePropW(self.hwnd(), name) }.map_or(0, |it| it.0 as usize);
        let (marks, zones, size) = (take(KEPT), take(ZONES), take(SIZE));
        let has = |at: usize| marks >> at & 1 != 0;
        has(0).then(|| Kept {
            met: has(1),
            by_all: has(2),
            excluded: has(3),
            refused: has(4),
            zones: (0..64).filter(|zone| zones >> zone & 1 != 0).collect(),
            size: (size != 0).then_some(((size & 0xFFFF) as i32, (size >> 16 & 0xFFFF) as i32)),
        })
    }

    /// If set_menu has something to do.
    pub fn has_other_menu(self, on: bool) -> bool {
        if on {
            self.has(MENU)
        } else {
            !unsafe { GetMenu(self.hwnd()) }.is_invalid()
        }
    }

    /// Takes the menu bar off, or puts it back. Does nothing if that was done already.
    pub fn set_menu(self, on: bool) {
        let window = self.hwnd();
        unsafe {
            if on && self.has(MENU) {
                let menu = HMENU(GetPropW(window, MENU).0);
                let _ = RemovePropW(window, MENU);
                // fails if the app has thrown the menu away, which is fine
                let _ = SetMenu(window, Some(menu));
            } else if !on {
                let menu = GetMenu(window);
                // the mark goes first, else the menu could be lost
                if !menu.is_invalid() && SetPropW(window, MENU, Some(HANDLE(menu.0))).is_ok() {
                    let _ = SetMenu(window, None);
                }
            }
        }
    }

    /// Keeps the window on top of the others. An app that does this itself is left alone.
    pub fn set_on_top(self, on: bool) {
        if on == self.has(ON_TOP) || on && self.is_topmost() {
            return;
        }
        let window = self.hwnd();
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        unsafe {
            if on {
                let _ = SetPropW(
                    window,
                    ON_TOP,
                    Some(HANDLE(std::ptr::without_provenance_mut(1))),
                );
                let _ = SetWindowPos(window, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
            } else {
                let _ = RemovePropW(window, ON_TOP);
                let _ = SetWindowPos(window, Some(HWND_NOTOPMOST), 0, 0, 0, 0, flags);
            }
        }
    }

    /// For the user, who can also change what the app itself wanted.
    pub fn toggle_on_top(self) {
        if !self.is_topmost() {
            self.set_on_top(true);
        } else if self.has(ON_TOP) {
            self.set_on_top(false);
        } else {
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            let after = Some(HWND_NOTOPMOST);
            let _ = unsafe { SetWindowPos(self.hwnd(), after, 0, 0, 0, 0, flags) };
        }
    }

    /// Shows it again if it is minimised. Waits for its app.
    pub fn unminimise(self) {
        if self.is_minimized() {
            let _ = unsafe { ShowWindow(self.hwnd(), SW_RESTORE) };
        }
    }

    pub fn bring_back(self) {
        self.unminimise();
        self.activate();
    }

    /// From being minimised, without making it the active window.
    pub fn show_again(self) {
        let _ = unsafe { ShowWindow(self.hwnd(), SW_SHOWNOACTIVATE) };
    }

    /// Right behind that window, in front of what was there. One that stays on top is there already, and
    /// behind another one that does, this one would stay on top too.
    pub fn show_behind(self, other: Self) {
        if self.is_topmost() {
            return;
        }
        let after = if other.is_topmost() {
            HWND_TOP
        } else {
            other.hwnd()
        };
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        let _ = unsafe { SetWindowPos(self.hwnd(), Some(after), 0, 0, 0, 0, flags) };
    }

    /// In front of all other windows but the active one.
    pub fn show_behind_active(self) {
        let active = Self::active().filter(|active| *active != self);
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        let _ = unsafe { SetWindowPos(self.hwnd(), active.map(Self::hwnd), 0, 0, 0, 0, flags) };
    }

    pub fn activate(self) {
        // windows only lets the app change the active window that had the last input
        let input = INPUT::default();
        unsafe {
            SendInput(&[input], size_of::<INPUT>() as i32);
            let _ = SetForegroundWindow(self.hwnd());
        }
    }
}

/// A picture with its size, as red, green, blue and opacity.
pub struct Picture {
    pub size: usize,
    pub pixels: Vec<u8>,
}

/// The icon of an app.
pub fn icon(path: &str) -> Option<Picture> {
    let mut found = SHFILEINFOW::default();
    unsafe {
        let size = size_of::<SHFILEINFOW>() as u32;
        let flags = SHGFI_ICON | SHGFI_LARGEICON;
        let path = HSTRING::from(path);
        SHGetFileInfoW(
            &path,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut found),
            size,
            flags,
        );
        let mut parts = ICONINFO::default();
        let known = GetIconInfo(found.hIcon, &mut parts);
        let _ = DestroyIcon(found.hIcon);
        known.ok()?;
        let picture = pixels(parts.hbmColor);
        let _ = DeleteObject(parts.hbmColor.into());
        let _ = DeleteObject(parts.hbmMask.into());
        picture
    }
}

fn pixels(bitmap: HBITMAP) -> Option<Picture> {
    let mut about = BITMAP::default();
    let to = Some((&raw mut about).cast());
    unsafe { GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, to) };
    let size = usize::try_from(about.bmWidth)
        .ok()
        .filter(|size| *size > 0)?;
    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = about.bmWidth;
    // from the top down
    info.bmiHeader.biHeight = -about.bmWidth;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    let mut pixels = vec![0; size * size * 4];
    let lines = unsafe {
        let screen = GetDC(None);
        let to = Some(pixels.as_mut_ptr().cast());
        let lines = GetDIBits(
            screen,
            bitmap,
            0,
            size as u32,
            to,
            &mut info,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, screen);
        lines
    };
    // icons from before Windows XP have no opacity
    let solid = pixels.chunks(4).all(|pixel| pixel[3] == 0);
    for pixel in pixels.chunks_mut(4) {
        pixel.swap(0, 2);
        if solid {
            pixel[3] = 255;
        }
    }
    (lines > 0).then_some(Picture { size, pixels })
}
