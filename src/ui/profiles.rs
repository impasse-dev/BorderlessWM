//! How apps open, and the list with these profiles and the setups.

use eframe::egui::{
    Align, Align2, Color32, ComboBox, CursorIcon, DragValue, FontId, Frame, Id, Layout as Flow,
    Margin, Modal, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui, UiBuilder,
    vec2,
};

use super::apps::{
    grey_item, group, group_fold, head, head_with, item, item_with, left_alone, place_name, rule,
    short, side_panel, two_sides,
};
use super::{DIM, LINE, TEXT, View, bare_icon, empty, icons, line, paint_icon, primary, switch};
use crate::launch;
use crate::settings::{Extra, MOST_DELAY, MOST_TRIM, Place, Profile, Spread};
use crate::setups::list;
use crate::shortcut::{STORE, STORE_FRAME, name_of};
use crate::window::Window;
use crate::zones::Rect as Area;

/// What the list and the panel are about.
#[derive(Clone, PartialEq)]
pub enum Entry {
    Setup(usize),
    Profile(usize),
    /// an excluded app
    Never(String),
}

const WAYS: [&str; 5] = ["Anywhere", "Zone", "Exact size", "Fullscreen", "Excluded"];
const NEVER: usize = 4;

fn way(place: Place) -> usize {
    match place {
        Place::Free => 0,
        Place::Zone(_) => 1,
        Place::At(_) => 2,
        Place::Screen => 3,
    }
}

/// One of a few, side by side.
fn choice(ui: &mut Ui, names: &[&str], now: usize) -> usize {
    let mut chosen = now;
    let size = vec2(ui.available_width(), 38.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let line = Stroke::new(1.0, LINE);
    let back = super::BACK;
    ui.painter().rect(rect, 7.0, back, line, StrokeKind::Inside);
    let width = (rect.width() - 6.0) / names.len() as f32;
    for (index, name) in names.iter().enumerate() {
        let at = rect.min + vec2(3.0 + index as f32 * width, 3.0);
        let part = Rect::from_min_size(at, vec2(width, 32.0));
        let response = ui.interact(part, ui.id().with(("way", index)), Sense::click());
        let is_now = index == now;
        if is_now || response.hovered() {
            let fill = if is_now { 0x45 } else { 0x2D };
            let fill = Color32::from_gray(fill);
            ui.painter().rect_filled(part.shrink(1.0), 5.0, fill);
        }
        let color = if is_now { TEXT } else { DIM };
        let font = FontId::proportional(14.0);
        let middle = Align2::CENTER_CENTER;
        ui.painter().text(part.center(), middle, *name, font, color);
        if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            chosen = index;
        }
    }
    chosen
}

/// The name of a part that opens, and what is in it.
pub fn fold(ui: &mut Ui, open: &mut bool, name: &str, about: &str) {
    let size = vec2(ui.available_width(), 46.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let text = |down: f32, text: &str, size: f32, color: Color32| {
        let at = rect.left_top() + vec2(0.0, down);
        let font = FontId::proportional(size);
        let width = rect.width() - 40.0;
        let text = ui.painter().layout(text.to_owned(), font, color, width);
        ui.painter().galley(at, text, color);
    };
    text(4.0, name, 14.0, TEXT);
    text(24.0, about, 12.0, DIM);
    let icon = if *open { icons::UP } else { icons::DOWN };
    let place = Rect::from_center_size(rect.right_center() - vec2(12.0, 0.0), vec2(0.0, 0.0));
    let color = if response.hovered() { TEXT } else { DIM };
    paint_icon(ui, place, icon, 18.0, color);
    if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        *open ^= true;
    }
}

/// Four numbers next to each other, with their names above them.
fn numbers(ui: &mut Ui, mut parts: [(&str, &mut i32, std::ops::RangeInclusive<i32>); 4]) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let width = (ui.available_width() - 30.0) / 4.0;
        for (name, number, range) in &mut parts {
            ui.vertical(|ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.label(RichText::new(*name).color(DIM).size(12.0));
                let value = DragValue::new(*number).range(range.clone()).suffix(" px");
                ui.add_sized(vec2(width, 32.0), value);
            });
        }
    });
}

/// The first one, before the user changes it: half of the monitor, in the middle.
fn half(area: Area) -> Area {
    let (width, height) = (area.width() / 2, area.height() / 2);
    let (left, top) = (area.left + width / 2, area.top + height / 2);
    Area::new(left, top, left + width, top + height)
}

