//! Starting a saved setup. Apps that are open are moved, and the others start and get their place as soon
//! as Windows tells of their window. One timer ends the wait, and nothing looks in between.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

use super::{App, about};
use crate::setups::{self, Open, Setup, Slot, Spot};
use crate::shortcut::ToOpen;
use crate::ui::{self, short};
use crate::window::{self, Monitor, Window};
use crate::{launch, log, tray};

/// ends the wait for apps of a setup
pub const SETUP_TIMER: usize = 13;
/// an app of a setup could not start: which start of a setup, and the slot
pub const SETUP_FAILED: u32 = WM_APP + 31;

/// how long the apps can take to open their windows
const WAIT: Duration = Duration::from_secs(120);
/// how long after the start a window that closes counts as one that only shows while the app loads
const LOADS_FOR: Duration = Duration::from_secs(30);

/// How far one window of the setup is.
#[derive(Clone, Copy, PartialEq)]
enum Now {
    /// its app was started, and has no window yet
    Waits,
    /// It has this window, which can still wait for the delay in its profile.
    Has(Window, bool),
    /// its app did not start, and the user knows
    Failed,
    /// Nothing opens it, such as a second window of an app that is open.
    Left,
}

/// A setup that has started.
pub struct Starting {
    setup: Setup,
    now: Vec<Now>,
    /// more windows of the same apps, in case the first one was only there while the app loads
    more: Vec<Window>,
    /// that were open before
    before: HashSet<Window>,
    /// the active window that the user did not choose since
    front: Option<Window>,
    /// that opened since its apps started, also if the user started it again after that
    opened: HashSet<Window>,
    /// when its apps started last
    since: Instant,
    /// counts, so that a message about an earlier one is not for this one
    number: usize,
}

impl Starting {
    /// The slot that this window can get now.
    fn slot_for(&self, window: Window) -> Option<usize> {
        let (app, title) = (window.app()?, window.title());
        let start = window.starts_with().unwrap_or_default();
        let is_free = |now: &Now| match now {
            Now::Waits | Now::Left | Now::Failed => true,
            // an app can also only hide the window that it shows while it loads
            Now::Has(other, _) => !other.exists() || !other.is_visible(),
        };
        let slots = self.setup.slots.iter().zip(&self.now).enumerate();
        let fits = slots.filter(|(_, (slot, now))| is_free(now) && slot.fits(&app, &title, &start));
        // one with a title first
        fits.max_by_key(|(at, (slot, _))| (!slot.title.is_empty(), usize::MAX - at))
            .map(|(at, _)| at)
    }

    fn at(&self, window: Window) -> Option<usize> {
        let is_it = |now: &Now| matches!(now, Now::Has(other, _) if *other == window);
        self.now.iter().position(is_it)
    }

    /// For a slot without a window now: if a second start of the app would open a second copy. Its first window
    /// can be gone again, as some only show while the app loads. Later than that, the user closed it.
    fn is_opening(&self, at: usize) -> bool {
        match self.now[at] {
            Now::Waits => true,
            Now::Has(window, _) => {
                self.opened.contains(&window) && self.since.elapsed() < LOADS_FOR
            }
            Now::Failed | Now::Left => false,
        }
    }

    /// If the user has not gone to another window since.
    fn is_untouched(&self) -> bool {
        Window::active()
            .is_none_or(|active| Some(active) == self.front || !self.before.contains(&active))
    }
}

/// In the order in which they were used, with the minimised ones at the end.
fn open_windows() -> Vec<Window> {
    let own = window::own_app();
    let mut windows = Window::all();
    windows.retain(|window| {
        (window.is_app() || window.is_app_elsewhere())
            && !window.is_owned()
            && window.app() != own
            && !window.title().is_empty()
    });
    windows.sort_by_key(|window| (window.is_minimized(), !window.is_here()));
    windows
}

