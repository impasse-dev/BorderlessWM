//! settings.txt, next to the app. Each line is "name = value".

use crate::grab::{Button, Grab, Held, Modifier, Series};
use crate::setups::{Setup, Shown, Slot};
use crate::zones::{Layout, Overlap, Rect};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Keys {
    pub win: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// a virtual key code
    pub key: u32,
}

impl Keys {
    pub fn parse(text: &str) -> Option<Self> {
        let mut keys = Self::default();
        for part in text.split('+') {
            match part.trim().to_ascii_lowercase().as_str() {
                "win" | "super" => keys.win = true,
                "ctrl" => keys.ctrl = true,
                "alt" => keys.alt = true,
                "shift" => keys.shift = true,
                _ if keys.key != 0 => return None,
                key => keys.key = code(key)?,
            }
        }
        keys.is_usable().then_some(keys)
    }

    /// A key alone, or with Shift, would be taken from normal typing.
    pub fn is_usable(self) -> bool {
        let alone = matches!(self.key, 0x70..=0x87 | 0x13 | 0x91);
        key_name(self.key).is_some() && (self.win || self.ctrl || self.alt || alone)
    }

    pub fn held(self) -> Held {
        Held([self.win, self.ctrl, self.alt, self.shift])
    }

    pub fn name(self) -> String {
        let held = [
            (self.win, "Win+"),
            (self.ctrl, "Ctrl+"),
            (self.alt, "Alt+"),
            (self.shift, "Shift+"),
        ];
        let held: String = held.iter().filter(|key| key.0).map(|key| key.1).collect();
        held + &key_name(self.key).unwrap_or_default()
    }
}

/// left of the 1
pub const GRAVE: u32 = 0xC0;

const NAMED: [(u32, &str); 9] = [
    (0x20, "Space"),
    (0x13, "Pause"),
    (0x23, "End"),
    (0x24, "Home"),
    (0x2D, "Insert"),
    (0x2E, "Delete"),
    (0x6A, "Num*"),
    (0x91, "ScrollLock"),
    (GRAVE, "`"),
];

fn key_name(key: u32) -> Option<String> {
    if let Some((_, name)) = NAMED.iter().find(|named| named.0 == key) {
        return Some((*name).to_owned());
    }
    match key {
        0x70..=0x87 => Some(format!("F{}", key - 0x6F)),
        // the codes of letters and digits are their ascii codes
        0x30..=0x39 | 0x41..=0x5A => char::from_u32(key).map(String::from),
        _ => None,
    }
}

fn code(name: &str) -> Option<u32> {
    let same = |key: &u32| key_name(*key).is_some_and(|key| key.eq_ignore_ascii_case(name));
    (0..=0xFF).find(same)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Border,
    Fill,
    Snapping,
    Open,
    /// the active app, or no longer
    Exclude,
    /// every window loses its border, or gets it back
    All,
    Minimise,
    Close,
}

impl Action {
    pub const ALL: [Self; 8] = [
        Self::Border,
        Self::Fill,
        Self::Snapping,
        Self::Open,
        Self::Exclude,
        Self::All,
        Self::Minimise,
        Self::Close,
    ];

    /// For the user.
    pub fn title(self) -> &'static str {
        match self {
            Self::Border => "Borderless on or off",
            Self::Fill => "Fullscreen",
            Self::Snapping => "Snapping on or off",
            Self::Open => "Open BorderlessWM",
            Self::Exclude => "Exclude or include its app",
            Self::All => "All windows borderless on or off",
            Self::Minimise => "Minimise",
            Self::Close => "Close",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Border => "border",
            Self::Fill => "fullscreen",
            Self::Snapping => "snapping",
            Self::Open => "open",
            Self::Exclude => "exclude",
            Self::All => "all borderless",
            Self::Minimise => "minimise",
            Self::Close => "close",
        }
    }
}

pub type Shortcuts = [Option<Keys>; Action::ALL.len()];

pub fn standard_shortcuts() -> Shortcuts {
    [
        "Win+B",
        "Win+Space",
        "",
        "Win+Shift+`",
        "Win+Shift+B",
        "Win+Ctrl+B",
        "Win+M",
        "Win+Q",
    ]
    .map(Keys::parse)
}

/// Where a window of an app goes when it opens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    #[default]
    Free,
    Zone(usize),
    Screen,
    /// on the screen, in pixels
    At(Rect),
}

/// What the second window of an app does, and the ones after it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Spread {
    /// the same as the first
    #[default]
    Same,
    /// the next zone without a window, or a bit further when there are no zones
    Next,
    /// it stays where it opens
    First,
}

/// Four numbers, such as "0 28 0 0".
fn sides(text: &str) -> Option<[i32; 4]> {
    let sides: Result<Vec<i32>, _> = text.split_whitespace().map(str::parse).collect();
    sides.ok()?.try_into().ok()
}

/// Left, top, width and height, such as "100 100 1280 720".
pub fn exact(text: &str) -> Option<Rect> {
    let [left, top, width, height] = sides(text)?;
    let is_size = |size: i32| (1..=20_000).contains(&size);
    let is_place = |at: i32| (-50_000..=50_000).contains(&at);
    let is_good = is_size(width) && is_size(height) && is_place(left) && is_place(top);
    is_good.then(|| Rect::new(left, top, left + width, top + height))
}

/// The advanced options of a profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extra {
    NoMenu,
    OnTop,
    NoTaskbar,
    NoCursor,
    KeepCursor,
    Mute,
}

impl Extra {
    pub const ALL: [Self; 6] = [
        Self::NoMenu,
        Self::OnTop,
        Self::NoTaskbar,
        Self::NoCursor,
        Self::KeepCursor,
        Self::Mute,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::NoMenu => "remove menus",
            Self::OnTop => "always on top",
            Self::NoTaskbar => "hide taskbar",
            Self::NoCursor => "hide cursor",
            Self::KeepCursor => "keep cursor inside",
            Self::Mute => "mute in background",
        }
    }
}

/// in seconds
pub const MOST_DELAY: u32 = 60;
/// in pixels
pub const MOST_TRIM: i32 = 500;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    /// the file name, such as RuneLite.exe
    pub app: String,
    pub on: bool,
    pub borderless: bool,
    pub place: Place,
    /// by the number of the extra
    pub extras: [bool; Extra::ALL.len()],
    /// seconds from when the app opens until its window changes
    pub delay: u32,
    /// only for windows with this in their title, unless it is empty
    pub title: String,
    pub spread: Spread,
    /// what is cut off the left, top, right and bottom of a window without a border
    pub trim: [i32; 4],
    /// opens the app, or shows it if it is open
    pub keys: Option<Keys>,
    /// what that starts, if it is not the app itself
    pub start: String,
}

impl Profile {
    pub fn new(app: &str) -> Self {
        Self {
            app: app.to_owned(),
            on: true,
            borderless: true,
            place: Place::Free,
            extras: [false; Extra::ALL.len()],
            delay: 0,
            title: String::new(),
            spread: Spread::Same,
            trim: [0; 4],
            keys: None,
            start: String::new(),
        }
    }

