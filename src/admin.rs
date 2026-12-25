//! Running as administrator. Windows itself asks for it, every time.

use std::env;

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, w};

pub fn is_on() -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut found = TOKEN_ELEVATION::default();
        let mut size = size_of::<TOKEN_ELEVATION>() as u32;
        let to = Some((&raw mut found).cast());
        let read = GetTokenInformation(token, TokenElevation, to, size, &mut size);
        let _ = CloseHandle(token);
        read.is_ok() && found.TokenIsElevated != 0
    }
}

/// Starts the app again with these words. Gives false if the user said no.
pub fn start(owner: Option<HWND>, words: &str) -> bool {
    let app = HSTRING::from(env::current_exe().unwrap_or_default().as_os_str());
    let words = HSTRING::from(words);
    let done = unsafe { ShellExecuteW(owner, w!("runas"), &app, &words, None, SW_SHOWNORMAL) };
    // more than 32 is good, for reasons from 16-bit Windows
    done.0 as usize > 32
}