impl App {
    /// If the window is already as the setup has it.
    fn is_there(&self, window: Window, slot: &Slot, monitor: Option<&Monitor>) -> bool {
        if window.is_minimized() || !window.is_here() || window.is_borderless() != slot.borderless {
            return false;
        }
        match &slot.spot {
            Spot::Zones(zones) => monitor.is_some_and(|m| self.current(window, m) == *zones),
            Spot::Screen => {
                let screen = window.screen();
                screen.is_some_and(|on| on.name == slot.monitor) && self.is_full(window)
            }
            Spot::At(place) => window.place() == *place,
        }
    }

    pub fn on_setup(&mut self, number: usize) {
        let Some(setup) = self.settings.setups.get(number).cloned() else {
            return;
        };
        log(&format!("setup {}: starts", number + 1));
        let monitors = window::monitors();
        let on = |name: &str| monitors.iter().find(|m| m.name.eq_ignore_ascii_case(name));
        let windows = open_windows();
        let open: Vec<Open> = windows
            .iter()
            .map(|window| {
                let is_it = |slot: &Slot| self.is_there(*window, slot, on(&slot.monitor));
                let there = setup.slots.iter().enumerate();
                Open {
                    app: window.app().unwrap_or_default(),
                    title: window.title(),
                    start: window.starts_with().unwrap_or_default(),
                    there: there
                        .filter(|(_, slot)| is_it(slot))
                        .map(|(at, _)| at)
                        .collect(),
                }
            })
            .collect();
        let chosen = setups::assign(&setup.slots, &open);
        let last = self.starting.take();
        // the same one again: its apps can still be opening
        let last_now = last.as_ref().filter(|last| last.setup == setup);
        let mut now = Vec::new();
        for (at, slot) in setup.slots.iter().enumerate() {
            let is_never = self.settings.is_never(&slot.app);
            let opening = last_now.is_some_and(|last| last.is_opening(at));
            now.push(match chosen[at] {
                _ if is_never => Now::Left,
                Some(window) => Now::Has(windows[window], false),
                None if opening => Now::Waits,
                None => Now::Left,
            });
        }
        let to_start = self.to_start(&setup, &open, &now);
        for (at, slot) in setup.slots.iter().enumerate() {
            // the others of the same app can open with it
            if to_start
                .iter()
                .any(|first| setup.slots[*first].opens_with(slot))
                && now[at] == Now::Left
            {
                now[at] = Now::Waits;
            }
        }
        let since = last_now.map_or_else(Instant::now, |last| last.since);
        let since = if to_start.is_empty() {
            since
        } else {
            Instant::now()
        };
        let opened = last_now.map_or_else(HashSet::new, |last| last.opened.clone());
        let count = last.map_or(0, |last| last.number) + 1;
        self.setup_layouts(&setup, &now, &monitors);
        self.starting = Some(Starting {
            now,
            more: Vec::new(),
            before: windows.into_iter().collect(),
            front: Window::active(),
            opened,
            since,
            number: count,
            setup,
        });
        for at in to_start {
            self.start_slot(at);
        }
        self.show_setup();
        self.minimise_others();
        self.timer(SETUP_TIMER, Some(WAIT.as_millis() as u32));
        ui::tell_window(self.main);
    }

    /// One slot for each app that has to start.
    fn to_start(&self, setup: &Setup, open: &[Open], now: &[Now]) -> Vec<usize> {
        let mut firsts: Vec<usize> = Vec::new();
        for (at, slot) in setup.slots.iter().enumerate() {
            let is_waiting =
                |(other, now): (&Slot, &Now)| *now == Now::Waits && other.opens_with(slot);
            let mut others = setup.slots.iter().zip(now);
            if now[at] != Now::Left
                || self.settings.is_never(&slot.app)
                || others.any(is_waiting)
                || firsts
                    .iter()
                    .any(|first| setup.slots[*first].opens_with(slot))
            {
                continue;
            }
            // Most apps only show the window that they have when they start again. One that is
            // for a title can have a start of its own.
            let has_own = !slot.title.is_empty() && !self.chosen_start(slot).is_empty();
            let is_open = open.iter().any(|open| {
                let title = if has_own {
                    open.title.as_str()
                } else {
                    slot.title.as_str()
                };
                slot.fits(&open.app, title, &open.start)
            });
            if !is_open {
                firsts.push(at);
            }
        }
        firsts
    }