    /// If it is for a window with this title.
    pub fn fits(&self, title: &str) -> bool {
        title.to_lowercase().contains(&self.title.to_lowercase())
    }

    pub fn has(&self, extra: Extra) -> bool {
        self.on && self.extras[extra as usize]
    }

    /// "RuneLite.exe | borderless | zone 2 | off", with | because names of files have none
    fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split('|').map(str::trim);
        let app = parts.next().filter(|app| !app.is_empty())?;
        let mut profile = Self {
            borderless: false,
            ..Self::new(app)
        };
        for part in parts {
            if let Some(title) = part.strip_prefix("title ") {
                let quoted = title.strip_prefix('"').and_then(|t| t.strip_suffix('"'));
                let title = quoted.unwrap_or(title);
                profile.title = title.replace("%7C", "|").replace("%25", "%");
                continue;
            }
            if let Some(file) = part.strip_prefix("starts ") {
                profile.start = file.trim_matches('"').to_owned();
                continue;
            }
            match part.to_ascii_lowercase().as_str() {
                "next free zone" => profile.spread = Spread::Next,
                "only the first window" => profile.spread = Spread::First,
                part if part.starts_with("at ") => {
                    profile.place = Place::At(exact(&part["at ".len()..])?);
                }
                part if part.starts_with("trim ") => {
                    let trim = sides(&part["trim ".len()..])?;
                    let fits = trim.iter().all(|side| (0..=MOST_TRIM).contains(side));
                    profile.trim = fits.then_some(trim)?;
                }
                part if part.starts_with("shortcut ") => {
                    profile.keys = Some(Keys::parse(&part["shortcut ".len()..])?);
                }
                "off" => profile.on = false,
                "borderless" => profile.borderless = true,
                "fullscreen" | "fill screen" => profile.place = Place::Screen,
                part if part.starts_with("delay ") => {
                    let delay: u32 = part["delay ".len()..].trim().parse().ok()?;
                    profile.delay = Some(delay).filter(|delay| *delay <= MOST_DELAY)?;
                }
                part if Extra::ALL.iter().any(|extra| extra.name() == part) => {
                    let extra = Extra::ALL.iter().position(|extra| extra.name() == part)?;
                    profile.extras[extra] = true;
                }
                part => {
                    let zone: usize = part.strip_prefix("zone ")?.parse().ok()?;
                    profile.place = Place::Zone(zone.checked_sub(1)?);
                }
            }
        }
        Some(profile)
    }

    fn text(&self) -> String {
        let mut text = self.app.clone();
        if self.borderless {
            text += " | borderless";
        }
        match self.place {
            Place::Free => {}
            Place::Zone(zone) => text += &format!(" | zone {}", zone + 1),
            Place::Screen => text += " | fullscreen",
            Place::At(at) => {
                let (width, height) = (at.width(), at.height());
                text += &format!(" | at {} {} {width} {height}", at.left, at.top);
            }
        }
        match self.spread {
            Spread::Same => {}
            Spread::Next => text += " | next free zone",
            Spread::First => text += " | only the first window",
        }
        if self.trim != [0; 4] {
            let [left, top, right, bottom] = self.trim;
            text += &format!(" | trim {left} {top} {right} {bottom}");
        }
        if !self.title.is_empty() {
            let title = self.title.replace('%', "%25").replace('|', "%7C");
            text += &format!(" | title \"{title}\"");
        }
        if let Some(keys) = self.keys {
            text += &format!(" | shortcut {}", keys.name());
        }
        if !self.start.is_empty() {
            text += &format!(" | starts \"{}\"", self.start);
        }
        for extra in Extra::ALL {
            if self.extras[extra as usize] {
                text += &format!(" | {}", extra.name());
            }
        }
        if self.delay > 0 {
            text += &format!(" | delay {}", self.delay);
        }
        if !self.on {
            text += " | off";
        }
        text
    }
}

/// Of what shows over the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Colors {
    /// light or dark, or else the mode of Windows
    pub light: Option<bool>,
    /// of the zones, as 0xRRGGBB, in place of the light or dark ones
    pub zone: Option<u32>,
    pub chosen: Option<u32>,
    pub edge: Option<u32>,
    pub number: Option<u32>,
}

impl Colors {
    /// If one of the zones' colors was picked.
    pub fn is_custom(&self) -> bool {
        let picked = [self.zone, self.chosen, self.edge, self.number];
        picked.iter().any(Option::is_some)
    }
}

/// "#AACDFF" or "auto"
fn color(text: &str) -> Option<Option<u32>> {
    if text.eq_ignore_ascii_case("auto") {
        return Some(None);
    }
    let digits = text.strip_prefix('#').unwrap_or(text);
    let is_hex = digits.len() == 6 && digits.bytes().all(|digit| digit.is_ascii_hexdigit());
    is_hex.then(|| u32::from_str_radix(digits, 16).ok())
}

fn color_text(color: Option<u32>) -> String {
    color.map_or("auto".into(), |color| format!("#{color:06X}"))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub shortcuts: Shortcuts,
    /// what is held for each of the shortcuts with all arrow keys or numbers
    pub series: [Option<Held>; Series::ALL.len()],
    /// the user has seen the introduction
    pub introduced: bool,
    /// starts without the window of the app
    pub start_minimized: bool,
    pub snapping: bool,
    /// also without the keys that show the zones. They hide them then.
    pub every_drag: bool,
    /// for a new version, on GitHub
    pub check: bool,
    /// an app opens in the zone that it was in last
    pub reopen: bool,
    /// windows in zones have no round corners
    pub square: bool,
    /// title bars and frames that cannot be removed
    pub black_bars: bool,
    /// the line that Windows 11 draws around windows that keep their frame, else in its own colour
    pub black_outline: bool,
    /// the window that is dragged lets the zones show through
    pub see_through: bool,
    pub colors: Colors,
    /// asks Windows for the rights of an administrator when it starts
    pub administrator: bool,
    /// Win and the arrow keys go on to the zones of the next monitor
    pub across: bool,
    /// a drag shows the zones of all monitors
    pub all_monitors: bool,
    /// all monitors together have one layout
    pub span: bool,
    /// windows open on the monitor with the mouse
    pub open_here: bool,
    /// Alt+X with the left and right arrow keys moves all windows to the next monitor
    pub rotate: bool,
    /// each virtual desktop has its own layouts on the monitors
    pub per_desktop: bool,
    /// the taskbar only shows together with the Start menu
    pub hide_taskbar: bool,
    /// The desktop that shows, and if there are others. Not in the file, like the next one.
    pub desktop: String,
    pub has_desktops: bool,
    /// monitors that are higher than they are wide
    pub tall: Vec<String>,
    /// all layouts at the top of the screen while a window is dragged
    pub panel: bool,
    /// which zone of a canvas wins
    pub overlap: Overlap,
    /// a window that is dragged to an edge of the screen snaps there without the key
    pub edges: bool,
    /// windows go to the zones with the same numbers when the layout changes
    pub follow: bool,
    /// a window that is dragged out of its zone gets the size from before
    pub restore: bool,
    pub only_borderless: bool,
    pub space: i32,
    /// the layout of a monitor that has none of its own yet
    pub start: usize,
    /// the same for one that is higher than it is wide
    pub start_tall: usize,
    /// by number, 0 to 9
    pub layouts: [Option<Layout>; 10],
    pub names: [Option<String>; 10],
    /// how many of the layouts that come with the app were in this list once
    pub ready_layouts: usize,
    /// of the zones while dragging, in percent
    pub opacity: i32,
    pub numbers: bool,
    /// draws the zones with the graphics card
    pub graphics: bool,
    /// every normal window loses its border
    pub all_borderless: bool,
    /// apps that keep it then
    pub bordered: Vec<String>,
    pub profiles: Vec<Profile>,
    pub setups: Vec<Setup>,
    /// the excluded apps: nothing in this app changes them
    pub never: Vec<String>,
    /// moves any window with the mouse
    pub drag: Option<Grab>,
    /// changes the size of any window with the mouse. Never the same as the other one.
    pub size: Option<Grab>,
    /// windows get their new size only at the end, and until then there is a line around it
    pub outline: bool,
    /// zones make room for a window that needs more than its own
    pub dynamic: bool,
    pub monitors: Vec<(String, usize)>,
    /// the layout of a monitor after the user dragged the edges between windows
    pub resized: Vec<(String, Layout)>,
}

