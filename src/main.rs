#![cfg_attr(windows, windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code))]

mod beside;
mod dynamic;
mod edit;
mod flyout;
mod frames;
mod grab;
mod panel;
mod places;
mod release;
mod settings;
mod setups;
mod shortcut;
mod theme;
mod zones;

#[cfg(windows)]
mod admin;
#[cfg(windows)]
mod app;
#[cfg(windows)]
mod desktop;
#[cfg(windows)]
mod extras;
#[cfg(windows)]
mod handles;
#[cfg(windows)]
mod keys;
#[cfg(windows)]
mod launch;
#[cfg(windows)]
mod mover;
#[cfg(windows)]
mod outline;
#[cfg(windows)]
mod overlay;
#[cfg(windows)]
mod painter;
#[cfg(windows)]
mod popup;
#[cfg(windows)]
mod snapbar;
#[cfg(windows)]
mod startup;
#[cfg(windows)]
mod store;
#[cfg(windows)]
mod together;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod ui;
#[cfg(windows)]
mod update;
#[cfg(windows)]
mod watch;
#[cfg(windows)]
mod window;

#[cfg(windows)]
pub use run::{
    CHANGED, CLASS, FILL_WINDOW, MOVE_WINDOW, RECORDS, START_SETUP, TOGGLE_WINDOW, TOP_WINDOW,
    ZONES_OF, log,
};

#[cfg(windows)]
mod run {
    use std::cell::RefCell;
    use std::env;
    use std::fs::OpenOptions;
    use std::io::Write;
    use std::process::{Child, Command};
    use std::sync::LazyLock;
    use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
    use std::time::{Duration, Instant};