    /// What the profile of the app starts in its place, such as a launcher.
    fn chosen_start(&self, slot: &Slot) -> String {
        if !slot.start.is_empty() {
            return slot.start.clone();
        }
        let profiles = self.settings.profiles.iter();
        let mut same = profiles.filter(|profile| {
            profile.on && profile.app.eq_ignore_ascii_case(&slot.app) && profile.title == slot.title
        });
        same.find(|profile| !profile.start.is_empty())
            .map_or(String::new(), |profile| profile.start.clone())
    }

    fn start_slot(&mut self, at: usize) {
        let Some(starting) = &self.starting else {
            return;
        };
        let slot = &starting.setup.slots[at];
        let wanted = ToOpen {
            app: slot.app.clone(),
            chosen: self.chosen_start(slot),
            known: self.known.of(&slot.app).unwrap_or_default().to_owned(),
        };
        let (main, number) = (self.main.0 as isize, starting.number);
        launch::start(wanted, move || {
            let main = HWND(main as *mut _);
            let (number, at) = (WPARAM(number), LPARAM(at as isize));
            let _ = unsafe { PostMessageW(Some(main), SETUP_FAILED, number, at) };
        });
    }

    /// The layouts of the setup. Its own windows do not follow, as they get their place after this.
    fn setup_layouts(&mut self, setup: &Setup, now: &[Now], monitors: &[Monitor]) {
        let mut changed = Vec::new();
        for shown in &setup.shown {
            let monitor = monitors
                .iter()
                .find(|m| m.name.eq_ignore_ascii_case(&shown.monitor));
            let Some(layout) = shown.now(&self.settings) else {
                continue;
            };
            // only when there are windows for its zones, or it would change for nothing
            let is_used = setup.slots.iter().any(|slot| {
                matches!(slot.spot, Spot::Zones(_))
                    && slot.monitor.eq_ignore_ascii_case(&shown.monitor)
            });
            if let Some(monitor) = monitor.filter(|_| is_used)
                && (self.settings.number(&monitor.name) != shown.number
                    || self.settings.layout(&monitor.name) != Some(&layout))
            {
                changed.push((monitor, shown));
            }
        }
        if changed.is_empty() {
            return;
        }
        self.change(|settings| {
            for (monitor, shown) in &changed {
                let sizes = shown.sizes(settings).map(|layout| layout.parts());
                settings.choose(&monitor.name, shown.number);
                if sizes.is_some() {
                    settings.resize(&monitor.name, sizes);
                }
            }
        });
        self.growth = None;
        let mine: Vec<Window> = now
            .iter()
            .filter_map(|now| match now {
                Now::Has(window, _) => Some(*window),
                _ => None,
            })
            .collect();
        let mut kept = Vec::new();
        for window in mine {
            kept.extend(
                self.zoned
                    .remove(&window)
                    .map(|zoned| (window, zoned.before)),
            );
        }
        for (monitor, _) in changed {
            self.follow_layout(monitor);
        }
        self.setup_sizes = kept.into_iter().collect();
    }

    /// Puts the windows that are open in their places, and in front of all others.
    fn show_setup(&mut self) {
        let Some(starting) = &self.starting else {
            return;
        };
        let mine = starting.now.iter().enumerate();
        let mine: Vec<(usize, Window)> = mine
            .filter_map(|(at, now)| match now {
                // Windows lets no app move a window of another one to this desktop
                Now::Has(window, _) if window.is_here() => Some((at, *window)),
                _ => None,
            })
            .collect();
        for &(at, window) in &mine {
            if window.is_minimized() {
                self.run(window, move || window.show_again());
            }
            if self.met.contains(&window) {
                self.put_in_slot(window, at);
            } else {
                // it was minimised since before this app started, so it gets its profile first
                self.meet(window, true);
            }
        }
        // one that was minimised takes its room back at once, also if another app does not answer now
        self.adapt();
        self.setup_sizes.clear();
        // The first one is the active window, and the others are right behind it. An app that is still
        // opening gets there when its window does.
        let Some((_, first)) = mine.first().copied() else {
            return;
        };
        first.activate();
        for &(_, window) in mine.iter().skip(1).rev() {
            self.run(window, move || window.show_behind(first));
        }
        if let Some(starting) = &mut self.starting {
            starting.front = Some(first);
        }
    }

