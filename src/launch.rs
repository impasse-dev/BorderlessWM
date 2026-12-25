//! Starts apps in the way that the user would: from the Start menu if they are there, and without
//! administrator rights.

use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::thread;

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, HWND, RPC_E_CHANGED_MODE};
use windows::Win32::System::Com::{
    CLSCTX_ALL, CLSCTX_INPROC_SERVER, CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED,
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IDispatch, IPersistFile,
    IServiceProvider, STGM_READ,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    CSIDL_DESKTOP, FOLDERID_CommonPrograms, FOLDERID_Programs, FOS_FILEMUSTEXIST,
    FOS_FORCEFILESYSTEM, FOS_NODEREFERENCELINKS, FileOpenDialog, IFileOpenDialog, IShellBrowser,
    IShellDispatch2, IShellFolderViewDual, IShellLinkW, IShellWindows, KF_FLAG_DEFAULT,
    SHGetKnownFolderPath, SID_STopLevelBrowser, SIGDN_FILESYSPATH, SVGIO_BACKGROUND, SWC_DESKTOP,
    SWFO_NEEDDISPATCH, ShellExecuteW, ShellLink, ShellWindows,
};
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow, SW_SHOWNORMAL};
use windows::core::{BSTR, GUID, HSTRING, Interface, PCWSTR, Result, w};

use crate::shortcut::{Link, STORE, ToOpen, folder_of, name_of, pick};
use crate::{admin, log};

/// Without waiting for it, as a slow disk would hold up the keys.
pub fn start(wanted: ToOpen, failed: impl FnOnce() + Send + 'static) {
    // the app may be in front of others then, also if Windows starts it for this one
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    thread::spawn(move || {
        let done = with_com(|| {
            let is_known = !wanted.chosen.is_empty() || wanted.known.starts_with(STORE);
            let links = if is_known { Vec::new() } else { links() };
            let file = pick(&wanted, &links, |path| Path::new(path).is_file());
            // the desktop would not say so
            let is_gone = folder_of(&file).is_some() && !Path::new(&file).exists();
            let done = if is_gone {
                Err(ERROR_FILE_NOT_FOUND.into())
            } else if admin::is_on() {
                open_as_user(&file)
            } else {
                open(&file)
            };
            log(&format!("opens {}: {done:?}", name_of(&file)));
            done.is_ok()
        });
        if !done {
            failed();
        }
    });
}

fn with_com<T>(run: impl FnOnce() -> T) -> T {
    let ready = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let result = run();
    if ready != RPC_E_CHANGED_MODE {
        unsafe { CoUninitialize() };
    }
    result
}

/// In the browser of the user.
pub fn browse(address: String) {
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    thread::spawn(move || {
        let done = with_com(|| {
            if admin::is_on() {
                open_as_user(&address)
            } else {
                open(&address)
            }
        });
        if let Err(error) = done {
            log(&format!("browser: {error}"));
        }
    });
}

fn open(file: &str) -> Result<()> {
    let name = HSTRING::from(file);
    let done = unsafe {
        let folder = HSTRING::from(folder_of(file).unwrap_or_default());
        ShellExecuteW(None, w!("open"), &name, None, &folder, SW_SHOWNORMAL)
    };
    // more than 32 is good, for reasons from 16-bit Windows
    if done.0 as usize > 32 {
        Ok(())
    } else {
        Err(windows::core::Error::from_thread())
    }
}

/// Everything that an administrator starts has the same rights. The desktop does not have them, and
/// so it can start the app.
fn open_as_user(file: &str) -> Result<()> {
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
        let (desktop, none) = (VARIANT::from(CSIDL_DESKTOP as i32), VARIANT::default());
        let (kind, how) = (SWC_DESKTOP, SWFO_NEEDDISPATCH);
        let mut window = 0;
        let desktop = windows.FindWindowSW(&desktop, &none, kind, &mut window, how)?;
        let services: IServiceProvider = desktop.cast()?;
        let browser: IShellBrowser = services.QueryService(&SID_STopLevelBrowser)?;
        let view = browser.QueryActiveShellView()?;
        let view: IDispatch = view.GetItemObject(SVGIO_BACKGROUND)?;
        let view: IShellFolderViewDual = view.cast()?;
        let shell: IShellDispatch2 = view.Application()?.cast()?;
        let folder = VARIANT::from(BSTR::from(folder_of(file).unwrap_or_default()));
        let (verb, show) = (VARIANT::from("open"), VARIANT::from(SW_SHOWNORMAL.0));
        shell.ShellExecute(&BSTR::from(file), &none, &folder, &verb, &show)
    }
}

/// The entries of the Start menu, for this user and for everyone.
fn links() -> Vec<Link> {
    let folder = |id: &GUID| unsafe {
        let path = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.0.cast()));
        text.map(PathBuf::from)
    };
    let mut files = Vec::new();
    for id in [&FOLDERID_Programs, &FOLDERID_CommonPrograms] {
        if let Some(folder) = folder(id) {
            find_links(&folder, 4, &mut files);
        }
    }
    files.into_iter().filter_map(read_link).collect()
}

fn find_links(folder: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    let Ok(files) = fs::read_dir(folder) else {
        return;
    };
    for file in files.flatten() {
        let path = file.path();
        if file.file_type().is_ok_and(|kind| kind.is_dir()) {
            if depth > 0 {
                find_links(&path, depth - 1, found);
            }
        } else if path
            .extension()
            .is_some_and(|end| end.eq_ignore_ascii_case("lnk"))
        {
            found.push(path);
        }
    }
}

fn read_link(file: PathBuf) -> Option<Link> {
    let text = |text: &[u16]| {
        let end = text.iter().position(|unit| *unit == 0)?;
        Some(String::from_utf16_lossy(&text[..end]))
    };
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let name: Vec<u16> = file.as_os_str().encode_wide().chain([0]).collect();
        let stored: IPersistFile = link.cast().ok()?;
        stored.Load(PCWSTR(name.as_ptr()), STGM_READ).ok()?;
        let (mut target, mut words) = ([0; 1024], [0; 1024]);
        link.GetPath(&mut target, std::ptr::null_mut(), 0).ok()?;
        link.GetArguments(&mut words).ok()?;
        let (target, words) = (text(&target)?, text(&words)?);
        (!target.is_empty()).then_some(Link {
            file,
            target,
            words,
        })
    }
}

/// Lets the user choose what to start.
pub fn choose(owner: Option<HWND>) -> Option<String> {
    with_com(|| unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL).ok()?;
        let kinds = [
            COMDLG_FILTERSPEC {
                pszName: w!("Apps and shortcuts"),
                pszSpec: w!("*.exe;*.lnk;*.url;*.bat;*.cmd;*.appref-ms"),
            },
            COMDLG_FILTERSPEC {
                pszName: w!("All files"),
                pszSpec: w!("*.*"),
            },
        ];
        dialog.SetFileTypes(&kinds).ok()?;
        // a shortcut can have words for the app, so it is not replaced by the app
        let options = FOS_NODEREFERENCELINKS | FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM;
        dialog.SetOptions(options).ok()?;
        dialog.SetTitle(w!("What the shortcut opens")).ok()?;
        dialog.Show(owner).ok()?;
        let path = dialog.GetResult().ok()?;
        let path = path.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.0.cast()));
        text
    })
}
