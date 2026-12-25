//! The app's window: open windows, layouts and settings.

mod apps;
mod editor;
mod layouts;
mod news;
mod profiles;
mod settings;
mod welcome;

use std::collections::HashMap;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use eframe::egui::{
    self, Align, Align2, Color32, Context, CornerRadius, CursorIcon, FontData, FontDefinitions,
    FontFamily, FontId, Frame, Layout as Flow, Margin, Pos2, Rect, Response, RichText, ScrollArea,
    Sense, Stroke, StrokeKind, SystemTheme, Ui, UiBuilder, Vec2, ViewportBuilder, ViewportCommand,
    pos2, vec2,
};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, PostMessageW, RemovePropW, SetPropW, WM_CLOSE,
};
use windows::core::{PCWSTR, w};

use crate::release::News;
use crate::settings::Settings;
use crate::window::{self, Monitor, Sight, Window};
use crate::{CHANGED, admin, startup, store};

use apps::{Icons, Listed};
use editor::Editor;
use profiles::Entry;
use settings::{Group, Recording};

const TITLE: &str = "BorderlessWM";
const BACK: Color32 = Color32::from_rgb(0x20, 0x20, 0x20);
const CARD: Color32 = Color32::from_rgb(0x2B, 0x2B, 0x2B);
const CARD_HOVER: Color32 = Color32::from_rgb(0x32, 0x32, 0x32);
const LINE: Color32 = Color32::from_rgb(0x3D, 0x3D, 0x3D);
const TEXT: Color32 = Color32::from_rgb(0xF3, 0xF3, 0xF3);
const DIM: Color32 = Color32::from_rgb(0xA6, 0xA6, 0xA6);
const ACCENT: Color32 = Color32::from_rgb(0x4C, 0xC2, 0xFF);
const CHOSEN: Color32 = Color32::from_rgb(0x00, 0x6C, 0xC4);
const ZONE: Color32 = Color32::from_rgb(0x4A, 0x5A, 0x70);
/// how often the list of windows and the settings file are looked at
const REFRESH: Duration = Duration::from_millis(500);
/// the same while another app is in front
const REFRESH_BEHIND: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    Windows,
    Profiles,
    Layouts,
    Settings,
    /// the screen for a new version, which is not one of the tabs
    News,
}

impl Page {
    const ALL: [Self; 5] = [
        Self::Windows,
        Self::Profiles,
        Self::Layouts,
        Self::Settings,
        Self::News,
    ];

    pub fn word(self) -> &'static str {
        match self {
            Self::Windows => "windows",
            Self::Profiles => "profiles",
            Self::Layouts => "layouts",
            Self::Settings => "settings",
            Self::News => "news",
        }
    }

    /// From the words that the app was started with.
    pub fn asked() -> Self {
        let word = std::env::args().next_back().unwrap_or_default();
        let page = Self::ALL.into_iter().find(|page| page.word() == word);
        page.unwrap_or(Self::Windows)
    }
}

/// The word for a window that opens by itself, and does not take the keyboard from another app.
pub const CALM: &str = "--calm";

/// On the window that is open already, with the number of the page that it should go to.
const GO_TO: PCWSTR = w!("BorderlessZones_Page");

fn own_window() -> Option<Window> {
    Window::all().into_iter().find(|window| {
        window.is_app() && window.title() == TITLE && window.app() == window::own_app()
    })
}

pub fn is_open() -> bool {
    own_window().is_some()
}

/// The window of the version that this one takes the place of. It does not know new settings, and
/// would remove them from the file. Its app can have another name.
pub fn close_others() {
    let folder = |path: &str| Path::new(path).parent().map(Path::to_owned);
    let own = std::env::current_exe().ok();
    let own = own.and_then(|app| folder(&app.to_string_lossy()));
    for window in Window::all() {
        if ["Borderless Zones", "ImmersiveWM", TITLE].contains(&window.title().as_str())
            && window.path().and_then(|path| folder(&path)) == own
        {
            let close = WM_CLOSE;
            let _ = unsafe { PostMessageW(Some(window.hwnd()), close, WPARAM(0), LPARAM(0)) };
        }
    }
}

