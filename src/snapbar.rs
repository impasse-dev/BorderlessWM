//! What the user has chosen in Windows for its panel with layouts, the taskbar and shadows.

use std::process::Command;
use std::thread;

use windows::Win32::Foundation::LPARAM;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::Shell::{
    ABM_GETSTATE, ABM_SETSTATE, ABS_ALWAYSONTOP, ABS_AUTOHIDE, APPBARDATA, SHAppBarMessage,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, SPI_GETDROPSHADOW, SPI_SETDROPSHADOW, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE,
    SystemParametersInfoW,
};
use windows::core::w;

use crate::window;

/// It is on until someone turns it off.
pub fn is_on() -> bool {
    let mut on = 1u32;
    let mut size = size_of::<u32>() as u32;
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced");
    let name = w!("EnableSnapBar");
    let to = Some((&raw mut on).cast());
    let kind = RRF_RT_REG_DWORD;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            name,
            kind,
            None,
            to,
            Some(&mut size),
        )
    };
    result.is_err() || on != 0
}

/// Only the user changes it.
pub fn open_settings() {
    let _ = Command::new("explorer")
        .arg("ms-settings:multitasking")
        .spawn();
}

/// Without this, windows leave the space of the taskbar free, also when it is hidden.
pub fn taskbar_hides() -> bool {
    let mut about = APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        ..Default::default()
    };
    let state = unsafe { SHAppBarMessage(ABM_GETSTATE, &mut about) };
    state as u32 & ABS_AUTOHIDE != 0
}

/// Only for the switch, because this is the user's setting of Windows.
pub fn hide_taskbar(on: bool) {
    let Ok(taskbar) = (unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }) else {
        return;
    };
    let state = if on { ABS_AUTOHIDE } else { ABS_ALWAYSONTOP };
    let mut wanted = APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: taskbar,
        lParam: LPARAM(state as isize),
        ..Default::default()
    };
    unsafe { SHAppBarMessage(ABM_SETSTATE, &mut wanted) };
}

/// "Show shadows under windows", in the visual effects of Windows.
pub fn has_shadows() -> bool {
    window::is_on(SPI_GETDROPSHADOW)
}

/// Only for the switch, and saved, as when the user changes it in Windows.
pub fn set_shadows(on: bool) {
    // all apps are told about it, and one that hangs must not hold up the window of this one
    thread::spawn(move || {
        let value = std::ptr::without_provenance_mut(usize::from(on));
        let how = SPIF_UPDATEINIFILE | SPIF_SENDCHANGE;
        let _ = unsafe { SystemParametersInfoW(SPI_SETDROPSHADOW, 0, Some(value), how) };
    });
}
