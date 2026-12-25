//! What the app does with the keys, the mouse and the windows.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant, SystemTime};

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use crate::beside::{self, Seen};
use crate::dynamic::{self, Change, Need};
use crate::edit::{self, Line, Side};
use crate::extras::{Extras, Wanted};
use crate::frames::Frames;
use crate::grab::Roles;
use crate::handles::{self, Handles};
use crate::mover::{Done, Mover, Movers, To};
use crate::overlay::Overlay;
use crate::panel::Panel;
use crate::places::Places;
use crate::settings::{self, Extra, Place, Profile, Settings, Spread};
use crate::shortcut::{Known, STORE_FRAME, ToOpen};
use crate::together::Together;
use crate::watch::Watch;
use crate::window::{self, Kept, Monitor, Window};
use crate::zones::{self, Direction, FULL, Growth, Layout, Rect};
use crate::{desktop, keys, launch, log, store, tray, ui};

mod setups;

pub use setups::{SETUP_FAILED, SETUP_TIMER};

/// follows a dragged window
pub const DRAG_TIMER: usize = 1;
/// checks that windows stay where they were put
pub const SETTLE_TIMER: usize = 2;
/// ends the short look at a new layout
pub const FLASH_TIMER: usize = 3;
/// follows a dragged edge between windows
pub const RESIZE_TIMER: usize = 4;

/// a shortcut does not start its app twice in this time
const STARTS_FOR: Duration = Duration::from_secs(8);
/// how long an app can take to open its window, to still get in front
const OPENS_FOR: Duration = Duration::from_secs(30);

/// An edge between windows is at least this wide for the mouse.
const GRIP: i32 = 10;

/// waits until Windows has moved everything after a change of the screens
pub const SCREEN_TIMER: usize = 5;
/// follows the mouse while it changes the size of a window
pub const SIZE_TIMER: usize = 6;

/// keeps up what the profile of the app in front asks for
pub const EXTRAS_TIMER: usize = 7;
/// waits until the windows of another desktop show
pub const DESKTOP_TIMER: usize = 9;
/// waits for windows with a delay in their profile
pub const DELAY_TIMER: usize = 8;
/// looks for borders that apps put back themselves
pub const FRAME_TIMER: usize = 10;
/// waits until a window in a zone has the size that it gives itself
pub const ADAPT_TIMER: usize = 11;
/// looks closely at windows whose app puts their border back just after they open
pub const BACK_TIMER: usize = 12;

/// Java apps such as RuneLite can go back to their old size a moment after a change.
const SETTLE: Duration = Duration::from_millis(1000);
/// The same for one that has just changed its size by itself, as the user can do that again soon.
const SETTLE_OWN: Duration = Duration::from_millis(200);
const TRIES: u32 = 8;
/// how many of these a window over a monitor gets as soon as it changes, and not at the next look
const QUICK_TRIES: u32 = 4;
/// An app that puts its border back this often in a row keeps it.
const FRAME_TRIES: u32 = 5;
const IN_A_ROW: Duration = Duration::from_secs(3);
/// How long an app counts as opening, in which its border can come back.
const OPENING: Duration = Duration::from_secs(5);
/// How often the border comes off again in that time, so that no app can keep this busy.
const OPENING_TRIES: u32 = 20;
/// how long this waits for an app to say how small its window gets, once until it answers
const ANSWER: Duration = Duration::from_millis(30);
/// how long this waits for windows that the user let go of, all together
const ARRIVE: Duration = Duration::from_millis(100);
/// Apps that do not answer keep the others waiting this long at most when this app quits.
const QUIT_FOR: Duration = Duration::from_secs(4);
/// How often it looks for them, in milliseconds. Less often, and the border of RuneLite can be seen.
const LOOK: u32 = 250;
/// It checks the colours of title bars every this many looks.
const COLOR_LOOKS: u32 = 4;
/// without a key or the mouse, before a window opens by itself
const IDLE: Duration = Duration::from_secs(10);
/// how much longer an app gets that is busy
const LATE: Duration = Duration::from_secs(4);

/// An app can change the place and the size of its window one after the other.
const QUIET: Duration = Duration::from_millis(20);
/// how long a change waits that cannot be looked at yet
const LATER: Duration = Duration::from_millis(100);
/// The windows next to one that changes its size follow at once, but not more often than this.
const FOLLOWS: Duration = Duration::from_millis(10);
/// A window that changes its size more often than this in a row has to wait, so that apps cannot keep each
/// other moving. A user who opens and closes a panel again and again should not get there.
const SIZES: u32 = 30;
/// A window that moves itself by a pixel or so this often in a row can stay there.
const NUDGES: u32 = 6;
const TOO_OFTEN: Duration = Duration::from_secs(1);
/// A window that covers a monitor goes back there this often in a row, and then its app has its way. A user who
/// opens and closes a panel again and again should not get there.
const HOLD_TRIES: u32 = 30;
/// how far a maximized window can go past the edges of the monitor with its frame, at most
const MOST_FRAME: i32 = 24;

struct Zoned {
    monitor: String,
    /// empty when Windows does not tell
    desktop: String,
    zones: Vec<usize>,
    place: Rect,
    /// the width and height from before it was snapped
    before: Option<(i32, i32)>,
    wants: Wants,
}

/// The room that a window took by itself, or because it does not get as small as it should.
#[derive(Clone, Copy, Default)]
struct Wants {
    /// the width and height, 0 if it is fine with its zone
    size: (i32, i32),
    /// how much of it is on its left and at its top
    before: (i32, i32),
    /// how often it changed in a row, and when that was
    changes: Option<(u32, Instant)>,
    /// The last size that its app gave it, and if that was more or less than the one before. An app that opens a
    /// panel bit by bit goes on in one direction, and that is not too often.
    asked: ((i32, i32), (i32, i32)),
    /// the same as `changes` for moves by a pixel or so
    nudges: Option<(u32, Instant)>,
}

/// The zones of a monitor with room for the windows in them.
struct Adapted {
    /// as the layout has them
    base: Vec<Rect>,
    zones: Vec<Rect>,
    /// that it was made for
    windows: Vec<(Window, Vec<usize>)>,
}

/// What a window was like before it covered the whole monitor.
#[derive(Clone)]
struct Before {
    place: Rect,
    zones: Vec<usize>,
    /// of the zones
    monitor: Option<Monitor>,
    /// from before it was in the zones
    size: Option<(i32, i32)>,
    borderless: bool,
    maximized: bool,
    /// it is on its way back
    back: bool,
}

/// What a window fills that goes back there when its app changes its size.
#[derive(Clone, PartialEq)]
enum Fills {
    /// the whole monitor with this name, with the taskbar
    Screen(String),
    /// the same without the taskbar, as it was maximized before its border went
    Area(String),
    /// all zones
    Zones,
    /// what Windows gave it on this monitor when it was maximized
    Maximized(Monitor, Rect),
}

struct Held {
    fills: Fills,
    /// where it stays, as some apps do not get as large as the monitor
    reached: Option<Rect>,
    /// how often it went back in a row, and when that was
    times: Option<(u32, Instant)>,
}

/// The size that a window really got where it should have been smaller. Only known while it is open.
struct Floor {
    /// the width and height, 0 if it got as small as it should
    size: (i32, i32),
    /// what its app said about its smallest size, and its scaling. With another one it is tried again.
    said: ((i32, i32), u32),
}

/// A window that has just lost its border, as its app can put that back while it opens.
struct Opening {
    since: Instant,
    /// that it does this is known, so it is looked at closely
    is_known: bool,
    /// how often it did
    times: u32,
}

struct Settling {
    window: Window,
    place: Option<Rect>,
    /// The same with its invisible border, just after the window got it. Windows is late with
    /// telling how large that border is.
    outside: Option<Rect>,
    until: Instant,
    /// how long it is held after it got there
    hold: Duration,
    tries: u32,
    /// while the window is still on its way
    mover: Option<Mover>,
    /// it loses its border on the way
    loses_border: bool,
    /// something else is still to happen to it first
    waits: bool,
    /// where the last look found it, if that was not its place
    last: Option<Rect>,
    /// It only moves by a pixel or so. If it gets another size, that is what its app wants.
    is_nudge: bool,
}

struct Drag {
    window: Window,
    snaps: bool,
    /// at the edges of the screen, where some windows are left to Windows
    edges: bool,
    /// the width and height that it gets back outside of a zone
    before: Option<(i32, i32)>,
    /// moved by this app, with Win and the mouse. Else Windows moves it.
    grab: Option<(i32, i32)>,
    mover: Option<Mover>,
    /// the key that shows the zones was down
    key: bool,
    monitor: String,
    first: Vec<usize>,
    chosen: Vec<usize>,
    /// went far enough for the panel with layouts, which else is there right away for a window
    /// at the top
    from: (i32, i32),
    is_away: bool,
    /// was in a zone when the drag started
    was_zoned: bool,
    /// of the panel: the zones are in this layout
    layout: Option<usize>,
}

/// An edge between snapped windows.
struct Edge {
    monitor: Monitor,
    side: Side,
    /// on both sides of it
    windows: Vec<Window>,
}

/// An edge that the user drags.
struct Resize {
    monitor: Monitor,
    /// with the number of its handle
    side: (usize, Side),
    line: Line,
    /// the zones in parts of the screen
    zones: Vec<Rect>,
    /// How far other lines are from their place in the layout.
    offsets: Vec<Rect>,
    /// between the cursor and the line
    grip: i32,
    /// where the cursor was, until it moves
    start: Option<i32>,
    /// how far the windows allow it, in pixels of the monitor
    limits: (i32, i32),
    /// the windows on the monitor, with their zones and their places
    windows: Vec<(Window, Vec<usize>, Rect)>,
    /// the ones that moved since the start
    follow: HashSet<Window>,
    mover: Together,
    /// The places that they had. Only there if they stay in them until the end.
    outline: Option<Vec<Rect>>,
    moved: bool,
}

/// A window that gets another size from the mouse.
struct Sizing {
    window: Window,
    from: Rect,
    cursor: (i32, i32),
    /// the sides that move: -1 for left or top, 1 for right or bottom
    sides: (i32, i32),
    least: (i32, i32),
    mover: Mover,
    /// The place that it gets at the end. Only there if it stays as it is until then.
    outline: Option<Rect>,
}

pub struct App {
    main: HWND,
    overlay: Overlay,
    handles: Handles,
    edges: Vec<Edge>,
    resize: Option<Resize>,
    sizing: Option<Sizing>,
    pub settings: Settings,
    /// when the settings file was written
    saved: Option<SystemTime>,
    zoned: HashMap<Window, Zoned>,
    /// by the name of the monitor
    adapted: HashMap<String, Adapted>,
    /// changed their own size or place, and when to look at them
    resized: HashMap<Window, Instant>,
    /// They changed their size, and have to move by a pixel or so when they are done with it.
    aside: HashSet<Window>,
    /// while the zones follow the size of this one
    sized: Option<Window>,
    watch: Watch,
    /// where the files of apps with a shortcut are
    known: Known,
    /// the profile whose shortcut started an app, until it has a window
    opened: Option<(Profile, Instant)>,
    /// the setup that was started last, while its apps can still be opening
    starting: Option<setups::Starting>,
    /// The sizes from before their zones, of windows that a setup moves right now.
    setup_sizes: HashMap<Window, Option<(i32, i32)>>,
    /// the zones that apps were in last
    places: Places,
    /// have no round corners while they are in a zone
    squared: HashSet<Window>,
    full: HashMap<Window, Before>,
    held: HashMap<Window, Held>,
    /// the monitors are changing, so the places of windows say nothing
    screens_change: bool,
    /// put their border back themselves: how often in a row, and when that was
    framed: HashMap<Window, (u32, Instant)>,
    /// what is known about the borders of apps
    frames: Frames,
    /// Their border is off, but Windows does not show that yet, so that they can move in the same step.
    /// With the place that they have without it.
    bare: HashMap<Window, Rect>,
    /// draw their own title bar, and it is not known yet if they keep their frame
    tried: HashSet<Window>,
    /// kept their frame by mistake once, and do not again
    corrected: HashSet<Window>,
    opening: HashMap<Window, Opening>,
    floors: HashMap<Window, Floor>,
    /// did not let their border be removed
    refused: HashSet<Window>,
    /// have a black title bar or frame
    black: HashSet<Window>,
    /// for borders that came back
    looks: u32,
    /// lost their border because all windows do
    by_all: HashSet<Window>,
    /// On other desktops while that was turned on or off. They follow when their desktop shows.
    late: HashSet<Window>,
    /// that lost its state without a border because its app was excluded
    excluded: HashSet<Window>,
    growth: Option<(Window, Growth)>,
    /// Win+Down has just minimised it, so Win+Up brings it back
    lowered: Option<(Window, Instant)>,
    settling: Vec<Settling>,
    /// does everything that waits for an app
    movers: Movers,
    /// the smallest sizes that apps said last
    least: HashMap<Window, (i32, i32)>,
    drag: Option<Drag>,
    /// had their profile, so what the user does to them later stays
    met: HashSet<Window>,
    /// The titles of the profiles that each window had, so that a tab of a browser that shows
    /// again does not move its window.
    titled: HashSet<(Window, String)>,
    /// get their profile later
    waiting: Vec<(Window, Instant)>,
    extras: Extras,
    /// windows whose sound goes off in the background, with the name of the app
    quiet: Vec<(Window, String)>,
    /// Windows moves a window, or changes its size
    moving: bool,
}

fn about(window: Window) -> String {
    let app = window.app().unwrap_or_else(|| "?".into());
    format!("{app} {:x}", window.0)
}

/// If the window loses its border only because all windows do.
fn all_wants(settings: &Settings, window: Window) -> bool {
    settings.all_borderless
        && window.is_normal()
        && window.app().is_some_and(|app| {
            let known = settings.profile_for(&app, &window.title()).is_some();
            !known && !settings.is_never(&app) && !settings.is_bordered(&app)
        })
}

/// Where a line between zones is on the screen.
fn pixel(at: i32, upright: bool, area: Rect) -> i32 {
    let (start, size) = if upright {
        (area.left, area.width())
    } else {
        (area.top, area.height())
    };
    start + (i64::from(size) * i64::from(at) / i64::from(FULL)) as i32
}

/// Another size, with the cursor over the same part of the window.
fn resized_at(place: Rect, (width, height): (i32, i32), x: i32, y: i32) -> Rect {
    let along = |from: i32, old: i32, new: i32, at: i32| {
        at - (i64::from(at - from) * i64::from(new) / i64::from(old.max(1))) as i32
    };
    let left = along(place.left, place.width(), width, x);
    let top = along(place.top, place.height(), height, y);
    Rect::new(left, top, left + width, top + height)
}

/// Over the gap between the windows, and a little over the windows if the gap is small.
fn side_place(side: &Side, area: Rect, space: i32, moved: (i32, i32, i32)) -> Rect {
    let at = pixel(side.at, side.upright, area) + moved.0;
    let width = space.max(GRIP);
    let (first, last) = (at - width / 2, at - width / 2 + width);
    let from = pixel(side.from, !side.upright, area) + moved.1 + space;
    let to = pixel(side.to, !side.upright, area) + moved.2 - space;
    if side.upright {
        Rect::new(first, from, last, to)
    } else {
        Rect::new(from, first, to, last)
    }
}

impl App {
    /// If it goes on after another version, that one has left the windows as they were.
    pub fn new(main: HWND, overlay: Overlay, goes_on: bool) -> Self {
        let settings = store::load();
        let mut app = Self {
            main,
            overlay,
            handles: Handles::new(main),
            edges: Vec::new(),
            resize: None,
            sizing: None,
            settings,
            saved: store::saved(),
            zoned: HashMap::new(),
            adapted: HashMap::new(),
            resized: HashMap::new(),
            aside: HashSet::new(),
            sized: None,
            watch: Watch::new(main),
            known: store::known(),
            opened: None,
            starting: None,
            setup_sizes: HashMap::new(),
            places: store::places(),
            squared: HashSet::new(),
            full: HashMap::new(),
            held: HashMap::new(),
            screens_change: false,
            framed: HashMap::new(),
            frames: store::frames(),
            bare: HashMap::new(),
            tried: HashSet::new(),
            corrected: HashSet::new(),
            opening: HashMap::new(),
            floors: HashMap::new(),
            refused: HashSet::new(),
            black: HashSet::new(),
            looks: 0,
            by_all: HashSet::new(),
            late: HashSet::new(),
            excluded: HashSet::new(),
            growth: None,
            lowered: None,
            settling: Vec::new(),
            movers: Movers::new(main),
            least: HashMap::new(),
            drag: None,
            met: HashSet::new(),
            titled: HashSet::new(),
            waiting: Vec::new(),
            extras: Extras::new(),
            quiet: Vec::new(),
            moving: false,
        };
        let desktops = desktop::all();
        if !desktops.is_empty() {
            app.settings.forget_desktops(&desktops);
        }
        app.apply();
        // windows that are open already keep their place
        for window in Window::all() {
            let kept = window.take_kept().filter(|_| goes_on);
            if let Some(kept) = kept {
                app.take_over(window, kept);
                continue;
            }
            // from before a crash
            app.run(window, move || window.set_on_top(false));
            app.see_through(window, false);
            if window.is_black() {
                window.set_black(false);
            }
            if window.has_black_outline() {
                window.set_black_outline(false);
            }
            app.meet(window, false);
            app.dress(window);
            app.find_zone(window);
        }
        app.show_snapped();
        app.adapt();
        app.attend();
        app.timer(FRAME_TIMER, Some(LOOK));
        app
    }