impl Default for Settings {
    fn default() -> Self {
        let layouts = [
            "",
            "priority 3",
            "columns 2",
            "columns 3",
            "grid 4",
            "priority 5",
            "rows 2",
            "split left",
            "split right",
            "",
        ];
        Self {
            shortcuts: standard_shortcuts(),
            series: Series::ALL.map(|series| Some(series.standard())),
            introduced: true,
            start_minimized: false,
            snapping: true,
            every_drag: false,
            check: true,
            reopen: false,
            square: true,
            black_bars: true,
            black_outline: false,
            see_through: false,
            colors: Colors::default(),
            administrator: false,
            across: false,
            all_monitors: false,
            span: false,
            open_here: false,
            rotate: false,
            per_desktop: true,
            hide_taskbar: false,
            desktop: String::new(),
            has_desktops: false,
            tall: Vec::new(),
            panel: false,
            overlap: Overlap::Smallest,
            edges: true,
            follow: true,
            restore: false,
            only_borderless: false,
            space: 0,
            start: 4,
            start_tall: 6,
            layouts: layouts.map(Layout::parse),
            names: [const { None }; 10],
            ready_layouts: 8,
            opacity: 10,
            numbers: true,
            graphics: true,
            all_borderless: false,
            bordered: Vec::new(),
            profiles: Vec::new(),
            setups: Vec::new(),
            never: Vec::new(),
            drag: Some(Grab::standard()),
            size: None,
            outline: false,
            dynamic: true,
            monitors: Vec::new(),
            resized: Vec::new(),
        }
    }
}

const LAYOUT: &str = "layout ";
const SHORTCUT: &str = "shortcut ";
const NAME: &str = "name ";
const MONITOR: &str = "monitor ";
const RESIZED: &str = "resized ";

/// As on the keyboard, where 0 comes after 9. The number of a layout is its place.
pub const LAYOUT_ORDER: [usize; 10] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 0];