struct View {
    settings: Settings,
    saved: Option<SystemTime>,
    page: Page,
    monitors: Vec<Monitor>,
    monitor: usize,
    /// the same as the monitors, also when these have one layout together
    screens: Vec<Monitor>,
    windows: Vec<Listed>,
    icons: Icons,
    /// where the apps are that were open since this window opened, by their name
    paths: HashMap<String, String>,
    editor: Option<Editor>,
    /// in the dialog for a new layout: its name, and which one it starts from
    new_layout: Option<layouts::NewLayout>,
    /// the window that the panel is about
    selected: Option<Window>,
    /// the profile that is open
    entry: Option<Entry>,
    /// the parts of a profile that are open
    folds: [bool; 3],
    /// if the advanced options of a window are open
    advanced: bool,
    /// options of windows that are not saved in a profile yet
    drafts: HashMap<Window, apps::Draft>,
    /// in the dialog that adds an app: the name that is typed
    adding: Option<String>,
    /// the layout with the mouse over it
    card: Option<usize>,
    /// the settings that show
    group: Group,
    /// the rare settings are open
    more: [bool; 3],
    /// a layout that moves in the order, and where the mouse holds its card
    dragged: Option<(usize, Vec2)>,
    /// a layout with the question if it should go on its card
    deleting: Option<usize>,
    /// the introduction shows in the place of the pages
    welcome: bool,
    /// for the screen for a new version, and the page to go back to from it, if there was one
    news: News,
    news_from: Option<Page>,
    recording: Recording,
    startup: bool,
    is_administrator: bool,
    /// the note about the panel of Windows is open
    snap_bar: bool,
    /// a change that is not in the file yet
    unsaved: bool,
    looked: Option<Instant>,
    own: Option<Window>,
}

fn main_window() -> Option<HWND> {
    unsafe { FindWindowW(w!("BorderlessZones"), None) }.ok()
}

fn tell(message: u32, value: usize, more: usize) {
    let _ = unsafe { PostMessageW(main_window(), message, WPARAM(value), LPARAM(more as isize)) };
}

pub fn run(page: Page) {
    if let Some(open) = own_window() {
        // just opening it leaves it on the page that it is on
        if let Some(number @ 1..) = Page::ALL.iter().position(|known| *known == page) {
            let number = HANDLE(std::ptr::without_provenance_mut(number));
            let _ = unsafe { SetPropW(open.hwnd(), GO_TO, Some(number)) };
        }
        open.bring_back();
        return;
    }
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"));
    let is_calm = std::env::args().any(|word| word == CALM);
    let mut viewport = ViewportBuilder::default()
        .with_title(TITLE)
        .with_active(!is_calm)
        .with_inner_size([960.0, 740.0])
        .with_min_inner_size([760.0, 500.0]);
    if let Ok(icon) = icon {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };
    let start = move |creation: &eframe::CreationContext<'_>| {
        look(&creation.egui_ctx);
        let command = ViewportCommand::SetTheme(SystemTheme::Dark);
        creation.egui_ctx.send_viewport_cmd(command);
        if !is_calm {
            creation.egui_ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
        let context = creation.egui_ctx.clone();
        thread::spawn(move || watch(&context));
        Ok(Box::new(View::new(page)) as Box<dyn eframe::App>)
    };
    if let Err(error) = eframe::run_native(TITLE, options, Box::new(start)) {
        crate::log(&format!("window: {error}"));
    }
}

