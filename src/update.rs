//! Looks for a new version on GitHub, and tells the user about it. It downloads nothing but the
//! notes of the release, and changes no program: the user gets the new version from its page.
//!
//! It asks once a day, and sends nothing about the user or the apps.

use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::Mutex;
use std::time::{Duration, SystemTime};
use std::{fs, ptr, thread};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

use crate::release::{self, News, Release, Version};
use crate::{log, store, tray};

/// From its thread: there is an outcome.
pub const DONE: u32 = WM_APP + 61;
/// From the app's window, with one of these.
pub const ASK: u32 = WM_APP + 62;
pub const LOOK: usize = 0;
/// the screen for the new version is open
pub const SHOWN: usize = 1;
/// not this version
pub const SKIP: usize = 2;
/// From the app's window, which gets a Now as a number.
pub const STATE: u32 = WM_APP + 63;
pub const TIMER: usize = 20;

/// so that it does not take part in the rush after Windows starts
const FIRST: Duration = Duration::from_secs(20);
/// after the introduction, so that there is time to turn it off
const SOON: Duration = Duration::from_secs(60);
const HOUR: Duration = Duration::from_secs(60 * 60);
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// between looks if this is a good moment
const PAUSE: Duration = Duration::from_secs(10);

/// far more than the notes of a release need
const LARGEST: usize = 4 << 20;
const FILE: &str = "update.txt";

/// From a version that could still install this one: it left the windows as they are.
pub const KEEP: &str = "--keep";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Stage {
    #[default]
    Off,
    Looking,
    Latest,
    Found,
    /// there is one, but the user does not want it
    Skipped,
    Offline,
}

impl Stage {
    const ALL: [Self; 6] = [
        Self::Off,
        Self::Looking,
        Self::Latest,
        Self::Found,
        Self::Skipped,
        Self::Offline,
    ];
}

/// For the app's window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Now {
    pub stage: Stage,
    pub version: Version,
}

impl Now {
    fn number(self) -> isize {
        let Version(major, minor, patch) = self.version;
        let version = i64::from(major & 0xFF) << 32 | i64::from(minor) << 16 | i64::from(patch);
        (version << 8 | self.stage as i64) as isize
    }

    fn from(number: usize) -> Self {
        let part = |shift: u32| (number as u64 >> shift) as u16;
        let stage = Stage::ALL.get(number & 0xFF).copied();
        Self {
            stage: stage.unwrap_or_default(),
            version: Version(part(40) & 0xFF, part(24), part(8)),
        }
    }

    /// Asks the main process.
    pub fn ask(main: HWND) -> Self {
        let mut answer = 0;
        let (none, more) = (WPARAM(0), LPARAM(0));
        let flags = SMTO_ABORTIFHUNG;
        unsafe { SendMessageTimeoutW(main, STATE, none, more, flags, 200, Some(&mut answer)) };
        Self::from(answer)
    }
}

pub enum Event {
    Timer,
    Done,
    Settings,
    Look,
    Shown,
    Skip,
}

/// What the user allows, and if a window that opens now would not be in the way.
pub struct Wishes {
    pub check: bool,
    pub is_quiet: bool,
}

/// An error is in the log already.
type Outcome = Result<Option<Release>, Offline>;

struct Offline;

#[derive(Default)]
struct Updates {
    stage: Stage,
    news: News,
    is_busy: bool,
    looked: Option<SystemTime>,
    /// it could not reach GitHub the last time
    failed: bool,
}

thread_local! {
    static UPDATES: RefCell<Updates> = RefCell::default();
}

static OUTCOME: Mutex<Option<Outcome>> = Mutex::new(None);

/// Without a version that is not newer than this one.
pub fn news() -> News {
    let text = fs::read_to_string(store::file(FILE)).unwrap_or_default();
    let mut news = News::parse(&text);
    news.release = news.release.filter(is_newer);
    news
}

fn is_newer(release: &Release) -> bool {
    release.version > Version::own()
}

fn wait(main: HWND, time: Duration) {
    unsafe { SetTimer(Some(main), TIMER, time.as_millis() as u32, None) };
}

/// When the app starts. The word says that another version put this one in.
pub fn start(main: HWND, comes_after: bool) {
    if comes_after {
        let text = format!("This is now version {}.", Version::own());
        tray::say(main, "BorderlessWM", &text);
    }
    UPDATES.with_borrow_mut(|updates| updates.news = news());
    wait(main, FIRST);
}

pub fn state() -> isize {
    let now = UPDATES.with_borrow(|updates| Now {
        stage: updates.stage,
        version: updates
            .news
            .release
            .as_ref()
            .map_or(Version::own(), |release| release.version),
    });
    now.number()
}

/// The version to show in the menu of the icon.
pub fn offer() -> Option<Version> {
    UPDATES.with_borrow(|updates| {
        let release = updates.news.release.as_ref();
        let release = release.filter(|_| updates.stage == Stage::Found);
        release.map(|release| release.version)
    })
}

/// Gives if the screen for the new version opens now.
pub fn on(main: HWND, event: Event, wishes: &Wishes) -> bool {
    UPDATES.with_borrow_mut(|updates| updates.on(main, event, wishes))
}

impl Updates {
    fn on(&mut self, main: HWND, event: Event, wishes: &Wishes) -> bool {
        if matches!(event, Event::Done) {
            self.is_busy = false;
        }
        if !wishes.check {
            self.stage = Stage::Off;
            self.looked = None;
            let _ = unsafe { KillTimer(Some(main), TIMER) };
            return false;
        }
        match event {
            Event::Settings if self.stage == Stage::Off && !self.is_busy => wait(main, SOON),
            Event::Settings => {}
            Event::Timer => {
                if self.is_due() {
                    self.look(main);
                } else if self.stage == Stage::Found && self.news.is_due() && wishes.is_quiet {
                    self.on_shown();
                    wait(main, HOUR);
                    return true;
                }
                self.wait(main);
            }
            Event::Look => self.look(main),
            Event::Shown => self.on_shown(),
            Event::Skip => {
                self.news.skip = self.version();
                self.stage = self.with_release();
                self.save();
            }
            Event::Done => self.on_done(main),
        }
        false
    }

