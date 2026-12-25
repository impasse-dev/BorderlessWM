//! The open windows, and what each of them is now.

use std::collections::HashMap;

use eframe::egui::{
    Align, Align2, Color32, ColorImage, ComboBox, CursorIcon, FontId, Id, Label, Layout as Flow,
    Pos2, Rect, Response, RichText, ScrollArea, Sense, Shape, Stroke, StrokeKind, TextureHandle,
    TextureOptions, Ui, UiBuilder, Vec2, pos2, vec2,
};

use super::{
    ACCENT, BACK, CARD, CARD_HOVER, DIM, LINE, Page, TEXT, View, card, empty, icons, layouts,
    paint_icon, primary,
    profiles::{Entry, advanced, has_advanced},
    switch, tell,
};
use crate::settings::{Action, Extra, Place, Profile};
use crate::window::{self, Window};
use crate::zones;
use crate::{FILL_WINDOW, MOVE_WINDOW, TOGGLE_WINDOW, TOP_WINDOW};

/// of the list on the left, here and on the page with profiles
const LIST: f32 = 300.0;
/// of the menu of a window
const MENU: f32 = 210.0;
/// of the line below the options of a window, which stays when they scroll
const FOOT: f32 = 58.0;

pub struct Listed {
    window: Window,
    pub title: String,
    pub app: String,
    pub path: String,
    pub borderless: bool,
    on_top: bool,
    pub minimized: bool,
    /// its app is left alone
    pub excluded: bool,
    /// where it is now
    pub place: Place,
}

/// What the picture of the zones has besides the zones.
#[derive(Default)]
pub struct Own {
    /// the zone that its profile has
    pub bookmarked: Option<usize>,
    /// if a zone can be bookmarked
    pub works: bool,
    /// if the layouts are below the zones
    pub layouts: bool,
    /// if there is nothing to put in a zone, so a click on one does nothing
    pub still: bool,
    /// clicked: another layout, and the zone whose bookmark changes
    pub layout: Option<usize>,
    pub mark: Option<usize>,
}

/// Options that are not saved yet.
pub struct Draft {
    /// the profile as it was before
    from: Profile,
    now: Profile,
}

#[derive(Default)]
pub struct Icons(HashMap<String, Option<TextureHandle>>);

/// What was clicked in the menu of a window.
enum Picked {
    Tile(Tile),
    /// saves a profile, or opens the one that it has
    Profile,
}

/// What to do with a window.
enum Change {
    Borderless(bool),
    OnTop(bool),
    Full(bool),
    Zone(usize),
    Layout(usize),
    Exclude(bool),
}

/// The name of an app without what only computers need.
pub fn short(app: &str) -> &str {
    let end = app.len().saturating_sub(4);
    match app.get(end..) {
        Some(last) if last.eq_ignore_ascii_case(".exe") => &app[..end],
        _ => app,
    }
}

/// None for a place that has nothing to say.
pub fn place_name(place: Place) -> Option<String> {
    match place {
        Place::Free => None,
        Place::Zone(zone) => Some(format!("Zone {}", zone + 1)),
        Place::Screen => Some("Fullscreen".into()),
        Place::At(at) => Some(format!("{} × {}", at.width(), at.height())),
    }
}

impl Listed {
    pub fn window(&self) -> Window {
        self.window
    }

    fn state(&self) -> String {
        if self.excluded {
            return "Excluded".into();
        }
        if self.minimized {
            return "Minimised".into();
        }
        let border = if self.borderless {
            "Borderless"
        } else {
            "Has a border"
        };
        let on_top = self.on_top.then(|| "Always on top".to_owned());
        let parts = [place_name(self.place), Some(border.to_owned()), on_top];
        parts.into_iter().flatten().collect::<Vec<_>>().join(" · ")
    }

    /// Writes what the window is now in a profile. Its zone is only in there if the user chose that.
    pub fn write_to(&self, profile: &mut Profile) {
        profile.on = true;
        profile.borderless = self.borderless;
        profile.extras[Extra::OnTop as usize] = self.on_top;
        if self.place == Place::Screen {
            profile.place = Place::Screen;
        } else if profile.place == Place::Screen && !self.minimized {
            profile.place = Place::Free;
        }
    }

    fn is_on(&self, tile: Tile) -> bool {
        match tile {
            Tile::Borderless => self.borderless,
            Tile::Fullscreen => self.place == Place::Screen,
            Tile::OnTop => self.on_top,
            Tile::Exclude => self.excluded,
        }
    }

    /// What a click on one of the large buttons does.
    fn change(&self, tile: Tile) -> Change {
        let on = !self.is_on(tile);
        match tile {
            Tile::Borderless => Change::Borderless(on),
            Tile::Fullscreen => Change::Full(on),
            Tile::OnTop => Change::OnTop(on),
            Tile::Exclude => Change::Exclude(on),
        }
    }

    pub fn exact_place(&self) -> Option<zones::Rect> {
        (!self.minimized).then(|| self.window.place())
    }
}

impl Icons {
    pub fn get(&mut self, ui: &Ui, path: &str) -> Option<TextureHandle> {
        if path.is_empty() {
            return None;
        }
        let load = || {
            let picture = window::icon(path)?;
            let size = [picture.size, picture.size];
            let image = ColorImage::from_rgba_unmultiplied(size, &picture.pixels);
            Some(ui.ctx().load_texture(path, image, TextureOptions::LINEAR))
        };
        self.0.entry(path.to_owned()).or_insert_with(load).clone()
    }
}