/// The window only draws itself again on its own while it is in front. This does it when it has been
/// behind another one for a while, and not at all as long as nobody can see it.
fn watch(context: &Context) {
    let mut own = None;
    let mut before = Sight::Front;
    let mut drawn = Instant::now();
    let mut was_gone = false;
    loop {
        thread::sleep(REFRESH_BEHIND / 2);
        own = own.or_else(own_window);
        let sight = own.map_or(Sight::Front, Window::sight);
        let is_due = match sight {
            Sight::Hidden => false,
            Sight::Front => before != sight,
            Sight::Behind => before == Sight::Hidden || drawn.elapsed() >= REFRESH_BEHIND,
        };
        let has_quit = main_window().is_none();
        if has_quit && was_gone {
            // a minimised window does not draw, and so it does not close itself
            let _ = unsafe { TerminateProcess(GetCurrentProcess(), 0) };
        }
        was_gone = has_quit;
        // also to close when the app has quit
        if is_due || has_quit {
            drawn = Instant::now();
            // without a delay it would draw twice
            context.request_repaint_after(Duration::from_millis(1));
        }
        before = sight;
    }
}

fn look(context: &Context) {
    let mut fonts = FontDefinitions::default();
    let folder = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
    if let Ok(font) = std::fs::read(format!(r"{folder}\Fonts\segoeui.ttf")) {
        let font = FontData::from_owned(font);
        fonts.font_data.insert("segoe".into(), font.into());
        if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
            family.insert(0, "segoe".into());
        }
    }
    let icons = FontData::from_static(include_bytes!("../assets/icons.ttf"));
    fonts.font_data.insert(icons::FAMILY.into(), icons.into());
    let family = FontFamily::Name(icons::FAMILY.into());
    fonts.families.insert(family, vec![icons::FAMILY.into()]);
    context.set_fonts(fonts);
    context.set_theme(egui::Theme::Dark);
    context.all_styles_mut(|style| {
        style.spacing.item_spacing = vec2(8.0, 8.0);
        style.spacing.button_padding = vec2(12.0, 6.0);
        style.spacing.interact_size.y = 30.0;
        style.spacing.slider_width = 180.0;
        style.interaction.selectable_labels = false;
        for font in style.text_styles.values_mut() {
            font.size = 14.0;
        }
        let visuals = &mut style.visuals;
        visuals.override_text_color = Some(TEXT);
        visuals.panel_fill = BACK;
        visuals.window_fill = CARD;
        visuals.extreme_bg_color = Color32::from_rgb(0x1A, 0x1A, 0x1A);
        visuals.selection.bg_fill = Color32::from_rgb(0x00, 0x5F, 0x9E);
        visuals.selection.stroke = Stroke::new(1.0, ACCENT);
        let widgets = &mut visuals.widgets;
        for (widget, fill) in [
            (&mut widgets.inactive, Color32::from_rgb(0x37, 0x37, 0x37)),
            (&mut widgets.hovered, Color32::from_rgb(0x42, 0x42, 0x42)),
            (&mut widgets.active, Color32::from_rgb(0x30, 0x30, 0x30)),
            (&mut widgets.open, Color32::from_rgb(0x37, 0x37, 0x37)),
        ] {
            widget.corner_radius = CornerRadius::same(5);
            widget.bg_fill = fill;
            widget.weak_bg_fill = fill;
            widget.bg_stroke = Stroke::new(1.0, Color32::from_rgb(0x5C, 0x5C, 0x5C));
            widget.expansion = 0.0;
        }
    });
}

fn shorter(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_owned();
    }
    let start: String = text.chars().take(most - 1).collect();
    format!("{}…", start.trim_end())
}

/// An on/off switch like the ones in Windows.
fn switch(ui: &mut Ui, on: &mut bool) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(vec2(42.0, 22.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let moved = ui.ctx().animate_bool_responsive(response.id, *on);
    let painter = ui.painter();
    let (fill, knob) = if *on {
        (ACCENT, Color32::BLACK)
    } else {
        (Color32::from_rgb(0x2D, 0x2D, 0x2D), DIM)
    };
    let line = Stroke::new(1.0, if *on { ACCENT } else { DIM });
    painter.rect(rect, 11.0, fill, line, StrokeKind::Inside);
    let x = egui::lerp(rect.left() + 11.0..=rect.right() - 11.0, moved);
    painter.circle_filled(pos2(x, rect.center().y), 6.0, knob);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

fn card<T>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> T) -> T {
    let frame = Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(6)
        .inner_margin(Margin::symmetric(16, 11));
    let shown = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui)
    });
    shown.inner
}