    fn version(&self) -> Option<Version> {
        self.news.release.as_ref().map(|release| release.version)
    }

    fn on_shown(&mut self) {
        if self.news.shown != self.version() {
            self.news.shown = self.version();
            self.save();
        }
    }

    fn save(&self) {
        if let Err(error) = fs::write(store::file(FILE), self.news.text()) {
            log(&format!("update: {error}"));
        }
    }

    /// Until there is something to do again.
    fn wait(&self, main: HWND) {
        let shows = self.stage == Stage::Found && self.news.is_due();
        wait(main, if shows { PAUSE } else { HOUR });
    }

    fn with_release(&self) -> Stage {
        if self.news.release.is_none() {
            Stage::Latest
        } else if self.news.is_skipped() {
            Stage::Skipped
        } else {
            Stage::Found
        }
    }

    fn is_due(&self) -> bool {
        let every = if self.failed { HOUR } else { DAY };
        // a clock that went back says nothing
        let since = self.looked.and_then(|looked| looked.elapsed().ok());
        since.is_none_or(|since| since + Duration::from_secs(60) >= every)
    }

    fn on_done(&mut self, main: HWND) {
        let outcome = OUTCOME.lock().ok().and_then(|mut outcome| outcome.take());
        self.failed = !matches!(outcome, Some(Ok(_)));
        match outcome {
            Some(Ok(release)) => {
                self.news.release = release.filter(is_newer);
                self.stage = self.with_release();
                if let Some(version) = self.version() {
                    log(&format!("update: there is {version}"));
                }
                self.save();
            }
            // one that was found before is still there
            _ if self.news.release.is_some() => self.stage = self.with_release(),
            _ => self.stage = Stage::Offline,
        }
        self.wait(main);
    }

    /// Not on this thread, because the shortcuts depend on it.
    fn look(&mut self, main: HWND) {
        if self.is_busy {
            return;
        }
        self.is_busy = true;
        self.looked = Some(SystemTime::now());
        self.stage = Stage::Looking;
        let main = main.0 as isize;
        thread::spawn(move || {
            let outcome = look();
            if let Ok(mut to) = OUTCOME.lock() {
                *to = Some(outcome);
            }
            let main = HWND(main as *mut _);
            let _ = unsafe { PostMessageW(Some(main), DONE, WPARAM(0), LPARAM(0)) };
        });
    }
}

fn look() -> Outcome {
    // GitHub leaves out drafts and releases for a test here
    let path = "/repos/impasse-dev/BorderlessWM/releases/latest";
    let answer = get("api.github.com", path)?;
    Ok(release::read(&String::from_utf8_lossy(&answer)))
}

/// One of the things of WinHTTP, which all close in the same way.
struct Handle(*mut c_void);

impl Handle {
    fn new(handle: *mut c_void) -> Result<Self, Offline> {
        if handle.is_null() {
            Err(offline(&windows::core::Error::from_thread()))
        } else {
            Ok(Self(handle))
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn offline(error: &windows::core::Error) -> Offline {
    log(&format!("update: {error}"));
    Offline
}

/// With HTTPS only: WinHTTP does not follow a server that wants to go on without it.
fn get(server: &str, path: &str) -> Result<Vec<u8>, Offline> {
    const SECONDS: i32 = 1000;
    unsafe {
        let access = WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY;
        // GitHub wants a name. The version is not in it.
        let session = WinHttpOpen(w!("BorderlessWM"), access, None, None, 0);
        let session = Handle::new(session)?;
        let _ = WinHttpSetTimeouts(
            session.0,
            15 * SECONDS,
            15 * SECONDS,
            30 * SECONDS,
            30 * SECONDS,
        );
        let port = INTERNET_DEFAULT_HTTPS_PORT;
        let server = WinHttpConnect(session.0, &HSTRING::from(server), port, 0);
        let server = Handle::new(server)?;
        let request = WinHttpOpenRequest(
            server.0,
            w!("GET"),
            &HSTRING::from(path),
            PCWSTR::null(),
            PCWSTR::null(),
            ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        let request = Handle::new(request)?;
        let without = WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION;
        let without = Some(&without.to_ne_bytes()[..]);
        let option = WINHTTP_OPTION_DISABLE_FEATURE;
        WinHttpSetOption(Some(request.0), option, without).map_err(|error| offline(&error))?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0)
            .and_then(|()| WinHttpReceiveResponse(request.0, ptr::null_mut()))
            .map_err(|error| offline(&error))?;
        let (mut status, mut size) = (0u32, size_of::<u32>() as u32);
        let what = WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER;
        let to = Some((&raw mut status).cast());
        WinHttpQueryHeaders(request.0, what, None, to, &mut size, ptr::null_mut())
            .map_err(|error| offline(&error))?;
        if status != 200 {
            log(&format!("update: GitHub answers {status}"));
            return Err(Offline);
        }
        let mut all = Vec::new();
        let mut part = vec![0u8; 64 << 10];
        loop {
            let mut length = 0;
            let to = part.as_mut_ptr().cast();
            WinHttpReadData(request.0, to, part.len() as u32, &mut length)
                .map_err(|error| offline(&error))?;
            if length == 0 {
                return Ok(all);
            }
            all.extend(&part[..length as usize]);
            if all.len() > LARGEST {
                return Err(Offline);
            }
        }
    }
}