    /// If the setup asks for it. After its first window is active, or Windows would choose another one.
    fn minimise_others(&self) {
        let Some(starting) = self.starting.as_ref().filter(|s| s.setup.minimises) else {
            return;
        };
        let own = window::own_app();
        for window in Window::all() {
            let is_other = starting.before.contains(&window) && starting.at(window).is_none()
                || window.is_app() && window.app() == own;
            if is_other && window.is_here() && !window.is_minimized() && !self.is_excluded(window) {
                window.minimise();
            }
        }
    }

    /// The border and the place that the setup has for this window.
    fn put_in_slot(&mut self, window: Window, at: usize) {
        let Some(starting) = &mut self.starting else {
            return;
        };
        starting.now[at] = Now::Has(window, true);
        let slot = starting.setup.slots[at].clone();
        let is_lost = starting.setup.is_lost(&self.settings, &slot);
        let monitors = window::monitors();
        let monitor = monitors
            .iter()
            .find(|m| m.name.eq_ignore_ascii_case(&slot.monitor));
        if self.is_there(window, &slot, monitor) {
            return;
        }
        log(&format!("{}: its place in the setup", about(window)));
        if window.is_borderless() != slot.borderless {
            if slot.borderless {
                let was_maximized = window.is_maximized();
                if let Some(place) = self.strip(window, true) {
                    self.settle(window, was_maximized.then_some(place));
                }
            } else {
                let _ = self.change_border(window, false);
            }
        }
        match slot.spot {
            Spot::Zones(zones) if !is_lost => {
                if let Some(monitor) = monitor {
                    self.growth = None;
                    self.note_place(window, monitor, &zones);
                    self.snap(window, monitor, zones);
                    let before = self.setup_sizes.get(&window).copied().flatten();
                    if let Some(zoned) = self.zoned.get_mut(&window).filter(|_| before.is_some()) {
                        zoned.before = before;
                    }
                }
            }
            Spot::Zones(_) => log(&format!("{}: its zone is gone", about(window))),
            Spot::Screen => {
                let mut screens = window::screens().into_iter();
                let screen = screens.find(|s| s.name.eq_ignore_ascii_case(&slot.monitor));
                if let Some(screen) = screen {
                    self.release(window);
                    self.cover(window, &screen);
                }
            }
            Spot::At(place) => {
                let (x, y) = place.center();
                let (x, y) = (x as i32, y as i32);
                let shows = |screen: &Monitor| {
                    let full = screen.full;
                    (full.left..full.right).contains(&x) && (full.top..full.bottom).contains(&y)
                };
                if window::screens().iter().any(shows) {
                    self.held.remove(&window);
                    self.full.remove(&window);
                    self.release(window);
                    self.put(window, window.in_zone(place));
                }
            }
        }
        // if it did not go anywhere
        self.show_borderless(window);
    }

    /// A window that opened, before anything is done with it. It keeps its slot also while it waits for the
    /// delay in its profile.
    pub(super) fn expect(&mut self, window: Window) {
        let Some(starting) = &mut self.starting else {
            return;
        };
        if window.is_owned() || starting.at(window).is_some() {
            return;
        }
        if !starting.before.contains(&window) {
            starting.opened.insert(window);
        }
        if let Some(at) = starting.slot_for(window) {
            starting.now[at] = Now::Has(window, false);
        } else if !starting.before.contains(&window)
            && let Some(app) = window.app()
            && starting
                .setup
                .slots
                .iter()
                .any(|slot| slot.app.eq_ignore_ascii_case(&app))
        {
            starting.more.push(window);
        }
    }