    use windows::Win32::Foundation::*;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::{CreateMutexW, GetCurrentProcess, TerminateProcess};
    use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
    use windows::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
    };
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::{PCWSTR, w};

    use crate::app::{self, App};
    use crate::flyout::{self, Choice};
    use crate::outline;
    use crate::overlay::Overlay;
    use crate::settings::{Action, Colors};
    use crate::theme::{self, Theme};
    use crate::window::{self, Monitor, Window};
    use crate::{
        admin, desktop, extras, handles, keys, mover, popup, startup, store, tray, ui, update,
        watch,
    };

    /// something happened to another window: the event is in wparam, the window in lparam
    const EVENT: u32 = WM_APP + 21;

    /// from the window of the app: the settings file is new
    pub const CHANGED: u32 = WM_APP + 22;
    /// from the window of the app: the window in wparam has no border, if lparam is 1
    pub const TOGGLE_WINDOW: u32 = WM_APP + 23;

    /// from the window of the app: the window in wparam takes a whole monitor, or goes back. The
    /// monitor is in the lowest byte of lparam, and 1 or 0 in the rest.
    pub const FILL_WINDOW: u32 = WM_APP + 24;
    /// from the window of the app: the window in wparam goes to a zone. The monitor is in the
    /// lowest byte of lparam, and the zone in the rest.
    pub const MOVE_WINDOW: u32 = WM_APP + 25;

    /// from the window of the app: the window in wparam stays on top, if lparam is 1
    pub const TOP_WINDOW: u32 = WM_APP + 26;
    /// from the window of the app, which is in wparam: it waits for a shortcut with a mouse button
    pub const RECORDS: u32 = WM_APP + 29;
    /// from the window of the app: starts the setup with the number in wparam
    pub const START_SETUP: u32 = WM_APP + 30;
    /// From the window of the app: the zones that the window in wparam is in. Only this process knows those of a
    /// window over several zones, or next to one that needs more room.
    pub const ZONES_OF: u32 = WM_APP + 32;
    /// from another start of the app
    const OPEN: u32 = WM_APP + 27;
    /// another virtual desktop shows
    const DESKTOP: u32 = WM_APP + 28;

    static STARTED: LazyLock<Instant> = LazyLock::new(Instant::now);
    /// sent when the taskbar starts again, after a crash of Explorer
    static TASKBAR: AtomicU32 = AtomicU32::new(0);

    thread_local! {
        static APP: RefCell<Option<App>> = const { RefCell::new(None) };
        static MAIN: RefCell<HWND> = const { RefCell::new(HWND(std::ptr::null_mut())) };
    }

    /// Has the names of apps in it, but no window titles.
    pub fn log(line: &str) {
        let path = store::file("log.txt");
        if let Ok(mut file) = OpenOptions::new().append(true).create(true).open(path) {
            let _ = writeln!(file, "{:>9} {line}", STARTED.elapsed().as_millis());
        }
    }

    fn with<T>(act: impl FnOnce(&mut App) -> T) -> Option<T> {
        APP.with(|app| Some(act(app.try_borrow_mut().ok()?.as_mut()?)))
    }

    fn change(
        main: HWND,
        window: Option<Window>,
        change: impl FnOnce(&mut App, Window) -> Result<(), String>,
    ) {
        let Some(window) = window.filter(|window| window.is_app()) else {
            return;
        };
        if let Some(Err(reason)) = with(|app| change(app, window)) {
            tray::say(main, "The border is still there", &reason);
        }
    }

    /// The window is a process of its own, so that nothing in it can hold up the keys.
    fn open(page: ui::Page) {
        if let Some(window) = open_with(&[page.word()]) {
            let _ = unsafe { AllowSetForegroundWindow(window.id()) };
        }
    }

    fn open_with(words: &[&str]) -> Option<Child> {
        let app = env::current_exe();
        let window = app.and_then(|app| Command::new(app).arg("--window").args(words).spawn());
        window
            .inspect_err(|error| log(&format!("window: {error}")))
            .ok()
    }

    /// If a shortcut has nothing to do with the active window. It then says why.
    fn is_excluded() -> bool {
        let Some(window) = Window::active().filter(|window| window.is_app()) else {
            return false;
        };
        let excluded = with(|app| {
            let excluded = app.is_excluded(window);
            if excluded {
                app.say_excluded(window);
            }
            excluded
        });
        excluded == Some(true)
    }

    fn act(main: HWND, action: usize) {
        with(App::forget_lowered);
        match Action::ALL.get(action) {
            Some(Action::Border | Action::Fill) if is_excluded() => {}
            Some(Action::Border) => change(main, Window::active(), App::toggle),
            Some(Action::Fill) => change(main, Window::active(), |app, window| {
                app.fill(window, window.screen())
            }),
            Some(Action::Snapping) => {
                let on = with(|app| {
                    app.change(|settings| settings.snapping = !settings.snapping);
                    app.settings.snapping
                });
                let now = if on == Some(true) { "on" } else { "off" };
                tray::say(main, "BorderlessWM", &format!("Snapping is {now}."));
            }
            Some(Action::Exclude) => {
                if let Some(window) = Window::active().filter(|window| window.is_app()) {
                    with(|app| app.exclude(window));
                }
            }
            Some(Action::All) => {
                with(App::toggle_all);
            }
            Some(Action::Open) => open(ui::Page::Windows),
            // also for excluded apps, because these are not about borders and zones
            Some(Action::Minimise) => {
                if let Some(window) = Window::to_leave() {
                    window.minimise();
                }
            }
            Some(Action::Close) => {
                if let Some(window) = Window::to_leave() {
                    window.close();
                }
            }
            None => {}
        }
    }

    fn on_update(main: HWND, event: update::Event) {
        // nothing goes online before the user could read about it
        let wishes = with(|app| update::Wishes {
            check: app.settings.check && app.settings.introduced,
            is_quiet: app.is_quiet() && !popup::is_open() && !ui::is_open(),
        });
        if wishes.is_some_and(|wishes| update::on(main, event, &wishes)) {
            // it comes by itself, so the keys stay with the app that has them
            open_with(&[ui::CALM, ui::Page::News.word()]);
        }
    }

    /// The panel next to the clock.
    fn ask() {
        // the monitor that it opens on
        let Some(monitor) = window::cursor_monitor() else {
            return;
        };
        let now = with(|app| {
            let settings = &app.settings;
            let tile = |number: usize| {
                Some(flyout::Tile {
                    number,
                    name: settings.layout_name(number),
                    layout: settings.layouts[number].clone()?,
                })
            };
            flyout::Now {
                tiles: settings
                    .layout_order()
                    .into_iter()
                    .filter_map(tile)
                    .collect(),
                setups: settings
                    .setups
                    .iter()
                    .take(flyout::MOST_SETUPS)
                    .map(|setup| setup.name.clone())
                    .collect(),
                layout: settings.number(&monitor.name),
                snapping: settings.snapping,
                all: settings.all_borderless,
                news: update::offer().map(|version| version.to_string()),
            }
        });
        let Some(now) = now else {
            return;
        };
        // it has no zones to choose from, so only the mode counts
        let colors = Colors {
            light: with(|app| app.settings.colors.light).flatten(),
            ..Colors::default()
        };
        let theme = Theme::new(theme::is_taskbar_light(), colors);
        if let Err(error) = popup::show(now, monitor, theme, on_choice) {
            log(&format!("panel: {error}"));
            open(ui::Page::Windows);
        }
    }

    fn on_choice(monitor: &Monitor, choice: Choice) {
        match choice {
            Choice::Open => open(ui::Page::Windows),
            Choice::Settings => open(ui::Page::Settings),
            Choice::Layout(number) => {
                with(|app| app.set_layout(monitor, number));
            }
            Choice::Setup(number) => {
                with(|app| app.on_setup(number));
            }
            Choice::Snapping(on) => {
                with(|app| app.change(|settings| settings.snapping = on));
            }
            Choice::All(on) => {
                with(|app| app.set_all(on));
            }
            Choice::News => open(ui::Page::News),
            Choice::Quit => {
                let main = MAIN.with_borrow(|main| *main);
                let _ = unsafe { DestroyWindow(main) };
            }
        }
    }

    fn is_resizing() -> bool {
        let mut info = CURSORINFO {
            cbSize: size_of::<CURSORINFO>() as u32,
            ..Default::default()
        };
        let sizes = [IDC_SIZENWSE, IDC_SIZENESW, IDC_SIZEWE, IDC_SIZENS];
        unsafe {
            GetCursorInfo(&mut info).is_ok()
                && sizes
                    .iter()
                    .any(|size| LoadCursorW(None, *size).is_ok_and(|size| size == info.hCursor))
        }
    }

    fn on_event(event: u32, window: Window) {
        match event {
            EVENT_SYSTEM_FOREGROUND => with(|app| {
                // the user can come back from the settings file
                app.reload();
                app.meet(window, true);
                app.on_title(window);
                // the one before can be closed
                app.adapt_if_still();
                app.show_edges();
                app.attend();
                app.on_front(window);
                app.follow_setup();
            }),
            EVENT_SYSTEM_MINIMIZESTART | EVENT_SYSTEM_MINIMIZEEND => with(|app| {
                app.adapt_if_still();
                app.show_edges();
            }),
            EVENT_OBJECT_SHOW => with(|app| app.meet(window, true)),
            EVENT_OBJECT_NAMECHANGE => with(|app| app.on_title(window)),
            EVENT_SYSTEM_MOVESIZESTART => with(|app| {
                if !is_resizing() {
                    app.on_drag(window, false);
                }
                app.let_go(window);
                app.set_moving(true);
            }),
            EVENT_SYSTEM_MOVESIZEEND => with(|app| {
                app.on_drop();
                app.set_moving(false);
                app.on_moved(window);
            }),
            _ => None,
        };
    }

    unsafe extern "system" fn on_message(
        main: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let value = wparam.0;
        match message {
            keys::ACTION => act(main, value),
            keys::APP => {
                with(|app| app.on_shortcut(value as u32));
            }
            keys::SNAP | keys::GROW => {
                if let Some(direction) = keys::direction(value as u32) {
                    with(|app| app.on_snap(direction, message == keys::GROW));
                }
            }
            keys::SWAP => {
                if let Some(direction) = keys::direction(value as u32) {
                    with(|app| app.on_swap(direction));
                }
            }
            keys::SWITCH => {
                if let Some(direction) = keys::direction(value as u32) {
                    with(|app| app.on_switch(direction));
                }
            }
            keys::CANCEL => {
                with(App::on_cancel);
            }
            keys::RAISE => {
                with(App::raise);
            }
            keys::LAYOUT => {
                with(|app| app.on_layout(value));
            }
            CHANGED => {
                with(App::reload);
                on_update(main, update::Event::Settings);
            }
            update::DONE => on_update(main, update::Event::Done),
            update::ASK if value == update::LOOK => on_update(main, update::Event::Look),
            update::ASK if value == update::SHOWN => on_update(main, update::Event::Shown),
            update::ASK if value == update::SKIP => on_update(main, update::Event::Skip),
            update::STATE => return LRESULT(update::state()),
            WM_TIMER if value == update::TIMER => on_update(main, update::Event::Timer),
            TOGGLE_WINDOW => change(main, Some(Window(value as isize)), |app, window| {
                if window.is_borderless() == (lparam.0 == 1) {
                    return Ok(());
                }
                app.toggle(window)
            }),
            FILL_WINDOW => change(main, Some(Window(value as isize)), |app, window| {
                let (monitor, on) = (lparam.0 as usize & 0xFF, lparam.0 >> 8 == 1);
                if app.is_full(window) == on {
                    return Ok(());
                }
                let screens = window::screens();
                let screen = if app.settings.span && window::can_span(&screens) {
                    window.screen()
                } else {
                    screens.into_iter().nth(monitor)
                };
                app.fill(window, screen)
            }),
            MOVE_WINDOW => {
                let (monitor, zone) = (lparam.0 as usize & 0xFF, lparam.0 as usize >> 8);
                let monitor = window::monitors().into_iter().nth(monitor);
                let window = Window(value as isize);
                if let Some(monitor) = monitor.filter(|_| window.is_app()) {
                    with(|app| app.move_to_zone(window, &monitor, zone));
                }
            }
            TOP_WINDOW => {
                let window = Window(value as isize);
                if window.is_app() && window.is_topmost() != (lparam.0 == 1) {
                    with(|app| {
                        app.run(window, move || window.toggle_on_top());
                        app.show_edges();
                    });
                }
            }
            START_SETUP => {
                with(|app| {
                    app.reload();
                    app.on_setup(value);
                });
            }
            ZONES_OF => {
                let zones = with(|app| app.zones_of(Window(value as isize)));
                return LRESULT(zones.unwrap_or(0) as isize);
            }
            app::SETUP_FAILED => {
                with(|app| app.on_setup_failed(value, lparam.0 as usize));
            }
            RECORDS => keys::leave_to(Window(value as isize)),
            keys::CYCLE => {
                with(|app| app.on_cycle(value != 0));
            }
            keys::DRAG => {
                with(|app| app.on_drag(Window(value as isize), true));
            }
            keys::SIZE => {
                with(|app| app.on_size(Window(value as isize)));
            }
            keys::MOVED => {
                keys::seen();
                with(App::on_mouse);
            }
            keys::DROP => {
                with(App::on_drop);
            }
            handles::GRAB => {
                with(|app| app.on_grab(value));
            }
            handles::MOVED => {
                with(App::on_resize);
            }
            handles::LET_GO => {
                with(App::on_let_go);
            }
            handles::RESET => {
                with(|app| app.on_reset(value));
            }
            mover::ANSWERED => {
                with(|app| app.on_answer(Window(lparam.0)));
            }
            watch::PLACED => {
                let window = Window(lparam.0);
                watch::heard(window);
                with(|app| app.on_place(window));
            }
            EVENT => on_event(value as u32, Window(lparam.0)),
            WM_TIMER => {
                with(|app| match value {
                    app::DRAG_TIMER => app.on_drag_move(),
                    app::SETTLE_TIMER => app.on_settle(),
                    app::FRAME_TIMER => app.on_frame_look(),
                    app::RESIZE_TIMER => app.on_resize(),
                    app::SCREEN_TIMER => app.on_screen_end(),
                    app::SIZE_TIMER => app.on_size_move(),
                    app::EXTRAS_TIMER => app.attend(),
                    app::DELAY_TIMER => app.on_delay(),
                    app::FLASH_TIMER => app.on_flash_end(),
                    app::DESKTOP_TIMER => app.on_desktop_end(),
                    app::ADAPT_TIMER => app.on_adapt(),
                    app::BACK_TIMER => app.on_back_look(),
                    app::SETUP_TIMER => app.on_setup_end(),
                    _ => {}
                });
            }
            OPEN => open(ui::Page::Windows),
            DESKTOP => {
                with(|app| app.on_desktop());
            }
            keys::ROTATE => {
                with(|app| app.on_rotate(value == 1));
            }
            tray::TRAY if lparam.0 as u32 == WM_LBUTTONUP => open(ui::Page::Windows),
            tray::TRAY if lparam.0 as u32 == WM_RBUTTONUP => ask(),
            WM_DISPLAYCHANGE => {
                with(|app| app.on_display());
            }
            WM_SETTINGCHANGE if value as u32 == SPI_SETWORKAREA.0 => {
                with(|app| app.on_screen());
            }
            WM_SETTINGCHANGE => tray::refresh(main),
            WM_ENDSESSION if value != 0 => {
                with(App::quit);
            }
            WM_DESTROY => {
                with(App::quit);
                tray::remove(main);
                unsafe { PostQuitMessage(0) };
            }
            _ if message != 0 && message == TASKBAR.load(Relaxed) => tray::add(main),
            _ => return unsafe { DefWindowProcW(main, message, wparam, lparam) },
        }
        LRESULT(0)
    }

    unsafe extern "system" fn on_window_event(
        _: HWINEVENTHOOK,
        event: u32,
        window: HWND,
        object: i32,
        child: i32,
        _: u32,
        _: u32,
    ) {
        if object == OBJID_WINDOW.0 && child == 0 && !window.is_invalid() {
            let main = MAIN.with_borrow(|main| *main);
            let (event, window) = (WPARAM(event as usize), LPARAM(window.0 as isize));
            let _ = unsafe { PostMessageW(Some(main), EVENT, event, window) };
        }
    }

    /// The class of the main window, and the start of all other names that Windows knows the app by. It is
    /// the app's first name, so that a new version can find an older one, and undo what that one left.
    pub const CLASS: PCWSTR = w!("BorderlessZones");

    pub fn run() -> windows::core::Result<()> {
        unsafe {
            if env::args().any(|word| word == "--window") {
                ui::run(ui::Page::asked());
                return Ok(());
            }
            let has = |wanted: &str| env::args().any(|word| word == wanted);
            // it takes the place of the one that runs without the rights of an administrator
            // or of another version, which can have another name
            let replaces = has("--replace") || {
                let old = FindWindowW(CLASS, None).ok();
                let old = old.and_then(|old| Window(old.0 as isize).path());
                let own = env::current_exe().unwrap_or_default();
                old.is_some_and(|old| !own.as_os_str().eq_ignore_ascii_case(&old))
            };
            if replaces && let Ok(old) = FindWindowW(CLASS, None) {
                ui::close_others();
                let _ = PostMessageW(Some(old), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            let mut tries = if replaces { 100 } else { 0 };
            let one = loop {
                match CreateMutexW(None, false, w!("BorderlessZones_Running")) {
                    Ok(one) if GetLastError() != ERROR_ALREADY_EXISTS => break one,
                    found if tries > 0 => {
                        // else it would stay taken by this one
                        if let Ok(one) = found {
                            let _ = CloseHandle(one);
                        }
                        tries -= 1;
                        std::thread::sleep(Duration::from_millis(100));
                    }
                    Ok(one) => {
                        let _ = CloseHandle(one);
                        ui::run(ui::Page::asked());
                        return Ok(());
                    }
                    // it runs as administrator, and this one does not, so it can only ask
                    Err(_) => {
                        let _ = AllowSetForegroundWindow(ASFW_ANY);
                        let main = FindWindowW(CLASS, None)?;
                        return PostMessageW(Some(main), OPEN, WPARAM(0), LPARAM(0));
                    }
                }
            };
            if store::load().administrator && !admin::is_on() && !has("--replace") {
                let words = if has("--tray") {
                    "--replace --tray"
                } else {
                    "--replace"
                };
                if admin::start(None, words) {
                    let _ = CloseHandle(one);
                    return Ok(());
                }
            }
            std::panic::set_hook(Box::new(|panic| {
                extras::rescue();
                log(&format!("crash: {panic}"));
            }));
            let _ = std::fs::remove_file(store::file("log.txt"));
            log(concat!("BorderlessWM ", env!("CARGO_PKG_VERSION")));
            if admin::is_on() {
                log("runs as administrator");
            }
            startup::mend();
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let instance: HINSTANCE = GetModuleHandleW(None)?.into();
            let class = WNDCLASSW {
                lpfnWndProc: Some(on_message),
                hInstance: instance,
                lpszClassName: CLASS,
                ..Default::default()
            };
            RegisterClassW(&class);
            // never shown, but a real window, so that it hears of a new taskbar
            let main = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                CLASS,
                w!("BorderlessWM"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance),
                None,
            )?;
            MAIN.set(main);
            // the only thing that an app without the rights of an administrator can ask for
            let _ = ChangeWindowMessageFilterEx(main, OPEN, MSGFLT_ALLOW, None);
            TASKBAR.store(RegisterWindowMessageW(w!("TaskbarCreated")), Relaxed);
            // before it, as it can make outlines black already
            outline::start();
            let app = App::new(main, Overlay::new(instance)?, has(update::KEEP));
            APP.set(Some(app));
            tray::add(main);
            update::start(main, has(update::KEEP));
            let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
            for (first, last) in [
                (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
                (EVENT_SYSTEM_MOVESIZESTART, EVENT_SYSTEM_MOVESIZEEND),
                (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
                (EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW),
                (EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE),
            ] {
                let _ = SetWinEventHook(first, last, None, Some(on_window_event), 0, 0, flags);
            }
            let window = main.0 as isize;
            desktop::watch(move || {
                let main = HWND(window as *mut _);
                let _ = PostMessageW(Some(main), DESKTOP, WPARAM(0), LPARAM(0));
            });
            keys::start(main);
            let minimized = with(|app| app.settings.start_minimized) == Some(true);
            let page = ui::Page::asked();
            if page != ui::Page::Windows || !minimized && !has("--tray") {
                open(page);
            }
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            APP.take();
            // the graphics driver can keep a program that ends normally from ending
            let _ = TerminateProcess(GetCurrentProcess(), 0);
        }
        Ok(())
    }
}

#[cfg(windows)]
fn main() -> windows::core::Result<()> {
    run::run()
}

#[cfg(not(windows))]
fn main() {}