fn name_and_about(ui: &mut Ui, name: &str, about: &str) {
    if about.is_empty() {
        ui.label(name);
        return;
    }
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(name);
        ui.label(RichText::new(about).color(DIM).size(12.0));
    });
}

/// A name on the left and its control on the right.
fn line(ui: &mut Ui, name: &str, about: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.set_min_height(34.0);
        name_and_about(ui, name, about);
        ui.with_layout(Flow::right_to_left(Align::Center), add);
    });
}

/// The keys next to each other. Gives where they end.
fn keys(ui: &Ui, align: Align2, at: Pos2, keys: &str, size: f32) -> f32 {
    let painter = ui.painter();
    let font = FontId::proportional(size);
    let text = |text: &str| painter.layout_no_wrap(text.to_owned(), font.clone(), TEXT);
    let parts: Vec<_> = keys.split('+').map(|key| text(key.trim())).collect();
    let plus = text("+");
    let (space, height) = ((size * 1.4).round(), size * 2.0);
    let widths: f32 = parts.iter().map(|part| part.size().x + space).sum();
    let gap = plus.size().x + 12.0;
    let all = vec2(widths + gap * (parts.len() as f32 - 1.0), height);
    let all = align.anchor_size(at, all);
    let mut left = all.left();
    for (index, part) in parts.into_iter().enumerate() {
        if index > 0 {
            let at = pos2(left - gap + 6.0, all.center().y - plus.size().y / 2.0);
            painter.galley(at, plus.clone(), TEXT);
        }
        let key = Rect::from_min_size(pos2(left, all.top()), vec2(part.size().x + space, height));
        let line = Stroke::new(1.0, Color32::from_gray(0x6A));
        let fill = Color32::from_gray(0x37);
        painter.rect(key, 5.0, fill, line, StrokeKind::Inside);
        painter.galley(key.center() - part.size() / 2.0, part, TEXT);
        left = key.right() + gap;
    }
    all.right()
}

fn paint_icon(ui: &Ui, place: Rect, icon: char, size: f32, color: Color32) {
    let center = place.center();
    ui.painter().text(
        center,
        Align2::CENTER_CENTER,
        icon,
        icons::font(size),
        color,
    );
}

/// An icon without a frame. The text shows when the mouse is over it.
fn bare_icon(ui: &mut Ui, icon: char, about: &str) -> Response {
    let (place, response) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(place, 5.0, CARD_HOVER);
    }
    let color = if ui.is_enabled() { TEXT } else { LINE };
    paint_icon(ui, place, icon, 20.0, color);
    response
        .on_hover_text(about)
        .on_hover_cursor(CursorIcon::PointingHand)
}

fn primary(text: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(text).color(Color32::BLACK)).fill(ACCENT)
}

/// In the place of a list that has nothing in it.
fn empty(ui: &mut Ui, title: &str, about: &str) {
    ui.add_space(90.0);
    ui.vertical_centered(|ui| {
        ui.label(RichText::new(title).strong().size(16.0));
        ui.label(RichText::new(about).color(DIM));
    });
}