    fn take_over(&mut self, window: Window, kept: Kept) {
        for (on, windows) in [
            (kept.met, &mut self.met),
            (kept.by_all, &mut self.by_all),
            (kept.excluded, &mut self.excluded),
            (kept.refused, &mut self.refused),
            (window.is_black(), &mut self.black),
        ] {
            if on {
                windows.insert(window);
            }
        }
        if window.is_black() && window.is_borderless() {
            self.framed.insert(window, (1, Instant::now()));
        }
        if let Some(profile) = self.profile(window).filter(|_| kept.met) {
            self.titled.insert((window, profile.title.clone()));
        }
        self.meet(window, false);
        self.dress(window);
        if let Some(monitor) = window.monitor().filter(|_| !kept.zones.is_empty()) {
            let zoned = Zoned {
                monitor: monitor.name,
                desktop: self.settings.desktop.clone(),
                zones: kept.zones,
                place: window.place(),
                before: kept.size,
                wants: Wants::default(),
            };
            self.zoned.insert(window, zoned);
        }
    }

    /// If a window that opens by itself would not be in the way: nothing is fullscreen, and nobody is
    /// typing or using the mouse.
    pub fn is_quiet(&self) -> bool {
        let covers = |window: &Window| {
            let full = window.screen().map(|screen| screen.full);
            window.is_app()
                && !window.is_minimized()
                && full.is_some_and(|full| window.place().covers(full))
        };
        !self.moving
            && self.drag.is_none()
            && self.resize.is_none()
            && self.sizing.is_none()
            && self.settling.is_empty()
            && self.waiting.is_empty()
            && window::is_idle(IDLE)
            && !Window::all().iter().any(covers)
    }

    fn apply(&mut self) {
        self.pause_docking();
        let settings = &self.settings;
        keys::apply(settings);
        self.overlay.set_look(
            settings.opacity,
            settings.colors,
            settings.numbers,
            settings.graphics,
        );
        handles::set_light(settings.colors.light);
        self.know_apps();
    }

    /// Windows snaps windows at the edges too, but to its own places.
    fn pause_docking(&mut self) {
        let settings = &self.settings;
        let ours = settings.snapping && settings.edges && !settings.only_borderless;
        self.extras.pause_docking(ours);
    }

    /// Reads the settings file again if it changed.
    pub fn reload(&mut self) {
        let saved = store::saved();
        if saved == self.saved {
            return;
        }
        self.saved = saved;
        let mut old = std::mem::replace(&mut self.settings, store::load());
        self.apply();
        // another desktop is not another layout
        old.desktop.clone_from(&self.settings.desktop);
        old.has_desktops = self.settings.has_desktops;
        if old.span != self.settings.span || old.per_desktop != self.settings.per_desktop {
            self.zoned.clear();
            self.find_zones();
        }
        let layout = |settings: &Settings, monitor: &str| settings.layout(monitor).cloned();
        let same = |monitor: &str| layout(&old, monitor) == layout(&self.settings, monitor);
        let changed: Vec<Monitor> = window::monitors()
            .into_iter()
            .filter(|monitor| !same(&monitor.name))
            .collect();
        let known: HashSet<&String> = self.zoned.values().map(|z| &z.monitor).collect();
        let gone: Vec<String> = known
            .into_iter()
            .filter(|monitor| !same(monitor) && !changed.iter().any(|c| c.name == **monitor))
            .cloned()
            .collect();
        self.zoned.retain(|_, zoned| !gone.contains(&zoned.monitor));
        for monitor in &changed {
            self.follow_layout(monitor);
        }
        self.show_snapped();
        if old.space != self.settings.space || old.dynamic != self.settings.dynamic {
            self.snap_again(!self.settings.dynamic);
        }
        self.adapt();
        self.follow_excluded(&old);
        self.square();
        self.follow_all(&old);
        for window in Window::all() {
            let Some(app) = window.app() else {
                continue;
            };
            let title = window.title();
            let old = old.profile_for(&app, &title);
            let new = self.settings.profile_for(&app, &title).cloned();
            if old == new.as_ref() {
                continue;
            }
            // the rest of a profile is for when the app opens
            self.dress(window);
        }
        self.attend();
    }

    /// An app that is excluded goes back to how it is without this app. When it is included again,
    /// it gets its border and its profile as before.
    fn follow_excluded(&mut self, old: &Settings) {
        if old.never == self.settings.never {
            return;
        }
        self.excluded.retain(|window| window.exists());
        for window in Window::all().into_iter().rev() {
            let Some(app) = window.app() else {
                continue;
            };
            let (before, now) = (old.is_never(&app), self.settings.is_never(&app));
            if now && !before {
                if !window.is_app() && !window.is_borderless() {
                    continue;
                }
                log(&format!("{}: excluded", about(window)));
                self.waiting.retain(|waiting| waiting.0 != window);
                self.full.remove(&window);
                self.held.remove(&window);
                self.release(window);
                if window.is_borderless() {
                    self.excluded.insert(window);
                    if window.is_app() && !window.is_minimized() {
                        let _ = self.toggle(window);
                    } else {
                        self.by_all.remove(&window);
                        self.run(window, move || {
                            window.restore_border(false);
                        });
                    }
                }
                self.run(window, move || window.set_on_top(false));
                self.dress(window);
            } else if before && !now {
                log(&format!("{}: included again", about(window)));
                self.met.remove(&window);
                self.meet(window, false);
                let had = self.excluded.remove(&window);
                if had && window.is_app() && !window.is_minimized() && !window.is_borderless() {
                    let _ = self.toggle(window);
                }
                self.find_zone(window);
            }
        }
        self.show_snapped();
    }

    pub fn is_excluded(&self, window: Window) -> bool {
        let app = window.app();
        app.is_some_and(|app| self.settings.is_never(&app))
    }

    /// The app of this window is left alone from now on, or no longer.
    pub fn exclude(&mut self, window: Window) {
        let own = window::own_app();
        let Some(app) = window.app().filter(|app| Some(app) != own.as_ref()) else {
            return;
        };
        let old = self.settings.clone();
        let on = !old.is_never(&app);
        self.change(|settings| settings.exclude(&app, on));
        self.follow_excluded(&old);
        self.square();
        self.attend();
        self.say(
            window,
            if on {
                "is excluded"
            } else {
                "is included again"
            },
        );
    }

    /// Else a shortcut that does nothing looks broken.
    pub fn say_excluded(&self, window: Window) {
        self.say(window, "is excluded");
    }

    /// Something about an app, on its monitor and for a moment.
    fn say(&self, window: Window, what: &str) {
        let (Some(app), Some(screen)) = (window.app(), window.screen()) else {
            return;
        };
        let name = app.strip_suffix(".exe").unwrap_or(&app);
        self.announce(screen.area, format!("{name} {what}"));
    }

    fn announce(&self, area: Rect, what: String) {
        self.overlay.set_title(Some(what));
        self.overlay.show_place(area, None, None);
        self.timer(FLASH_TIMER, Some(1500));
    }

    /// Does something to a window that waits for its app. If that takes too long, this goes on without it, and
    /// it happens as soon as the app goes on.
    pub fn run(&mut self, window: Window, act: impl FnOnce() + Send + 'static) {
        self.ask(window, move || {
            act();
            Done::Nothing
        });
    }

    /// The same, for something that the app has to say. None if that comes later, in on_answer.
    fn ask(&mut self, window: Window, act: impl FnOnce() -> Done + Send + 'static) -> Option<Done> {
        let was_late = self.movers.is_late(window);
        let done = self.movers.run(window, act);
        if done.is_none() && !was_late {
            log(&format!("{}: does not answer", about(window)));
        }
        done
    }

    /// The app of this window goes on, and this has happened by now.
    pub fn on_answer(&mut self, window: Window) {
        for done in self.movers.take_done(window) {
            if !window.exists() {
                continue;
            }
            if done != Done::Nothing {
                log(&format!("{}: later, {done:?}", about(window)));
            }
            match done {
                Done::Stripped(place) => {
                    // it was not known where it would be
                    let is_left = self.refused.contains(&window);
                    let place = self.stripped(window, place).filter(|_| is_left);
                    if let Some(place) = place.filter(|_| !window.keeps_frame()) {
                        self.bare.insert(window, place);
                        self.show_borderless(window);
                    }
                }
                Done::Bare => self.learn_frame(window),
                Done::Restored(place) => self.restored(window, place),
                Done::Back(true) => self.came_back(window),
                Done::Framed(true) => self.framed_again(window),
                Done::Least(size) => {
                    let is_new = self.least.insert(window, size) != Some(size);
                    let zoned = self.zoned.get(&window).filter(|_| is_new);
                    let name = zoned.map(|zoned| zoned.monitor.clone());
                    let mut monitors = window::monitors().into_iter();
                    let monitor = monitors.find(|monitor| Some(&monitor.name) == name.as_ref());
                    if let Some(monitor) = monitor.filter(|_| !self.is_busy()) {
                        self.arrange(&monitor, &[]);
                    }
                }
                Done::Nothing | Done::Back(false) | Done::Framed(false) => {}
            }
        }
    }

    fn see_through(&mut self, window: Window, on: bool) {
        // an app that hangs is asked once, and not for every move of the mouse
        if window.is_see_through() != on && !(on && self.movers.is_late(window)) {
            self.run(window, move || window.set_see_through(on));
        }
    }

    /// Shows it again if it is minimised, and makes it the active one.
    fn bring_back(&mut self, window: Window) {
        if window.is_minimized() {
            self.run(window, move || window.unminimise());
        }
        window.activate();
    }

    /// The smallest size of the window. If its app does not answer, this is what it said last.
    fn least(&mut self, window: Window) -> (i32, i32) {
        if self.sized == Some(window) {
            // It is busy with its new size now, and the others should not have to wait for that. What it said
            // before can be from when it was larger.
            let (known, now) = (self.least.get(&window), window.place());
            let (width, height) = known.copied().unwrap_or_default();
            return (width.min(now.width()), height.min(now.height()));
        }
        if !self.movers.is_late(window) {
            if let Some(least) = window.least(Some(ANSWER)) {
                self.least.insert(window, least);
                return least;
            }
            log(&format!(
                "{}: does not say its smallest size",
                about(window)
            ));
            self.movers.run_later(window, move || {
                window.least(None).map_or(Done::Nothing, Done::Least)
            });
        }
        self.least.get(&window).copied().unwrap_or_default()
    }

    fn find_zones(&mut self) {
        for window in Window::all() {
            if !self.zoned.contains_key(&window) {
                self.find_zone(window);
            }
        }
    }

    /// Another desktop shows, or will in a moment.
    pub fn on_desktop(&self) {
        self.timer(DESKTOP_TIMER, Some(120));
    }

    pub fn on_desktop_end(&mut self) {
        self.timer(DESKTOP_TIMER, None);
        store::look(&mut self.settings);
        log(&format!("desktop {}", self.settings.desktop));
        self.growth = None;
        for window in Window::all() {
            // opened there while it did not show
            self.meet(window, false);
        }
        let late = std::mem::take(&mut self.late);
        let (here, late) = late.into_iter().partition(|window| window.is_here());
        self.late = late;
        let old = self.settings.clone();
        self.follow_these(&old, &here);
        // moved here from another desktop
        let desktop = self.settings.desktop.clone();
        self.zoned.retain(|window, zoned| {
            let known = !zoned.desktop.is_empty() && !desktop.is_empty();
            !known || zoned.desktop == desktop || !window.is_here()
        });
        self.find_zones();
        self.show_snapped();
        self.adapt();
        self.attend();
    }

    /// Every window loses its border, or gets it back.
    pub fn set_all(&mut self, on: bool) {
        let old = self.settings.clone();
        self.change(|settings| settings.all_borderless = on);
        self.follow_all(&old);
    }

    pub fn toggle_all(&mut self) {
        let on = !self.settings.all_borderless;
        self.set_all(on);
        log(&format!("all windows borderless: {on}"));
        if let Some(screen) = window::cursor_monitor() {
            let what = if on {
                "All windows are borderless"
            } else {
                "Borders are back"
            };
            self.announce(screen.area, what.to_owned());
        }
    }

    fn follow_all(&mut self, old: &Settings) {
        self.by_all.retain(|window| window.exists());
        let new = &self.settings;
        if old.all_borderless != new.all_borderless || old.bordered != new.bordered {
            let elsewhere = self.met.iter().copied();
            self.late
                .extend(elsewhere.filter(|window| !window.is_here()));
        }
        self.late.retain(|window| window.exists());
        self.follow_these(old, &HashSet::new());
    }

    /// The ones that are late did not follow a change from before.
    fn follow_these(&mut self, old: &Settings, late: &HashSet<Window>) {
        // from the back, so that windows that are maximized again keep their order
        for window in Window::all().into_iter().rev() {
            let now = all_wants(&self.settings, window);
            let before = if late.contains(&window) {
                !now
            } else {
                all_wants(old, window)
            };
            if now && !before {
                if window.is_minimized() {
                    // when it is back
                    self.met.remove(&window);
                } else if !window.is_borderless() {
                    self.uncover(window, false);
                }
            } else if before && !now && self.by_all.remove(&window) {
                let keeps = self
                    .profile(window)
                    .is_some_and(|profile| profile.borderless);
                if !keeps && window.is_borderless() {
                    let _ = self.toggle(window);
                }
            }
        }
    }

    /// Takes the border off because all windows lose it.
    fn uncover(&mut self, window: Window, is_new: bool) {
        // while an app opens it can still be setting its own size, so only the border is held
        let is_free = is_new && !window.is_maximized();
        let Some(place) = self.remove_border(window, is_new) else {
            log(&format!("{}: border stays", about(window)));
            return;
        };
        let how = if window.keeps_frame() {
            ", and keeps its own title bar"
        } else {
            ""
        };
        log(&format!("{}: borderless, as all are{how}", about(window)));
        self.by_all.insert(window);
        self.settle(window, (!is_free).then_some(place));
        if !is_new {
            self.show_borderless(window);
        }
    }

    /// After a change of the layout, the number of a zone can mean another place.
    fn follow_layout(&mut self, monitor: &Monitor) {
        let count = self.zones(monitor).len();
        let mut follow = self.snapped_on(monitor);
        follow.retain(|(_, zones)| self.settings.follow && zones.iter().all(|z| *z < count));
        let stay: HashSet<Window> = follow.iter().map(|window| window.0).collect();
        let separate = self.settings.per_desktop;
        self.zoned.retain(|window, zoned| {
            zoned.monitor != monitor.name || stay.contains(window) || separate && !window.is_here()
        });
        self.put_all(monitor, follow.into_iter().map(|window| window.0), true);
        // others can be right where the new layout has a zone
        self.find_zones();
        self.show_snapped();
        self.adapt();
    }

    /// The resolution or the taskbar changed.
    pub fn on_screen(&self) {
        self.timer(SCREEN_TIMER, Some(1000));
    }

    /// The same, for the monitors themselves. Windows can move windows until then.
    pub fn on_display(&mut self) {
        self.screens_change = true;
        self.on_screen();
    }

    pub fn on_screen_end(&mut self) {
        self.timer(SCREEN_TIMER, None);
        let had_change = std::mem::take(&mut self.screens_change);
        store::look(&mut self.settings);
        // if there is one monitor or more
        self.apply();
        for monitor in window::monitors() {
            let zones = self.zones(&monitor);
            let on_it = self.zoned.iter().filter(|z| z.1.monitor == monitor.name);
            let moved: Vec<(Window, Vec<usize>)> = on_it
                .filter(|(window, _)| window.exists() && !window.is_minimized() && window.is_here())
                .filter(|(window, zoned)| {
                    let place = zones::around(&zones, &zoned.zones);
                    // where it is can differ from its zone if it has a smallest size
                    place.is_some_and(|place| {
                        let now = window.place();
                        zones::fit(place, now.width(), now.height(), monitor.area) != now
                            || now.width() < place.width()
                            || now.height() < place.height()
                    })
                })
                .map(|(window, zoned)| (*window, zoned.zones.clone()))
                .collect();
            for (window, zones) in moved {
                self.snap(window, &monitor, zones);
            }
        }
        for window in self.held.keys().copied().collect::<Vec<_>>() {
            self.hold(window, had_change);
        }
        self.show_edges();
    }

