//! Saved setups: a few windows with their places, which one shortcut opens or moves. No Windows
//! functions.

use crate::settings::{self, Keys, Settings};
use crate::shortcut::STORE_FRAME;
use crate::zones::{Layout, Rect};

/// Where a window of a setup goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spot {
    Zones(Vec<usize>),
    Screen,
    /// on the screen, in pixels
    At(Rect),
}

/// One window of a setup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    /// the file name, such as RuneLite.exe
    pub app: String,
    /// only a window with this in its title, unless it is empty
    pub title: String,
    /// for older apps from the Store, whose windows are all in the same app
    pub start: String,
    pub monitor: String,
    pub spot: Spot,
    pub borderless: bool,
}

/// The layout that a monitor had.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub monitor: String,
    pub number: usize,
    /// what it was then, as the user can have edited it since
    pub layout: Layout,
    /// after the user dragged the edges between windows
    pub resized: Option<Layout>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Setup {
    pub name: String,
    pub keys: Option<Keys>,
    /// all other windows, when it starts. Else they end up behind its own.
    pub minimises: bool,
    pub shown: Vec<Shown>,
    /// the first one gets the keyboard
    pub slots: Vec<Slot>,
}

const MINIMISES: &str = "minimise others";

fn written(text: &str) -> String {
    text.replace('%', "%25").replace('|', "%7C")
}

fn read(text: &str) -> String {
    text.replace("%7C", "|").replace("%25", "%")
}

fn quoted(text: &str) -> String {
    let inner = text.strip_prefix('"').and_then(|t| t.strip_suffix('"'));
    read(inner.unwrap_or(text))
}

impl Slot {
    /// "RuneLite.exe | on display1 | borderless | zone 2"
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split('|').map(str::trim);
        let app = parts.next().filter(|app| !app.is_empty())?.to_owned();
        let mut slot = Self {
            app,
            title: String::new(),
            start: String::new(),
            monitor: String::new(),
            spot: Spot::Screen,
            borderless: false,
        };
        let mut has_spot = false;
        for part in parts {
            let (word, rest) = part.split_once(' ').unwrap_or((part, ""));
            let spot = match word.to_ascii_lowercase().as_str() {
                "borderless" => {
                    slot.borderless = true;
                    continue;
                }
                "on" => {
                    slot.monitor = rest.to_owned();
                    continue;
                }
                "title" => {
                    slot.title = quoted(rest);
                    continue;
                }
                "starts" => {
                    slot.start = quoted(rest);
                    continue;
                }
                "fullscreen" => Spot::Screen,
                "zone" => {
                    let zones = rest.split_whitespace();
                    let zones = zones.map(|zone| zone.parse::<usize>().ok()?.checked_sub(1));
                    let zones: Vec<usize> = zones.collect::<Option<_>>()?;
                    Spot::Zones(Some(zones).filter(|zones| !zones.is_empty())?)
                }
                "at" => Spot::At(settings::exact(rest)?),
                _ => return None,
            };
            slot.spot = spot;
            has_spot = true;
        }
        has_spot.then_some(slot)
    }

    pub fn text(&self) -> String {
        let mut text = self.app.clone();
        if !self.monitor.is_empty() {
            text += &format!(" | on {}", self.monitor);
        }
        if self.borderless {
            text += " | borderless";
        }
        text += &match &self.spot {
            Spot::Zones(zones) => {
                let zones: Vec<String> = zones.iter().map(|zone| (zone + 1).to_string()).collect();
                format!(" | zone {}", zones.join(" "))
            }
            Spot::Screen => " | fullscreen".into(),
            Spot::At(at) => {
                let (width, height) = (at.width(), at.height());
                format!(" | at {} {} {width} {height}", at.left, at.top)
            }
        };
        if !self.title.is_empty() {
            text += &format!(" | title \"{}\"", written(&self.title));
        }
        if !self.start.is_empty() {
            text += &format!(" | starts \"{}\"", written(&self.start));
        }
        text
    }

    /// If a window of this app, with this title, can be the one.
    pub fn fits(&self, app: &str, title: &str, start: &str) -> bool {
        let is_frame = self.app.eq_ignore_ascii_case(STORE_FRAME) && !self.start.is_empty();
        self.app.eq_ignore_ascii_case(app)
            && title.to_lowercase().contains(&self.title.to_lowercase())
            && (!is_frame || self.start == start)
    }

    /// If one start opens both.
    pub fn opens_with(&self, other: &Self) -> bool {
        self.app.eq_ignore_ascii_case(&other.app)
            && self.title == other.title
            && self.start == other.start
    }
}