pub fn paint_app(ui: &Ui, place: Rect, icon: Option<&TextureHandle>) {
    if let Some(icon) = icon {
        let all = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        ui.painter().image(icon.id(), place, all, Color32::WHITE);
    } else {
        paint_icon(ui, place, icons::WINDOW, 24.0, DIM);
    }
}

/// Text on one line in that place, cut off where the place ends.
fn text_in(ui: &mut Ui, place: Rect, text: RichText) {
    let place = UiBuilder::new()
        .max_rect(place)
        .layout(Flow::left_to_right(Align::Center));
    ui.new_child(place)
        .add(Label::new(text).truncate().sense(Sense::hover()));
}

/// Marks what is chosen in a list.
pub fn mark(ui: &Ui, rect: Rect, chosen: bool, hovered: bool) {
    if chosen || hovered {
        ui.painter().rect_filled(rect, 6.0, CARD_HOVER);
    }
    if chosen {
        let line = Rect::from_center_size(rect.left_center() + vec2(1.5, 0.0), vec2(3.0, 20.0));
        ui.painter().rect_filled(line, 1.5, ACCENT);
    }
}

/// An app in the list on the left.
pub fn item(
    ui: &mut Ui,
    icon: Option<&TextureHandle>,
    text: (&str, &str),
    chosen: bool,
) -> Response {
    any_item(ui, text, chosen, |ui, place| paint_app(ui, place, icon))
}

/// The same for something that is no app.
pub fn item_with(ui: &mut Ui, icon: char, text: (&str, &str), chosen: bool) -> Response {
    any_item(ui, text, chosen, |ui, place| {
        paint_icon(ui, place, icon, 24.0, TEXT);
    })
}