impl Settings {
    /// Gives the settings, and the lines that it could not read.
    pub fn parse(text: &str) -> (Self, Vec<String>) {
        let mut settings = Self {
            // files from before there were more do not say it
            ready_layouts: 6,
            ..Self::default()
        };
        let mut bad = Vec::new();
        for line in text.trim_start_matches('\u{feff}').lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let known = line.split_once('=').and_then(|(name, value)| {
                let name = name.trim().to_ascii_lowercase();
                settings.set(&name, value.trim())
            });
            if known.is_none() {
                bad.push(line.to_owned());
            }
        }
        settings.add_ready_layouts();
        settings.part_shortcuts();
        if settings.size == settings.drag {
            settings.size = None;
        }
        for (index, series) in Series::ARROWS.into_iter().enumerate() {
            let mut before = Series::ARROWS[..index].iter();
            if before.any(|other| settings.held(*other) == settings.held(series)) {
                settings.series[series as usize] = None;
            }
        }
        (settings, bad)
    }

    /// The user can have the keys of an action that came with a newer version on another one, which
    /// keeps them.
    fn part_shortcuts(&mut self) {
        for action in 1..self.shortcuts.len() {
            let (before, after) = self.shortcuts.split_at_mut(action);
            if before.contains(&after[0]) {
                after[0] = None;
            }
        }
    }

    /// Adds the layouts that came with a newer version than the one that wrote the file. They go to
    /// free numbers, so that no other layout gets another one.
    fn add_ready_layouts(&mut self) {
        let ready = Self::default().layouts;
        let ready: Vec<Layout> = ready.into_iter().flatten().collect();
        let count = ready.len();
        for layout in ready.into_iter().skip(self.ready_layouts) {
            let is_there = self
                .layouts
                .iter()
                .flatten()
                .any(|own| own.is_like(&layout));
            let mut free = LAYOUT_ORDER.into_iter();
            let free = free.find(|number| self.layouts[*number].is_none());
            if let Some(number) = free.filter(|_| !is_there) {
                self.layouts[number] = Some(layout);
            }
        }
        self.ready_layouts = count;
    }

    fn set(&mut self, name: &str, value: &str) -> Option<()> {
        let on = || match value.to_ascii_lowercase().as_str() {
            "on" => Some(true),
            "off" => Some(false),
            _ => None,
        };
        let number = |text: &str| text.parse().ok().filter(|number| *number < 10);
        if let Some(name) = name.strip_prefix(LAYOUT) {
            let layout = match value {
                "" => None,
                _ => Some(Layout::parse(value)?),
            };
            self.layouts[number(name)?] = layout;
        } else if name == "shortcut fill screen" {
            // the old name, from when it had no keys at first
            if !value.is_empty() {
                self.shortcuts[Action::Fill as usize] = Some(Keys::parse(value)?);
            }
        } else if let Some(name) = name.strip_prefix(SHORTCUT) {
            let action = Action::ALL
                .iter()
                .position(|action| action.name() == name)?;
            self.shortcuts[action] = match value {
                "" => None,
                _ => Some(Keys::parse(value)?),
            };
        } else if let Some(series) = Series::ALL.into_iter().find(|series| series.name() == name) {
            self.series[series as usize] = if value.eq_ignore_ascii_case("off") {
                None
            } else {
                Some(Held::parse(value).filter(|held| series.problem(*held).is_none())?)
            };
        } else if let Some(name) = name.strip_prefix(NAME) {
            self.names[number(name)?] = Some(value.to_owned()).filter(|name| !name.is_empty());
        } else if let Some(name) = name.strip_prefix(MONITOR) {
            self.monitors.push((name.to_owned(), number(value)?));
        } else if let Some(name) = name.strip_prefix(RESIZED) {
            self.resized.push((name.to_owned(), Layout::parse(value)?));
        } else {
            match name {
                // from the first version
                "toggle" => self.shortcuts[0] = Some(Keys::parse(value)?),
                "introduction seen" => self.introduced = on()?,
                "start minimized" => self.start_minimized = on()?,
                "snapping" | "snap keys" => self.snapping = on()?,
                "screen edges" => self.edges = on()?,
                "follow layout" => self.follow = on()?,
                "dynamic zones" => self.dynamic = on()?,
                // was on for everyone before
                "restore size" => {}
                "size from before" => self.restore = on()?,
                "grab and move" => {
                    self.drag = match value.to_ascii_lowercase().as_str() {
                        "off" => None,
                        // from when it was only a key, always with the middle button
                        "win" | "shift" => Some(Grab::standard()),
                        "alt" => Some(Grab::new(&[Modifier::Alt], Button::Middle)),
                        other => Some(Grab::parse(other)?),
                    }
                }
                "resize with the mouse" => {
                    self.size = match value.to_ascii_lowercase().as_str() {
                        "off" => None,
                        // from when it was the other one with Shift
                        "on" => self.drag.map(|drag| {
                            let mut size = drag;
                            size.held.0[Modifier::Shift as usize] = true;
                            size
                        }),
                        other => Some(Grab::parse(other)?),
                    }
                }
                "outline while resizing" => self.outline = on()?,
                // was on for everyone before
                "grab to resize" => {}
                "check for updates" => self.check = on()?,
                // from when the app installed new versions
                "update automatically" => {}
                "zones with every drag" => self.every_drag = on()?,
                // from when Shift did this
                "hold shift" => self.every_drag = !on()?,
                "reopen in last zone" => self.reopen = on()?,
                "square corners" => self.square = on()?,
                "black title bars" => self.black_bars = on()?,
                "outline" => {
                    self.black_outline = match value.to_ascii_lowercase().as_str() {
                        "black" => true,
                        "native" => false,
                        _ => return None,
                    }
                }
                "see through while dragging" => self.see_through = on()?,
                // only in 0.32.1, and most apps did not let it work
                "cut off own frames" => {}
                "run as administrator" => self.administrator = on()?,
                "colors" => {
                    self.colors.light = match value {
                        "auto" => None,
                        "light" => Some(true),
                        "dark" => Some(false),
                        _ => return None,
                    }
                }
                "zone color" => self.colors.zone = color(value)?,
                "chosen zone color" => self.colors.chosen = color(value)?,
                "zone edge color" => self.colors.edge = color(value)?,
                "zone number color" => self.colors.number = color(value)?,
                "arrows across monitors" => self.across = on()?,
                "zones on all monitors" => self.all_monitors = on()?,
                "zones span monitors" => self.span = on()?,
                "open on active monitor" => self.open_here = on()?,
                "rotate windows" => self.rotate = on()?,
                "layouts per desktop" => self.per_desktop = on()?,
                "taskbar only with start" => self.hide_taskbar = on()?,
                "start layout for tall monitors" => self.start_tall = number(value)?,
                "top panel" => self.panel = on()?,
                "overlapping zones" => {
                    let known = OVERLAPS.iter().find(|known| known.1 == value)?;
                    self.overlap = known.0;
                }
                "graphics card" => self.graphics = on()?,
                "zone numbers" => self.numbers = on()?,
                "zone opacity" => {
                    self.opacity = value.parse().ok().filter(|o| (10..=100).contains(o))?
                }
                "all borderless" => self.all_borderless = on()?,
                "keep border" => self.bordered.push(value.to_owned()),
                "never" => self.never.push(value.to_owned()),
                "only borderless" => self.only_borderless = on()?,
                "space" => self.space = value.parse().ok().filter(|s| (0..=200).contains(s))?,
                "ready layouts" => self.ready_layouts = value.parse().ok()?,
                "start layout" => self.start = number(value)?,
                "always" => self.profiles.push(Profile::new(value)),
                "profile" => self.profiles.push(Profile::parse(value)?),
                "setup" => self.setups.push(Setup::parse(value)),
                // these are about the setup above them
                "setup layout" => {
                    let shown = Shown::parse(value)?;
                    self.setups.last_mut()?.shown.push(shown);
                }
                "setup window" => {
                    let slot = Slot::parse(value)?;
                    self.setups.last_mut()?.slots.push(slot);
                }
                _ => return None,
            }
        }
        Some(())
    }

    pub fn text(&self) -> String {
        let on = |on| if on { "on" } else { "off" };
        let mut text = format!(
            "# BorderlessWM. The app's window changes this file too.\n\
             \n\
             introduction seen = {}\n\
             start minimized = {}\n\
             # on GitHub, once a day\n\
             check for updates = {}\n\
             snapping = {}\n\
             zones with every drag = {}\n\
             # the layouts at the top of the screen while a window is dragged\n\
             top panel = {}\n\
             # the zone that wins: smallest, largest, split or nearest\n\
             overlapping zones = {}\n\
             reopen in last zone = {}\n\
             square corners = {}\n\
             # only the ones that cannot be removed\n\
             black title bars = {}\n\
             # around browsers and other apps that keep their frame: native or black\n\
             outline = {}\n\
             see through while dragging = {}\n\
             run as administrator = {}\n\
             # light, dark or auto for the mode of Windows\n\
             colors = {}\n\
             # such as #3F9BE0, or auto\n\
             zone color = {}\n\
             chosen zone color = {}\n\
             zone edge color = {}\n\
             zone number color = {}\n\
             # for several monitors. Rotating is Alt+X with the left or right arrow key\n\
             arrows across monitors = {}\n\
             zones on all monitors = {}\n\
             zones span monitors = {}\n\
             open on active monitor = {}\n\
             rotate windows = {}\n\
             start layout for tall monitors = {}\n\
             # virtual desktops\n\
             layouts per desktop = {}\n\
             taskbar only with start = {}\n\
             screen edges = {}\n\
             follow layout = {}\n\
             # the zones next to a window get smaller when it needs more room\n\
             dynamic zones = {}\n\
             # when a window is dragged out of its zone\n\
             size from before = {}\n\
             # keys and a mouse button: Left, Middle, Right, Mouse4 or Mouse5. Or off\n\
             grab and move = {}\n\
             resize with the mouse = {}\n\
             outline while resizing = {}\n\
             only borderless = {}\n\
             zone numbers = {}\n\
             zone opacity = {}\n\
             graphics card = {}\n\
             # pixels around zones\n\
             space = {}\n\
             \n\
             # the layouts are columns, rows, grid, priority, zones or canvas.\n\
             # \"columns 3\" is three equal columns, \"columns 25 50 25\" gives their sizes.\n",
            on(self.introduced),
            on(self.start_minimized),
            on(self.check),
            on(self.snapping),
            on(self.every_drag),
            on(self.panel),
            OVERLAPS
                .iter()
                .find(|known| known.0 == self.overlap)
                .map_or("", |known| known.1),
            on(self.reopen),
            on(self.square),
            on(self.black_bars),
            if self.black_outline {
                "black"
            } else {
                "native"
            },
            on(self.see_through),
            on(self.administrator),
            match self.colors.light {
                None => "auto",
                Some(true) => "light",
                Some(false) => "dark",
            },
            color_text(self.colors.zone),
            color_text(self.colors.chosen),
            color_text(self.colors.edge),
            color_text(self.colors.number),
            on(self.across),
            on(self.all_monitors),
            on(self.span),
            on(self.open_here),
            on(self.rotate),
            self.start_tall,
            on(self.per_desktop),
            on(self.hide_taskbar),
            on(self.edges),
            on(self.follow),
            on(self.dynamic),
            on(self.restore),
            self.drag.map_or("off".into(), Grab::text),
            self.size.map_or("off".into(), Grab::text),
            on(self.outline),
            on(self.only_borderless),
            on(self.numbers),
            self.opacity,
            on(self.graphics),
            self.space,
        );
        for (number, layout) in self.layouts.iter().enumerate() {
            let layout = layout.as_ref().map_or(String::new(), value);
            text += format!("{LAYOUT}{number} = {layout}").trim_end();
            text += "\n";
            if let Some(name) = &self.names[number] {
                text += &format!("{NAME}{number} = {name}\n");
            }
        }
        text += "# how many of the layouts that come with the app were in this list once\n";
        text += &format!("ready layouts = {}\n", self.ready_layouts);
        text += &format!("start layout = {}\n", self.start);
        text += "\n";
        for (action, keys) in Action::ALL.iter().zip(self.shortcuts) {
            let keys = keys.map_or(String::new(), Keys::name);
            text += format!("{SHORTCUT}{} = {keys}", action.name()).trim_end();
            text += "\n";
        }
        text += "# the keys to hold with the arrow keys, or with a number for the layout. Or off\n";
        for series in Series::ALL {
            let held = self.held(series).map_or("off".into(), Held::text);
            text += &format!("{} = {held}\n", series.name());
        }
        text +=
            "\n# what an app gets when it opens: profile = RuneLite.exe | borderless | zone 2\n";
        for profile in &self.profiles {
            text += &format!("profile = {}\n", profile.text());
        }
        text += "\n# windows with their places, which one shortcut opens or moves\n";
        for setup in &self.setups {
            text += &format!("setup = {}\n", setup.text());
            for shown in &setup.shown {
                text += &format!("setup layout = {}\n", shown.text());
            }
            for slot in &setup.slots {
                text += &format!("setup window = {}\n", slot.text());
            }
        }
        text += "\n# every window without a border, but not these: keep border = App.exe\n";
        text += &format!("all borderless = {}\n", on(self.all_borderless));
        for app in &self.bordered {
            text += &format!("keep border = {app}\n");
        }
        text += "\n# excluded apps, which are never changed, such as: never = Game.exe\n";
        for app in &self.never {
            text += &format!("never = {app}\n");
        }
        text += "\n# the last layout of each monitor\n";
        for (monitor, layout) in &self.monitors {
            text += &format!("{MONITOR}{monitor} = {layout}\n");
        }
        for (monitor, layout) in &self.resized {
            text += &format!("{RESIZED}{monitor} = {}\n", value(layout));
        }
        text
    }

    /// What the user calls a layout.
    pub fn layout_name(&self, number: usize) -> String {
        let own = self.names[number].clone();
        own.unwrap_or_else(|| {
            self.layouts[number]
                .as_ref()
                .map_or(String::new(), Layout::name)
        })
    }

    /// The one that a window with this title gets. A profile with a title goes first.
    pub fn profile_for(&self, app: &str, title: &str) -> Option<&Profile> {
        let mine = |profile: &&Profile| {
            profile.on && profile.app.eq_ignore_ascii_case(app) && profile.fits(title)
        };
        let profiles = self.profiles.iter().filter(mine);
        // the first of the longest
        profiles.rev().max_by_key(|profile| profile.title.len())
    }

    pub fn keys(&self, action: Action) -> Option<Keys> {
        self.shortcuts[action as usize]
    }

    pub fn held(&self, series: Series) -> Option<Held> {
        self.series[series as usize]
    }

    /// For the user, such as "Win + Ctrl + 3".
    pub fn layout_keys(&self, number: usize) -> Option<String> {
        let held = self.held(Series::Layout)?;
        Some(format!("{} + {number}", held.name()))
    }

    /// The profiles with a shortcut that opens their app, and their numbers.
    pub fn openers(&self) -> impl Iterator<Item = (usize, &Profile)> {
        let works = |profile: &Profile| {
            profile.on && profile.keys.is_some() && !self.is_never(&profile.app)
        };
        let profiles = self.profiles.iter().enumerate();
        profiles.filter(move |(_, profile)| works(profile))
    }

    /// If a shortcut or a setup starts this app.
    pub fn is_started(&self, app: &str) -> bool {
        let same = |other: &str| other.eq_ignore_ascii_case(app);
        self.openers().any(|(_, profile)| same(&profile.app))
            || self
                .setups
                .iter()
                .any(|setup| setup.slots.iter().any(|slot| same(&slot.app)))
    }

    /// Takes the keys from any other action.
    pub fn set_keys(&mut self, action: Action, keys: Option<Keys>) {
        for old in &mut self.shortcuts {
            if *old == keys {
                *old = None;
            }
        }
        self.shortcuts[action as usize] = keys;
    }

    /// If the app keeps its border when all others lose theirs.
    pub fn is_bordered(&self, app: &str) -> bool {
        self.bordered
            .iter()
            .any(|name| name.eq_ignore_ascii_case(app))
    }

    pub fn keep_border(&mut self, app: &str, keep: bool) {
        self.bordered.retain(|name| !name.eq_ignore_ascii_case(app));
        if keep {
            self.bordered.push(app.to_owned());
        }
    }

    /// Leaves an app out of everything, or no longer. A profile that it has is kept.
    pub fn exclude(&mut self, app: &str, on: bool) {
        self.never.retain(|name| !name.eq_ignore_ascii_case(app));
        if on {
            self.never.push(app.to_owned());
            self.never.sort_by_key(|name| name.to_lowercase());
        }
    }

    pub fn is_never(&self, app: &str) -> bool {
        self.never.iter().any(|name| name.eq_ignore_ascii_case(app))
    }

    /// What the layout of a monitor is kept under. That is only its name until there is another
    /// desktop.
    fn place_of(&self, monitor: &str) -> String {
        if self.per_desktop && self.has_desktops && !self.desktop.is_empty() {
            format!("{monitor} {}", self.desktop)
        } else {
            monitor.to_owned()
        }
    }

    fn known_number(&self, place: &str) -> Option<usize> {
        let own = |known: &&(String, usize)| known.0.eq_ignore_ascii_case(place);
        self.monitors.iter().find(own).map(|known| known.1)
    }

    pub fn number(&self, monitor: &str) -> usize {
        let is_tall = self.tall.iter().any(|tall| tall == monitor);
        let start = if is_tall { self.start_tall } else { self.start };
        // a new desktop starts with the layouts from before there were more
        self.known_number(&self.place_of(monitor))
            .or_else(|| self.known_number(monitor))
            .unwrap_or(start)
    }

    /// The layout that is on a monitor now.
    pub fn layout(&self, monitor: &str) -> Option<&Layout> {
        let place = self.place_of(monitor);
        let has_own = self.known_number(&place).is_some();
        let place = if has_own { &place } else { monitor };
        let resized = |known: &&(String, Layout)| known.0.eq_ignore_ascii_case(place);
        let resized = self.resized.iter().find(resized).map(|known| &known.1);
        resized.or(self.layouts[self.number(monitor)].as_ref())
    }

    /// The numbers of all layouts, in the order in which they show, which is that of the keyboard.
    pub fn layout_order(&self) -> Vec<usize> {
        let numbers = LAYOUT_ORDER.into_iter();
        numbers
            .filter(|number| self.layouts[*number].is_some())
            .collect()
    }

    /// Puts the layouts with these numbers in this order, and gives them their new numbers. What
    /// uses a layout keeps the same one.
    pub fn arrange_layouts(&mut self, order: &[usize]) {
        let mut layouts: [Option<Layout>; 10] = Default::default();
        let mut names: [Option<String>; 10] = Default::default();
        for (old, new) in order.iter().zip(LAYOUT_ORDER) {
            layouts[new] = self.layouts[*old].take();
            names[new] = self.names[*old].take();
        }
        (self.layouts, self.names) = (layouts, names);
        let used = self.monitors.iter_mut().map(|monitor| &mut monitor.1);
        let setups = self.setups.iter_mut().flat_map(|setup| &mut setup.shown);
        let setups = setups.map(|shown| &mut shown.number);
        for number in used
            .chain([&mut self.start, &mut self.start_tall])
            .chain(setups)
        {
            let place = order.iter().position(|old| old == number);
            *number = LAYOUT_ORDER[place.unwrap_or(0)];
        }
    }

    /// What used the layout gets the one that takes its place. The last layout stays.
    pub fn delete_layout(&mut self, number: usize) {
        let order = self.layout_order();
        let Some(place) = order.iter().position(|known| *known == number) else {
            return;
        };
        let Some(next) = order.get(place + 1).or(order[..place].last()).copied() else {
            return;
        };
        self.forget_resized(number);
        self.layouts[number] = None;
        self.names[number] = None;
        let used = self.monitors.iter_mut().map(|monitor| &mut monitor.1);
        let setups = self.setups.iter_mut().flat_map(|setup| &mut setup.shown);
        let setups = setups.map(|shown| &mut shown.number);
        for used in used
            .chain([&mut self.start, &mut self.start_tall])
            .chain(setups)
        {
            if *used == number {
                *used = next;
            }
        }
        // the ones after it move up
        self.arrange_layouts(&self.layout_order());
    }

    /// The layouts that the app came with, and that are not in the list any more.
    pub fn deleted_layouts(&self) -> Vec<Layout> {
        let ready = Self::default().layouts.into_iter().flatten();
        ready
            .filter(|layout| {
                !self
                    .layouts
                    .iter()
                    .flatten()
                    .any(|known| known.is_like(layout))
            })
            .collect()
    }

    /// Keeps the zones that the user made by dragging edges, or goes back to the layout.
    pub fn resize(&mut self, monitor: &str, zones: Option<Vec<Rect>>) {
        // so that it is this desktop that changes, and no other
        let (place, number) = (self.place_of(monitor), self.number(monitor));
        self.keep_number(&place, number);
        self.resized
            .retain(|known| !known.0.eq_ignore_ascii_case(&place));
        let resized = zones.map(|zones| (place, Layout::Custom(zones)));
        self.resized.extend(resized);
    }

    fn keep_number(&mut self, place: &str, layout: usize) {
        self.monitors
            .retain(|known| !known.0.eq_ignore_ascii_case(place));
        self.monitors.push((place.to_owned(), layout));
    }

    /// Forgets what is kept for desktops that are gone.
    pub fn forget_desktops(&mut self, desktops: &[String]) {
        let stays = |place: &str| {
            let desktop = place.split_once(' ').map(|place| place.1);
            desktop.is_none_or(|desktop| desktops.iter().any(|known| known == desktop))
        };
        self.monitors.retain(|known| stays(&known.0));
        self.resized.retain(|known| stays(&known.0));
    }

    /// For when a layout was edited.
    pub fn forget_resized(&mut self, layout: usize) {
        let mut resized = std::mem::take(&mut self.resized);
        resized.retain(|known| self.number(&known.0) != layout);
        self.resized = resized;
    }

    pub fn choose(&mut self, monitor: &str, layout: usize) {
        self.resize(monitor, None);
        self.keep_number(&self.place_of(monitor), layout);
    }
}