impl Shown {
    /// "display1 | 4 | columns 3", with the sizes after the user dragged an edge at the end
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split('|').map(str::trim);
        let monitor = parts.next().filter(|monitor| !monitor.is_empty())?;
        Some(Self {
            monitor: monitor.to_owned(),
            number: parts.next()?.parse().ok().filter(|number| *number < 10)?,
            layout: Layout::parse(parts.next()?)?,
            resized: match parts.next() {
                Some(resized) => Some(Layout::parse(resized)?),
                None => None,
            },
        })
    }

    pub fn text(&self) -> String {
        let layout = settings::value(&self.layout);
        let mut text = format!("{} | {} | {layout}", self.monitor, self.number);
        if let Some(resized) = &self.resized {
            text += &format!(" | {}", settings::value(resized));
        }
        text
    }

    /// What the monitor gets now: the layout with that number, and the sizes from dragging an edge if the
    /// layout is still the same.
    pub fn sizes(&self, settings: &Settings) -> Option<Layout> {
        let layout = settings.layouts[self.number].as_ref()?;
        let resized = self.resized.as_ref();
        resized.filter(|_| layout.is_like(&self.layout)).cloned()
    }

    pub fn now(&self, settings: &Settings) -> Option<Layout> {
        let sizes = self.sizes(settings);
        sizes.or_else(|| settings.layouts[self.number].clone())
    }
}

impl Setup {
    /// "Evening | shortcut Win+Alt+1 | minimise others". Its layouts and windows are on lines of their own, so it is
    /// there also if the shortcut cannot be read, or they would go to the setup before it.
    pub fn parse(text: &str) -> Self {
        let mut parts = text.split('|').map(str::trim);
        let name = parts.next().filter(|name| !name.is_empty());
        let parts: Vec<&str> = parts.collect();
        let mut keys = parts
            .iter()
            .filter_map(|part| part.strip_prefix("shortcut "));
        Self {
            name: read(name.unwrap_or("Setup")),
            keys: keys.next().and_then(Keys::parse),
            minimises: parts.contains(&MINIMISES),
            ..Self::default()
        }
    }

    pub fn text(&self) -> String {
        let keys = self.keys.map(|keys| format!(" | shortcut {}", keys.name()));
        let mut text = written(&self.name) + &keys.unwrap_or_default();
        if self.minimises {
            text += &format!(" | {MINIMISES}");
        }
        text
    }

    pub fn shown_on(&self, monitor: &str) -> Option<&Shown> {
        let mut shown = self.shown.iter();
        shown.find(|shown| shown.monitor.eq_ignore_ascii_case(monitor))
    }

    /// How many zones the layout of this monitor has, if the setup knows it.
    pub fn zone_count(&self, settings: &Settings, monitor: &str) -> usize {
        let layout = self
            .shown_on(monitor)
            .and_then(|shown| shown.now(settings))
            .or_else(|| settings.layout(monitor).cloned());
        layout.map_or(0, |layout| layout.parts().len())
    }

    /// If its zone is no longer in the layout, so that the user has to choose another one.
    pub fn is_lost(&self, settings: &Settings, slot: &Slot) -> bool {
        match &slot.spot {
            Spot::Zones(zones) => {
                let count = self.zone_count(settings, &slot.monitor);
                zones.iter().any(|zone| *zone >= count)
            }
            _ => false,
        }
    }
}

/// An open window, for the choice of the ones that a setup moves.
pub struct Open {
    pub app: String,
    pub title: String,
    pub start: String,
    /// the slots whose place it has already
    pub there: Vec<usize>,
}

/// The number of the window for each slot. The windows are in the order in which they were used, the
/// last one first.
pub fn assign(slots: &[Slot], windows: &[Open]) -> Vec<Option<usize>> {
    let mut found: Vec<Option<usize>> = vec![None; slots.len()];
    // the ones with a title first, as the others can take any window
    let mut order: Vec<usize> = (0..slots.len()).collect();
    order.sort_by_key(|slot| slots[*slot].title.is_empty());
    let fits =
        |slot: usize, window: &Open| slots[slot].fits(&window.app, &window.title, &window.start);
    let has_title = |window: &Open| {
        let mut titled = (0..slots.len()).filter(|slot| !slots[*slot].title.is_empty());
        titled.any(|slot| fits(slot, window))
    };
    for stays in [true, false] {
        for slot in &order {
            if found[*slot].is_some() {
                continue;
            }
            let free = |number: &usize| {
                let window = &windows[*number];
                !found.contains(&Some(*number))
                    && fits(*slot, window)
                    && (!stays || window.there.contains(slot))
            };
            let free: Vec<usize> = (0..windows.len()).filter(free).collect();
            // a window that a title asks for is only for another slot if there is nothing else
            let is_plain =
                |number: &&usize| !slots[*slot].title.is_empty() || !has_title(&windows[**number]);
            found[*slot] = free.iter().find(is_plain).or(free.first()).copied();
        }
    }
    found
}