fn any_item(
    ui: &mut Ui,
    (name, about): (&str, &str),
    chosen: bool,
    paint: impl FnOnce(&Ui, Rect),
) -> Response {
    let size = vec2(ui.available_width(), 54.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    mark(ui, rect, chosen, response.hovered());
    let place = Rect::from_center_size(rect.left_center() + vec2(28.0, 0.0), Vec2::splat(28.0));
    paint(ui, place);
    let text = Rect::from_x_y_ranges(rect.left() + 54.0..=rect.right() - 10.0, rect.y_range());
    let middle = text.center().y;
    let name = RichText::new(name).color(TEXT);
    text_in(
        ui,
        text.with_min_y(text.top() + 7.0).with_max_y(middle + 1.0),
        name,
    );
    let about = RichText::new(about).color(DIM).size(12.0);
    text_in(
        ui,
        text.with_min_y(middle + 1.0)
            .with_max_y(text.bottom() - 7.0),
        about,
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// The same for an app that is left alone.
pub fn grey_item(
    ui: &mut Ui,
    icon: Option<&TextureHandle>,
    text: (&str, &str),
    chosen: bool,
) -> Response {
    let grey = |ui: &mut Ui| {
        ui.multiply_opacity(0.55);
        item(ui, icon, text, chosen)
    };
    ui.scope(grey).inner
}

/// A name between two parts of a list.
pub fn group(ui: &mut Ui, name: &str) {
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.add_space(14.0);
        ui.label(RichText::new(name).color(DIM).size(12.0));
    });
    ui.add_space(2.0);
}

/// The same for a part that opens and closes. Gives if it was clicked.
pub fn group_fold(ui: &mut Ui, name: &str, open: bool) -> bool {
    ui.add_space(10.0);
    let size = vec2(ui.available_width(), 28.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let color = if response.hovered() { TEXT } else { DIM };
    let at = rect.left_center() + vec2(14.0, 0.0);
    let font = FontId::proportional(12.0);
    ui.painter()
        .text(at, Align2::LEFT_CENTER, name, font, color);
    let icon = if open { icons::UP } else { icons::DOWN };
    let place = Rect::from_center_size(rect.right_center() - vec2(16.0, 0.0), Vec2::ZERO);
    paint_icon(ui, place, icon, 16.0, color);
    response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// What the panel says about an excluded app.
pub fn left_alone(ui: &mut Ui, app: &str) {
    ui.add_space(6.0);
    let about = format!(
        "{} is excluded. BorderlessWM leaves its border, size and place alone, and shortcuts, \
         dragging and profiles do nothing with it.",
        short(app)
    );
    ui.label(RichText::new(about).color(DIM));
}

/// What a profile saves, such as "bookmarked zone 2, borderless and advanced options".
fn saves(profile: &Profile) -> String {
    let mut parts = Vec::new();
    match profile.place {
        Place::Free => {}
        Place::Zone(zone) => parts.push(format!("bookmarked zone {}", zone + 1)),
        Place::Screen => parts.push("fullscreen".into()),
        Place::At(_) => parts.push("its exact size".into()),
    }
    parts.push(if profile.borderless {
        "borderless".into()
    } else {
        "its border".into()
    });
    if profile.has(Extra::OnTop) {
        parts.push("always on top".into());
    }
    if profile.keys.is_some() {
        parts.push("its shortcut".into());
    }
    if has_advanced(profile) {
        parts.push("advanced options".into());
    }
    let last = parts.pop().unwrap_or_default();
    let mut text = if parts.is_empty() {
        last
    } else {
        format!("{} and {last}", parts.join(", "))
    };
    if profile.place == Place::Free {
        text += ". Opens anywhere";
    }
    text
}

/// A bookmark, filled or as a line.
fn bookmark(ui: &Ui, middle: Pos2, filled: bool, color: Color32) {
    let at = |x: f32, y: f32| middle + vec2(x, y);
    let (left, right, top, bottom, notch) = (-4.5, 4.5, -6.0, 6.0, 2.5);
    if filled {
        for side in [left, right] {
            let half = vec![
                at(side, top),
                at(0.0, top),
                at(0.0, notch),
                at(side, bottom),
            ];
            let half = Shape::convex_polygon(half, color, Stroke::NONE);
            ui.painter().add(half);
        }
    }
    let line = vec![
        at(left, top),
        at(right, top),
        at(right, bottom),
        at(0.0, notch),
        at(left, bottom),
    ];
    ui.painter()
        .add(Shape::closed_line(line, Stroke::new(1.3, color)));
}

/// The button in a zone to bookmark it, with words if there is room. Gives if it was clicked.
fn bookmark_button(ui: &Ui, zone: Rect, number: usize, on: bool, is_now: bool) -> bool {
    let words = if on { "Bookmarked" } else { "Bookmark zone" };
    let color = if is_now {
        Color32::from_rgb(0x10, 0x10, 0x10)
    } else {
        TEXT
    };
    let font = FontId::proportional(12.0);
    let words = ui.painter().layout_no_wrap(words.into(), font, color);
    let size = vec2(words.size().x + 32.0, 24.0);
    let fits = zone.width() >= size.x + 12.0 && zone.height() >= 78.0;
    let rect = if fits {
        Rect::from_center_size(zone.center() + vec2(0.0, 27.0), size)
    } else {
        Rect::from_center_size(zone.right_top() + vec2(-13.0, 13.0), Vec2::splat(22.0))
    };
    let response = ui.interact(rect, Id::new(("bookmark", number)), Sense::click());
    let strength = match (fits, response.hovered()) {
        (_, true) => 0x40,
        (true, false) => 0x1E,
        (false, false) => 0,
    };
    let fill = Color32::from_black_alpha(strength);
    ui.painter().rect_filled(rect, 5.0, fill);
    if fits {
        bookmark(ui, rect.left_center() + vec2(14.0, 0.0), on, color);
        let place = pos2(rect.left() + 24.0, rect.center().y - words.size().y / 2.0);
        ui.painter().galley(place, words, color);
    } else {
        bookmark(ui, rect.center(), on, color);
    }
    let about = if on {
        "The app opens in this zone. Click to remove the bookmark."
    } else {
        "Bookmark this zone, so that the app opens in it."
    };
    response
        .on_hover_text(about)
        .on_hover_cursor(CursorIcon::PointingHand)
        .clicked()
}

/// The list on the left, what goes below it, and the panel on the right.
pub fn two_sides(ui: &Ui, below: f32) -> (Rect, Rect, Rect) {
    let space = ui.available_rect_before_wrap();
    let list = LIST.min(space.width() * 0.36);
    let (left, right) = space.split_left_right_at_x(space.left() + list);
    let (top, bottom) = left.split_top_bottom_at_y(left.bottom() - below);
    let top = top.with_max_y(top.bottom() - 10.0);
    (top, bottom, right.with_min_x(right.left() + 16.0))
}

/// The card on the right, which scrolls when it is too long. Some room at its end can stay free.
pub fn side_panel(ui: &mut Ui, rect: Rect, below: f32, id: &str, add: impl FnOnce(&mut Ui)) {
    let line = Stroke::new(1.0, LINE);
    ui.painter().rect(rect, 8.0, CARD, line, StrokeKind::Inside);
    let inside = rect.shrink2(vec2(20.0, 16.0));
    let inside = inside.with_max_y(inside.bottom() - below);
    // the scroll bar goes next to the switches, not over them
    let room = inside.with_max_x(inside.right() + 14.0);
    ui.scope_builder(UiBuilder::new().max_rect(room), |ui| {
        let scroll = ScrollArea::vertical().auto_shrink(false).id_salt(id);
        scroll.show(ui, |ui| {
            ui.set_max_width(inside.width());
            add(ui);
        });
    });
}

/// The icon and the name at the top of the panel.
pub fn head(ui: &mut Ui, icon: Option<&TextureHandle>, name: &str, about: &str) {
    let (place, _) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
    paint_app(ui, place, icon);
    head_text(ui, name, about);
}

/// Next to the icon.
fn head_text(ui: &mut Ui, name: &str, about: &str) {
    ui.add_space(4.0);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        // room for a button at the end
        ui.set_max_width(ui.available_width() - 44.0);
        ui.add(Label::new(RichText::new(name).strong().size(18.0)).truncate());
        ui.label(RichText::new(about).color(DIM).size(12.0));
    });
}

/// The large buttons in the panel, which are also in the menu of a window.
#[derive(Clone, Copy, PartialEq)]
pub enum Tile {
    Borderless,
    Fullscreen,
    OnTop,
    Exclude,
}

impl Tile {
    const ALL: [Self; 4] = [
        Self::Borderless,
        Self::Fullscreen,
        Self::OnTop,
        Self::Exclude,
    ];

    fn looks(self) -> (char, &'static str) {
        match self {
            Self::Borderless => (icons::BORDER, "Borderless"),
            Self::Fullscreen => (icons::FULL, "Fullscreen"),
            Self::OnTop => (icons::PIN, "Always on top"),
            Self::Exclude => (icons::EXCLUDE, "Exclude"),
        }
    }

    fn action(self) -> Option<Action> {
        match self {
            Self::Borderless => Some(Action::Border),
            Self::Fullscreen => Some(Action::Fill),
            Self::OnTop => None,
            Self::Exclude => Some(Action::Exclude),
        }
    }
}

/// All of them next to each other, with their keys if there are some. Only the last one works for an
/// excluded app. Gives the one that was clicked.
pub fn tiles(
    ui: &mut Ui,
    keys: Option<&dyn Fn(Action) -> Option<String>>,
    is_on: impl Fn(Tile) -> bool,
) -> Option<Tile> {
    let excluded = is_on(Tile::Exclude);
    let height = if keys.is_some() { 80.0 } else { 64.0 };
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let size = vec2((ui.available_width() - 30.0) / 4.0, height);
        for one in Tile::ALL {
            let works = !excluded || one == Tile::Exclude;
            let (icon, name) = one.looks();
            let keys = keys
                .zip(one.action())
                .and_then(|(keys, action)| keys(action));
            let text = (name, keys.as_deref().unwrap_or_default());
            let add = |ui: &mut Ui| tile(ui, size, icon, text, works && is_on(one));
            if ui.add_enabled_ui(works, add).inner {
                clicked = Some(one);
            }
        }
    });
    clicked
}