    /// Windows in zones follow a change of the gaps, or of how zones make room.
    fn snap_again(&mut self, forget: bool) {
        for monitor in window::monitors() {
            let windows = self.snapped_on(&monitor).into_iter();
            self.put_all(&monitor, windows.map(|window| window.0), forget);
        }
    }

    /// Puts windows in the zones that they have already, where these are now. What they took more than
    /// that can be forgotten.
    fn put_all(&mut self, monitor: &Monitor, windows: impl Iterator<Item = Window>, forget: bool) {
        let windows: Vec<Window> = windows.filter(|window| window.exists()).collect();
        for window in &windows {
            if let Some(zoned) = self.zoned.get_mut(window).filter(|_| forget) {
                zoned.wants = Wants::default();
            }
            self.full.remove(window);
            self.held.remove(window);
        }
        self.arrange(monitor, &windows);
    }

    /// If zones make room for windows on this monitor. The zones of a canvas have no lines in common.
    fn is_dynamic(&self, monitor: &Monitor) -> bool {
        let layout = self.settings.layout(&monitor.name);
        self.settings.dynamic
            && self.settings.snapping
            && layout.is_some_and(|layout| !layout.is_canvas())
    }

    /// The windows that count for the zones of this monitor, always in the same order.
    fn in_zones(&self, monitor: &Monitor) -> Vec<(Window, Vec<usize>)> {
        let mut windows = self.snapped_on(monitor);
        windows.retain(|(window, _)| {
            let is_going = self.is_going(*window);
            // such as a video over the whole screen, which goes back to its zone after
            let covers = |place: Rect| place.covers(monitor.full);
            let is_full = covers(window.place())
                && !self
                    .zoned
                    .get(window)
                    .is_some_and(|zoned| covers(zoned.place));
            window.is_visible() && (is_going || !window.is_maximized() && !is_full)
        });
        windows.sort_by(|a, b| (&a.1, a.0.0).cmp(&(&b.1, b.0.0)));
        windows
    }

    /// This app is moving it right now.
    fn is_going(&self, window: Window) -> bool {
        let goes = |settling: &Settling| settling.window == window && settling.mover.is_some();
        self.settling.iter().any(goes)
    }

    /// The user or this app is moving windows, so where they are says nothing.
    fn is_busy(&self) -> bool {
        self.moving || self.drag.is_some() || self.resize.is_some() || self.sizing.is_some()
    }

    /// The zones make room for the windows that are in them now, if these are not the same as before.
    pub fn adapt(&mut self) {
        if !self.settings.dynamic || self.zoned.is_empty() && self.adapted.is_empty() {
            return;
        }
        for monitor in window::monitors() {
            let windows = self.in_zones(&monitor);
            let known = self.adapted.get(&monitor.name);
            if known.map_or(!windows.is_empty(), |known| known.windows != windows) {
                self.arrange(&monitor, &[]);
            }
        }
    }

    /// The same, but not while windows are on their way or can still go back. One that closed or is
    /// minimised does not come back by itself.
    pub fn adapt_if_still(&mut self) {
        let is_gone = |window: &Window| !window.is_visible() || window.is_minimized();
        let mut known = self.adapted.values().flat_map(|adapted| &adapted.windows);
        // the others do not wait for one whose app does not answer
        let settling = self.settling.iter().map(|settling| &settling.window);
        let mut moving = settling.chain(self.resized.keys());
        let is_still = moving.all(|window| self.movers.is_late(*window));
        if !self.is_busy() && (is_still || known.any(|(window, _)| is_gone(window))) {
            self.adapt();
        }
    }

    /// The smallest size that a window in a zone can get, with what it took by itself.
    fn need(&mut self, window: Window) -> Need {
        let has_sizes = window.has_sizes() && self.zoned.contains_key(&window);
        let least = has_sizes.then(|| self.least(window));
        let Some(zoned) = self.zoned.get(&window) else {
            return Need::default();
        };
        let size = if let Some(least) = least {
            let wants = zoned.wants.size;
            let floor = self.floors.get(&window);
            let floor = floor.filter(|floor| floor.said == (least, window.dpi()));
            let floor = floor.map_or((0, 0), |floor| floor.size);
            (
                least.0.max(wants.0).max(floor.0),
                least.1.max(wants.1).max(floor.1),
            )
        } else {
            let now = window.place();
            (now.width(), now.height())
        };
        Need {
            zones: zoned.zones.clone(),
            size,
            before: zoned.wants.before,
        }
    }

    /// Makes the zones fit the windows in them, and puts the windows where their zones are then. The new
    /// ones are not there yet, and always move.
    fn arrange(&mut self, monitor: &Monitor, new: &[Window]) {
        let base = self.base_zones(monitor);
        let is_dynamic = self.is_dynamic(monitor);
        let was_moved = self
            .adapted
            .remove(&monitor.name)
            .is_some_and(|adapted| adapted.zones != adapted.base);
        let mut windows: Vec<Window> = new.to_vec();
        if is_dynamic || was_moved {
            let others = self.in_zones(monitor).into_iter().map(|window| window.0);
            windows.extend(others.filter(|window| !new.contains(window)));
            windows.sort_by_key(|window| (self.zoned.get(window).map(|z| &z.zones), window.0));
        }
        let mut needs: Vec<Need> = windows.iter().map(|window| self.need(*window)).collect();
        for need in &mut needs {
            need.zones.retain(|zone| *zone < base.len());
            // no zone gets larger than the screen
            need.size.0 = need.size.0.min(monitor.area.width());
            need.size.1 = need.size.1.min(monitor.area.height());
        }
        let zones = match self.settings.layout(&monitor.name).filter(|_| is_dynamic) {
            Some(layout) => dynamic::adapt(&layout.parts(), &base, monitor.area, &needs),
            None => base.clone(),
        };
        if is_dynamic && zones != base {
            log(&format!("zones on {} are now {zones:?}", monitor.name));
        }
        let mut moves = Vec::new();
        for (window, need) in windows.iter().zip(&needs) {
            let Some(zone) = zones::around(&zones, &need.zones) else {
                continue;
            };
            // Some apps have a smallest size that is larger than the zone, such as RuneLite. Then it goes
            // where it ends up at once, else it is seen to jump there from the edge of the screen.
            let place = window.in_zone(zone);
            let size = (
                place.width().max(need.size.0),
                place.height().max(need.size.1),
            );
            let mut place = zones::fit(place, size.0, size.1, monitor.area);
            let is_new = new.contains(window);
            let now = window.place();
            // one that took its room by itself is there already
            if !is_new
                && (now.width(), now.height()) == size
                && now.covers(zone)
                && monitor.area.covers(now)
            {
                place = now;
            }
            let Some(zoned) = self.zoned.get_mut(window) else {
                continue;
            };
            // One pixel already shows as an overlap or a gap. Java apps can be off by that after they changed
            // their size.
            if is_new || place != zoned.place {
                zoned.place = place;
                moves.push((*window, place, is_new));
            }
            if zones == base {
                // a size that fits in the zone says nothing about the next time
                let fits = zones::around(&base, &need.zones).unwrap_or(zone);
                let wants = &mut zoned.wants.size;
                if wants.0 <= fits.width() {
                    wants.0 = 0;
                }
                if wants.1 <= fits.height() {
                    wants.1 = 0;
                }
            }
        }
        if is_dynamic {
            let mut windows: Vec<(Window, Vec<usize>)> = windows
                .iter()
                .filter_map(|window| Some((*window, self.zoned.get(window)?.zones.clone())))
                .collect();
            windows.sort_by(|a, b| (&a.1, a.0.0).cmp(&(&b.1, b.0.0)));
            let adapted = Adapted {
                base,
                zones,
                windows,
            };
            self.adapted.insert(monitor.name.clone(), adapted);
        }
        // the windows go first, as the edges between them depend on which ones are on their way
        for (window, place, is_new) in moves {
            let now = window.place();
            // A Java app is still busy with its new size, and could go back to the old one if it is moved now.
            if self.sized == Some(window) && now != place && now.is_near(place, dynamic::NEAR) {
                self.aside.insert(window);
            } else if is_new || self.is_going(window) || now != place {
                self.aside.remove(&window);
                self.put(window, place);
            }
        }
        self.show_snapped();
    }

    /// A window in a zone has another place or size.
    pub fn on_place(&mut self, window: Window) {
        if !window.is_minimized() {
            self.lower_floor(window, window.place());
        }
        if self.held.contains_key(&window) {
            // Java can set its own size once more after it was put back, from before it heard of that. Not all
            // tries at once, as an app can need a moment.
            let is_early = |s: &Settling| s.window == window && s.tries > TRIES - QUICK_TRIES;
            if self.settling.iter().any(is_early) {
                self.on_settle();
            } else {
                self.hold(window, false);
            }
            return;
        }
        let Some(zoned) = self.zoned.get(&window) else {
            return;
        };
        let (before, now) = (zoned.place, window.place());
        if !self.settings.dynamic || now == before {
            self.resized.remove(&window);
            return;
        }
        // One that is just being put there can still go back, and one that got to another place can be about to
        // change its size too.
        let has_size = dynamic::change(before, now) == Change::Size;
        self.settling
            .retain(|s| s.window != window || !(s.is_nudge && has_size));
        let is_settling = self.settling.iter().any(|s| s.window == window);
        if is_settling || self.is_busy() || self.movers.is_busy(window) || !has_size {
            self.look_later(window, QUIET);
            return;
        }
        let last = zoned.wants.changes.map(|(_, last)| last.elapsed());
        if last.is_some_and(|last| last < FOLLOWS) {
            self.look_later(window, FOLLOWS);
            return;
        }
        self.resized.remove(&window);
        if let Some(later) = self.follow_size(window) {
            self.look_later(window, later);
        }
    }

    fn look_later(&mut self, window: Window, wait: Duration) {
        if self.resized.is_empty() {
            self.timer(ADAPT_TIMER, Some(15));
        }
        self.resized.insert(window, Instant::now() + wait);
    }

    pub fn on_adapt(&mut self) {
        let now = Instant::now();
        let ready = self.resized.iter().filter(|(_, at)| **at <= now);
        let ready: Vec<Window> = ready.map(|(window, _)| *window).collect();
        for window in ready {
            // while it is held in its place it can still go back
            let is_going = self.settling.iter().any(|s| s.window == window);
            if self.is_busy() || is_going || self.movers.is_busy(window) {
                self.resized.insert(window, now + LATER);
                continue;
            }
            self.resized.remove(&window);
            if self.held.contains_key(&window) {
                self.hold(window, false);
            } else if let Some(later) = self.follow_size(window) {
                self.resized.insert(window, now + later);
            }
        }
        if self.resized.is_empty() {
            self.timer(ADAPT_TIMER, None);
        }
    }

    /// Looks at what an app did to its window in a zone. Gives how long that has to wait, if it does.
    fn follow_size(&mut self, window: Window) -> Option<Duration> {
        let zoned = self.zoned.get(&window)?;
        let mut monitors = window::monitors().into_iter();
        let monitor = monitors.find(|monitor| monitor.name == zoned.monitor)?;
        let now = window.place();
        let is_there = window.exists() && window.is_here() && !window.is_minimized();
        if !is_there
            || window.is_maximized()
            || now.covers(monitor.full)
            || !self.is_dynamic(&monitor)
        {
            return None;
        }
        let zone = zones::around(&self.base_zones(&monitor), &zoned.zones)?;
        match dynamic::change(zoned.place, now) {
            Change::None => {
                // It moved itself by a pixel or so. If it does that again and again it can stay there.
                let same =
                    (now.width(), now.height()) == (zoned.place.width(), zoned.place.height());
                let place = zoned.place;
                let nudges = zoned.wants.nudges;
                let nudges = nudges.filter(|(_, last)| last.elapsed() < IN_A_ROW);
                let count = nudges.map_or(0, |nudges| nudges.0);
                // The last bit of a change in many small steps. Otherwise it has a size that suits its app.
                let is_rest = zoned.wants.changes;
                let is_rest = is_rest.is_some_and(|(_, last)| last.elapsed() < TOO_OFTEN);
                let most = if same { NUDGES } else { u32::from(is_rest) };
                if self.aside.remove(&window) && now != place {
                    self.put(window, place);
                    self.hold_shortly(window, true);
                } else if now != place && count < most {
                    if let Some(zoned) = self.zoned.get_mut(&window) {
                        zoned.wants.nudges = Some((count + 1, Instant::now()));
                    }
                    self.put(window, place);
                    if is_rest {
                        self.hold_shortly(window, true);
                    }
                }
                return None;
            }
            Change::Moved => {
                // it left its zone, so the others can have the room
                self.adapt();
                return None;
            }
            Change::Size => {}
        }
        let (old, given) = (zoned.wants, zoned.place);
        let across = dynamic::wish(
            (old.size.0, old.before.0),
            given.width(),
            (now.left, now.right),
            (zone.left, zone.right),
        );
        let down = dynamic::wish(
            (old.size.1, old.before.1),
            given.height(),
            (now.top, now.bottom),
            (zone.top, zone.bottom),
        );
        let (size, before) = ((across.0, down.0), (across.1, down.1));
        if (size, before) == (old.size, old.before) {
            // it only got smaller than its zone
            return None;
        }
        let changes = old.changes.filter(|(_, last)| last.elapsed() < IN_A_ROW);
        let count = changes.map_or(0, |changes| changes.0);
        let (own, last) = ((now.width(), now.height()), old.asked.0);
        let way = ((own.0 - last.0).signum(), (own.1 - last.1).signum());
        let goes_on = count > 0 && way == old.asked.1 && way != (0, 0);
        if let Some((_, last)) = changes
            && !goes_on
            && count >= SIZES
            && last.elapsed() < TOO_OFTEN
        {
            return Some(TOO_OFTEN);
        }
        log(&format!(
            "{}: changed its size, {given:?} to {now:?}",
            about(window)
        ));
        if let Some(zoned) = self.zoned.get_mut(&window) {
            zoned.place = now;
            zoned.wants = Wants {
                size,
                before,
                changes: Some((count + u32::from(!goes_on), Instant::now())),
                asked: (own, way),
                nudges: None,
            };
        }
        self.sized = Some(window);
        self.arrange(&monitor, &[]);
        self.sized = None;
        if self.aside.contains(&window) {
            self.look_later(window, QUIET);
        } else {
            self.hold_shortly(window, false);
        }
        None
    }

    /// The user can have it change its size again soon.
    fn hold_shortly(&mut self, window: Window, is_nudge: bool) {
        if let Some(settling) = self.settling.iter_mut().find(|s| s.window == window) {
            settling.hold = SETTLE_OWN;
            settling.is_nudge = is_nudge;
        }
    }

    /// These windows did not get as small as they should. Their app did not say so before.
    fn follow_refused(&mut self, refused: Vec<(Window, Rect, Rect)>) {
        for (window, place, now) in refused {
            let Some(zoned) = self.zoned.get(&window) else {
                continue;
            };
            let mut monitors = window::monitors().into_iter();
            let monitor = monitors.find(|monitor| monitor.name == zoned.monitor);
            let Some(monitor) = monitor.filter(|monitor| self.is_dynamic(monitor)) else {
                continue;
            };
            let Some(zoned) = self.zoned.get_mut(&window) else {
                continue;
            };
            if now.width() > place.width() {
                zoned.wants.size.0 = now.width();
            }
            if now.height() > place.height() {
                zoned.wants.size.1 = now.height();
            }
            self.arrange(&monitor, &[]);
        }
    }

    /// A window stayed larger than it should be, twice. The next time it goes where it fits at once.
    fn learn_floor(&mut self, window: Window, place: Rect, now: Rect) {
        let said = (self.least(window), window.dpi());
        let floor = self
            .floors
            .entry(window)
            .or_insert(Floor { size: (0, 0), said });
        if floor.said != said {
            *floor = Floor { size: (0, 0), said };
        }
        if now.width() > place.width() {
            floor.size.0 = now.width();
        }
        if now.height() > place.height() {
            floor.size.1 = now.height();
        }
        log(&format!(
            "{}: does not get smaller than {:?}",
            about(window),
            floor.size
        ));
    }

    /// It is smaller than that by now.
    fn lower_floor(&mut self, window: Window, now: Rect) {
        if let Some(floor) = self.floors.get_mut(&window) {
            floor.size.0 = floor.size.0.min(now.width());
            floor.size.1 = floor.size.1.min(now.height());
        }
    }