/// For the user, such as "RuneLite, Claude and Brave".
pub fn list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [start @ .., last] => format!("{} and {last}", start.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(app: &str, zone: usize) -> Slot {
        Slot {
            app: app.into(),
            title: String::new(),
            start: String::new(),
            monitor: "display1".into(),
            spot: Spot::Zones(vec![zone]),
            borderless: true,
        }
    }

    fn open(app: &str, title: &str, there: &[usize]) -> Open {
        Open {
            app: app.into(),
            title: title.into(),
            start: String::new(),
            there: there.to_vec(),
        }
    }

    #[test]
    fn a_window_comes_back_the_same() {
        let mut one = slot("a b.exe", 0);
        one.spot = Spot::Zones(vec![0, 2]);
        one.title = "100% | \"x\" ".into();
        let mut two = slot("RuneLite.exe", 0);
        two.spot = Spot::At(Rect::new(-860, 0, 860, 1440));
        two.borderless = false;
        two.start = r"shell:AppsFolder\Game_1!App".into();
        let mut three = slot("c.exe", 0);
        three.spot = Spot::Screen;
        for slot in [one, two, three] {
            assert_eq!(Slot::parse(&slot.text()), Some(slot));
        }
        for bad in [
            "",
            "a.exe",
            "a.exe | zone 0",
            "a.exe | zone",
            "a.exe | at 1 2 0 4",
            "a.exe | up",
        ] {
            assert_eq!(Slot::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn sizes_go_with_an_edited_layout() {
        let mut settings = Settings::default();
        let shown = Shown::parse("display1 | 3 | columns 3 | columns 20 60 20").unwrap();
        assert_eq!(Shown::parse(&shown.text()), Some(shown.clone()));
        assert_eq!(shown.now(&settings), Layout::parse("columns 20 60 20"));
        settings.layouts[3] = Layout::parse("columns 2");
        assert_eq!(shown.sizes(&settings), None);
        assert_eq!(shown.now(&settings), Layout::parse("columns 2"));
        let setup = Setup {
            shown: vec![shown],
            slots: vec![slot("a.exe", 1), slot("b.exe", 2)],
            ..Setup::default()
        };
        let lost = |number: usize| setup.is_lost(&settings, &setup.slots[number]);
        assert_eq!((lost(0), lost(1)), (false, true));
    }

    #[test]
    fn windows_in_the_right_place_stay() {
        let slots = [slot("Brave.exe", 0), slot("Brave.exe", 2)];
        let windows = [
            open("Notes.exe", "", &[]),
            open("brave.exe", "used last", &[]),
            open("brave.exe", "", &[]),
            open("brave.exe", "in place", &[0]),
        ];
        assert_eq!(assign(&slots, &windows), [Some(3), Some(1)]);
        assert_eq!(assign(&slots, &windows[..2]), [Some(1), None]);
        assert_eq!(assign(&slots, &[]), [None, None]);
    }

    #[test]
    fn a_title_goes_first() {
        let mut mail = slot("Brave.exe", 1);
        mail.title = "Mail".into();
        let slots = [slot("Brave.exe", 0), mail];
        let windows = [
            open("Brave.exe", "my mail", &[]),
            open("Brave.exe", "News", &[]),
        ];
        assert_eq!(assign(&slots, &windows), [Some(1), Some(0)]);
        // nothing is in its place because of the title that it had before
        assert_eq!(assign(&slots, &windows[1..]), [Some(0), None]);
    }

    #[test]
    fn store_apps_are_told_apart() {
        let mut one = slot(STORE_FRAME, 0);
        one.start = "one".into();
        assert!(one.fits(STORE_FRAME, "", "one") && !one.fits(STORE_FRAME, "", "two"));
    }

    #[test]
    fn names_make_a_sentence() {
        let names = |count: usize| {
            ["A", "B", "C"][..count]
                .iter()
                .map(|n| (*n).into())
                .collect::<Vec<String>>()
        };
        assert_eq!(list(&names(1)), "A");
        assert_eq!(list(&names(2)), "A and B");
        assert_eq!(list(&names(3)), "A, B and C");
    }
}
