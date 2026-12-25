//! The icon next to the clock.

use windows::Win32::Foundation::HWND;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::PCWSTR;

use crate::theme;

pub const TRAY: u32 = WM_APP + 20;

fn icon(main: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: main,
        uID: 1,
        ..Default::default()
    }
}

fn write(to: &mut [u16], text: &str) {
    let last = to.len() - 1;
    for (to, from) in to[..last].iter_mut().zip(text.encode_utf16()) {
        *to = from;
    }
}

/// White on a dark taskbar, and black on a light one.
fn image() -> HICON {
    let number = if theme::is_taskbar_light() { 3 } else { 2 };
    unsafe {
        let size = GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem());
        let instance = GetModuleHandleW(None).unwrap_or_default();
        let name = PCWSTR(std::ptr::without_provenance(number));
        let flags = LR_SHARED;
        LoadImageW(Some(instance.into()), name, IMAGE_ICON, size, size, flags)
            .map(|image| HICON(image.0))
            .unwrap_or_default()
    }
}

pub fn add(main: HWND) {
    let mut data = icon(main);
    data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    data.uCallbackMessage = TRAY;
    data.hIcon = image();
    write(&mut data.szTip, "BorderlessWM");
    let _ = unsafe { Shell_NotifyIconW(NIM_ADD, &data) };
}

/// After a change of the light or dark mode.
pub fn refresh(main: HWND) {
    let mut data = icon(main);
    data.uFlags = NIF_ICON;
    data.hIcon = image();
    let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
}

pub fn remove(main: HWND) {
    let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &icon(main)) };
}

pub fn say(main: HWND, title: &str, text: &str) {
    let mut data = icon(main);
    data.uFlags = NIF_INFO;
    data.dwInfoFlags = NIIF_INFO;
    write(&mut data.szInfoTitle, title);
    write(&mut data.szInfo, text);
    let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
}