    fn show_snapped(&mut self) {
        keys::set_snapped(self.zoned.keys().copied().collect());
        self.held.retain(|window, held| {
            window.exists() && (held.fills != Fills::Zones || self.zoned.contains_key(window))
        });
        let watched = self.zoned.keys().filter(|_| self.settings.dynamic);
        self.watch
            .set(watched.chain(self.held.keys()).copied().collect());
        self.square();
        self.show_edges();
    }

    /// Windows in zones have square corners, and get theirs back outside of them.
    fn square(&mut self) {
        let on = self.settings.square;
        let wanted: HashSet<Window> = self.zoned.keys().copied().filter(|_| on).collect();
        for window in wanted.difference(&self.squared) {
            window.set_square(true);
        }
        for window in self.squared.difference(&wanted) {
            window.set_square(false);
        }
        self.squared = wanted;
    }

    /// The user put the window in these zones, or took it out of them.
    fn note_place(&mut self, window: Window, monitor: &Monitor, zones: &[usize]) {
        let Some(app) = window.app().filter(|_| self.settings.reopen) else {
            return;
        };
        let layout = self.settings.layouts[self.settings.number(&monitor.name)].as_ref();
        let changed = match layout {
            _ if window.is_owned() => return,
            Some(layout) if !zones.is_empty() => {
                self.places.set(&app, &monitor.name, layout, zones)
            }
            _ => self.places.forget(&app),
        };
        if changed {
            store::save_places(&self.places);
        }
    }

    /// An app that opens goes to the zone that it was in last. More windows of an app that has
    /// one in a zone already stay where they open.
    fn reopen(&mut self, window: Window) -> bool {
        let settings = &self.settings;
        if !settings.reopen
            || !settings.snapping
            || !window.is_normal()
            || window.is_owned()
            || (settings.only_borderless && !window.is_borderless())
        {
            return false;
        }
        let Some(app) = window.app().filter(|app| !settings.is_never(app)) else {
            return false;
        };
        let same = |other: &&Window| {
            **other != window && other.exists() && other.app().as_ref() == Some(&app)
        };
        if self.zoned.keys().any(|other| same(&other)) {
            return false;
        }
        let Some(place) = self.places.of(&app).cloned() else {
            return false;
        };
        let monitors = window::monitors().into_iter();
        let Some(monitor) = monitors.into_iter().find(|m| m.name == place.monitor) else {
            return false;
        };
        let layout = settings.layouts[settings.number(&monitor.name)].as_ref();
        let is_same = layout.is_some_and(|layout| settings::value(layout) == place.layout);
        let count = self.zones(&monitor).len();
        let fits = is_same && place.zones.iter().all(|zone| *zone < count);
        if fits {
            log(&format!("{}: back to {:?}", about(window), place.zones));
            self.snap(window, &monitor, place.zones);
        }
        fits
    }

    /// For a window that was in a zone before this app started.
    fn find_zone(&mut self, window: Window) {
        let never = |app: String| self.settings.is_never(&app);
        if !window.is_app() || window.is_minimized() || window.app().is_none_or(never) {
            return;
        }
        let Some(monitor) = window.monitor() else {
            return;
        };
        let place = window.place();
        let near = |a: i32, b: i32| (a - b).abs() <= 3;
        let zones = self.base_zones(&monitor);
        let zone = zones.iter().position(|zone| {
            near(zone.left, place.left)
                && near(zone.top, place.top)
                && near(zone.right, place.right)
                && near(zone.bottom, place.bottom)
        });
        if let Some(zone) = zone {
            let zoned = Zoned {
                monitor: monitor.name,
                desktop: self.settings.desktop.clone(),
                zones: vec![zone],
                place,
                before: None,
                wants: Wants::default(),
            };
            self.zoned.insert(window, zoned);
        }
    }

    /// Windows that are still in their zones on this monitor.
    fn snapped_on(&self, monitor: &Monitor) -> Vec<(Window, Vec<usize>)> {
        let windows = self.zoned.iter().filter(|z| z.1.monitor == monitor.name);
        windows
            .map(|zoned| *zoned.0)
            .filter(|window| window.exists() && !window.is_minimized() && window.is_here())
            .map(|window| (window, self.current(window, monitor)))
            .filter(|(_, zones)| !zones.is_empty())
            .collect()
    }

    /// Puts something to grab over every edge between snapped windows.
    pub fn show_edges(&mut self) {
        // the handle that is dragged has to stay
        if self.resize.is_some() {
            return;
        }
        self.edges.clear();
        let mut places = Vec::new();
        for monitor in window::monitors() {
            let Some(layout) = self.settings.layout(&monitor.name) else {
                continue;
            };
            // the zones of a canvas have no edges in common
            if !self.settings.snapping || layout.is_canvas() {
                continue;
            }
            let parts = layout.parts();
            let offsets = self.offsets(&monitor);
            let snapped = self.snapped_on(&monitor);
            let windows: Vec<(Window, Rect)> = snapped
                .iter()
                .filter_map(|(window, zones)| Some((*window, zones::around(&parts, zones)?)))
                .collect();
            let areas: Vec<Rect> = windows.iter().map(|window| window.1).collect();
            for side in edit::sides(&areas) {
                let beside: Vec<Window> = windows
                    .iter()
                    .filter(|window| edit::sides(&[window.1]).iter().any(|s| side.has(s)))
                    .map(|window| window.0)
                    .collect();
                let Some(highest) = Window::highest(&beside) else {
                    continue;
                };
                let moved = dynamic::side_offset(&parts, &offsets, &side);
                let place = side_place(&side, monitor.area, self.settings.space, moved);
                places.push((place, highest));
                self.edges.push(Edge {
                    monitor: monitor.clone(),
                    side,
                    windows: beside,
                });
            }
        }
        self.handles.show(&places);
    }

    pub fn on_grab(&mut self, handle: usize) {
        let Some(index) = self.handles.index(handle) else {
            return;
        };
        let Some(edge) = self.edges.get(index) else {
            return;
        };
        let (monitor, count) = (edge.monitor.clone(), edge.windows.len());
        let Some(layout) = self.settings.layout(&monitor.name) else {
            return;
        };
        let (side, zones) = (edge.side, layout.parts());
        let middle = i32::midpoint(side.from, side.to);
        let Some(line) = edit::line(&zones, side.upright, side.at, middle, 0) else {
            return;
        };
        let places = self.zones(&monitor);
        let mut offsets = self.offsets(&monitor);
        let moved = dynamic::side_offset(&zones, &offsets, &side).0;
        let windows: Vec<(Window, Vec<usize>, Rect)> = self
            .snapped_on(&monitor)
            .into_iter()
            .filter_map(|(window, chosen)| {
                let place = zones::around(&places, &chosen)?;
                Some((window, chosen, place))
            })
            .collect();
        let gap = self.settings.space / 2;
        let (mut least, mut most) = (i32::MIN, i32::MAX);
        for (window, chosen, place) in &windows {
            let Some(part) = zones::around(&zones, chosen) else {
                continue;
            };
            let smallest = self.least(*window);
            let (start, end, from, to, smallest) = if side.upright {
                (part.left, part.right, place.left, place.right, smallest.0)
            } else {
                (part.top, part.bottom, place.top, place.bottom, smallest.1)
            };
            if end == line.at {
                least = least.max(from + smallest + gap);
            }
            if start == line.at {
                most = most.min(to - smallest - gap);
            }
        }
        let cursor = window::cursor();
        let cursor = if side.upright { cursor.x } else { cursor.y };
        for (window, _, _) in &windows {
            self.settling.retain(|settling| settling.window != *window);
        }
        log(&format!(
            "resize on {}: {side:?}, {} windows, {least} to {most}",
            monitor.name, count
        ));
        // where it is now is where it starts from
        dynamic::forget_line(&mut offsets, &line);
        let outline = self.settings.outline;
        keys::set_outlines(outline);
        let all = windows.iter().map(|window| window.0);
        let slow = all.clone();
        let slow = slow.filter(|w| self.movers.is_late(*w) || self.movers.is_busy(*w));
        let slow = slow.collect();
        let movers = all.map(|window| (window, self.movers.mover(window)));
        let movers = movers.collect();
        self.resize = Some(Resize {
            grip: cursor - pixel(side.at, side.upright, monitor.area) - moved,
            start: Some(cursor),
            offsets,
            monitor,
            side: (index, side),
            line,
            zones,
            limits: (least, most),
            follow: HashSet::new(),
            mover: Together::new(movers, slow),
            outline: outline.then(|| windows.iter().map(|window| window.2).collect()),
            windows,
            moved: false,
        });
        self.timer(RESIZE_TIMER, Some(15));
    }

    pub fn on_resize(&mut self) {
        let space = self.settings.space;
        let Some(resize) = &mut self.resize else {
            self.timer(RESIZE_TIMER, None);
            return;
        };
        let (upright, area) = (resize.line.upright, resize.monitor.area);
        let cursor = window::cursor();
        let (cursor, start, size) = if upright {
            (cursor.x, area.left, area.width())
        } else {
            (cursor.y, area.top, area.height())
        };
        let (least, most) = resize.limits;
        // the windows are as small as they get already
        if least > most || resize.start == Some(cursor) {
            return;
        }
        resize.start = None;
        let to = (cursor - resize.grip).clamp(least, most);
        if to == pixel(resize.line.at, upright, area) {
            return;
        }
        // rounded up, as a pixel is made of it by rounding down
        let part = (i64::from(to - start) * i64::from(FULL) + i64::from(size) - 1)
            .div_euclid(i64::from(size));
        edit::move_line(&mut resize.zones, &mut resize.line, part as i32);
        let places = Layout::Custom(resize.zones.clone()).zones(area, space);
        let places = dynamic::with_offsets(&places, &resize.offsets);
        let (handle, side) = &mut resize.side;
        side.at = resize.line.at;
        let moved = dynamic::side_offset(&resize.zones, &resize.offsets, side);
        self.handles
            .follow(*handle, side_place(side, area, space, moved));
        let mut moved = Vec::new();
        for (window, chosen, place) in &mut resize.windows {
            if let Some(new) = zones::around(&places, chosen)
                && new != *place
            {
                *place = new;
                moved.push(*window);
            }
        }
        resize.moved |= !moved.is_empty();
        resize.follow.extend(moved);
        if resize.outline.is_none() && resize.moved {
            let all = resize.windows.iter();
            let all = all.filter(|(window, _, _)| resize.follow.contains(window));
            let all = all.map(|(window, _, place)| (*window, window.in_zone(*place)));
            resize.mover.go(all.collect());
        }
        if let Some(before) = &resize.outline {
            let changed = resize.windows.iter().zip(before);
            let changed = changed.filter(|((_, _, place), before)| place != *before);
            let places = changed.map(|((window, _, place), _)| window.in_zone(*place));
            self.overlay.show_places(area, places.collect());
        }
    }

    fn hide_outlines(&mut self) {
        keys::set_outlines(false);
        self.overlay.hide();
    }

    /// Esc: the windows keep the sizes that they have.
    pub fn on_cancel(&mut self) {
        if self
            .resize
            .take_if(|resize| resize.outline.is_some())
            .is_some()
        {
            self.timer(RESIZE_TIMER, None);
            // the one that was dragged goes back
            self.show_edges();
        }
        if self
            .sizing
            .take_if(|sizing| sizing.outline.is_some())
            .is_some()
        {
            self.timer(SIZE_TIMER, None);
            self.attend();
        }
        self.hide_outlines();
    }

    pub fn on_let_go(&mut self) {
        self.on_resize();
        self.timer(RESIZE_TIMER, None);
        let resize = self.resize.take();
        if resize.as_ref().is_some_and(|r| r.outline.is_some()) {
            self.hide_outlines();
        }
        let Some(resize) = resize.filter(|resize| resize.moved) else {
            return;
        };
        if resize.outline.is_none() {
            resize.mover.finish(Instant::now() + ARRIVE);
            let count = resize.follow.len();
            log(&format!(
                "{count} windows at the edge: {}",
                resize.mover.about()
            ));
        }
        let (monitor, line) = (resize.monitor, resize.line);
        // the user says how large the windows at this line are
        for (window, chosen, _) in &resize.windows {
            let is_at = |zone: &usize| line.before.contains(zone) || line.after.contains(zone);
            if let Some(zoned) = self.zoned.get_mut(window)
                && chosen.iter().any(is_at)
            {
                let (size, before) = (&mut zoned.wants.size, &mut zoned.wants.before);
                if line.upright {
                    (size.0, before.0) = (0, 0);
                } else {
                    (size.1, before.1) = (0, 0);
                }
            }
        }
        let zones = resize.zones;
        self.change(|settings| settings.resize(&monitor.name, Some(zones)));
        self.growth = None;
        let windows = resize.windows.into_iter().map(|window| window.0);
        self.put_all(&monitor, windows, false);
    }

    /// Goes back to the sizes of the layout.
    pub fn on_reset(&mut self, handle: usize) {
        let edge = self.handles.index(handle);
        let Some(edge) = edge.and_then(|index| self.edges.get(index)) else {
            return;
        };
        let monitor = edge.monitor.clone();
        let snapped = self.snapped_on(&monitor);
        self.change(|settings| settings.resize(&monitor.name, None));
        log(&format!("sizes back on {}", monitor.name));
        self.put_all(&monitor, snapped.into_iter().map(|window| window.0), true);
    }

    /// Changes one setting. The file is read first, so that edits in it stay.
    pub fn change(&mut self, change: impl FnOnce(&mut Settings)) {
        self.settings = store::load();
        change(&mut self.settings);
        store::save(&self.settings);
        self.saved = store::saved();
        self.apply();
        ui::tell_window(self.main);
    }

    fn timer(&self, timer: usize, every: Option<u32>) {
        unsafe {
            match every {
                Some(every) => {
                    SetTimer(Some(self.main), timer, every, None);
                }
                None => {
                    let _ = KillTimer(Some(self.main), timer);
                }
            }
        }
    }

    /// The zones with room for the windows in them.
    fn zones(&self, monitor: &Monitor) -> Vec<Rect> {
        let base = self.base_zones(monitor);
        // the layout or the screen can have changed since
        let adapted = self.adapted.get(&monitor.name);
        match adapted.filter(|adapted| adapted.base == base) {
            Some(adapted) => adapted.zones.clone(),
            None => base,
        }
    }

    /// How far the sides of these zones are from where the layout has them.
    fn offsets(&self, monitor: &Monitor) -> Vec<Rect> {
        dynamic::offsets(&self.base_zones(monitor), &self.zones(monitor))
    }

    /// The zones as the layout has them.
    fn base_zones(&self, monitor: &Monitor) -> Vec<Rect> {
        let layout = self.settings.layout(&monitor.name);
        layout.map_or(Vec::new(), |layout| {
            layout.zones(monitor.area, self.settings.space)
        })
    }

    /// Puts the window there, and holds it there for a moment.
    fn put(&mut self, window: Window, place: Rect) {
        log(&format!("{}: to {place:?}", about(window)));
        self.settle(window, Some(place));
        let loses_border = self.bare.remove(&window).is_some();
        if let Some(settling) = self.settling.last_mut() {
            let mover = self.movers.mover(window);
            mover.go(if loses_border {
                To::Borderless(place, self.settings.black_outline)
            } else {
                To::Place(place)
            });
            settling.mover = Some(mover);
            settling.loses_border = loses_border;
        }
    }

    /// The user takes over: moves the window, or changes its size.
    pub fn let_go(&mut self, window: Window) {
        self.settling.retain(|settling| settling.window != window);
    }

    fn settle(&mut self, window: Window, place: Option<Rect>) {
        self.settling.retain(|settling| settling.window != window);
        self.settling.push(Settling {
            window,
            place,
            outside: None,
            until: Instant::now() + SETTLE,
            hold: SETTLE,
            tries: TRIES,
            mover: None,
            loses_border: false,
            waits: false,
            last: None,
            is_nudge: false,
        });
        self.timer(SETTLE_TIMER, Some(30));
    }