/// Gives the tab that was clicked.
fn tab_line<T: Copy + PartialEq>(ui: &mut Ui, tabs: &[(T, &str)], now: T) -> Option<T> {
    ui.spacing_mut().item_spacing.x = 24.0;
    let mut chosen = None;
    for (tab, name) in tabs {
        let text = RichText::new(*name).size(15.0);
        let text = if now == *tab {
            text.strong()
        } else {
            text.color(DIM)
        };
        let response = ui.add(egui::Button::new(text).frame(false));
        if now == *tab {
            let middle = response.rect.center_bottom() + vec2(0.0, 2.0);
            let line = Rect::from_center_size(middle, vec2(response.rect.width(), 3.0));
            ui.painter().rect_filled(line, 1.5, ACCENT);
        }
        if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            chosen = Some(*tab);
        }
    }
    ui.spacing_mut().item_spacing.x = 8.0;
    chosen
}

fn scroll(ui: &mut Ui, id: u8, add: impl FnOnce(&mut Ui)) {
    let scroll = ScrollArea::vertical().auto_shrink(false).id_salt(id);
    scroll.show(ui, |ui| {
        // room for the scroll bar
        let size = Vec2::new(ui.available_width() - 12.0, ui.available_height());
        let place = Rect::from_min_size(ui.cursor().min, size);
        ui.scope_builder(UiBuilder::new().max_rect(place), add);
    });
}

/// From Fluent UI System Icons, in assets/icons.ttf.
mod icons {
    use super::{FontFamily, FontId, RichText};

    pub const FAMILY: &str = "icons";
    pub const EDIT: char = '\u{f3dd}';
    pub const DELETE: char = '\u{f34c}';
    pub const CLOSE: char = '\u{f369}';
    pub const WINDOW: char = '\u{f8b5}';
    pub const BORDER: char = '\u{eb86}';
    pub const FULL: char = '\u{e684}';
    pub const PIN: char = '\u{f601}';
    pub const DOWN: char = '\u{f2a3}';
    pub const UP: char = '\u{f2b6}';
    pub const MORE: char = '\u{e824}';
    pub const GEAR: char = '\u{f6a9}';
    pub const KEYS: char = '\u{f4b8}';
    pub const MONITOR: char = '\u{f359}';
    pub const ADD: char = '\u{f109}';
    pub const CHECK: char = '\u{f294}';
    pub const RIGHT: char = '\u{f181}';
    pub const EYE: char = '\u{e5f2}';
    pub const MOUSE: char = '\u{e443}';
    pub const EXCLUDE: char = '\u{f62e}';
    pub const ZONES: char = '\u{f462}';

    pub fn font(size: f32) -> FontId {
        FontId::new(size, FontFamily::Name(FAMILY.into()))
    }

    pub fn text(icon: char, size: f32) -> RichText {
        RichText::new(icon).font(font(size))
    }
}

/// Over what is already there, without moving what comes next.
fn add_at(ui: &mut Ui, rect: Rect, widget: impl egui::Widget) -> Response {
    let middle = Flow::centered_and_justified(egui::Direction::TopDown);
    let place = UiBuilder::new().max_rect(rect).layout(middle);
    ui.new_child(place).add(widget)
}

impl View {
    fn new(page: Page) -> Self {
        let mut view = Self {
            settings: store::load(),
            saved: store::saved(),
            page,
            own: None,
            monitors: window::monitors(),
            monitor: 0,
            screens: window::screens(),
            windows: Vec::new(),
            icons: Icons::default(),
            paths: HashMap::new(),
            editor: None,
            new_layout: None,
            selected: None,
            entry: None,
            folds: [false; 3],
            advanced: false,
            drafts: HashMap::new(),
            adding: None,
            card: None,
            group: Group::General,
            more: [false; 3],
            dragged: None,
            deleting: None,
            welcome: false,
            news: News::default(),
            news_from: None,
            recording: Recording::default(),
            startup: startup::is_on(),
            is_administrator: admin::is_on(),
            snap_bar: false,
            unsaved: false,
            looked: None,
        };
        // the monitor that the user is looking at
        let now = window::cursor_monitor();
        let same = |monitor: &Monitor| now.as_ref() == Some(monitor);
        view.monitor = view.monitors.iter().position(same).unwrap_or(0);
        view.welcome = !view.settings.introduced;
        if page == Page::News {
            view.open_news(None);
        }
        view
    }