/// One line of the menu of a window. Gives if it was clicked.
fn menu_line(ui: &mut Ui, name: &str, on: bool, paint: impl FnOnce(&Ui, Rect, Color32)) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(MENU, 34.0), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, 5.0, LINE);
    }
    let color = if on { ACCENT } else { TEXT };
    let place = Rect::from_center_size(rect.left_center() + vec2(20.0, 0.0), Vec2::ZERO);
    paint(ui, place, color);
    let at = rect.left_center() + vec2(42.0, 0.0);
    let font = FontId::proportional(14.0);
    ui.painter().text(at, Align2::LEFT_CENTER, name, font, TEXT);
    if on {
        let place = Rect::from_center_size(rect.right_center() - vec2(18.0, 0.0), Vec2::ZERO);
        paint_icon(ui, place, icons::CHECK, 16.0, ACCENT);
    }
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    if response.clicked() {
        ui.close();
    }
    response.clicked()
}

/// A large button that stays on: an icon, a name and its keys.
fn tile(ui: &mut Ui, size: Vec2, icon: char, (name, keys): (&str, &str), on: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let fill = match (on, response.hovered()) {
        (true, _) => Color32::from_rgb(0x17, 0x38, 0x4A),
        (false, true) => Color32::from_rgb(0x3E, 0x3E, 0x3E),
        (false, false) => Color32::from_rgb(0x33, 0x33, 0x33),
    };
    let edge = if on {
        ACCENT
    } else {
        Color32::from_rgb(0x4A, 0x4A, 0x4A)
    };
    let painter = ui.painter();
    painter.rect(rect, 6.0, fill, Stroke::new(1.0, edge), StrokeKind::Inside);
    let top = rect.center_top();
    let place = Rect::from_center_size(top + vec2(0.0, 20.0), Vec2::ZERO);
    paint_icon(ui, place, icon, 22.0, if on { ACCENT } else { TEXT });
    let text = |down: f32, text: &str, size: f32, color: Color32| {
        let font = FontId::proportional(size);
        painter.text(
            top + vec2(0.0, down),
            Align2::CENTER_CENTER,
            text,
            font,
            color,
        );
    };
    text(43.0, name, 14.0, TEXT);
    text(63.0, keys, 12.0, DIM);
    response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

impl View {
    pub fn list_windows(&mut self) {
        let own = window::own_app();
        let known = |window: Window| {
            let title = window.title();
            let path = window.path()?;
            let app = path.rsplit('\\').next()?.to_owned();
            let shown = !title.is_empty() && !window.is_owned() && Some(&app) != own.as_ref();
            shown.then(|| Listed {
                minimized: window.is_minimized(),
                excluded: self.settings.is_never(&app),
                place: self.place_of(window),
                window,
                title,
                app,
                path,
                borderless: window.is_borderless(),
                on_top: window.is_topmost(),
            })
        };
        let windows = Window::all().into_iter().filter(|window| window.is_app());
        let mut list: Vec<Listed> = windows.filter_map(known).collect();
        // the order of windows changes all the time, which would make the list jump
        list.sort_by_key(|listed| {
            let app = listed.app.to_lowercase();
            (app, listed.window.0)
        });
        for listed in &list {
            let app = listed.app.to_lowercase();
            self.paths.insert(app, listed.path.clone());
        }
        self.windows = list;
    }

    /// The picture of an app that was seen since this window opened.
    pub fn icon_of(&mut self, ui: &Ui, app: &str) -> Option<TextureHandle> {
        let path = self.paths.get(&app.to_lowercase())?;
        self.icons.get(ui, path)
    }

    /// The zone that the window is in, however it got there.
    fn place_of(&self, window: Window) -> Place {
        let Some(monitor) = window.monitor().filter(|_| !window.is_minimized()) else {
            return Place::Free;
        };
        let place = window.place();
        if place == monitor.full {
            return Place::Screen;
        }
        // an app with a smallest size can be larger than its zone
        let same = |zone: &zones::Rect| {
            let fit = zones::fit(*zone, place.width(), place.height(), monitor.area);
            let larger = place.width() >= zone.width() && place.height() >= zone.height();
            larger && (fit.left - place.left).abs() <= 3 && (fit.top - place.top).abs() <= 3
        };
        let layout = self.settings.layout(&monitor.name);
        let zones = layout.map_or(Vec::new(), |layout| {
            layout.zones(monitor.area, self.settings.space)
        });
        let zone = zones
            .iter()
            .position(|zone| *zone == place)
            .or_else(|| zones.iter().position(same));
        zone.map_or(Place::Free, Place::Zone)
    }

    /// The window in the panel. There is none until the user picks one, or after it closed.
    fn selected(&self) -> Option<usize> {
        let same = |listed: &Listed| Some(listed.window) == self.selected;
        self.windows.iter().position(same)
    }

    fn select(&mut self, index: usize) {
        let window = self.windows[index].window;
        self.selected = Some(window);
        // the zones of the panel are those of the monitor that the window is on
        let monitor = window.monitor();
        let same = |other: &window::Monitor| Some(&other.name) == monitor.as_ref().map(|m| &m.name);
        self.monitor = self.monitors.iter().position(same).unwrap_or(self.monitor);
    }

    pub fn windows_page(&mut self, ui: &mut Ui) {
        let (list, below, panel) = two_sides(ui, 64.0);
        ui.scope_builder(UiBuilder::new().max_rect(below), |ui| {
            let keys = self.settings.keys(Action::All);
            let about = keys.map_or("New ones too".into(), |keys| {
                format!("New ones too. {}", keys.name().replace('+', " + "))
            });
            self.all_borderless(ui, &about);
        });
        if self.windows.is_empty() {
            ui.scope_builder(UiBuilder::new().max_rect(panel), |ui| {
                empty(ui, "No windows", "Open an app, and it shows up here.");
            });
            return;
        }
        ui.scope_builder(UiBuilder::new().max_rect(list), |ui| self.window_list(ui));
        if self.selected().is_none() {
            side_panel(ui, panel, 0.0, "layout", |ui| self.layout_panel(ui));
            return;
        }
        side_panel(ui, panel, FOOT, "window", |ui| self.panel(ui));
        let foot = panel.with_min_y(panel.bottom() - 16.0 - FOOT);
        let foot = foot.shrink2(vec2(20.0, 0.0));
        ui.scope_builder(UiBuilder::new().max_rect(foot), |ui| self.profile_line(ui));
    }

    /// The card with the switch for every window.
    pub fn all_borderless(&mut self, ui: &mut Ui, about: &str) {
        let mut all = self.settings.all_borderless;
        card(ui, |ui| {
            super::line(ui, "All windows borderless", about, |ui| {
                switch(ui, &mut all);
            });
        });
        if all != self.settings.all_borderless {
            self.settings.all_borderless = all;
            self.save();
            self.list_soon();
        }
    }

    fn window_list(&mut self, ui: &mut Ui) {
        let selected = self.selected();
        let mut select = None;
        let mut picked = None;
        let scroll = ScrollArea::vertical().auto_shrink(false).id_salt("windows");
        scroll.show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for (index, listed) in self.windows.iter().enumerate() {
                let icon = self.icons.get(ui, &listed.path);
                let text = (listed.title.as_str(), listed.state());
                let text = (text.0, text.1.as_str());
                let chosen = selected == Some(index);
                let response = if listed.excluded {
                    grey_item(ui, icon.as_ref(), text, chosen)
                } else {
                    item(ui, icon.as_ref(), text, chosen)
                };
                // the panel is about the window that has the menu
                if response.clicked() || response.secondary_clicked() {
                    select = Some(index);
                }
                response.context_menu(|ui| {
                    if let Some(what) = self.window_menu(ui, listed) {
                        picked = Some((index, what));
                    }
                });
            }
        });
        if let Some(index) = select {
            self.select(index);
        }
        if let Some((index, what)) = picked {
            // it goes to the monitor of the panel
            self.select(index);
            match what {
                Picked::Tile(tile) => self.act(index, self.windows[index].change(tile)),
                Picked::Profile if self.has_profile(&self.windows[index]) => {
                    self.edit_profile(index);
                }
                Picked::Profile => self.save_profile(index),
            }
        }
    }

    fn has_profile(&self, listed: &Listed) -> bool {
        let profile = self.settings.profile_for(&listed.app, &listed.title);
        profile.is_some()
    }

    /// What a right click on a window opens: the same as the buttons in the panel.
    fn window_menu(&self, ui: &mut Ui, listed: &Listed) -> Option<Picked> {
        ui.set_width(MENU);
        ui.spacing_mut().item_spacing.y = 0.0;
        let works = !listed.excluded;
        let mut picked = None;
        for tile in Tile::ALL {
            let (icon, name) = tile.looks();
            let on = listed.is_on(tile) && (works || tile == Tile::Exclude);
            let add = |ui: &mut Ui| {
                menu_line(ui, name, on, |ui, place, color| {
                    paint_icon(ui, place, icon, 18.0, color);
                })
            };
            if ui.add_enabled_ui(works || tile == Tile::Exclude, add).inner {
                picked = Some(Picked::Tile(tile));
            }
        }
        rule(ui);
        let name = if self.has_profile(listed) {
            "Edit profile"
        } else {
            "Save as profile"
        };
        let add = |ui: &mut Ui| {
            menu_line(ui, name, false, |ui, place, color| {
                bookmark(ui, place.center(), false, color);
            })
        };
        if ui.add_enabled_ui(works, add).inner {
            picked = Some(Picked::Profile);
        }
        picked
    }

    /// What is there until a window is picked: the layout, which can be changed without one.
    fn layout_panel(&mut self, ui: &mut Ui) {
        let Some(on) = self.monitors.get(self.monitor) else {
            return;
        };
        let name = self.settings.layout_name(self.settings.number(&on.name));
        let mut monitor = self.monitor;
        ui.horizontal(|ui| {
            let (place, _) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
            paint_icon(ui, place, icons::ZONES, 26.0, DIM);
            head_text(ui, &name, "Layout in use");
        });
        self.monitor_choice(ui, &mut monitor);
        let mut own = Own {
            layouts: true,
            still: true,
            ..Own::default()
        };
        ui.add_space(6.0);
        self.zone_box(ui, 200.0, None, &mut own);
        ui.add_space(12.0);
        ui.vertical_centered(|ui| {
            let about = "Pick a window in the list to move it to a zone or change its options.";
            ui.label(RichText::new(about).color(DIM));
        });
        if let Some(number) = own.layout {
            self.choose_layout(number);
        }
        self.monitor = monitor;
    }

    /// Only there if there are several.
    fn monitor_choice(&self, ui: &mut Ui, monitor: &mut usize) {
        if self.monitors.len() < 2 {
            return;
        }
        let name = |index: usize| format!("Monitor {}", index + 1);
        ComboBox::from_id_salt("monitor")
            .selected_text(name(*monitor))
            .show_ui(ui, |ui| {
                for index in 0..self.monitors.len() {
                    ui.selectable_value(monitor, index, name(index));
                }
            });
    }

    /// For the monitor in the panel.
    fn choose_layout(&mut self, number: usize) {
        if let Some(monitor) = self.monitors.get(self.monitor) {
            self.settings.choose(&monitor.name, number);
            self.save();
            self.list_soon();
        }
    }

    /// Everything about the selected window.
    fn panel(&mut self, ui: &mut Ui) {
        let Some(index) = self.selected() else {
            return;
        };
        let mut change = None;
        let mut monitor = self.monitor;
        let icon = self.icons.get(ui, &self.windows[index].path);
        let listed = &self.windows[index];
        ui.horizontal(|ui| head(ui, icon.as_ref(), &listed.title, &listed.app));
        // the rest has nothing to do with an excluded app
        let works = !listed.excluded;
        self.monitor_choice(ui, &mut monitor);
        let on_it = listed.window.monitor().map(|monitor| monitor.name);
        let here = self.monitors.get(self.monitor).map(|m| m.name.clone()) == on_it;
        let now = match listed.place {
            Place::Zone(zone) if here => Some(zone),
            _ => None,
        };
        let place = self.draft(index).1.place;
        let mut own = Own {
            works,
            layouts: true,
            bookmarked: match place {
                Place::Zone(zone) => Some(zone),
                _ => None,
            },
            ..Own::default()
        };
        ui.add_space(6.0);
        let zones = |ui: &mut Ui| self.zone_box(ui, 200.0, now, &mut own);
        if let Some(zone) = ui.add_enabled_ui(works, zones).inner {
            change = Some(Change::Zone(zone));
        }
        if let Some(number) = own.layout {
            change = Some(Change::Layout(number));
        }
        ui.add_space(6.0);
        let keys = |action| {
            let keys = self.settings.keys(action)?;
            Some(keys.name().replace('+', " + "))
        };
        if let Some(tile) = tiles(ui, Some(&keys), |tile| listed.is_on(tile)) {
            change = Some(listed.change(tile));
        }
        rule(ui);
        let mut profile = self.draft(index).1;
        let before = profile.clone();
        let mut open = self.advanced && works;
        let (title, window) = (listed.title.clone(), listed.window);
        let number = self.base(index).0;
        ui.add_enabled_ui(works, |ui| {
            let keys = profile.keys.map(|keys| {
                let keys = keys.name().replace('+', " + ");
                format!("Opens with {keys}")
            });
            let first = ("Open the app", "Shortcut", keys);
            advanced(
                ui,
                &mut open,
                &mut profile,
                Some(&title),
                first,
                |ui, profile| {
                    self.opener(ui, number, profile, Some(window));
                },
            );
        });
        self.monitor = monitor;
        if works {
            self.advanced = open;
        }
        if let Some(zone) = own.mark {
            profile.place = if own.bookmarked == Some(zone) {
                Place::Free
            } else {
                Place::Zone(zone)
            };
        }
        if profile != before {
            let draft = Draft {
                from: self.base(index).1,
                now: profile,
            };
            self.drafts.insert(self.windows[index].window, draft);
        }
        if let Some(change) = change {
            self.act(index, change);
        }
    }

    /// The profile that the window has, or had before it was turned off, or a new one.
    fn base(&self, index: usize) -> (Option<usize>, Profile) {
        let listed = &self.windows[index];
        let profiles = &self.settings.profiles;
        let has = self.settings.profile_for(&listed.app, &listed.title);
        let has = has.and_then(|has| profiles.iter().position(|known| std::ptr::eq(known, has)));
        let off = || {
            profiles.iter().position(|known| {
                !known.on && known.title.is_empty() && known.app.eq_ignore_ascii_case(&listed.app)
            })
        };
        let at = has.or_else(off);
        let profile = at.map_or_else(|| Profile::new(&listed.app), |at| profiles[at].clone());
        (at, profile)
    }

    /// What the user chose for the window here, saved or not.
    fn draft(&self, index: usize) -> (Option<usize>, Profile) {
        let listed = &self.windows[index];
        let (at, base) = self.base(index);
        let draft = self.drafts.get(&listed.window);
        // not if its profile was changed somewhere else since
        let draft = draft.filter(|draft| draft.from == base);
        (at, draft.map_or(base, |draft| draft.now.clone()))
    }

    /// What would be saved: the same with how the window is now.
    fn to_save(&self, index: usize) -> (Option<usize>, Profile) {
        let (at, mut profile) = self.draft(index);
        self.windows[index].write_to(&mut profile);
        (at, profile)
    }

    /// Below the panel: what is saved for the window.
    fn profile_line(&mut self, ui: &mut Ui) {
        let Some(index) = self.selected() else {
            return;
        };
        let listed = &self.windows[index];
        let works = !listed.excluded;
        let profile = self.settings.profile_for(&listed.app, &listed.title);
        let profile = profile.filter(|_| works);
        let now = self.to_save(index).1;
        let is_saved = profile == Some(&now);
        let (name, about) = match profile {
            _ if !works => (
                "BorderlessWM leaves this app alone",
                "No shortcuts, dragging or profile, and its own border".into(),
            ),
            None => (
                "Open like this every time",
                format!("Saves {}", saves(&now)),
            ),
            Some(_) if is_saved => (
                "Opens like this every time",
                format!("Saved: {}", saves(&now)),
            ),
            Some(_) => (
                "Not the same as its profile",
                format!("Update saves {}", saves(&now)),
            ),
        };
        let (mut save, mut edit) = (false, false);
        rule(ui);
        super::line(ui, name, &about, |ui| {
            if works && !is_saved {
                let name = if profile.is_some() {
                    "Update"
                } else {
                    "Save as profile"
                };
                save = ui.add(primary(name)).clicked();
            }
            edit = profile.is_some() && ui.button("Edit profile").clicked();
        });
        if edit {
            self.edit_profile(index);
        }
        if save {
            self.save_profile(index);
        }
    }

    fn edit_profile(&mut self, index: usize) {
        self.entry = self.base(index).0.map(Entry::Profile);
        self.page = Page::Profiles;
    }

    fn save_profile(&mut self, index: usize) {
        let (at, profile) = self.to_save(index);
        self.drafts.remove(&self.windows[index].window);
        if let Some(at) = at {
            self.settings.profiles[at] = profile;
        } else {
            self.settings.profiles.push(profile);
        }
        self.save();
        self.list_soon();
    }

    /// The zones of the monitor in a box, and below them all layouts if it is for an open window.
    /// Gives the zone that was clicked.
    pub fn zone_box(
        &self,
        ui: &mut Ui,
        height: f32,
        chosen: Option<usize>,
        own: &mut Own,
    ) -> Option<usize> {
        let area = self.monitors.get(self.monitor)?.area;
        let strip = if own.layouts { 46.0 } else { 0.0 };
        let width = ui.available_width();
        let shape = area.width().max(1) as f32 / area.height().max(1) as f32;
        let picture = vec2(height * shape, height).min(vec2(width - 28.0, f32::INFINITY));
        let picture = vec2(picture.x, picture.x / shape);
        let size = vec2(width, picture.y + 28.0 + strip);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        ui.painter().rect_filled(rect, 6.0, BACK);
        let top = rect.center_top() + vec2(0.0, 14.0 + picture.y / 2.0);
        let picture = Rect::from_center_size(top, picture);
        let clicked = self.zone_picture(ui, picture, chosen, own);
        if own.layouts {
            let below = rect.with_min_y(rect.bottom() - strip - 4.0);
            own.layout = self.layout_strip(ui, below);
        }
        clicked
    }

    /// Small pictures of all layouts. Gives the one that was clicked.
    fn layout_strip(&self, ui: &mut Ui, place: Rect) -> Option<usize> {
        let monitor = self.monitors.get(self.monitor)?;
        let now = self.settings.number(&monitor.name);
        let shape = monitor.area.width() as f32 / monitor.area.height().max(1) as f32;
        let order = self.settings.layout_order().into_iter();
        let layouts: Vec<_> = order
            .filter_map(|number| Some((number, self.settings.layouts[number].as_ref()?)))
            .collect();
        let count = layouts.len().max(1) as f32;
        let most = (place.width() - 16.0) / count - 4.0;
        let width = ((24.0 * shape).min(50.0) + 10.0).min(most);
        let height = ((width - 10.0) / shape).clamp(12.0, 26.0) + 10.0;
        let left = place.center().x - (count * (width + 4.0) - 4.0) / 2.0;
        let mut chosen = None;
        for (index, (number, layout)) in layouts.into_iter().enumerate() {
            let at = pos2(left + index as f32 * (width + 4.0), place.center().y);
            let rect = Rect::from_min_size(at - vec2(0.0, height / 2.0), vec2(width, height));
            let response = ui.interact(rect, Id::new(("strip", number)), Sense::click());
            let edge = if number == now {
                Stroke::new(2.0, ACCENT)
            } else if response.hovered() {
                Stroke::new(1.0, DIM)
            } else {
                Stroke::NONE
            };
            layouts::small_preview(ui, rect.shrink(5.0), layout);
            let clear = Color32::TRANSPARENT;
            ui.painter()
                .rect(rect, 5.0, clear, edge, StrokeKind::Inside);
            let name = self.settings.layout_name(number);
            let response = response
                .on_hover_text(match self.settings.layout_keys(number) {
                    Some(keys) => format!("{name}\n{keys}"),
                    None => name,
                })
                .on_hover_cursor(CursorIcon::PointingHand);
            if response.clicked() {
                chosen = Some(number);
            }
        }
        chosen
    }

    fn act(&mut self, index: usize, change: Change) {
        let listed = &mut self.windows[index];
        let (window, app) = (listed.window, listed.app.clone());
        let send = |message, more| tell(message, window.0 as usize, more);
        // what is shown until the next look at the windows changes here too
        match change {
            Change::Borderless(on) => {
                listed.borderless = on;
                let profile = self.settings.profile_for(&app, &listed.title);
                if profile.is_none() && self.settings.all_borderless {
                    self.settings.keep_border(&app, !on);
                    self.save();
                }
                send(TOGGLE_WINDOW, usize::from(on));
            }
            Change::OnTop(on) => {
                listed.on_top = on;
                send(TOP_WINDOW, usize::from(on));
            }
            Change::Full(on) => {
                listed.place = if on { Place::Screen } else { Place::Free };
                send(FILL_WINDOW, usize::from(on) << 8 | self.monitor);
            }
            Change::Zone(zone) => {
                listed.place = Place::Zone(zone);
                send(MOVE_WINDOW, zone << 8 | self.monitor);
            }
            Change::Layout(number) => self.choose_layout(number),
            Change::Exclude(on) => {
                listed.excluded = on;
                if on {
                    self.exclude(&app);
                } else {
                    self.include(&app);
                }
                return;
            }
        }
        self.list_soon();
    }

    /// The app gets its border back, and nothing changes it any more.
    pub fn exclude(&mut self, app: &str) {
        self.settings.exclude(app, true);
        self.save();
        self.list_soon();
    }

    pub fn include(&mut self, app: &str) {
        self.settings.exclude(app, false);
        self.save();
        self.list_soon();
    }

    /// Gives the zone that was clicked.
    fn zone_picture(
        &self,
        ui: &Ui,
        rect: Rect,
        chosen: Option<usize>,
        own: &mut Own,
    ) -> Option<usize> {
        let monitor = self.monitors.get(self.monitor)?;
        let layout = self.settings.layout(&monitor.name);
        let area = zones::Rect::new(0, 0, monitor.area.width(), monitor.area.height());
        let scale = rect.width() / area.width().max(1) as f32;
        let places = layout.map_or(Vec::new(), |layout| {
            layout.zones(area, (6.0 / scale) as i32)
        });
        let mut clicked = None;
        let is_canvas = layout.is_some_and(zones::Layout::is_canvas);
        for number in zones::back_to_front(&places) {
            let zone = places[number];
            let corner = |x: i32, y: i32| rect.min + vec2(x as f32, y as f32) * scale;
            let zone =
                Rect::from_two_pos(corner(zone.left, zone.top), corner(zone.right, zone.bottom));
            let sense = if own.still {
                Sense::empty()
            } else {
                Sense::click()
            };
            let mut response = ui.interact(zone, Id::new(("pick", number)), sense);
            if !own.still {
                response = response.on_hover_cursor(CursorIcon::PointingHand);
            }
            if response.clicked() {
                if chosen == Some(number) {
                    own.mark = Some(number);
                } else {
                    clicked = Some(number);
                }
            }
            let line = if response.hovered() && !own.still {
                Stroke::new(1.0, ACCENT)
            } else if is_canvas {
                Stroke::new(1.0, CARD)
            } else {
                Stroke::NONE
            };
            let (fill, text) = if chosen == Some(number) {
                (ACCENT, Color32::from_rgb(0x10, 0x10, 0x10))
            } else {
                (super::ZONE, TEXT)
            };
            ui.painter().rect(zone, 4.0, fill, line, StrokeKind::Inside);
            let font = FontId::proportional((zone.height() * 0.3).clamp(12.0, 20.0));
            ui.painter()
                .text(zone.center(), Align2::CENTER_CENTER, number + 1, font, text);
            if own.works {
                let (on, is_now) = (own.bookmarked == Some(number), chosen == Some(number));
                if (on || is_now) && bookmark_button(ui, zone, number, on, is_now) {
                    own.mark = Some(number);
                }
            }
        }
        clicked
    }
}

pub fn rule(ui: &mut Ui) {
    let (place, _) = ui.allocate_exact_size(vec2(ui.available_width(), 9.0), Sense::hover());
    ui.painter()
        .hline(place.x_range(), place.center().y, Stroke::new(1.0, LINE));
}