    pub fn on_settle(&mut self) {
        let settled: Vec<Window> = self.settling.iter().map(|s| s.window).collect();
        let (mut refused, mut stayed) = (Vec::new(), Vec::new());
        let (mut arrived, mut back, mut bare) = (false, Vec::new(), Vec::new());
        // that did not stay over their monitor, although they were put back more than once
        let mut insisted = Vec::new();
        self.settling.retain_mut(|settling| {
            let window = settling.window;
            let is_busy = self.movers.is_busy(window);
            let late = if settling.mover.is_some() || is_busy {
                LATE
            } else {
                Duration::ZERO
            };
            if Instant::now() > settling.until + late || !window.exists() || window.is_minimized() {
                return false;
            }
            if let Some(mover) = &settling.mover {
                if !mover.is_idle() || is_busy {
                    return true;
                }
                log(&format!(
                    "{}: now {:?}, {}",
                    about(window),
                    window.place(),
                    mover.about()
                ));
                settling.mover = None;
                settling.until = Instant::now() + settling.hold;
                arrived = true;
                if std::mem::take(&mut settling.loses_border) {
                    bare.push(window);
                }
            }
            if is_busy {
                // its app does not answer
                settling.waits = true;
                return true;
            }
            if std::mem::take(&mut settling.waits) {
                settling.until = Instant::now() + settling.hold;
            }
            if window.has_frame() {
                let keep = move || Done::Back(window.keep_borderless());
                match self.movers.run(window, keep) {
                    Some(Done::Back(true)) => back.push(window),
                    Some(_) => {}
                    None => return true,
                }
            }
            if let Some(place) = settling.outside {
                if window.is_maximized() {
                    return false;
                }
                if window.outside() != place {
                    log(&format!("{}: was {:?}", about(window), window.outside()));
                    self.movers.run(window, move || {
                        window.move_outside(place);
                        Done::Nothing
                    });
                    settling.tries -= 1;
                }
                return settling.tries > 0;
            }
            let now = window.place();
            if settling.place == Some(now) {
                settling.last = None;
            }
            let is_held = self.held.contains_key(&window);
            if let Some(place) = settling.place
                && now != place
            {
                log(&format!("{}: was {now:?}", about(window)));
                let too_large = now.width() > place.width() || now.height() > place.height();
                let is_same = settling.last.replace(now) == Some(now);
                if too_large && is_same && !is_held && settling.tries == TRIES - 2 {
                    stayed.push((window, place, now));
                }
                if too_large
                    && !is_held
                    && settling.tries == TRIES - 2
                    && let Some(monitor) = window.monitor()
                {
                    // it has a smallest size
                    let (width, height) = (
                        now.width().max(place.width()),
                        now.height().max(place.height()),
                    );
                    let fit = zones::fit(place, width, height, monitor.area);
                    settling.place = Some(fit);
                    if let Some(zoned) = self.zoned.get_mut(&window) {
                        zoned.place = fit;
                        refused.push((window, place, now));
                    }
                }
                let place = settling.place.unwrap_or(place);
                self.movers.run(window, move || {
                    window.move_to(place);
                    Done::Nothing
                });
                settling.tries -= 1;
                if is_held && is_same && settling.tries == 0 {
                    insisted.push(window);
                }
            }
            settling.tries > 0
        });
        for (window, place, now) in stayed {
            self.learn_floor(window, place, now);
        }
        for window in bare {
            self.learn_frame(window);
        }
        for window in back {
            self.came_back(window);
        }
        self.follow_refused(refused);
        if arrived {
            ui::tell_window(self.main);
        }
        for window in insisted {
            if let Some(held) = self.held.get_mut(&window) {
                held.reached = Some(window.place());
            }
        }
        for window in settled {
            // its app can have changed it at the very end
            if self.held.contains_key(&window) && !self.settling.iter().any(|s| s.window == window)
            {
                self.hold(window, false);
            }
        }
        if self.settling.is_empty() {
            self.timer(SETTLE_TIMER, None);
            self.show_edges();
        }
    }

    /// Nothing tells when an app changes the border of its window, so this always looks.
    pub fn on_frame_look(&mut self) {
        self.looks = self.looks.wrapping_add(1);
        if self.looks.is_multiple_of(COLOR_LOOKS) {
            self.color_all();
        }
        self.met.retain(|window| window.exists());
        self.framed.retain(|window, _| window.exists());
        self.floors.retain(|window, _| window.exists());
        self.aside.retain(|window| window.exists());
        self.corrected.retain(|window| window.exists());
        self.end_opening();
        self.movers.forget_closed();
        self.least.retain(|window, _| window.exists());
        // the others are looked at when their app goes on
        let mut met: Vec<Window> = self.met.iter().copied().collect();
        met.retain(|window| !self.movers.is_busy(*window));
        for window in met.clone() {
            self.look_at(window);
        }
        for window in met.clone() {
            let is_held = self.settling.iter().any(|s| s.window == window);
            if !is_held && !self.is_busy() && window.needs_frame() {
                let black_outline = self.settings.black_outline;
                let check = move || Done::Framed(window.check_own_frame(black_outline));
                if self.ask(window, check) == Some(Done::Framed(true)) {
                    self.framed_again(window);
                }
            }
        }
        met.retain(|window| !self.movers.is_busy(*window));
        for window in met.clone() {
            self.look_if_filled(window);
        }
        for window in met {
            // such as a browser that shows the title bar of Windows from now on
            if !self.corrected.contains(&window) && !self.is_busy() && window.stop_keeping() {
                self.corrected.insert(window);
                log(&format!("{}: has a normal title bar now", about(window)));
                self.color(window);
            }
        }
        self.save_frames();
        // nothing tells either when a window behind the others closes
        self.adapt_if_still();
    }

    /// Its app leaves room for a frame since a moment ago, so it has that again.
    fn framed_again(&mut self, window: Window) {
        log(&format!("{}: keeps its own title bar", about(window)));
        self.tried.insert(window);
        self.learn_frame(window);
        // the change of its frame can move it
        let place = self.zoned.get(&window).map(|zoned| zoned.place);
        if let Some(place) = place {
            self.put(window, place);
        }
    }

    fn save_frames(&mut self) {
        if self.frames.take_new() {
            store::save_frames(&self.frames);
        }
    }

    /// If this window keeps its frame, as far as that is known before its border goes.
    fn keeps_frame(&mut self, window: Window) -> bool {
        if self.corrected.contains(&window) || !window.has_own_title() {
            return false;
        }
        if window.is_chromium() {
            return true;
        }
        let known = window.app().and_then(|app| self.frames.keeps(&app));
        if known.is_none() {
            self.tried.insert(window);
        }
        known.unwrap_or(false)
    }

    /// The border of this window went, and Windows gave its frame back if it had to. The next time this is
    /// known before. Apps made with Chromium are known anyway.
    fn learn_frame(&mut self, window: Window) {
        let keeps = window.keeps_frame();
        let is_new = self.tried.remove(&window) || keeps;
        if let Some(app) = window.app().filter(|_| is_new && !window.is_chromium()) {
            self.frames.set_keeps(&app, keeps);
        }
        if keeps {
            log(&format!("{}: keeps its frame", about(window)));
        }
        self.color(window);
    }

    /// Windows shows that the border is gone, for a window that did not move at the same time.
    fn show_borderless(&mut self, window: Window) {
        if let Some(place) = self.bare.remove(&window) {
            let black_outline = self.settings.black_outline;
            let show = move || {
                window.show_borderless(place, black_outline);
                Done::Bare
            };
            if self.ask(window, show).is_some() {
                self.learn_frame(window);
            }
        }
    }

    /// From now on its app can put its border back.
    fn opens(&mut self, window: Window) {
        let app = window.app();
        let is_known = app.is_some_and(|app| self.frames.returns(&app));
        if is_known {
            // so that it is black when it comes back
            self.framed.insert(window, (1, Instant::now()));
            self.timer(BACK_TIMER, Some(10));
        }
        let opening = Opening {
            since: Instant::now(),
            is_known,
            times: 0,
        };
        self.opening.insert(window, opening);
    }

    /// The app put the border of this window back, and it is off again.
    fn came_back(&mut self, window: Window) {
        let Some(opening) = self.opening.get_mut(&window) else {
            return;
        };
        opening.times += 1;
        if opening.times == 1 {
            log(&format!("{}: its border was back", about(window)));
            if let Some(app) = window.app() {
                self.frames.set_returns(&app, true);
            }
        }
    }

    /// Takes the border off again, if its app put it back.
    fn keep_borderless(&mut self, window: Window) {
        if window.has_frame() {
            let keep = move || Done::Back(window.keep_borderless());
            if self.ask(window, keep) == Some(Done::Back(true)) {
                self.came_back(window);
            }
        }
    }

    /// Closely, for the ones that are known to put their border back.
    pub fn on_back_look(&mut self) {
        let is_due = |opening: &Opening| {
            opening.is_known && opening.times < OPENING_TRIES && opening.since.elapsed() < OPENING
        };
        let due = self.opening.iter().filter(|(_, opening)| is_due(opening));
        let due: Vec<Window> = due.map(|(window, _)| *window).collect();
        if due.is_empty() {
            self.timer(BACK_TIMER, None);
        }
        for window in due {
            if !window.is_minimized() && !self.movers.is_busy(window) {
                self.keep_borderless(window);
            }
        }
    }

    /// For the ones that have opened by now. An app that no longer puts its border back is forgotten.
    fn end_opening(&mut self) {
        let frames = &mut self.frames;
        self.opening.retain(|window, opening| {
            let is_open = opening.since.elapsed() >= OPENING;
            if is_open
                && opening.is_known
                && opening.times == 0
                && let Some(app) = window.app()
            {
                frames.set_returns(&app, false);
            }
            !is_open && window.exists()
        });
    }

    /// The settings, the title or the profile can have changed.
    fn color_all(&mut self) {
        self.black.retain(|window| window.exists());
        self.refused.retain(|window| window.exists());
        for window in self.met.clone() {
            if window.exists() {
                self.color(window);
            }
        }
    }

    /// Takes the border of the window off again if the app put it back.
    fn look_at(&mut self, window: Window) {
        if !self.met.contains(&window) || !window.has_frame() || window.is_minimized() {
            return;
        }
        let (times, last) = self
            .framed
            .get(&window)
            .copied()
            .unwrap_or((0, Instant::now()));
        if times > FRAME_TRIES {
            return;
        }
        let times = if last.elapsed() > IN_A_ROW {
            1
        } else {
            times + 1
        };
        self.framed.insert(window, (times, Instant::now()));
        // so that it is hard to see until it is gone, and also when it stays
        self.color(window);
        if times > FRAME_TRIES {
            log(&format!("{}: keeps its frame", about(window)));
        } else {
            log(&format!("{}: its frame was back", about(window)));
            self.keep_borderless(window);
        }
    }

    /// The zones that the window is in, if nothing else has moved it since.
    fn current(&self, window: Window, monitor: &Monitor) -> Vec<usize> {
        let zoned = self.zoned.get(&window);
        let zoned = zoned.filter(|zoned| zoned.monitor == monitor.name);
        zoned
            .filter(|_| self.is_snapped(window))
            .map_or(Vec::new(), |zoned| zoned.zones.clone())
    }

    fn is_snapped(&self, window: Window) -> bool {
        let moves = |settling: &Settling| settling.window == window && settling.mover.is_some();
        if self.settling.iter().any(moves) {
            return self.zoned.contains_key(&window);
        }
        let place = window.place();
        // an app with a smallest size can be larger than its zone
        self.zoned.get(&window).is_some_and(|zoned| {
            (zoned.place.left - place.left).abs() <= 3 && (zoned.place.top - place.top).abs() <= 3
        })
    }

    fn snap(&mut self, window: Window, monitor: &Monitor, chosen: Vec<usize>) {
        let Some(place) = zones::around(&self.zones(monitor), &chosen) else {
            return;
        };
        self.zoned.retain(|window, _| window.exists());
        let before = if self.is_snapped(window) {
            self.zoned.get(&window).and_then(|zoned| zoned.before)
        } else {
            let now = self.bare.get(&window).copied();
            let now = now.unwrap_or_else(|| window.place());
            // the whole screen is no size to go back to
            (now.width() < monitor.area.width()).then_some((now.width(), now.height()))
        };
        let zoned = Zoned {
            before,
            monitor: monitor.name.clone(),
            desktop: self.settings.desktop.clone(),
            zones: chosen,
            place,
            wants: Wants::default(),
        };
        self.zoned.insert(window, zoned);
        self.full.remove(&window);
        self.held.remove(&window);
        self.arrange(monitor, &[window]);
        // it can come from another monitor
        self.adapt();
    }

    fn release(&mut self, window: Window) {
        self.zoned.remove(&window);
        self.settling.retain(|settling| settling.window != window);
        self.show_snapped();
        self.adapt();
    }

    pub fn on_snap(&mut self, direction: Direction, grow: bool) {
        let Some(window) = Window::active().filter(|window| window.is_app()) else {
            return;
        };
        if window.is_minimized() {
            // it can still be the active one, if there is no other
            if direction == Direction::Up && !grow {
                self.bring_back(window);
            }
            return;
        }
        let Some(monitor) = window.monitor() else {
            return;
        };
        self.forget_lowered();
        let zones = self.zones(&monitor);
        let current: Vec<usize> = self.current(window, &monitor);
        let current: Vec<usize> = current.into_iter().filter(|z| *z < zones.len()).collect();
        let place = window.place();
        let taken = self.taken(window, &monitor);
        let before = self.growth.take();
        log(&format!(
            "{}: {direction:?}, grow: {grow}, from {place:?}, zones {current:?}, taken {taken:?}",
            about(window)
        ));
        if grow {
            let before = before.filter(|before| before.0 == window && !current.is_empty());
            let growth = before.map(|before| before.1);
            if let Some((chosen, growth)) =
                zones::grow(&zones, place, &current, growth.clone(), direction)
            {
                self.growth = Some((window, growth));
                self.note_place(window, &monitor, &chosen);
                self.snap(window, &monitor, chosen);
            } else {
                self.growth = growth.map(|growth| (window, growth));
            }
        } else if direction == Direction::Down && !current.is_empty() {
            // as in Windows, it does not start again at the top
            let here = zones::lower(&zones, &current, &taken).map(|zone| (monitor.clone(), zone));
            if let Some((monitor, zone)) = here.or_else(|| self.below(window, &monitor)) {
                self.note_place(window, &monitor, &[zone]);
                self.snap(window, &monitor, vec![zone]);
            } else if window.minimise() {
                log("minimised");
                self.lowered = Some((window, Instant::now()));
                keys::set_lowered(true);
            }
        } else if let Some((monitor, zone)) = self
            .settings
            .across
            .then(|| self.next_across(window, &monitor, &current, direction, true))
            .flatten()
        {
            self.note_place(window, &monitor, &[zone]);
            self.snap(window, &monitor, vec![zone]);
        } else if let Some(zone) =
            zones::next(&zones, monitor.area, place, &current, &taken, direction)
        {
            self.note_place(window, &monitor, &[zone]);
            self.snap(window, &monitor, vec![zone]);
        }
    }

    /// The active window trades places with the one in the next zone. Without one there it just moves.
    pub fn on_swap(&mut self, direction: Direction) {
        let Some(window) = Window::active().filter(|window| window.is_app()) else {
            return;
        };
        let Some(monitor) = window.monitor().filter(|_| !window.is_minimized()) else {
            return;
        };
        self.forget_lowered();
        let zones = self.zones(&monitor);
        let mut current = self.current(window, &monitor);
        current.retain(|zone| *zone < zones.len());
        // a free zone is no better than the nearest one here
        let across = self
            .settings
            .across
            .then(|| self.next_across(window, &monitor, &current, direction, false))
            .flatten();
        let next = across.or_else(|| {
            let place = window.place();
            let zone = zones::next(&zones, monitor.area, place, &current, &[], direction)?;
            Some((monitor.clone(), zone))
        });
        let Some((target, zone)) = next else {
            return;
        };
        // it starts again on the other side, which can be where it is
        if target.name == monitor.name && current.contains(&zone) {
            return;
        }
        self.growth = None;
        // a window outside of the zones has no place to give
        let other = self
            .topmost_in(&target, zone, window)
            .filter(|_| !current.is_empty());
        log(&format!(
            "{}: swap {direction:?}, zones {current:?} to {zone} on {}, with {}",
            about(window),
            target.name,
            other.map_or("none".into(), about)
        ));
        let Some(other) = other else {
            self.note_place(window, &target, &[zone]);
            self.snap(window, &target, vec![zone]);
            return;
        };
        let theirs = self.current(other, &target);
        for (window, monitor, zones) in [(window, &target, &theirs), (other, &monitor, &current)] {
            self.note_place(window, monitor, zones);
            if let Some(zoned) = self.zoned.get_mut(&window) {
                zoned.monitor.clone_from(&monitor.name);
                zoned.zones.clone_from(zones);
            }
        }
        // else it can end up behind another window in that zone
        self.run(other, move || other.show_behind_active());
        if target.name == monitor.name {
            self.put_all(&monitor, [window, other].into_iter(), true);
        } else {
            self.put_all(&target, [window].into_iter(), true);
            self.put_all(&monitor, [other].into_iter(), true);
        }
    }

    /// The highest of the other windows in this zone.
    fn topmost_in(&self, monitor: &Monitor, zone: usize, but: Window) -> Option<Window> {
        let windows = self.snapped_on(monitor).into_iter();
        let there = windows.filter(|(window, zones)| *window != but && zones.contains(&zone));
        let there: Vec<Window> = there.map(|window| window.0).collect();
        Window::highest(&there)
    }

    pub fn forget_lowered(&mut self) {
        if self.lowered.take().is_some() {
            keys::set_lowered(false);
        }
    }