fn about(profile: &Profile) -> String {
    let border = profile.borderless.then(|| "Borderless".to_owned());
    let on_top = profile
        .has(Extra::OnTop)
        .then(|| "Always on top".to_owned());
    let parts = [place_name(profile.place), border, on_top];
    let text = parts.into_iter().flatten().collect::<Vec<_>>().join(" · ");
    if text.is_empty() {
        "Opens as it is".into()
    } else {
        text
    }
}

fn spread_name(spread: Spread) -> &'static str {
    match spread {
        Spread::Same => "All in the same place",
        Spread::Next => "Next free zone",
        Spread::First => "Only change the first",
    }
}

const IN_FRONT: [(Extra, &str, &str); 4] = [
    (
        Extra::NoTaskbar,
        "Hide the taskbar",
        "Use it with Fullscreen, as zones keep its space free",
    ),
    (
        Extra::NoCursor,
        "Hide the mouse cursor",
        "A cursor that the app has made itself stays",
    ),
    (
        Extra::KeepCursor,
        "Keep the cursor inside",
        "Alt + Tab lets it out",
    ),
    (Extra::Mute, "Mute when it is not in front", ""),
];

/// What is not as in a new profile, for the three parts of the advanced options.
fn which_parts(profile: &Profile) -> Vec<String> {
    let mut parts = Vec::new();
    if !profile.title.is_empty() {
        parts.push(format!("Only with \"{}\" in the title", profile.title));
    }
    if profile.spread != Spread::Same {
        parts.push(spread_name(profile.spread).into());
    }
    parts
}

fn front_parts(profile: &Profile) -> Vec<String> {
    let on = IN_FRONT.iter().filter(|part| profile.has(part.0));
    on.map(|part| part.1.to_owned()).collect()
}

fn fine_parts(profile: &Profile) -> Vec<String> {
    let mut parts = Vec::new();
    if profile.trim != [0; 4] {
        let [left, top, right, bottom] = profile.trim;
        parts.push(format!("Trims {left}, {top}, {right} and {bottom} px"));
    }
    if profile.has(Extra::NoMenu) {
        parts.push("No menu bar".into());
    }
    if profile.delay > 0 {
        parts.push(format!("Waits {} s", profile.delay));
    }
    parts
}

pub fn has_advanced(profile: &Profile) -> bool {
    let parts = [which_parts, front_parts, fine_parts];
    parts.iter().any(|parts| !parts(profile).is_empty())
}

fn or(parts: &[String], none: &str) -> String {
    if parts.is_empty() {
        none.into()
    } else {
        parts.join(" · ")
    }
}

/// All three parts below one name, for a window with this title.
pub fn advanced(
    ui: &mut Ui,
    open: &mut bool,
    profile: &mut Profile,
    title: &str,
    shortcut: impl FnOnce(&mut Ui, &mut Profile),
) {
    let keys = profile.keys.map(|keys| {
        let keys = keys.name().replace('+', " + ");
        format!("Opens with {keys}")
    });
    let all = [
        keys.into_iter().collect(),
        which_parts(profile),
        front_parts(profile),
        fine_parts(profile),
    ];
    let about = or(
        &all.concat(),
        "Shortcut, several windows, taskbar, cursor, sound, trimming",
    );
    let (top, was_open) = (ui.cursor(), *open);
    fold(ui, open, "Advanced options", &about);
    if !*open {
        return;
    }
    if !was_open {
        ui.scroll_to_rect(top.with_max_y(top.top() + 46.0), Some(Align::TOP));
    }
    let part = |ui: &mut Ui, name: &str| {
        ui.add_space(6.0);
        ui.label(RichText::new(name).color(DIM).size(12.0));
    };
    part(ui, "Open the app");
    shortcut(ui, profile);
    part(ui, "Which windows");
    which(ui, profile, Some(title));
    part(ui, "While it is in front");
    in_front(ui, profile);
    part(ui, "Fine tuning");
    fine_tuning(ui, profile);
}