    /// If a setup says where this window goes, and it is not there yet.
    pub(super) fn has_slot(&mut self, window: Window) -> bool {
        // one with a title can have it only by now
        self.expect(window);
        let starting = self.starting.as_ref();
        starting.is_some_and(|s| s.now.contains(&Now::Has(window, false)))
    }

    /// After its profile, which gives it everything but its place.
    pub(super) fn arrives(&mut self, window: Window) {
        let Some(at) = self
            .starting
            .as_ref()
            .and_then(|starting| starting.at(window))
        else {
            return;
        };
        self.put_in_slot(window, at);
        let Some(starting) = &mut self.starting else {
            return;
        };
        // Windows can open it in front of the first one, or behind everything
        let has_front =
            |now: &Now| matches!(now, Now::Has(other, true) if Some(*other) == starting.front);
        let first_is_there = starting.now[..at].iter().any(has_front);
        if !starting.is_untouched() {
            if let Some(active) = Window::active() {
                self.run(window, move || window.show_behind(active));
            }
        } else if let Some(front) = starting.front.filter(|_| first_is_there) {
            if Window::active() != Some(front) {
                front.activate();
            }
            self.run(window, move || window.show_behind(front));
        } else {
            starting.front = Some(window);
            window.activate();
        }
    }

    /// The first window of an app can be one that only shows while it loads. When that is gone, the
    /// next one gets its place.
    pub fn follow_setup(&mut self) {
        let Some(starting) = &mut self.starting else {
            return;
        };
        if starting.more.is_empty() {
            return;
        }
        starting.more.retain(|window| window.exists());
        for window in starting.more.clone() {
            if window.is_app() && !window.is_minimized() && self.has_slot(window) {
                if let Some(starting) = &mut self.starting {
                    starting.more.retain(|other| *other != window);
                }
                self.arrives(window);
            }
        }
    }

    pub fn on_setup_failed(&mut self, number: usize, at: usize) {
        let Some(starting) = self.starting.as_mut().filter(|s| s.number == number) else {
            return;
        };
        let Some(slot) = starting.setup.slots.get(at) else {
            return;
        };
        for (other, now) in starting.setup.slots.iter().zip(&mut starting.now) {
            if other.opens_with(slot) && *now == Now::Waits {
                *now = Now::Failed;
            }
        }
        let text = format!(
            "{} did not start. Open it once yourself, and the setup finds it again.",
            short(&slot.app)
        );
        tray::say(self.main, &starting.setup.name, &text);
    }

    /// The wait is over. Whatever opens later follows its profile.
    pub fn on_setup_end(&mut self) {
        self.timer(SETUP_TIMER, None);
        let Some(starting) = self.starting.take() else {
            return;
        };
        let mut names: Vec<String> = Vec::new();
        for (slot, now) in starting.setup.slots.iter().zip(&starting.now) {
            let has_window = starting
                .setup
                .slots
                .iter()
                .zip(&starting.now)
                .any(|(other, now)| other.opens_with(slot) && matches!(now, Now::Has(..)));
            let name = short(&slot.app).to_owned();
            // a second window that its app did not open is no surprise
            if *now == Now::Waits && !has_window && !names.contains(&name) {
                names.push(name);
            }
        }
        log(&format!("setup: over, {} did not open", names.len()));
        if !names.is_empty() {
            let text = format!("{} did not open.", setups::list(&names));
            tray::say(self.main, &starting.setup.name, &text);
        }
    }

    /// For the window of the app: the zones that a window is in, each as a bit.
    pub fn zones_of(&self, window: Window) -> u64 {
        let zones = window
            .monitor()
            .map(|monitor| self.current(window, &monitor));
        let zones = zones.unwrap_or_default();
        if zones.is_empty() || zones.iter().any(|zone| *zone > 61) {
            return 0;
        }
        zones.iter().map(|zone| 1 << zone).sum()
    }
}