const OVERLAPS: [(Overlap, &str); 4] = [
    (Overlap::Smallest, "smallest"),
    (Overlap::Largest, "largest"),
    (Overlap::Split, "split"),
    (Overlap::Nearest, "nearest"),
];

pub fn value(layout: &Layout) -> String {
    let shares = |kind: &str, shares: &[i32]| {
        if shares.iter().all(|share| *share == shares[0]) {
            return format!("{kind} {}", shares.len());
        }
        let shares: Vec<String> = shares.iter().map(i32::to_string).collect();
        format!("{kind} {}", shares.join(" "))
    };
    match layout {
        Layout::Columns(columns) => shares("columns", columns),
        Layout::Rows(rows) => shares("rows", rows),
        Layout::Grid(count) => format!("grid {count}"),
        Layout::Priority(count) => format!("priority {count}"),
        Layout::Split { left: true } => "split left".into(),
        Layout::Split { left: false } => "split right".into(),
        Layout::Custom(zones) | Layout::Canvas(zones) => {
            let zone = |z: &Rect| format!(" {},{},{},{}", z.left, z.top, z.right, z.bottom);
            let kind = if layout.is_canvas() {
                "canvas"
            } else {
                "zones"
            };
            format!("{kind}{}", zones.iter().map(zone).collect::<String>())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_comes_back_the_same() {
        let mut settings = Settings {
            introduced: false,
            start_minimized: true,
            space: 0,
            only_borderless: true,
            profiles: vec![Profile::new("RuneLite.exe"), Profile::new("a b.exe")],
            ..Settings::default()
        };
        settings.profiles[0].place = Place::Zone(1);
        settings.profiles[1] = Profile {
            on: false,
            borderless: false,
            place: Place::Screen,
            ..settings.profiles[1].clone()
        };
        settings.profiles[0].extras = [true, false, true, true, false, true];
        settings.profiles[0].delay = 7;
        settings.profiles[0].title = "100% | \u{c9}t\u{e9} - ".into();
        settings.profiles[0].spread = Spread::Next;
        settings.profiles[0].trim = [0, 28, 3, 0];
        settings.profiles.push(Profile {
            place: Place::At(Rect::new(-860, 0, 860, 1440)),
            spread: Spread::First,
            ..Profile::new("c.exe")
        });
        settings.set_keys(Action::Fill, Keys::parse("Win+B"));
        settings.series = ["Ctrl+Shift", "Win+Shift", "Alt", "Ctrl+Alt"].map(Held::parse);
        assert_eq!(settings.keys(Action::Border), None);
        settings.layouts[7] = Layout::parse("columns 25 50 25");
        settings.layouts[6] = None;
        settings.layouts[8] = Layout::parse("zones 0,0,5000,10000 5000,0,10000,10000");
        settings.names[8] = Some("Game = left".into());
        settings.never.push("Riot Client.exe".into());
        settings.every_drag = true;
        settings.check = false;
        settings.across = true;
        settings.all_monitors = true;
        settings.span = true;
        settings.open_here = true;
        settings.rotate = true;
        settings.start_tall = 2;
        settings.per_desktop = false;
        settings.reopen = true;
        settings.square = false;
        settings.black_bars = false;
        settings.black_outline = true;
        settings.see_through = true;
        settings.administrator = true;
        settings.colors.light = Some(false);
        settings.colors.chosen = Some(0x00AB01);
        settings.panel = true;
        settings.overlap = Overlap::Nearest;
        settings.layouts[9] = Layout::parse("canvas 0,0,5000,10000 2500,0,10000,9000");
        settings.all_borderless = true;
        settings.keep_border("Notes.exe", true);
        settings.edges = false;
        settings.follow = false;
        settings.dynamic = false;
        settings.restore = true;
        settings.drag = Grab::parse("Ctrl+Alt+Left");
        settings.size = Grab::parse("Mouse5");
        settings.outline = true;
        settings.setups = ["Work | shortcut Win+Alt+1", "a | b"]
            .map(Setup::parse)
            .into();
        settings.setups[0].name = "50% | Work".into();
        settings.setups[1].minimises = true;
        for text in [
            "display1 | 3 | columns 25 50 25",
            "display2 | 1 | grid 4 | columns 2",
        ] {
            settings.setups[0].shown.extend(Shown::parse(text));
        }
        settings.setups[0].slots = vec![Slot::parse("a.exe | on display1 | zone 1 2").unwrap()];
        settings.choose("display1", 2);
        settings.choose("DISPLAY1", 3);
        let halves = Layout::parse("columns 2").unwrap().parts();
        settings.resize("display1", Some(halves.clone()));
        let (read, bad) = Settings::parse(&settings.text());
        assert_eq!(bad, Vec::<String>::new());
        assert_eq!(read.number("display1"), 3);
        assert_eq!(read.number("display2"), 4);
        assert!(read.profile_for("C.EXE", "").is_some());
        settings.monitors = read.monitors.clone();
        assert_eq!(read, settings);
    }

    #[test]
    fn setups_keep_their_layout() {
        let mut settings = Settings::default();
        let shown = ["display1 | 3 | columns 3", "display2 | 2 | columns 2"];
        settings.setups = vec![Setup {
            shown: shown.iter().filter_map(|text| Shown::parse(text)).collect(),
            ..Setup::parse("Work")
        }];
        settings.arrange_layouts(&[3, 1, 2, 4, 5, 6, 7, 8]);
        let numbers = |settings: &Settings| {
            let shown = settings.setups[0].shown.iter();
            shown.map(|shown| shown.number).collect::<Vec<usize>>()
        };
        assert_eq!(numbers(&settings), [1, 3]);
        // the one that takes its place
        settings.delete_layout(1);
        assert_eq!(numbers(&settings), [1, 2]);
        assert_eq!(settings.layouts[1], Layout::parse("priority 3"));
    }

    #[test]
    fn a_profile_is_for_some_titles() {
        let (settings, bad) = Settings::parse(
            "profile = a.exe | zone 1\nprofile = a.exe | zone 2 | title Main\n\
             profile = a.exe | zone 3 | title \"main - \"\nprofile = b.exe | title x\n\
             profile = a.exe | zone 4 | title Chat | off",
        );
        assert_eq!(bad, Vec::<String>::new());
        let place = |app, title| settings.profile_for(app, title).map(|p| p.place);
        assert_eq!(place("A.exe", "Hello"), Some(Place::Zone(0)));
        assert_eq!(place("a.exe", "The MAIN one"), Some(Place::Zone(1)));
        assert_eq!(place("a.exe", "Main - Two"), Some(Place::Zone(2)));
        assert_eq!(place("a.exe", "Chat"), Some(Place::Zone(0)));
        assert_eq!(place("b.exe", "Hello"), None);
    }

    #[test]
    fn the_mouse_shortcuts_carry_over() {
        let grabs = |text| {
            let (settings, bad) = Settings::parse(text);
            assert_eq!(bad, Vec::<String>::new());
            [settings.drag, settings.size].map(|grab| grab.map_or("off".into(), Grab::text))
        };
        assert_eq!(grabs(""), ["Win+Middle", "off"]);
        let old = "grab and move = alt\nresize with the mouse = on";
        assert_eq!(grabs(old), ["Alt+Middle", "Alt+Shift+Middle"]);
        let old = "grab and move = win\nresize with the mouse = on";
        assert_eq!(grabs(old), ["Win+Middle", "Win+Shift+Middle"]);
        let old = "grab and move = off\nresize with the mouse = on";
        assert_eq!(grabs(old), ["off", "off"]);
        let new = "grab and move = off\nresize with the mouse = mouse4";
        assert_eq!(grabs(new), ["off", "Mouse4"]);
        let same = "grab and move = Alt+Left\nresize with the mouse = Alt+Left";
        assert_eq!(grabs(same), ["Alt+Left", "off"]);
    }

    #[test]
    fn a_bad_line_keeps_the_default() {
        let (read, bad) =
            Settings::parse("toggle = B\nprofile = |\nspace = -4\nlayout 1 = circle\nhello");
        assert_eq!(read, Settings::default());
        assert_eq!(bad.len(), 5);
    }

    #[test]
    fn each_desktop_has_its_own_layouts() {
        let mut settings = Settings::default();
        settings.choose("display1", 2);
        settings.resize("display1", Some(Layout::Grid(4).parts()));
        let before = settings.layout("display1").cloned();
        settings.desktop = "aa".into();
        settings.has_desktops = true;
        assert_eq!(settings.layout("display1").cloned(), before);
        settings.choose("display1", 5);
        assert_eq!(settings.number("display1"), 5);
        assert_eq!(settings.layout("display1"), settings.layouts[5].as_ref());
        settings.desktop = "bb".into();
        assert_eq!(settings.layout("display1").cloned(), before);
        settings.resize("display1", None);
        assert_eq!(settings.layout("display1"), settings.layouts[2].as_ref());
        let (mut read, bad) = Settings::parse(&settings.text());
        assert_eq!(bad, Vec::<String>::new());
        read.has_desktops = true;
        read.desktop = "aa".into();
        assert_eq!(read.number("display1"), 5);
        read.forget_desktops(&["bb".into()]);
        assert_eq!(read.number("display1"), 2);
        read.tall = vec!["display2".into()];
        assert_eq!((read.number("display2"), read.number("display3")), (6, 4));
    }

    #[test]
    fn new_layouts_go_to_free_numbers() {
        let zones = "zones 0,0,5000,5000 0,5000,5000,10000 5000,0,10000,10000";
        let mut old = format!("layout 0 =\nlayout 1 = {zones}\nname 1 = Mine\n");
        old += "layout 7 = priority 3\nlayout 8 = columns 5\nlayout 9 = columns 6\n";
        let (settings, bad) = Settings::parse(&old);
        assert!(bad.is_empty());
        // the user made one of them before
        assert_eq!(settings.layouts[1], Layout::parse(zones));
        assert_eq!(settings.layouts[7], Layout::parse("priority 3"));
        assert_eq!(settings.layouts[0], Layout::parse("split right"));
        assert!(settings.deleted_layouts().is_empty());
        let mut settings = settings;
        settings.delete_layout(0);
        let (read, _) = Settings::parse(&settings.text());
        assert_eq!(read, settings);
        assert_eq!(read.layouts[0], None);
        // there is no free number
        let (full, _) = Settings::parse(&old.replace("layout 0 =", "layout 0 = rows 5"));
        assert_eq!(full.layouts[0], Layout::parse("rows 5"));
        assert_eq!(full.deleted_layouts(), [Layout::Split { left: false }]);
    }

    #[test]
    fn a_layout_gets_another_number() {
        let mut settings = Settings::default();
        settings.choose("display1", 2);
        let two = settings.layouts[2].clone();
        let (left, right) = (Layout::Split { left: true }, Layout::Split { left: false });
        let (three, start) = (settings.layouts[3].clone(), settings.start);
        assert_eq!(settings.layout_order(), [1, 2, 3, 4, 5, 6, 7, 8]);
        settings.arrange_layouts(&[2, 3, 1, 4, 5, 6]);
        assert_eq!(settings.layouts[1], two);
        assert_eq!(settings.layouts[2], three);
        assert_eq!(settings.number("display1"), 1);
        assert_eq!(settings.start, start);
        // one less, so the numbers after it go down
        settings.arrange_layouts(&[1, 3, 4, 5, 6]);
        assert_eq!(settings.layout_order(), [1, 2, 3, 4, 5]);
        assert_eq!(settings.start, start - 1);
        assert_eq!(settings.deleted_layouts(), [three.unwrap(), left, right]);
        // the one that was on the monitor
        settings.choose("display1", 2);
        let (second, third) = (settings.layouts[2].clone(), settings.layouts[3].clone());
        settings.delete_layout(2);
        assert_eq!(settings.layout("display1"), third.as_ref());
        assert_eq!(settings.number("display1"), 2);
        assert!(settings.deleted_layouts().contains(&second.unwrap()));
        settings.choose("display1", 4);
        settings.delete_layout(4);
        assert_eq!(settings.number("display1"), 3);
        for _ in 0..5 {
            settings.delete_layout(1);
        }
        assert_eq!(settings.layout_order(), [1]);
        assert_eq!((settings.number("display1"), settings.start), (1, 1));
        assert_eq!(
            (color("#00ff10"), color("red")),
            (Some(Some(0x00FF10)), None)
        );
    }

    #[test]
    fn the_keys_for_arrows_and_numbers() {
        let read = |text: &str| {
            let (settings, bad) = Settings::parse(text);
            let held = settings
                .series
                .map(|held| held.map_or("off".into(), Held::text));
            (held.join(" "), bad.len())
        };
        let same = |text: &str, held: &str, bad: usize| {
            assert_eq!(read(text), (held.to_owned(), bad), "{text}");
        };
        let usual = "Win+Alt Win+Ctrl+Alt Win+Ctrl Win+Ctrl+Shift";
        // a file from before they were there
        same("snapping = on", usual, 0);
        same(
            "swap windows = off",
            "off Win+Ctrl+Alt Win+Ctrl Win+Ctrl+Shift",
            0,
        );
        same(
            "swap windows = shift + win",
            "Win+Shift Win+Ctrl+Alt Win+Ctrl Win+Ctrl+Shift",
            0,
        );
        same(
            "change layout = Win+Ctrl+Alt",
            "Win+Alt Win+Ctrl+Alt Win+Ctrl+Alt Win+Ctrl+Shift",
            0,
        );
        same(
            "change layout = Win",
            "Win+Alt Win+Ctrl+Alt Win Win+Ctrl+Shift",
            0,
        );
        // one arrow key cannot do two things
        same(
            "swap windows = Win+Ctrl+Alt",
            "Win+Ctrl+Alt off Win+Ctrl Win+Ctrl+Shift",
            0,
        );
        let other = "swap windows = Win+Ctrl+Alt\nstretch windows = Win+Alt";
        same(other, "Win+Ctrl+Alt Win+Alt Win+Ctrl Win+Ctrl+Shift", 0);
        // from before there were keys to switch windows, so the user keeps what these did
        let old = "stretch windows = Win+Ctrl+Shift";
        same(old, "Win+Alt Win+Ctrl+Shift Win+Ctrl off", 0);
        let all = "swap windows = off\nstretch windows = off\nswitch windows = off";
        same(all, "off off Win+Ctrl off", 0);
        for name in [
            "swap windows",
            "stretch windows",
            "change layout",
            "switch windows",
        ] {
            for bad in ["Shift", "", "Win+A"] {
                same(&format!("{name} = {bad}"), usual, 1);
            }
        }
        same("stretch windows = Win", usual, 1);
        let off = Settings {
            series: [None; 4],
            ..Settings::default()
        };
        assert_eq!(off.layout_keys(3), None);
        assert_eq!(Settings::parse(&off.text()), (off, vec![]));
        let keys = Settings::default().layout_keys(3);
        assert_eq!(keys.unwrap(), "Win + Ctrl + 3");
    }

    #[test]
    fn keys() {
        let keys = Keys::parse("win + shift + f5").unwrap();
        assert_eq!(keys.name(), "Win+Shift+F5");
        assert_eq!(keys.key, 0x74);
        let (old, _) = Settings::parse("toggle = Alt+Space\nalways = RuneLite.exe");
        assert_eq!(old.keys(Action::Border), Keys::parse("alt+space"));
        assert!(old.profiles[0].borderless);
        assert_eq!(old.keys(Action::Minimise), Keys::parse("Win+M"));
        // a file from before there were more shortcuts
        let (old, _) = Settings::parse("shortcut open = Win+Q");
        assert_eq!(old.keys(Action::Open), Keys::parse("Win+Q"));
        assert_eq!(old.keys(Action::Close), None);
        for bad in ["", "Win", "Shift+A", "Win+A+B", "Win+é"] {
            assert_eq!(Keys::parse(bad), None, "{bad}");
        }
    }
}