/// The title is that of the open window, if it is about one.
fn which(ui: &mut Ui, profile: &mut Profile, title: Option<&str>) {
    let hint = if title.is_some_and(|title| !profile.fits(title)) {
        "This window does not have that in its title"
    } else {
        "Empty means every window of this app"
    };
    line(ui, "Title contains", hint, |ui| {
        let edit = TextEdit::singleline(&mut profile.title)
            .margin(Margin::symmetric(10, 7))
            .char_limit(200)
            .desired_width(180.0);
        ui.add(edit);
    });
    let hint = match (profile.spread, profile.place) {
        (Spread::Next, Place::Zone(_)) => "The second window goes to the next zone without one",
        (Spread::Next, Place::At(_)) => "Each window goes a bit further down and right",
        _ => "",
    };
    line(ui, "If it has several windows", hint, |ui| {
        ComboBox::from_id_salt("spread")
            .width(200.0)
            .selected_text(spread_name(profile.spread))
            .show_ui(ui, |ui| {
                for other in [Spread::Same, Spread::Next, Spread::First] {
                    ui.selectable_value(&mut profile.spread, other, spread_name(other));
                }
            });
    });
}

fn in_front(ui: &mut Ui, profile: &mut Profile) {
    for (extra, name, about) in IN_FRONT {
        line(ui, name, about, |ui| {
            switch(ui, &mut profile.extras[extra as usize]);
        });
    }
}

fn fine_tuning(ui: &mut Ui, profile: &mut Profile) {
    let [left, top, right, bottom] = &mut profile.trim;
    let most = || 0..=MOST_TRIM;
    ui.add_enabled_ui(profile.borderless, |ui| {
        numbers(
            ui,
            [
                ("Trim left", left, most()),
                ("Trim top", top, most()),
                ("Trim right", right, most()),
                ("Trim bottom", bottom, most()),
            ],
        );
    });
    if !profile.borderless {
        let about = "Trimming only works on a borderless window.";
        ui.label(RichText::new(about).color(DIM).size(12.0));
    }
    let about = "A menu that the app draws itself stays";
    line(ui, "Remove the menu bar", about, |ui| {
        switch(ui, &mut profile.extras[Extra::NoMenu as usize]);
    });
    let about = "For apps that change their own size at the start";
    line(ui, "Wait before changing it", about, |ui| {
        let delay = DragValue::new(&mut profile.delay)
            .range(0..=MOST_DELAY)
            .speed(0.1)
            .suffix(" s");
        ui.add_sized(vec2(70.0, 32.0), delay);
    });
}

impl View {
    /// The shortcut that opens the app, and what it starts. The window is one of the app's, if it
    /// is open.
    pub fn opener(
        &mut self,
        ui: &mut Ui,
        number: Option<usize>,
        profile: &mut Profile,
        window: Option<Window>,
    ) {
        let settings = self.settings.clone();
        let had = profile.keys.is_some();
        self.app_keys(ui, &settings, number, profile, "Shortcut to open it");
        if profile.keys.is_none() {
            return;
        }
        // these are all in the same app, so only the window tells which one it is
        let is_frame = profile.app.eq_ignore_ascii_case(STORE_FRAME);
        if !had && is_frame && profile.start.is_empty() {
            let start = window.and_then(Window::starts_with);
            profile.start = start.unwrap_or_default();
        }
        let file = name_of(&profile.start);
        let about = match profile.start.as_str() {
            "" if is_frame => "Open the app, and set the shortcut on the Windows page".into(),
            "" => "The app, as from the Start menu. Choose its launcher if it has one".into(),
            start if start.starts_with(STORE) => "The app from the Microsoft Store".into(),
            _ => file.to_owned(),
        };
        line(ui, "What it opens", &about, |ui| {
            let button = ui.button("Choose a file");
            if button.on_hover_text(&profile.start).clicked()
                && let Some(file) = launch::choose(self.own.map(Window::hwnd))
            {
                profile.start = file;
            }
            let about = "Open the app itself";
            let is_chosen = !profile.start.is_empty() && !is_frame;
            if is_chosen && bare_icon(ui, icons::CLOSE, about).clicked() {
                profile.start.clear();
            }
        });
    }

    fn entries(&self) -> Vec<Entry> {
        let settings = &self.settings;
        let mut entries: Vec<(String, Entry)> = settings
            .profiles
            .iter()
            .enumerate()
            .filter(|(_, profile)| profile.on && !settings.is_never(&profile.app))
            .map(|(index, profile)| (profile.app.to_lowercase(), Entry::Profile(index)))
            .collect();
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        let never = settings.never.iter().cloned().map(Entry::Never);
        let setups = (0..settings.setups.len()).map(Entry::Setup);
        setups
            .chain(entries.into_iter().map(|entry| entry.1))
            .chain(never)
            .collect()
    }