    /// The window that Win+Down has just minimised comes back to its zone.
    pub fn raise(&mut self) {
        let lowered = self.lowered;
        self.forget_lowered();
        match lowered.filter(|(window, _)| window.exists() && window.is_minimized()) {
            Some((window, _)) => self.bring_back(window),
            None => self.on_snap(Direction::Up, false),
        }
    }

    /// Another window is active now.
    pub fn on_front(&mut self, window: Window) {
        // at first it is the one that Windows chooses after the minimised one
        let chosen = |(lowered, at): (Window, Instant)| {
            lowered == window && !window.is_minimized() || at.elapsed() > Duration::from_millis(700)
        };
        if self.lowered.is_some_and(chosen) {
            self.forget_lowered();
        }
    }

    /// The first zone of a monitor under this one, if the arrow keys go on to other monitors.
    fn below(&self, window: Window, here: &Monitor) -> Option<(Monitor, usize)> {
        if !self.settings.across {
            return None;
        }
        let under = |other: &Monitor| other.full.top >= here.full.bottom;
        let monitors = window::monitors().into_iter().filter(under);
        let found = monitors.filter_map(|monitor| {
            let zones = self.zones(&monitor);
            let taken = self.taken(window, &monitor);
            let zone = zones::step(&zones, window.place(), &[], &taken, Direction::Down)?;
            Some((zones[zone].center().1, monitor, zone))
        });
        let nearest = found.min_by(|a, b| a.0.total_cmp(&b.0))?;
        Some((nearest.1, nearest.2))
    }

    /// The next zone, also on another monitor. After the last monitor it starts again at the
    /// first. None if there is only one.
    fn next_across(
        &self,
        window: Window,
        here: &Monitor,
        current: &[usize],
        direction: Direction,
        free_first: bool,
    ) -> Option<(Monitor, usize)> {
        let monitors = window::monitors();
        if monitors.len() < 2 {
            return None;
        }
        let place = window.place();
        let taken_on = |monitor: &Monitor| {
            if free_first {
                self.taken(window, monitor)
            } else {
                Vec::new()
            }
        };
        let taken = taken_on(here);
        let zones = self.zones(here);
        if let Some(zone) = zones::step(&zones, place, current, &taken, direction) {
            return Some((here.clone(), zone));
        }
        // each with its monitor, its number there, and if it is taken
        let zones_of = |monitor: &Monitor| {
            let taken = taken_on(monitor);
            let zones = self.zones(monitor).into_iter().enumerate();
            let zones: Vec<(Monitor, usize, Rect, bool)> = zones
                .map(|(number, zone)| (monitor.clone(), number, zone, taken.contains(&number)))
                .collect();
            zones
        };
        let parts = |all: &[(Monitor, usize, Rect, bool)]| -> (Vec<Rect>, Vec<usize>) {
            let taken = (0..all.len()).filter(|zone| all[*zone].3);
            (all.iter().map(|zone| zone.2).collect(), taken.collect())
        };
        let others: Vec<_> = monitors.iter().filter(|m| m.name != here.name).collect();
        let others: Vec<_> = others.into_iter().flat_map(zones_of).collect();
        let (places, taken) = parts(&others);
        if let Some(found) = zones::step(&places, place, &[], &taken, direction) {
            return others.into_iter().nth(found).map(|zone| (zone.0, zone.1));
        }
        let all: Vec<_> = monitors.iter().flat_map(zones_of).collect();
        let (places, taken) = parts(&all);
        let numbers: Vec<usize> = (0..places.len()).collect();
        let around = zones::around(&places, &numbers)?;
        let found = zones::again(&places, around, place, &taken, direction)?;
        all.into_iter().nth(found).map(|zone| (zone.0, zone.1))
    }

    /// Moves all windows to the next monitor, or to the one before.
    pub fn on_rotate(&mut self, forward: bool) {
        let monitors = window::screens();
        let count = monitors.len();
        if count < 2 || self.settings.span && window::can_span(&monitors) {
            return;
        }
        self.growth = None;
        for window in Window::all().into_iter().rev() {
            let never = |app: String| self.settings.is_never(&app);
            if !window.is_app() || window.is_minimized() || window.app().is_none_or(never) {
                continue;
            }
            let from = window.screen();
            let from = monitors.iter().position(|m| Some(m) == from.as_ref());
            let Some(from) = from else {
                continue;
            };
            let to = (from + if forward { 1 } else { count - 1 }) % count;
            let (from, to) = (&monitors[from], &monitors[to]);
            let zones = self.current(window, from);
            let has = self.zones(to).len();
            log(&format!(
                "{}: from {} to {}",
                about(window),
                from.name,
                to.name
            ));
            if self.is_full(window) {
                self.cover(window, to);
            } else if !zones.is_empty() && zones.iter().all(|zone| *zone < has) {
                self.snap(window, to, zones);
            } else {
                self.held.remove(&window);
                self.release(window);
                let (from, to) = (from.clone(), to.clone());
                self.run(window, move || window.move_between(&from, &to, false));
            }
        }
        self.show_edges();
    }

    /// A window that opens goes to the monitor with the mouse.
    fn open_here(&mut self, window: Window) {
        if !self.settings.open_here || !window.is_normal() || self.is_excluded(window) {
            return;
        }
        if let (Some(from), Some(to)) = (window.screen(), window::cursor_screen())
            && from != to
        {
            log(&format!("{}: opens on {}", about(window), to.name));
            if let Some(place) = self.bare.get_mut(&window) {
                // it goes there when it loses its border
                *place = if *place == from.area {
                    to.area
                } else {
                    zones::between(*place, from.area, to.area, true)
                };
                let mut settling = self.settling.iter_mut();
                if let Some(settling) = settling.find(|s| s.window == window && s.place.is_some()) {
                    settling.place = Some(*place);
                }
            } else {
                self.run(window, move || window.move_between(&from, &to, true));
            }
        }
    }

    /// The window beside the active one becomes the active one. Neither of them moves, so this is also for
    /// excluded apps.
    pub fn on_switch(&mut self, direction: Direction) {
        self.forget_lowered();
        let active = Window::to_leave();
        let mut windows = Window::all();
        windows
            .retain(|window| Some(*window) == active || window.is_app() && !window.is_minimized());
        let seen: Vec<Seen> = windows
            .iter()
            .map(|window| Seen {
                place: window.place(),
                hides: window.hides_others(),
            })
            .collect();
        let found = match active {
            Some(active) => beside::next(&seen, active.place(), direction),
            // such as the desktop, which has nothing beside it
            None => beside::first(&seen),
        };
        let next = found.map(|found| windows[found]);
        log(&format!(
            "{}: switch {direction:?}, to {}",
            active.map_or("none".into(), about),
            next.map_or("none".into(), about)
        ));
        if let Some(next) = next.filter(|next| Some(*next) != active) {
            next.activate();
        }
    }

    /// Goes to the next window in the same zone.
    pub fn on_cycle(&self, forward: bool) {
        let Some(window) = Window::active() else {
            return;
        };
        let Some(zoned) = self.zoned.get(&window) else {
            return;
        };
        let same = |other: &Zoned| other.monitor == zoned.monitor && other.zones == zoned.zones;
        let mut windows: Vec<Window> = self
            .zoned
            .iter()
            .filter(|z| same(z.1))
            .map(|z| *z.0)
            .collect();
        windows.retain(|window| window.exists() && !window.is_minimized() && window.is_here());
        windows.sort_by_key(|window| window.0);
        let Some(index) = windows.iter().position(|other| *other == window) else {
            return;
        };
        let step = if forward { 1 } else { windows.len() - 1 };
        windows[(index + step) % windows.len()].activate();
    }

    pub fn on_layout(&mut self, number: usize) {
        if self
            .settings
            .layouts
            .get(number)
            .is_none_or(Option::is_none)
        {
            return;
        }
        let Some(monitor) = window::cursor_monitor() else {
            return;
        };
        self.set_layout(&monitor, number);
        self.flash(&monitor);
        if let Some(drag) = &mut self.drag {
            // these were zones of the other layout
            drag.first.clear();
            self.on_drag_move();
        }
    }

    pub fn set_layout(&mut self, monitor: &Monitor, number: usize) {
        log(&format!("layout {number} on {}", monitor.name));
        self.change(|settings| settings.choose(&monitor.name, number));
        self.growth = None;
        self.follow_layout(monitor);
    }

    fn flash(&self, monitor: &Monitor) {
        let name = self
            .settings
            .layout_name(self.settings.number(&monitor.name));
        self.overlay.set_title(Some(name));
        self.overlay
            .show(monitor.area, &self.zones(monitor), &[], None);
        self.timer(FLASH_TIMER, Some(1000));
    }

    pub fn on_flash_end(&mut self) {
        self.timer(FLASH_TIMER, None);
        self.overlay.set_title(None);
        if self.drag.is_none() {
            self.overlay.hide();
        } else {
            self.on_drag_move();
        }
    }

    /// Gives the reason when it could not be done.
    pub fn toggle(&mut self, window: Window) -> Result<(), String> {
        let done = self.change_border(window, false);
        self.show_borderless(window);
        done
    }

    fn change_border(&mut self, window: Window, was_maximized: bool) -> Result<(), String> {
        self.settling.retain(|settling| settling.window != window);
        self.by_all.remove(&window);
        self.full.remove(&window);
        self.held.remove(&window);
        self.framed.remove(&window);
        if !self.movers.wait(window) {
            // what it is now is not what it will be
            log(&format!(
                "{}: does not answer, so its border stays as it is",
                about(window)
            ));
            return Ok(());
        }
        if window.is_borderless() {
            let restore = move || Done::Restored(window.restore_border(was_maximized));
            if let Some(Done::Restored(outside)) = self.ask(window, restore) {
                self.restored(window, outside);
            }
        } else {
            let Some(place) = self.strip(window, false) else {
                log(&format!("{}: border stays", about(window)));
                let app = window.app().unwrap_or_else(|| "This app".into());
                return Err(format!(
                    "{app} did not let its border be removed. If it runs as administrator, \
                     run BorderlessWM as administrator too."
                ));
            };
            self.settle(window, Some(place));
            log(&format!("{}: borderless", about(window)));
        }
        ui::tell_window(self.main);
        Ok(())
    }

    /// The window has its border again.
    fn restored(&mut self, window: Window, outside: Option<Rect>) {
        // it can have gone somewhere else since
        let is_settling = self.settling.iter().any(|s| s.window == window);
        if outside.is_some() && !is_settling {
            self.settle(window, None);
            if let Some(settling) = self.settling.last_mut() {
                settling.outside = outside;
            }
        }
        self.refused.remove(&window);
        self.color(window);
        // which also made its corners round
        self.squared.remove(&window);
        self.square();
        log(&format!("{}: border back", about(window)));
    }

    /// If the window covers the monitor, or is on its way there.
    pub fn is_full(&self, window: Window) -> bool {
        let Some(monitor) = window.screen().filter(|_| window.is_borderless()) else {
            return false;
        };
        let goes = self.settling.iter().find(|s| s.window == window);
        let place = goes.and_then(|s| s.place).unwrap_or(window.place());
        // one that is held can have another size for a moment, or not get as large as the monitor
        let is_screen = |held: &Held| matches!(held.fills, Fills::Screen(_));
        place == monitor.full || self.held.get(&window).is_some_and(is_screen)
    }

    /// Puts the window over the whole monitor, and keeps it there.
    fn cover(&mut self, window: Window, screen: &Monitor) {
        let held = Held {
            fills: Fills::Screen(screen.name.clone()),
            reached: None,
            times: None,
        };
        self.held.insert(window, held);
        self.put(window, screen.full);
        self.show_snapped();
    }

    fn stop_holding(&mut self, window: Window) {
        if self.held.remove(&window).is_some() {
            log(&format!("{}: no longer fills the screen", about(window)));
            self.show_snapped();
        }
    }

    /// Whatever way a window got to fill the screen, it is held there from now on. Nothing tells of all of
    /// these ways, so this looks.
    fn look_if_filled(&mut self, window: Window) {
        let is_known = self.held.contains_key(&window);
        let is_settling = self.settling.iter().any(|s| s.window == window);
        if is_known || is_settling || self.is_busy() || self.screens_change {
            return;
        }
        let is_maximized = window.is_maximized();
        let zoned = self.zoned.get(&window).map(|zoned| zoned.place);
        if !is_maximized && zoned.is_none() && !window.was_maximized() {
            return;
        }
        if window.is_minimized() || !window.is_app() || self.is_excluded(window) {
            return;
        }
        let Some(screen) = window.screen() else {
            return;
        };
        let place = window.place();
        let fills = if is_maximized {
            let outside = window.outside();
            // an app can have a largest size, which is no reason to do anything
            let fills = [screen.area, screen.full]
                .iter()
                .any(|area| outside.is_near(*area, MOST_FRAME));
            fills.then_some(Fills::Maximized(screen, outside))
        } else if let Some(zoned) = zoned {
            let is_there = place == zoned && self.all_zones(window) == Some(place);
            is_there.then_some(Fills::Zones)
        } else {
            (window.is_borderless() && place == screen.area).then_some(Fills::Area(screen.name))
        };
        let Some(fills) = fills else {
            return;
        };
        log(&format!("{}: fills the screen", about(window)));
        let held = Held {
            fills,
            reached: None,
            times: None,
        };
        self.held.insert(window, held);
        self.show_snapped();
    }

    /// The place of a window in a zone, had it all zones of its monitor.
    fn all_zones(&self, window: Window) -> Option<Rect> {
        let zoned = self.zoned.get(&window)?;
        let mut monitors = window::monitors().into_iter();
        let monitor = monitors.find(|monitor| monitor.name == zoned.monitor)?;
        let zones = self.base_zones(&monitor);
        let all: Vec<usize> = (0..zones.len()).collect();
        zones::around(&zones, &all).map(|all| window.in_zone(all))
    }

    /// Where a window that is held has to be, and the monitor of that. None if that monitor is gone, which can
    /// come back.
    fn held_place(&self, window: Window) -> Option<(Rect, Monitor)> {
        let named = |name: &String, monitors: Vec<Monitor>| {
            let mut monitors = monitors.into_iter();
            monitors.find(|monitor| monitor.name == *name)
        };
        match &self.held.get(&window)?.fills {
            Fills::Screen(name) => {
                let screen = named(name, window::screens())?;
                Some((screen.full, screen))
            }
            Fills::Area(name) => {
                let screen = named(name, window::screens())?;
                Some((screen.area, screen))
            }
            Fills::Zones => {
                let zoned = self.zoned.get(&window)?;
                Some((zoned.place, named(&zoned.monitor, window::monitors())?))
            }
            Fills::Maximized(screen, place) => Some((*place, screen.clone())),
        }
    }

    /// Puts a window that fills the screen back there if its app changed its size, such as RuneLite when its
    /// panel opens. After a change of the monitors it goes back from anywhere.
    fn hold(&mut self, window: Window, from_anywhere: bool) {
        // while it is on its way, or was just put there, on_settle does this
        let is_settling = self.settling.iter().any(|s| s.window == window);
        let is_there = window.exists() && window.is_here() && !window.is_minimized();
        if is_settling || !is_there || self.screens_change {
            return;
        }
        if self.is_busy() || self.movers.is_busy(window) {
            self.look_later(window, LATER);
            return;
        }
        let Some(fills) = self.held.get(&window).map(|held| held.fills.clone()) else {
            return;
        };
        let is_screen = matches!(fills, Fills::Screen(_));
        let is_maximized = matches!(fills, Fills::Maximized(..));
        // The app or the user did that. If it fills the screen in another way by now, that is soon seen.
        if window.is_maximized() != is_maximized {
            self.stop_holding(window);
            return;
        }
        let Some((place, screen)) = self.held_place(window) else {
            return;
        };
        if is_maximized && window.screen().as_ref() != Some(&screen) {
            // Windows gave it another place, as it is on another monitor or this one changed
            self.stop_holding(window);
            return;
        }
        let now = if is_maximized {
            window.outside()
        } else {
            window.place()
        };
        let Some(held) = self.held.get_mut(&window) else {
            return;
        };
        if held.reached != Some(now) {
            held.reached = None;
        }
        if now == place || held.reached.is_some() && !from_anywhere {
            return;
        }
        if !is_screen && now == screen.full {
            // such as a video over the whole screen, which goes back after
            return;
        }
        let stays = if is_screen {
            let (x, y) = now.center();
            let (x, y) = (x as i32, y as i32);
            (place.left..place.right).contains(&x) && (place.top..place.bottom).contains(&y)
        } else {
            zones::keeps_corner(place, now)
        };
        if !stays && !from_anywhere {
            // moved away, such as by a shortcut of Windows, or its app has a button for a smaller size
            self.stop_holding(window);
            if self.zoned.contains_key(&window) && self.settings.dynamic {
                self.look_later(window, QUIET);
            }
            return;
        }
        let times = held.times.filter(|(_, last)| last.elapsed() < IN_A_ROW);
        let times = times.map_or(0, |times| times.0);
        if times >= HOLD_TRIES {
            held.reached = Some(now);
            log(&format!("{}: keeps {now:?}", about(window)));
            return;
        }
        held.times = Some((times + 1, Instant::now()));
        log(&format!(
            "{}: fills the screen, but was {now:?}",
            about(window)
        ));
        if is_maximized {
            self.run(window, move || window.move_outside(place));
        } else {
            self.put(window, place);
        }
    }

