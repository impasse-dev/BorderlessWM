//! "Start with Windows", for this user only.

use std::env;
use std::path::Path;

use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows::core::{PCWSTR, w};

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
/// the app's first name, because Windows keeps by this name if it is off
const NAME: PCWSTR = w!("BorderlessZones");

fn command() -> Vec<u16> {
    let app = env::current_exe().unwrap_or_default();
    format!("\"{}\" --tray\0", app.display())
        .encode_utf16()
        .collect()
}

/// Only when it starts this copy of the app.
pub fn is_on() -> bool {
    value().is_some_and(|value| value.starts_with(&command()))
}

/// The file of the app can have another name than when this was turned on.
pub fn mend() {
    let Some(old) = value() else {
        return;
    };
    let old = String::from_utf16_lossy(&old);
    let old = Path::new(
        old.trim_start_matches('"')
            .split('"')
            .next()
            .unwrap_or_default(),
    );
    let app = env::current_exe().unwrap_or_default();
    if old != app && old.parent() == app.parent() {
        set(true);
    }
}

fn value() -> Option<Vec<u16>> {
    let mut value = vec![0u16; 1024];
    let mut size = size_of_val(&value[..]) as u32;
    let found = unsafe {
        let value = Some(value.as_mut_ptr().cast());
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            NAME,
            RRF_RT_REG_SZ,
            None,
            value,
            Some(&mut size),
        )
    };
    found.is_ok().then_some(value)
}

pub fn set(on: bool) -> bool {
    let command = command();
    let size = size_of_val(&command[..]) as u32;
    let done = unsafe {
        if on {
            let command = Some(command.as_ptr().cast());
            RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ.0, command, size)
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME)
        }
    };
    done.is_ok()
}