    fn save(&mut self) {
        store::save(&self.settings);
        store::look(&mut self.settings);
        self.monitors = window::monitors();
        self.monitor = self.monitor.min(self.monitors.len().saturating_sub(1));
        self.saved = store::saved();
        self.unsaved = false;
        tell(CHANGED, 0, 0);
    }

    fn refresh(&mut self, context: &Context) {
        if self.looked.is_some_and(|looked| looked.elapsed() < REFRESH) {
            return;
        }
        self.looked = Some(Instant::now());
        // the user quit the app from the tray
        if main_window().is_none() {
            context.send_viewport_cmd(ViewportCommand::Close);
        }
        let saved = store::saved();
        // a change that is still being made here must not be lost
        if saved != self.saved && !self.unsaved {
            self.saved = saved;
            self.settings = store::load();
        }
        // another desktop or monitor can have another layout
        store::look(&mut self.settings);
        self.screens = window::screens();
        self.monitors = window::monitors();
        self.monitor = self.monitor.min(self.monitors.len().saturating_sub(1));
        if matches!(self.page, Page::Windows | Page::Profiles) {
            self.list_windows();
        }
    }

    /// Someone chose a page in the menu of the icon while this was open.
    fn go_to_page(&mut self) {
        self.own = self.own.or_else(own_window);
        let Some(own) = self.own else {
            return;
        };
        let number = unsafe { RemovePropW(own.hwnd(), GO_TO) };
        let number = number.map_or(0, |number| number.0 as usize);
        if let Some(page) = Some(number)
            .filter(|number| *number > 0)
            .and_then(|number| Page::ALL.get(number))
            && self.editor.is_none()
        {
            if *page == Page::News {
                self.open_news(Some(self.page));
            }
            self.page = *page;
            self.deleting = None;
            self.stop_recording();
            self.list_windows();
        }
    }

    /// After the app has had a moment to change the window.
    fn list_soon(&mut self) {
        self.looked = Instant::now().checked_sub(REFRESH / 3);
    }

    fn main_page(&mut self, ui: &mut Ui) {
        if self.welcome {
            self.introduction(ui);
            return;
        }
        if self.page == Page::News {
            self.news_page(ui);
            return;
        }
        ui.horizontal(|ui| {
            let tabs = [
                (Page::Windows, "Windows"),
                (Page::Profiles, "Profiles"),
                (Page::Layouts, "Layouts"),
                (Page::Settings, "Settings"),
            ];
            if let Some(page) = tab_line(ui, &tabs, self.page) {
                self.page = page;
                self.stop_recording();
                self.list_windows();
            }
        });
        ui.add_space(8.0);
        match self.page {
            Page::Windows => self.windows_page(ui),
            Page::Profiles => self.profiles_page(ui),
            Page::Layouts => scroll(ui, 0, |ui| self.layouts(ui)),
            Page::Settings => self.settings_page(ui),
            Page::News => {}
        }
        self.add_dialog(ui);
        self.layout_dialog(ui.ctx());
    }
}

impl eframe::App for View {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let context = ui.ctx().clone();
        self.refresh(&context);
        self.go_to_page();
        // else the thread does it
        let sight = self.own.map_or(Sight::Front, Window::sight);
        if sight == Sight::Front {
            context.request_repaint_after(REFRESH);
        }
        let frame = Frame::new()
            .fill(BACK)
            .inner_margin(Margin::symmetric(24, 16));
        egui::CentralPanel::default().frame(frame).show(ui, |ui| {
            let copies = self.free_layout().is_some();
            if let Some(editor) = &mut self.editor {
                ui.disable();
                if let Some(done) = editor.show(&context, self.settings.space, copies) {
                    self.end_edit(done);
                }
            }
            self.main_page(ui);
        });
        self.check_recording();
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        crate::keys::record::stop();
    }
}