    /// The user has moved this window or changed its size, and is done.
    pub fn on_moved(&mut self, window: Window) {
        let Some(held) = self.held.get(&window) else {
            return;
        };
        let is_maximized = matches!(held.fills, Fills::Maximized(..));
        let place = if is_maximized {
            window.outside()
        } else {
            window.place()
        };
        let reached = held.reached == Some(place);
        if !reached && self.held_place(window).is_none_or(|held| held.0 != place) {
            self.stop_holding(window);
        }
    }

    /// Covers the whole monitor, with the taskbar, and without a border. Or goes back.
    pub fn fill(&mut self, window: Window, monitor: Option<Monitor>) -> Result<(), String> {
        let here = window.screen();
        if let Some(here) = here.as_ref().filter(|_| self.is_full(window)) {
            return self.leave_full(window, here);
        }
        let moves = self.settling.iter().any(|s| s.window == window);
        let back = self.full.get(&window).filter(|full| full.back && moves);
        let before = if let Some(back) = back {
            // it is not there yet, so what it is now says nothing
            Before {
                back: false,
                ..back.clone()
            }
        } else {
            let on = window.monitor();
            let zones = on
                .as_ref()
                .map_or(Vec::new(), |monitor| self.current(window, monitor));
            Before {
                place: match &here {
                    Some(here) if window.is_maximized() => here.area,
                    _ => window.place(),
                },
                size: self.zoned.get(&window).and_then(|zoned| zoned.before),
                zones,
                monitor: on,
                borderless: window.is_borderless(),
                maximized: window.is_maximized(),
                back: false,
            }
        };
        if !window.is_borderless() {
            self.change_border(window, false)?;
        }
        self.full.retain(|window, _| window.exists());
        if let Some(monitor) = monitor {
            self.release(window);
            self.cover(window, &monitor);
            window.activate();
        }
        self.show_borderless(window);
        self.full.insert(window, before);
        Ok(())
    }

    fn leave_full(&mut self, window: Window, monitor: &Monitor) -> Result<(), String> {
        let before = self.full.remove(&window);
        self.held.remove(&window);
        // it was opened like this
        let (width, height) = (monitor.area.width(), monitor.area.height());
        let (left, top) = (monitor.area.left + width / 6, monitor.area.top + height / 6);
        let before = before.unwrap_or(Before {
            place: Rect::new(left, top, left + width * 2 / 3, top + height * 2 / 3),
            zones: Vec::new(),
            monitor: None,
            size: None,
            borderless: true,
            maximized: false,
            back: false,
        });
        if before.zones.is_empty() {
            let place = before.place;
            self.run(window, move || {
                window.move_to(place);
            });
        }
        if !before.borderless {
            self.change_border(window, before.maximized)?;
        } else if before.zones.is_empty() {
            self.put(window, before.place);
        }
        if !before.zones.is_empty() {
            // the monitor can be gone
            let mut monitors = window::monitors().into_iter();
            let name = before.monitor.as_ref().map(|monitor| &monitor.name);
            let same = monitors.find(|other| Some(&other.name) == name);
            let monitor = same
                .or_else(|| window.monitor())
                .unwrap_or_else(|| monitor.clone());
            self.snap(window, &monitor, before.zones.clone());
            if let Some(zoned) = self.zoned.get_mut(&window) {
                zoned.before = before.size;
            }
        }
        self.show_snapped();
        let back = true;
        self.full.insert(window, Before { back, ..before });
        Ok(())
    }

    /// From the app's own window, which stays in front.
    pub fn move_to_zone(&mut self, window: Window, monitor: &Monitor, zone: usize) {
        if window.is_minimized() {
            self.bring_back(window);
        }
        self.run(window, move || window.show_behind_active());
        self.growth = None;
        self.note_place(window, monitor, &[zone]);
        self.snap(window, monitor, vec![zone]);
    }

    /// Remembers what starts the apps that have a shortcut, while they are open.
    fn know_apps(&mut self) {
        let mut is_new = self.known.keep(|app| self.settings.is_started(app));
        if self.settings.openers().next().is_some() || !self.settings.setups.is_empty() {
            for window in Window::all() {
                if window.is_app() {
                    is_new |= self.know(window);
                }
            }
        }
        if is_new {
            store::save_known(&self.known);
        }
    }

    /// Gives if anything changed.
    fn know(&mut self, window: Window) -> bool {
        let Some(app) = window.app() else {
            return false;
        };
        let is_used = self.settings.is_started(&app);
        let file = is_used.then(|| window.starts_with()).flatten();
        file.is_some_and(|file| self.known.set(&app, &file))
    }

    /// The window of the app that was used last. One that is minimised only if there is no other.
    fn open_window(&self, profile: &Profile) -> Option<Window> {
        let is_frame = profile.app.eq_ignore_ascii_case(STORE_FRAME) && !profile.start.is_empty();
        let mut windows: Vec<Window> = Window::all()
            .into_iter()
            .filter(|window| window.is_app() || window.is_app_elsewhere())
            .filter(|window| {
                let app = window.app();
                app.is_some_and(|app| app.eq_ignore_ascii_case(&profile.app))
                    && profile.fits(&window.title())
                    && (!is_frame || window.starts_with().as_ref() == Some(&profile.start))
            })
            .collect();
        windows.sort_by_key(|window| (window.is_minimized(), !window.is_here()));
        windows.first().copied()
    }

    /// The shortcut of a profile shows its app, or starts it.
    pub fn on_shortcut(&mut self, code: u32) {
        let same = |keys| keys::code_of(keys) == code;
        let mut setups = self.settings.setups.iter();
        if let Some(number) = setups.position(|setup| setup.keys.is_some_and(same)) {
            self.on_setup(number);
            return;
        }
        let mut openers = self.settings.openers();
        let Some((_, profile)) = openers.find(|(_, profile)| profile.keys.is_some_and(same)) else {
            return;
        };
        let profile = profile.clone();
        drop(openers);
        if let Some(window) = self.open_window(&profile) {
            log(&format!("{}: its shortcut", about(window)));
            self.opened = None;
            if Window::active() != Some(window) || window.is_minimized() {
                self.bring_back(window);
            }
            return;
        }
        // the user can press it again before there is a window
        let is_starting = |(other, at): &(Profile, Instant)| {
            other.keys == profile.keys && at.elapsed() < STARTS_FOR
        };
        if self.opened.as_ref().is_some_and(is_starting) {
            return;
        }
        let wanted = ToOpen {
            app: profile.app.clone(),
            chosen: profile.start.clone(),
            known: self.known.of(&profile.app).unwrap_or_default().to_owned(),
        };
        self.opened = Some((profile, Instant::now()));
        let (app, main) = (wanted.app.clone(), self.main.0 as isize);
        launch::start(wanted, move || {
            let text = format!(
                "{app} did not start. In its profile, you can choose the file that opens it."
            );
            tray::say(HWND(main as *mut _), "BorderlessWM", &text);
        });
    }

    /// The first window of an app that a shortcut has started goes in front, as Windows can open it
    /// behind the others.
    fn show_opened(&mut self, window: Window) {
        let app = window.app().unwrap_or_default();
        let is_it = |(profile, at): &(Profile, Instant)| {
            profile.app.eq_ignore_ascii_case(&app) && at.elapsed() < OPENS_FOR
        };
        if self.opened.as_ref().is_some_and(is_it) {
            self.opened = None;
            if Window::active() != Some(window) {
                window.activate();
            }
        }
        if self.know(window) {
            store::save_known(&self.known);
        }
    }

    fn profile(&self, window: Window) -> Option<&Profile> {
        let app = window.app().filter(|app| !self.settings.is_never(app))?;
        if window.is_owned() {
            return None;
        }
        self.settings.profile_for(&app, &window.title())
    }

    /// A window that opened, or was seen for the first time.
    pub fn meet(&mut self, window: Window, and_move: bool) {
        // most windows on the way are not of an app, and this is called for all of them
        if self.met.contains(&window) || !window.is_app() || window.is_minimized() {
            return;
        }
        if and_move {
            self.show_opened(window);
            self.expect(window);
        }
        let delay = self.profile(window).map_or(0, |profile| profile.delay);
        if delay > 0 && and_move {
            self.met.insert(window);
            let at = Instant::now() + Duration::from_secs(delay.into());
            self.waiting.push((window, at));
            self.timer(DELAY_TIMER, Some(200));
            log(&format!("{}: waits {delay} s", about(window)));
            return;
        }
        self.give(window, and_move);
        self.dress(window);
        self.color(window);
    }

    /// An app can open with another title than it has later.
    pub fn on_title(&mut self, window: Window) {
        let mut profiles = self.settings.profiles.iter();
        if !profiles.any(|profile| profile.on && !profile.title.is_empty())
            || !self.met.contains(&window)
            || self.waiting.iter().any(|waiting| waiting.0 == window)
            || !window.is_app()
            || window.is_minimized()
        {
            return;
        }
        let title = self.profile(window).map(|profile| profile.title.clone());
        let is_new = |title: &String| !self.titled.contains(&(window, title.clone()));
        if title.is_some_and(|title| !title.is_empty() && is_new(&title)) {
            self.give(window, true);
            self.dress(window);
            self.attend();
        }
    }

    /// Either put or show_borderless has to follow, as Windows does not show it before that.
    fn remove_border(&mut self, window: Window, is_new: bool) -> Option<Rect> {
        let keeps_frame = self.keeps_frame(window);
        let black_outline = self.settings.black_outline;
        // if its app does not answer, everything goes on as if its border went
        let expected = window.place_without_border();
        let remove = move || {
            // asked for twice, while its app did not answer
            if window.is_borderless() {
                return Done::Stripped(window.place_without_border());
            }
            Done::Stripped(window.remove_border(keeps_frame, black_outline))
        };
        let place = match self.ask(window, remove) {
            Some(Done::Stripped(place)) => place,
            _ => expected,
        };
        if let Some(place) = place.filter(|_| !keeps_frame) {
            self.bare.insert(window, place);
            if is_new {
                self.opens(window);
            }
        }
        self.stripped(window, place)
    }

    /// The border of this window went, or stayed.
    fn stripped(&mut self, window: Window, place: Option<Rect>) -> Option<Rect> {
        if place.is_some() {
            self.refused.remove(&window);
        } else {
            self.bare.remove(&window);
            self.tried.remove(&window);
            self.refused.insert(window);
        }
        self.color(window);
        place
    }

    /// If its title bar or frame should not be there, but cannot be removed.
    fn wants_black(&self, window: Window) -> bool {
        if !self.settings.black_bars || window.is_minimized() && !self.black.contains(&window) {
            return false;
        }
        if window.is_borderless() {
            return self.framed.contains_key(&window) && !window.keeps_frame();
        }
        let Some(app) = window.app().filter(|_| window.has_caption()) else {
            return false;
        };
        let settings = &self.settings;
        if settings.is_never(&app) || Some(&app) == window::own_app().as_ref() {
            return false;
        }
        // such as dialogs and apps from the Store, which keep their border when all others lose it
        let profile = settings.profile_for(&app, &window.title());
        let kept = settings.all_borderless
            && !window.is_normal()
            && !settings.is_bordered(&app)
            && profile.is_none_or(|profile| profile.borderless);
        kept || self.refused.contains(&window)
    }

    /// Gives the title bar and the outline the colour that they should have now.
    fn color(&mut self, window: Window) {
        // both are about the same line around the window, so this goes first when it is turned off
        let outline = self.settings.black_outline && window.keeps_frame();
        if !outline && window.has_black_outline() {
            window.set_black_outline(false);
        }
        self.color_bar(window);
        // again each time, because an app can choose a colour too
        if outline {
            window.set_black_outline(true);
        }
    }

    fn color_bar(&mut self, window: Window) {
        let on = self.wants_black(window);
        if on == self.black.contains(&window) {
            return;
        }
        let done = window.set_black(on);
        if on {
            self.black.insert(window);
        } else {
            self.black.remove(&window);
        }
        let how = match (on, done) {
            (true, true) => "black title bar",
            (false, true) => "normal title bar",
            (_, false) => "its title bar cannot get another colour",
        };
        log(&format!("{}: {how}", about(window)));
    }

    /// Takes the border off, and the sides that its profile says.
    fn strip(&mut self, window: Window, is_new: bool) -> Option<Rect> {
        let place = self.remove_border(window, is_new)?;
        let trim = self.profile(window).map(|profile| profile.trim);
        if let Some(trim) = trim.filter(|trim| *trim != [0; 4]) {
            self.show_borderless(window);
            self.run(window, move || window.set_trim(trim));
        }
        Some(place)
    }

    pub fn on_delay(&mut self) {
        let now = Instant::now();
        let (ready, waiting) = self.waiting.drain(..).partition(|waiting| waiting.1 <= now);
        self.waiting = waiting;
        for (window, _) in ready {
            // when it is minimized, it gets its profile after that
            self.met.remove(&window);
            if window.exists() && window.is_app() && !window.is_minimized() {
                self.give(window, true);
                self.dress(window);
                self.attend();
            }
        }
        if self.waiting.is_empty() {
            self.timer(DELAY_TIMER, None);
        }
    }

    /// The advanced options that stay with the window. Undone if the profile no longer has them.
    fn dress(&mut self, window: Window) {
        if !window.is_app() || self.waiting.iter().any(|waiting| waiting.0 == window) {
            return;
        }
        let profile = self.profile(window);
        let has = |extra| profile.is_some_and(|profile| profile.has(extra));
        let (quiet, menu) = (has(Extra::Mute), !has(Extra::NoMenu));
        let trim = profile.map_or([0; 4], |profile| profile.trim);
        if window.has_other_trim(trim) {
            self.run(window, move || window.set_trim(trim));
        }
        if window.has_other_menu(menu) {
            self.run(window, move || window.set_menu(menu));
        }
        self.quiet.retain(|quiet| quiet.0 != window);
        if let Some(app) = window.app().filter(|_| quiet) {
            self.quiet.push((window, app));
        }
    }

    /// The advanced options that depend on which app is in front.
    pub fn attend(&mut self) {
        // there is none for a moment while Windows changes it
        let Some(active) = Window::active() else {
            self.timer(EXTRAS_TIMER, Some(200));
            return;
        };
        let app = active.app();
        let profile = self.profile(active);
        let has = |extra| profile.is_some_and(|profile| profile.has(extra));
        let still = !self.moving && self.drag.is_none() && self.sizing.is_none();
        let clip = has(Extra::KeepCursor) && !active.is_minimized() && active.is_app();
        let wanted = Wanted {
            no_taskbar: has(Extra::NoTaskbar) || self.settings.hide_taskbar && !active.is_shell(),
            no_cursor: has(Extra::NoCursor),
            clip: (clip && still && self.resize.is_none()).then(|| active.place()),
        };
        self.quiet.retain(|quiet| quiet.0.exists());
        let same = |name: &String| app.as_ref().is_some_and(|a| a.eq_ignore_ascii_case(name));
        let mut quiet: Vec<String> = self.quiet.iter().map(|quiet| quiet.1.clone()).collect();
        quiet.retain(|name| !same(name));
        quiet.sort();
        quiet.dedup();
        let front = app.is_some_and(|app| self.quiet.iter().any(|quiet| quiet.1 == app));
        self.extras.apply(wanted);
        self.extras.mute(&quiet);
        // its sound can also start later
        let taskbar = wanted.no_taskbar || self.settings.hide_taskbar;
        let every = if clip || taskbar || wanted.no_cursor {
            Some(200)
        } else if front || !quiet.is_empty() || self.extras.has_muted() {
            Some(500)
        } else {
            None
        };
        self.timer(EXTRAS_TIMER, every);
    }

    /// Windows starts or ends moving a window.
    pub fn set_moving(&mut self, moving: bool) {
        self.moving = moving;
        self.attend();
    }

    /// Gives a window the border and the place that its profile says, once.
    fn give(&mut self, window: Window, and_move: bool) {
        let has_slot = and_move && self.has_slot(window);
        self.give_profile(window, and_move && !has_slot);
        if has_slot {
            self.arrives(window);
        }
        // if it did not go anywhere
        self.show_borderless(window);
        ui::tell_window(self.main);
    }

