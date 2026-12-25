//! The virtual desktops of Windows. It only tells other apps about them in the registry.

use std::thread;

use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_NOTIFY, REG_NOTIFY_CHANGE_LAST_SET, RRF_RT_REG_BINARY,
    RegGetValueW, RegNotifyChangeKeyValue, RegOpenKeyExW,
};
use windows::core::{PCWSTR, w};

const KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops");
/// the size of an id
const ID: usize = 16;

fn read(name: PCWSTR) -> Vec<u8> {
    let mut value = vec![0u8; ID * 64];
    let mut size = value.len() as u32;
    let to = Some(value.as_mut_ptr().cast());
    let kind = RRF_RT_REG_BINARY;
    let size_to = Some(&raw mut size);
    let done = unsafe { RegGetValueW(HKEY_CURRENT_USER, KEY, name, kind, None, to, size_to) };
    value.truncate(if done.is_ok() { size as usize } else { 0 });
    value
}

fn name(id: &[u8]) -> String {
    id.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The desktop that shows now. Empty when Windows does not tell, such as before the first change.
pub fn now() -> String {
    let id = read(w!("CurrentVirtualDesktop"));
    if id.len() == ID {
        name(&id)
    } else {
        String::new()
    }
}

pub fn all() -> Vec<String> {
    let ids = read(w!("VirtualDesktopIDs"));
    ids.as_chunks::<ID>().0.iter().map(|id| name(id)).collect()
}

/// Calls this after each change of the desktop.
pub fn watch(changed: impl Fn() + Send + 'static) {
    thread::spawn(move || unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, KEY, None, KEY_NOTIFY, &mut key).is_err() {
            return;
        }
        let what = REG_NOTIFY_CHANGE_LAST_SET;
        while RegNotifyChangeKeyValue(key, false, what, None, false).is_ok() {
            changed();
        }
    });
}