    pub fn profiles_page(&mut self, ui: &mut Ui) {
        let entries = self.entries();
        let (list, below, panel) = two_sides(ui, 80.0);
        ui.scope_builder(UiBuilder::new().max_rect(below), |ui| {
            self.below_profiles(ui);
        });
        let now = self.entry.clone().filter(|entry| entries.contains(entry));
        self.entry = now.or_else(|| entries.first().cloned());
        let Some(entry) = self.entry.clone() else {
            ui.scope_builder(UiBuilder::new().max_rect(panel), |ui| {
                let about = "A profile says how an app opens. Add one, or save one on the page \
                             Windows. A setup opens several apps in their places.";
                empty(ui, "No profiles yet", about);
            });
            return;
        };
        ui.scope_builder(UiBuilder::new().max_rect(list), |ui| {
            let scroll = ScrollArea::vertical()
                .auto_shrink(false)
                .id_salt("profiles");
            scroll.show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let is_never = |entry: &Entry| matches!(entry, Entry::Never(_));
                let is_setup = |entry: &Entry| matches!(entry, Entry::Setup(_));
                // without setups there are only apps, which need no name
                let has_setups = entries.iter().any(is_setup);
                let is_app = |entry: &Entry| matches!(entry, Entry::Profile(_));
                let apps = entries.iter().position(is_app).filter(|_| has_setups);
                let first = entries.iter().position(is_never);
                let never = entries.iter().filter(|entry| is_never(entry)).count();
                // without anything else there is nothing that they would be in the way of
                let excluded = self.excluded || never == entries.len();
                for (index, other) in entries.into_iter().enumerate() {
                    if has_setups && index == 0 {
                        group(ui, "Setups");
                    }
                    if apps == Some(index) {
                        group(ui, "Apps");
                    }
                    if first == Some(index) {
                        let open = excluded || is_never(&entry);
                        if group_fold(ui, &format!("Excluded ({never})"), open) {
                            self.excluded = !open;
                            if open && is_never(&entry) {
                                self.entry = None;
                            }
                        }
                    }
                    if is_never(&other) && !excluded && !is_never(&entry) {
                        continue;
                    }
                    if let Entry::Setup(number) = other {
                        let setup = &self.settings.setups[number];
                        let text = (setup.name.as_str(), &*super::setups::about(setup));
                        if item_with(ui, icons::ZONES, text, entry == other).clicked() {
                            self.entry = Some(other);
                        }
                        continue;
                    }
                    let (app, title, about) = match &other {
                        Entry::Profile(index) => {
                            let profile = &self.settings.profiles[*index];
                            (profile.app.clone(), profile.title.as_str(), about(profile))
                        }
                        Entry::Never(app) => (app.clone(), "", "Excluded".to_owned()),
                        Entry::Setup(_) => continue,
                    };
                    let name = if title.is_empty() {
                        short(&app).to_owned()
                    } else {
                        format!("{}: {title}", short(&app))
                    };
                    let icon = self.icon_of(ui, &app);
                    let chosen = entry == other;
                    let text = (name.as_str(), about.as_str());
                    let response = if is_never(&other) {
                        grey_item(ui, icon.as_ref(), text, chosen)
                    } else {
                        item(ui, icon.as_ref(), text, chosen)
                    };
                    if response.clicked() {
                        self.entry = Some(other);
                    }
                }
            });
        });
        side_panel(ui, panel, 0.0, "profile", |ui| match entry {
            Entry::Setup(number) => self.setup_panel(ui, number),
            Entry::Profile(index) => self.profile_panel(ui, index),
            Entry::Never(app) => self.never_panel(ui, &app),
        });
        // a number writes once, at the end
        if self.unsaved && !ui.input(|input| input.pointer.any_down()) {
            self.save();
        }
    }

    fn profile_panel(&mut self, ui: &mut Ui, index: usize) {
        let mut profile = self.settings.profiles[index].clone();
        let icon = self.icon_of(ui, &profile.app);
        let (mut another, mut remove) = (false, false);
        ui.horizontal(|ui| {
            let name = short(&profile.app);
            head(ui, icon.as_ref(), name, "When it opens, do this");
            ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
                ui.menu_button(icons::text(icons::MORE, 20.0), |ui| {
                    another = ui.button("Add one for another title").clicked();
                    remove = ui.button("Remove this profile").clicked();
                });
            });
        });
        ui.add_space(4.0);
        let now = way(profile.place);
        let chosen = choice(ui, &WAYS, now);
        let open = |listed: &&super::Listed| {
            listed.app.eq_ignore_ascii_case(&profile.app) && profile.fits(&listed.title)
        };
        let open = self.windows.iter().find(open);
        let exact = open.and_then(super::Listed::exact_place);
        if chosen != now {
            let area = self.monitors.get(self.monitor).map(|monitor| monitor.area);
            profile.place = match chosen {
                1 => Place::Zone(0),
                2 => exact
                    .or_else(|| area.map(half))
                    .map_or(Place::Free, Place::At),
                3 => Place::Screen,
                _ => Place::Free,
            };
        }
        ui.add_space(4.0);
        match &mut profile.place {
            Place::Zone(zone) => {
                if let Some(clicked) = self.zone_box(ui, 132.0, Some(*zone), None) {
                    *zone = clicked;
                }
            }
            Place::At(at) => {
                let (mut width, mut height) = (at.width(), at.height());
                let place = -20_000..=20_000;
                let size = 50..=20_000;
                numbers(
                    ui,
                    [
                        ("Left", &mut at.left, place.clone()),
                        ("Top", &mut at.top, place),
                        ("Width", &mut width, size.clone()),
                        ("Height", &mut height, size),
                    ],
                );
                (at.right, at.bottom) = (at.left + width, at.top + height);
                let button = eframe::egui::Button::new("Use its size and place now");
                let button = ui.add_enabled(exact.is_some(), button);
                let button = button.on_disabled_hover_text("Open the app first.");
                if let Some(exact) = exact.filter(|_| button.clicked()) {
                    *at = exact;
                }
            }
            Place::Free | Place::Screen => {}
        }
        ui.add_space(4.0);
        let window = open.map(super::Listed::window);
        self.opener(ui, Some(index), &mut profile, window);
        line(ui, "Borderless", "", |ui| {
            switch(ui, &mut profile.borderless);
        });
        line(ui, "Always on top", "", |ui| {
            switch(ui, &mut profile.extras[Extra::OnTop as usize]);
        });
        let setups = self.settings.setups.iter().filter(|setup| {
            let mut slots = setup.slots.iter();
            slots.any(|slot| slot.app.eq_ignore_ascii_case(&profile.app))
        });
        let setups: Vec<String> = setups.map(|setup| setup.name.clone()).collect();
        if !setups.is_empty() {
            let has = if setups.len() == 1 {
                "has its own place"
            } else {
                "have their own places"
            };
            let about = format!("{} {has} for this app.", list(&setups));
            ui.label(RichText::new(about).color(DIM).size(12.0));
        }
        let [windows, front, fine] = &mut self.folds;
        rule(ui);
        let every = format!("Every {} window", short(&profile.app));
        let about = match which_parts(&profile) {
            parts if profile.title.is_empty() => [vec![every], parts].concat().join(" · "),
            parts => parts.join(" · "),
        };
        fold(ui, windows, "Which windows", &about);
        if *windows {
            which(ui, &mut profile, None);
            rule(ui);
        }
        let about = or(&front_parts(&profile), "Nothing extra");
        fold(ui, front, "While it is in front", &about);
        if *front {
            in_front(ui, &mut profile);
            rule(ui);
        }
        let about = or(&fine_parts(&profile), "No trimming, no wait");
        fold(ui, fine, "Fine tuning", &about);
        if *fine {
            fine_tuning(ui, &mut profile);
        }
        if chosen == NEVER {
            let app = profile.app.clone();
            self.exclude(&app);
            self.entry = Some(Entry::Never(app));
        } else if remove {
            self.settings.profiles.remove(index);
            self.entry = None;
            self.unsaved = true;
        } else if another {
            let new = Profile {
                title: "New title".into(),
                keys: None,
                ..profile
            };
            self.settings.profiles.insert(index + 1, new);
            self.entry = Some(Entry::Profile(index + 1));
            self.folds[0] = true;
            self.unsaved = true;
        } else if self.settings.profiles[index] != profile {
            self.settings.profiles[index] = profile;
            self.unsaved = true;
        }
    }

    fn never_panel(&mut self, ui: &mut Ui, app: &str) {
        let icon = self.icon_of(ui, app);
        let text = (short(app), "When it opens, do this");
        let include = head_with(ui, icon.as_ref(), text, "Include");
        ui.add_space(4.0);
        let chosen = choice(ui, &WAYS, NEVER);
        ui.add_space(4.0);
        left_alone(ui, app);
        if include {
            self.include(app);
            let same = |profile: &Profile| profile.on && profile.app.eq_ignore_ascii_case(app);
            let index = self.settings.profiles.iter().position(same);
            self.entry = index.map(Entry::Profile);
        } else if chosen != NEVER {
            let place = match chosen {
                1 => Place::Zone(0),
                2 => {
                    let monitor = self.monitors.get(self.monitor);
                    monitor.map_or(Place::Free, |monitor| Place::At(half(monitor.area)))
                }
                3 => Place::Screen,
                _ => Place::Free,
            };
            self.include(app);
            let index = self.profile_of(app);
            self.settings.profiles[index].place = place;
            self.entry = Some(Entry::Profile(index));
            self.unsaved = true;
        }
    }

    /// The number of the profile for all windows of an app, which can be new.
    fn profile_of(&mut self, app: &str) -> usize {
        let profiles = &mut self.settings.profiles;
        let same = |known: &Profile| known.title.is_empty() && known.app.eq_ignore_ascii_case(app);
        let index = profiles.iter().position(same).unwrap_or_else(|| {
            profiles.push(Profile::new(app));
            profiles.len() - 1
        });
        profiles[index].on = true;
        index
    }

    pub fn add_dialog(&mut self, ui: &Ui) {
        let Some(mut name) = self.adding.take() else {
            return;
        };
        let frame = Frame::popup(ui.style()).inner_margin(22);
        let modal = Modal::new(Id::new("add an app")).frame(frame);
        let mut chosen = None;
        let mut cancel = false;
        let has = |app: &str| {
            let mut profiles = self.settings.profiles.iter();
            profiles.any(|profile| profile.on && profile.app.eq_ignore_ascii_case(app))
        };
        let mut open: Vec<usize> = Vec::new();
        for (index, listed) in self.windows.iter().enumerate() {
            let known = |other: &usize| self.windows[*other].app == listed.app;
            if !listed.excluded && !has(&listed.app) && !open.iter().any(known) {
                open.push(index);
            }
        }
        let shown = modal.show(ui.ctx(), |ui| {
            ui.set_width(380.0);
            ui.label(RichText::new("Add an app").strong().size(20.0));
            ui.add_space(4.0);
            if !open.is_empty() {
                ui.label(RichText::new("Open now").color(DIM));
                ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for index in open {
                        let listed = &self.windows[index];
                        let icon = self.icons.get(ui, &listed.path);
                        let text = (short(&listed.app), listed.title.as_str());
                        if item(ui, icon.as_ref(), text, false).clicked() {
                            chosen = Some((listed.app.clone(), Some(index)));
                        }
                    }
                });
                ui.add_space(4.0);
            }
            ui.label(RichText::new("Or type its file name").color(DIM));
            ui.horizontal(|ui| {
                let edit = TextEdit::singleline(&mut name)
                    .hint_text("For example Game.exe")
                    .margin(Margin::symmetric(10, 7))
                    .desired_width(230.0);
                ui.add(edit);
                let typed = name.trim();
                let button = ui.add_enabled(!typed.is_empty(), primary("Add"));
                if button.clicked() {
                    let app = if typed.contains('.') {
                        typed.to_owned()
                    } else {
                        format!("{typed}.exe")
                    };
                    chosen = Some((app.replace('|', ""), None));
                }
                cancel = ui.button("Cancel").clicked();
            });
        });
        if let Some((app, listed)) = chosen {
            self.settings.exclude(&app, false);
            let index = self.profile_of(&app);
            if let Some(listed) = listed {
                self.windows[listed].write_to(&mut self.settings.profiles[index]);
            }
            self.entry = Some(Entry::Profile(index));
            self.save();
        } else if !cancel && !shown.should_close() {
            self.adding = Some(name);
        }
    }
}