    fn give_profile(&mut self, window: Window, and_move: bool) {
        self.met.retain(|window| window.exists());
        self.met.insert(window);
        self.titled.retain(|titled| titled.0.exists());
        let Some(profile) = self.profile(window).cloned() else {
            if all_wants(&self.settings, window) {
                if window.is_borderless() {
                    // from before a crash
                    self.by_all.insert(window);
                } else {
                    self.uncover(window, true);
                }
            }
            if and_move && !self.reopen(window) {
                self.open_here(window);
            }
            return;
        };
        self.titled.insert((window, profile.title.clone()));
        if profile.has(Extra::OnTop) {
            self.run(window, move || window.set_on_top(true));
        }
        log(&format!("{}: profile {profile:?}", about(window)));
        if profile.borderless && !window.is_borderless() {
            let was_maximized = window.is_maximized();
            let place = self.strip(window, true);
            // the app can still be setting its own size, so only the border is held
            self.settle(window, place.filter(|_| was_maximized));
        }
        let monitor = if self.settings.open_here {
            window::cursor_monitor()
        } else {
            window.monitor()
        };
        let Some(monitor) = monitor.filter(|_| and_move) else {
            return;
        };
        let others = self.others(window, &profile);
        if others > 0 && profile.spread == Spread::First {
            self.open_here(window);
            return;
        }
        let spreads = others > 0 && profile.spread == Spread::Next;
        match profile.place {
            Place::Free => self.open_here(window),
            Place::Zone(zone) if spreads => {
                let zone = self.free_zone(window, &monitor, zone);
                self.snap(window, &monitor, vec![zone]);
            }
            Place::Zone(zone) => self.snap(window, &monitor, vec![zone]),
            Place::At(place) => {
                let step = if spreads { 32 * others as i32 } else { 0 };
                let place = place.offset(step, step);
                let (x, y) = place.center();
                let shows = |screen: &Monitor| {
                    let full = screen.full;
                    let (x, y) = (x as i32, y as i32);
                    (full.left..full.right).contains(&x) && (full.top..full.bottom).contains(&y)
                };
                if window::screens().iter().any(shows) {
                    self.held.remove(&window);
                    self.release(window);
                    self.put(window, window.in_zone(place));
                } else {
                    log(&format!("{}: {place:?} is not on a monitor", about(window)));
                }
            }
            Place::Screen => {
                self.release(window);
                let screen = if self.settings.open_here {
                    window::cursor_screen()
                } else {
                    window.screen()
                };
                self.cover(window, &screen.unwrap_or(monitor));
            }
        }
    }

    /// How many other windows on this desktop have the same profile.
    fn others(&self, window: Window, profile: &Profile) -> usize {
        let same = |other: &&Window| {
            **other != window
                && other.exists()
                && other.is_app()
                && other.is_here()
                && self.profile(**other) == Some(profile)
        };
        self.met.iter().filter(same).count()
    }

    /// The zones with other windows in them that can be seen.
    fn taken(&self, window: Window, monitor: &Monitor) -> Vec<usize> {
        let others = self.zoned.iter().filter(|(other, zoned)| {
            **other != window
                && zoned.monitor == monitor.name
                && zoned.desktop == self.settings.desktop
                && other.exists()
                && !other.is_minimized()
                && self.is_snapped(**other)
        });
        others.flat_map(|(_, zoned)| zoned.zones.clone()).collect()
    }

    /// The first zone from this one on without a window. The same zone if there is none.
    fn free_zone(&self, window: Window, monitor: &Monitor, zone: usize) -> usize {
        let count = self.zones(monitor).len();
        let taken = self.taken(window, monitor);
        let mut zones = (zone..count).chain(0..zone.min(count));
        zones.find(|zone| !taken.contains(zone)).unwrap_or(zone)
    }

    pub fn on_drag(&mut self, window: Window, ours: bool) {
        // something else can have turned it on again
        self.pause_docking();
        let settings = &self.settings;
        let snaps = settings.snapping
            && (window.is_borderless() || !settings.only_borderless)
            && !window.app().is_some_and(|app| settings.is_never(&app));
        if !window.is_app() || !(snaps || ours) {
            return;
        }
        let mut place = window.place();
        let cursor = window::cursor();
        let was_zoned = self.zoned.contains_key(&window);
        let snapped = self.settings.restore && self.is_snapped(window);
        let zoned = self.zoned.get(&window).filter(|_| snapped);
        let mut before = zoned.and_then(|zoned| zoned.before);
        self.release(window);
        if ours && window.is_maximized() {
            self.run(window, move || window.leave_maximized());
            let now = window.place();
            place = resized_at(place, (now.width(), now.height()), cursor.x, cursor.y);
            self.run(window, move || {
                window.move_to(place);
            });
        }
        // Windows keeps the size during a drag of its own, so there it has to wait for the end
        if ours && let Some(size) = before.take() {
            place = resized_at(place, size, cursor.x, cursor.y);
            self.run(window, move || {
                window.move_to(place);
            });
        }
        self.growth = None;
        if ours {
            window.activate();
        }
        self.drag = Some(Drag {
            window,
            snaps,
            edges: snaps && self.settings.edges && (ours || !window.docks()),
            before,
            grab: ours.then_some((cursor.x - place.left, cursor.y - place.top)),
            mover: ours.then(|| self.movers.mover(window)),
            key: false,
            monitor: String::new(),
            first: Vec::new(),
            chosen: Vec::new(),
            from: (cursor.x, cursor.y),
            is_away: false,
            was_zoned,
            layout: None,
        });
        self.timer(DRAG_TIMER, Some(10));
        self.attend();
    }

    pub fn on_drag_move(&mut self) {
        self.show_drag();
        let shows = self.drag.is_some() && self.overlay.is_shown();
        keys::set_zones_show(shows);
        if let Some(window) = self.drag.as_ref().map(|drag| drag.window) {
            self.see_through(window, shows && self.settings.see_through);
        }
    }

    fn show_drag(&mut self) {
        let Some(mut drag) = self.drag.take() else {
            self.timer(DRAG_TIMER, None);
            return;
        };
        let cursor = window::cursor();
        if let (Some((x, y)), Some(mover)) = (drag.grab, &drag.mover) {
            mover.go(To::Corner(cursor.x - x, cursor.y - y));
        }
        let monitor = window::cursor_monitor();
        let ours = drag.grab.is_some();
        let roles = Roles::of(self.settings.drag);
        let hides = roles.free.is_some_and(keys::is_held);
        let zones = !roles.zones.is_empty() && roles.zones.keys().all(keys::is_held);
        let shows = drag.snaps
            && if ours {
                !hides
            } else {
                zones != self.settings.every_drag
            };
        // so that Windows does not open the start menu or the menu of the window
        if !drag.key && if ours { hides } else { zones } {
            drag.key = true;
            keys::spend();
        }
        let panel = monitor
            .as_ref()
            .filter(|_| drag.snaps && self.settings.panel && !(ours && !shows))
            .and_then(|monitor| self.panel(monitor, &mut drag));
        drag.layout = None;
        if let (Some(panel), Some(monitor)) = (&panel, &monitor)
            && panel.has(cursor.x, cursor.y)
        {
            drag.first.clear();
            drag.chosen.clear();
            let mut place = None;
            if let Some((tile, zone)) = panel.chosen {
                let number = panel.tiles[tile].number;
                let layout = self.settings.layouts[number].as_ref();
                let zones = layout.map(|layout| layout.zones(monitor.area, self.settings.space));
                place = zones.and_then(|zones| zones.get(zone).copied());
                drag.layout = Some(number);
                drag.chosen.push(zone);
            }
            self.overlay.show_place(monitor.area, place, Some(panel));
            self.drag = Some(drag);
            return;
        }
        // with a title bar and the key there are only the zones to choose from
        let edge = monitor
            .as_ref()
            .filter(|_| drag.edges && (ours || !shows && !self.settings.every_drag))
            .filter(|monitor| {
                let layout = self.settings.layout(&monitor.name);
                !layout.is_some_and(Layout::is_canvas)
            })
            .and_then(|monitor| {
                let zones = self.zones(monitor);
                let chosen = zones::edge(&zones, monitor.full, cursor.x, cursor.y)?;
                let place = zones::around(&zones, &chosen)?;
                Some((monitor.area, chosen, place))
            });
        if let Some((area, chosen, place)) = edge {
            drag.first.clear();
            drag.chosen = chosen;
            self.overlay.show_place(area, Some(place), panel.as_ref());
        } else if let Some(monitor) = monitor.filter(|_| shows) {
            if drag.monitor != monitor.name {
                drag.monitor.clone_from(&monitor.name);
                drag.first.clear();
            }
            let zones = self.zones(&monitor);
            let mut chosen = zones::at(&zones, cursor.x, cursor.y, self.settings.overlap);
            if !roles.more.is_some_and(keys::is_held) {
                drag.first.clear();
            } else if drag.first.is_empty() {
                drag.first.clone_from(&chosen);
            } else {
                chosen = zones::range(&zones, &drag.first, &chosen);
            }
            drag.chosen = chosen;
            let monitors = if self.settings.all_monitors {
                window::monitors()
            } else {
                vec![monitor.clone()]
            };
            let now = monitors.iter().position(|m| m.name == monitor.name);
            let shown: Vec<(Rect, Vec<Rect>)> =
                monitors.iter().map(|m| (m.area, self.zones(m))).collect();
            self.overlay
                .show_all(&shown, now.unwrap_or(0), &drag.chosen, panel.as_ref());
        } else {
            drag.monitor.clear();
            drag.first.clear();
            drag.chosen.clear();
            match (panel, window::cursor_monitor()) {
                (Some(panel), Some(monitor)) => {
                    self.overlay.show_place(monitor.area, None, Some(&panel));
                }
                _ => self.overlay.hide(),
            }
        }
        self.drag = Some(drag);
    }

    /// If the mouse is near the top of the screen.
    fn panel(&self, monitor: &Monitor, drag: &mut Drag) -> Option<Panel> {
        let cursor = window::cursor();
        let layouts = &self.settings.layouts;
        let order = self.settings.layout_order().into_iter();
        let layouts = order.filter_map(|number| Some((number, layouts[number].as_ref()?)));
        let now = self.settings.number(&monitor.name);
        let mut panel = Panel::new(monitor.area, now, layouts);
        let moved = (cursor.x - drag.from.0).abs() + (cursor.y - drag.from.1).abs();
        let is_near = panel.is_near(cursor.x, cursor.y);
        drag.is_away |= !is_near || moved > panel.place.height();
        if !drag.is_away || !is_near {
            return None;
        }
        if panel.has(cursor.x, cursor.y) {
            panel.choose(cursor.x, cursor.y);
        }
        Some(panel)
    }

    /// It moved while this app drags a window or changes its size.
    pub fn on_mouse(&mut self) {
        if self.sizing.is_some() {
            self.on_size_move();
        } else {
            self.on_drag_move();
        }
    }

    /// The nearest corner or side of the window follows the mouse.
    pub fn on_size(&mut self, window: Window) {
        if !window.has_sizes() || window.is_maximized() {
            return;
        }
        let (from, cursor) = (window.place(), window::cursor());
        let outline = self.settings.outline;
        keys::set_outlines(outline);
        if !outline {
            self.release(window);
        }
        self.growth = None;
        window.activate();
        let least = self.least(window);
        self.sizing = Some(Sizing {
            window,
            from,
            cursor: (cursor.x, cursor.y),
            sides: zones::nearest_side(from, cursor.x, cursor.y),
            least,
            mover: self.movers.mover(window),
            outline: outline.then_some(from),
        });
        self.timer(SIZE_TIMER, Some(15));
        self.attend();
    }

    pub fn on_size_move(&mut self) {
        let Some(sizing) = &mut self.sizing else {
            self.timer(SIZE_TIMER, None);
            return;
        };
        let cursor = window::cursor();
        let moved = (cursor.x - sizing.cursor.0, cursor.y - sizing.cursor.1);
        let place = zones::with_side_moved(sizing.from, sizing.sides, moved, sizing.least);
        if let Some(outline) = &mut sizing.outline {
            *outline = place;
            let screens = window::screens().into_iter().map(|screen| screen.full);
            let screens: Vec<Rect> = screens.collect();
            let all: Vec<usize> = (0..screens.len()).collect();
            if let Some(area) = zones::around(&screens, &all) {
                self.overlay.show_places(area, vec![place]);
            }
        } else {
            sizing.mover.go(To::Place(place));
        }
    }

    pub fn on_drop(&mut self) {
        let sizing = self.sizing.as_ref().map(|sizing| sizing.window);
        let window = sizing.or(self.drag.as_ref().map(|drag| drag.window));
        self.drop_window();
        if let Some(window) = window {
            self.on_moved(window);
        }
    }

    fn drop_window(&mut self) {
        if self.sizing.is_some() {
            self.on_size_move();
            self.timer(SIZE_TIMER, None);
            if let Some(sizing) = self.sizing.take() {
                if let Some(place) = sizing.outline {
                    self.hide_outlines();
                    if place != sizing.from && sizing.window.exists() {
                        self.release(sizing.window);
                        sizing.mover.go(To::Place(place));
                    }
                }
                sizing.mover.finish(Instant::now() + ARRIVE);
                let (window, moves) = (about(sizing.window), sizing.mover.about());
                log(&format!("{window}: {moves}"));
            }
            return;
        }
        self.timer(DRAG_TIMER, None);
        self.on_drag_move();
        self.overlay.hide();
        let Some(drag) = self.drag.take() else {
            return;
        };
        keys::set_zones_show(false);
        self.overlay.set_title(None);
        self.see_through(drag.window, false);
        if let Some(mover) = &drag.mover {
            mover.finish(Instant::now() + ARRIVE);
            log(&format!("{}: {}", about(drag.window), mover.about()));
        }
        log(&format!(
            "{}: dropped on {:?} at {:?}",
            about(drag.window),
            drag.chosen,
            drag.window.place()
        ));
        // Windows maximized it at the top of the screen, or it was a tab that went back to its window
        let is_done = drag.window.is_maximized() && drag.layout.is_none();
        if drag.grab.is_none() && (is_done || !drag.window.exists()) {
            return;
        }
        if let Some(number) = drag.layout
            && let Some(monitor) = window::cursor_monitor()
        {
            log(&format!(
                "layout {number} on {}, from the panel",
                monitor.name
            ));
            self.change(|settings| settings.choose(&monitor.name, number));
            self.follow_layout(&monitor);
        }
        if let Some(monitor) = window::cursor_monitor()
            && !drag.chosen.is_empty()
            && drag.window.exists()
        {
            self.note_place(drag.window, &monitor, &drag.chosen);
            self.snap(drag.window, &monitor, drag.chosen);
            return;
        }
        if drag.was_zoned
            && drag.window.exists()
            && let Some(monitor) = window::cursor_monitor()
        {
            self.note_place(drag.window, &monitor, &[]);
        }
        if let Some(size) = drag.before
            && let Some(monitor) = window::cursor_monitor()
        {
            let cursor = window::cursor();
            let zones = self.zones(&monitor);
            // at an edge Windows snaps it
            if zones::edge(&zones, monitor.full, cursor.x, cursor.y).is_none() {
                let place = resized_at(drag.window.place(), size, cursor.x, cursor.y);
                let window = drag.window;
                self.run(window, move || {
                    window.move_to(place);
                });
            }
        }
    }

    pub fn quit(&mut self) {
        if let Some(drag) = self.drag.take() {
            self.see_through(drag.window, false);
        }
        self.resize = None;
        self.sizing = None;
        self.settling.clear();
        self.movers.stop();
        self.extras.undo();
        for window in std::mem::take(&mut self.squared) {
            window.set_square(false);
        }
        for window in std::mem::take(&mut self.black) {
            window.set_black(false);
        }
        self.save_frames();
        // An app that hangs would keep all others waiting, so it comes last. If it goes on hanging it keeps its
        // marks, and the next start of this app undoes them.
        let end = Instant::now() + QUIT_FOR;
        let mut windows = Window::all();
        windows.reverse();
        windows.retain(|window| window.is_changed() || self.movers.is_busy(*window));
        while !windows.is_empty() {
            let (ready, stuck): (Vec<Window>, Vec<Window>) =
                windows.into_iter().partition(|window| {
                    !self.movers.is_late(*window)
                        && window.answers(100)
                        && self.movers.wait(*window)
                });
            for window in ready {
                window.set_menu(true);
                window.set_on_top(false);
                if window.is_borderless() {
                    window.restore_border(false);
                }
            }
            windows = stuck;
            windows.retain(|window| window.exists());
            if Instant::now() >= end {
                for window in &windows {
                    log(&format!("{}: hangs, so it stays as it is", about(*window)));
                }
                break;
            }
            if !windows.is_empty() {
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
}
