//! The settings page.

use std::os::windows::process::CommandExt;
use std::process::Command;

use eframe::egui::{
    Align, Button, Color32, ComboBox, CursorIcon, FontId, Frame, Id, Key, Layout as Flow, Modal,
    Rect, RichText, Sense, Slider, Stroke, StrokeKind, Ui, UiBuilder, Vec2, vec2,
};

use super::apps::{mark, rule, short};
use super::profiles::fold;
use super::{
    DIM, LINE, Page, TEXT, View, bare_icon, card, icons, line, main_window, paint_icon, primary,
    scroll, switch, tell,
};
use crate::grab::{Grab, Modifier, Roles, Series};
use crate::keys::record;
use crate::settings::{Action, Colors, Keys, Profile, Settings, standard_shortcuts};
use crate::shortcut::Owner;
use crate::theme::{self, Strength, Theme};
use crate::update::{self, Stage};
use crate::window::{self, Window};
use crate::zones::{self, Overlap};
use crate::{RECORDS, admin, shortcut, snapbar, startup, store};

/// What a shortcut is for.
#[derive(Clone, Copy, PartialEq)]
enum Target {
    Action(Action),
    /// with all arrow keys or numbers
    Series(Series),
    /// with the mouse
    Drag,
    Size,
    /// that of a profile or a setup
    App(Id),
}

/// a shortcut that is waiting for keys
#[derive(Default)]
pub struct Recording {
    target: Option<Target>,
    note: Option<String>,
    /// its button was there since the last check
    shown: bool,
}

/// The parts of the page, in the list on the left.
#[derive(Clone, Copy, PartialEq)]
pub enum Group {
    General,
    Snapping,
    Mouse,
    Appearance,
    Shortcuts,
    Monitors,
}

const GROUPS: [(Group, &str, char); 6] = [
    (Group::General, "General", icons::GEAR),
    (Group::Snapping, "Snapping", icons::ZONES),
    (Group::Mouse, "Mouse", icons::MOUSE),
    (Group::Appearance, "Appearance", icons::EYE),
    (Group::Shortcuts, "Shortcuts", icons::KEYS),
    (Group::Monitors, "Monitors and desktops", icons::MONITOR),
];

const ACTIVE_WINDOW: [(Action, &str); 5] = [
    (Action::Border, ""),
    (Action::Fill, "Maximises without a border. Again to go back"),
    (Action::Minimise, ""),
    (Action::Close, "The app can still ask to save"),
    (Action::Exclude, "Leaves the app alone, or no longer"),
];
const GLOBAL: [(Action, &str); 3] = [
    (Action::All, ""),
    (
        Action::Snapping,
        "Off gives Win + arrow keys back to Windows",
    ),
    (Action::Open, ""),
];
const KEYBOARD: [(&str, &str); 3] = [
    ("Move to the next zone", "Win + arrow keys"),
    (
        "Minimise from the lowest zone",
        "Win + down, and up to undo",
    ),
    ("Next window in the same zone", "Win + PgUp or PgDn"),
];
const MOUSE: [(&str, &str); 3] = [
    (
        "Snap to a side or a corner",
        "Drag to the edge of the screen",
    ),
    ("Resize windows together", "Drag the edge between them"),
    ("Back to the sizes of the layout", "Double-click that edge"),
];

fn series_hint(series: Series) -> &'static str {
    if series == Series::Layout {
        "Hold the keys, then press a number."
    } else {
        "Hold the keys, then press an arrow key."
    }
}

/// The name of the settings below it.
fn part(ui: &mut Ui, name: &str) {
    ui.add_space(8.0);
    ui.label(RichText::new(name).color(DIM).size(13.0));
}

/// One of the lines of a card, with a divider above it if it is not the first one.
fn item(ui: &mut Ui, name: &str, about: &str, add: impl FnOnce(&mut Ui)) {
    if ui.min_rect().height() > 0.0 {
        rule(ui);
    }
    line(ui, name, about, add);
}

/// Yes or no.
fn option(ui: &mut Ui, name: &str, about: &str, on: &mut bool) {
    item(ui, name, about, |ui| {
        switch(ui, on);
    });
}

/// For the ones that need another one. The divider is not part of it.
fn option_if(ui: &mut Ui, enabled: bool, name: &str, about: &str, on: &mut bool) {
    rule(ui);
    ui.add_enabled_ui(enabled, |ui| option(ui, name, about, on));
}

fn hex(color: u32) -> Color32 {
    let [_, red, green, blue] = color.to_be_bytes();
    Color32::from_rgb(red, green, blue)
}

impl View {
    pub fn settings_page(&mut self, ui: &mut Ui) {
        let mut settings = self.settings.clone();
        let space = ui.available_rect_before_wrap();
        let (left, right) = space.split_left_right_at_x(space.left() + 214.0);
        ui.scope_builder(UiBuilder::new().max_rect(left), |ui| self.groups(ui));
        let right = right.with_min_x(right.left() + 16.0);
        ui.scope_builder(UiBuilder::new().max_rect(right), |ui| {
            scroll(ui, 10 + self.group as u8, |ui| match self.group {
                Group::Snapping => self.snapping(ui, &mut settings),
                Group::Mouse => self.mouse(ui, &mut settings),
                Group::Appearance => self.appearance(ui, &mut settings),
                Group::Shortcuts => self.shortcuts(ui, &mut settings),
                Group::Monitors => self.several_monitors(ui, &mut settings),
                Group::General => self.general(ui, &mut settings),
            });
        });
        self.snap_bar_note(ui, &mut settings);
        let changed = settings != self.settings;
        self.settings = settings;
        self.unsaved |= changed;
        // a slider writes once, at the end
        if self.unsaved && !ui.input(|input| input.pointer.any_down()) {
            self.save();
        }
    }

    fn groups(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 4.0;
        for (group, name, icon) in GROUPS {
            let size = vec2(ui.available_width(), 40.0);
            let (rect, response) = ui.allocate_exact_size(size, Sense::click());
            mark(ui, rect, group == self.group, response.hovered());
            let place = Rect::from_center_size(rect.left_center() + vec2(24.0, 0.0), Vec2::ZERO);
            paint_icon(ui, place, icon, 20.0, TEXT);
            ui.painter().text(
                rect.left_center() + vec2(46.0, 0.0),
                eframe::egui::Align2::LEFT_CENTER,
                name,
                FontId::proportional(14.0),
                TEXT,
            );
            if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                self.group = group;
                self.stop_recording();
            }
        }
    }

    fn snapping(&mut self, ui: &mut Ui, settings: &mut Settings) {
        card(ui, |ui| {
            let about = "With Win + arrow keys, or by dragging";
            option(ui, "Snap windows to zones", about, &mut settings.snapping);
        });
        ui.add_enabled_ui(settings.snapping, |ui| self.with_zones(ui, settings));
    }

    /// What only does something while windows snap.
    fn with_zones(&mut self, ui: &mut Ui, settings: &mut Settings) {
        card(ui, |ui| {
            let about = "When an app needs more room, such as for a side panel, the windows next to it shrink";
            option(ui, "Dynamic zones", about, &mut settings.dynamic);
        });
        part(ui, "When you drag a window to the edge");
        card(ui, |ui| {
            let about = "Uses your zones. Windows' own edge snapping is paused.";
            let name = "Snap at the edges of the screen";
            option(ui, name, about, &mut settings.edges);
            self.panel_switch(ui, settings);
        });
        part(ui, "When windows open or leave a zone");
        card(ui, |ui| {
            let about = "A profile comes first, if the app has one";
            let name = "Reopen apps in their last zone";
            option(ui, name, about, &mut settings.reopen);
            let about = "A window that leaves its zone gets the size from before";
            let name = "Back to the original size";
            option(ui, name, about, &mut settings.restore);
        });
        ui.add_space(8.0);
        card(ui, |ui| {
            fold(ui, &mut self.more[0], "Advanced", "Overlapping zones");
            if self.more[0] {
                overlapping(ui, settings);
            }
        });
    }

    /// How the zones look with these settings, over a desktop.
    fn sample(&self, ui: &mut Ui, settings: &Settings) {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 170.0), Sense::hover());
        let painter = ui.painter();
        let edge = Stroke::new(1.0, LINE);
        let back = Color32::from_rgb(0x2F, 0x48, 0x66);
        painter.rect(rect, 8.0, back, edge, StrokeKind::Inside);
        // a window behind the zones, to see through them
        let window = Rect::from_center_size(rect.center(), vec2(250.0, 96.0));
        painter.rect_filled(window, 6.0, Color32::from_rgb(0xD5, 0xDD, 0xE6));
        let bar = window.with_max_y(window.top() + 16.0);
        painter.rect_filled(bar, 6.0, Color32::from_rgb(0x8E, 0xA0, 0xB5));
        let Some(monitor) = self.monitors.get(self.monitor) else {
            return;
        };
        let theme = Theme::new(theme::is_light(), settings.colors);
        let strength = Strength::new(settings.opacity as f32 / 100.0);
        let area = zones::Rect::new(0, 0, monitor.area.width(), monitor.area.height());
        let scale = (142.0 / area.height().max(1) as f32)
            .min((rect.width() - 40.0) / area.width().max(1) as f32);
        let size = vec2(area.width() as f32, area.height() as f32) * scale;
        let screen = Rect::from_center_size(rect.center(), size);
        // the gap is larger than it is, else it would not show
        let space = settings.space * 3;
        let zones = settings.layout(&monitor.name);
        let zones = zones.map_or(Vec::new(), |layout| layout.zones(area, space));
        for (number, zone) in zones.into_iter().enumerate() {
            let corner = |x: i32, y: i32| screen.min + vec2(x as f32, y as f32) * scale;
            let place =
                Rect::from_two_pos(corner(zone.left, zone.top), corner(zone.right, zone.bottom));
            let fill = if number == 0 {
                hex(theme.chosen).gamma_multiply(strength.chosen)
            } else {
                hex(theme.zone).gamma_multiply(strength.zone)
            };
            let line = Stroke::new(1.0, hex(theme.edge).gamma_multiply(strength.edge));
            painter.rect(place.shrink(1.0), 5.0, fill, line, StrokeKind::Inside);
            if settings.numbers {
                let plate = Rect::from_center_size(place.center(), Vec2::splat(30.0));
                let color = if number == 0 {
                    theme.chosen
                } else {
                    theme.zone
                };
                painter.rect_filled(plate, 6.0, hex(color).gamma_multiply(strength.plate));
                painter.text(
                    place.center(),
                    eframe::egui::Align2::CENTER_CENTER,
                    number + 1,
                    FontId::proportional(20.0),
                    hex(theme.number).gamma_multiply(strength.number),
                );
            }
        }
    }

    fn appearance(&self, ui: &mut Ui, settings: &mut Settings) {
        self.sample(ui, settings);
        part(ui, "Zones");
        card(ui, |ui| {
            item(ui, "Opacity", "", |ui| {
                ui.add(Slider::new(&mut settings.opacity, 10..=100).suffix(" %"));
            });
            colors(ui, &mut settings.colors);
            option(ui, "Numbers", "", &mut settings.numbers);
        });
        part(ui, "Windows");
        card(ui, |ui| {
            item(ui, "Gap between them", "", |ui| {
                ui.add(Slider::new(&mut settings.space, 0..=64).suffix(" px"));
            });
            let about = "No small gaps between round corners";
            let name = "Square corners in zones";
            option(ui, name, about, &mut settings.square);
            let about = "Only the ones that cannot be removed";
            option(ui, "Black title bars", about, &mut settings.black_bars);
            // Windows keeps this one, and it can change there too
            let was = snapbar::has_shadows();
            let mut shadows = was;
            let about = "This is Windows' own setting for all apps, so it also stays when you quit";
            option(ui, "Window shadows", about, &mut shadows);
            if shadows != was {
                snapbar::set_shadows(shadows);
            }
            let about = "The thin line around browsers and other apps with their own title bar";
            item(ui, "Outline", about, |ui| {
                let name = |black| if black { "Black" } else { "Native" };
                ComboBox::from_id_salt("outline")
                    .width(130.0)
                    .selected_text(name(settings.black_outline))
                    .show_ui(ui, |ui| {
                        for black in [false, true] {
                            let now = &mut settings.black_outline;
                            ui.selectable_value(now, black, name(black));
                        }
                    });
            });
        });
        part(ui, "Taskbar");
        card(ui, |ui| {
            // Windows keeps this one, and it can change there too
            let was = snapbar::taskbar_hides();
            let mut hides = was;
            let about = "This is Windows' own setting, so it also stays when you quit the app";
            let name = "Automatically hide the taskbar";
            option(ui, name, about, &mut hides);
            if hides != was {
                snapbar::hide_taskbar(hides);
            }
            let about = if settings.hide_taskbar && !hides {
                "Its space stays empty until automatic hiding is on too"
            } else {
                "Press the Windows key to see it. The line at the edge of the screen goes too."
            };
            let name = "Only show the taskbar with the Start menu";
            option(ui, name, about, &mut settings.hide_taskbar);
        });
    }

    /// The panel with layouts at the top of the screen.
    fn panel_switch(&mut self, ui: &mut Ui, settings: &mut Settings) {
        let mut on = settings.panel;
        let about = if on && snapbar::is_on() {
            "Windows' own snap bar is on too, and shows in the same place."
        } else {
            "Drag a window to the top of the screen to pick any zone"
        };
        let mut help = false;
        item(ui, "Layout panel", about, |ui| {
            switch(ui, &mut on);
            if settings.panel && snapbar::is_on() {
                help = ui.button("Fix").clicked();
            }
        });
        self.snap_bar |= help;
        if on && !settings.panel && snapbar::is_on() {
            // the note has the button that turns it on
            self.snap_bar = true;
        } else {
            settings.panel = on;
        }
    }

    fn snap_bar_note(&mut self, ui: &Ui, settings: &mut Settings) {
        if !self.snap_bar {
            return;
        }
        let frame = Frame::popup(ui.style()).inner_margin(22);
        let modal = Modal::new(Id::new("snap bar")).frame(frame);
        let shown = modal.show(ui.ctx(), |ui| {
            ui.set_width(460.0);
            let title = "Turn off the snap bar of Windows";
            ui.label(RichText::new(title).strong().size(20.0));
            ui.add_space(4.0);
            ui.label(
                "Windows shows its own snap bar in the same place when you drag a window to the \
                 top of the screen. The layout panel only works well when that bar is off.",
            );
            ui.add_space(4.0);
            for step in [
                "1.  Open the Windows settings with the button below.",
                "2.  Open the list under \"Snap windows\".",
                "3.  Clear \"Show snap layouts when I drag a window to the top of my screen\".",
            ] {
                ui.label(step);
            }
            ui.add_space(4.0);
            let is_on = snapbar::is_on();
            let now = if is_on {
                "The snap bar of Windows is on."
            } else {
                "The snap bar of Windows is off, so the layout panel is ready to use."
            };
            ui.label(RichText::new(now).color(DIM));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if is_on && ui.add(primary("Open Windows settings")).clicked() {
                    snapbar::open_settings();
                }
                if settings.panel {
                    return ui.button("Close").clicked();
                }
                let turn_on = if is_on {
                    ui.button("Turn on anyway")
                } else {
                    ui.add(primary("Turn on the layout panel"))
                };
                settings.panel = turn_on.clicked();
                turn_on.clicked() || ui.button("Cancel").clicked()
            })
            .inner
        });
        if shown.inner || shown.should_close() {
            self.snap_bar = false;
        }
    }

    fn general(&mut self, ui: &mut Ui, settings: &mut Settings) {
        let mut on = self.startup;
        card(ui, |ui| {
            let about = "It waits next to the clock";
            option(ui, "Start with Windows", about, &mut on);
            item(ui, "Introduction", "The first steps", |ui| {
                self.welcome |= ui.button("Show again").clicked();
            });
        });
        if on != self.startup {
            startup::set(on);
            self.startup = startup::is_on();
        }
        part(ui, "Updates");
        card(ui, |ui| self.updates(ui, settings));
        ui.add_space(8.0);
        card(ui, |ui| {
            let about = "Run as administrator, settings folder, reset";
            fold(ui, &mut self.more[1], "Advanced", about);
            if self.more[1] {
                self.rare(ui, settings);
            }
        });
    }

    fn updates(&mut self, ui: &mut Ui, settings: &mut Settings) {
        let about = "Once a day, on GitHub. Nothing about you or your apps is sent.";
        option(ui, "Check for updates", about, &mut settings.check);
        let Some(main) = main_window() else {
            return;
        };
        let now = update::Now::ask(main);
        let version = now.version;
        let (about, button) = match now.stage {
            Stage::Off if settings.check => (String::new(), Some("Check now")),
            Stage::Off => (String::new(), None),
            Stage::Looking => ("Looking for a new version…".into(), None),
            Stage::Latest => ("This is the newest version".into(), Some("Check now")),
            Stage::Found => (format!("{version} is available"), Some("See what is new")),
            Stage::Skipped => (
                format!("{version} is available, but you skipped it"),
                Some("See what is new"),
            ),
            Stage::Offline => ("GitHub could not be reached".into(), Some("Try again")),
        };
        let own = concat!("BorderlessWM ", env!("CARGO_PKG_VERSION"));
        let mut clicked = false;
        item(ui, own, &about, |ui| {
            clicked = button.is_some_and(|button| ui.button(button).clicked());
        });
        if clicked && matches!(now.stage, Stage::Found | Stage::Skipped) {
            self.open_news(Some(Page::Settings));
        } else if clicked {
            tell(update::ASK, update::LOOK, 0);
        }
        if clicked || now.stage == Stage::Looking {
            // nothing tells when it is done
            ui.ctx().request_repaint_after_secs(0.5);
        }
    }

    fn rare(&mut self, ui: &mut Ui, settings: &mut Settings) {
        self.administrator(ui, settings);
        let folder = store::file("").display().to_string();
        item(ui, "Settings folder", &folder, |ui| {
            if ui.button("Open").clicked() {
                // explorer reads its own kind of quotes
                let folder = format!("\"{}\"", folder.trim_end_matches('\\'));
                let _ = Command::new("explorer").raw_arg(folder).spawn();
            }
        });
        let about = "Keeps your layouts, profiles and setups";
        item(ui, "Reset settings", about, |ui| {
            if ui.button("Reset").clicked() {
                *settings = Settings {
                    layouts: settings.layouts.clone(),
                    names: settings.names.clone(),
                    profiles: settings.profiles.clone(),
                    setups: settings.setups.clone(),
                    bordered: settings.bordered.clone(),
                    never: settings.never.clone(),
                    monitors: settings.monitors.clone(),
                    desktop: settings.desktop.clone(),
                    has_desktops: settings.has_desktops,
                    tall: settings.tall.clone(),
                    ..Settings::default()
                };
            }
        });
    }

    fn several_monitors(&self, ui: &mut Ui, settings: &mut Settings) {
        card(ui, |ui| {
            let name = "Each virtual desktop has its own layout";
            option(ui, name, "", &mut settings.per_desktop);
        });
        if self.screens.len() < 2 {
            return;
        }
        part(ui, "With more than one monitor");
        card(ui, |ui| self.across_monitors(ui, settings));
    }

    fn across_monitors(&self, ui: &mut Ui, settings: &mut Settings) {
        let name = "Win + arrows go on to the next monitor";
        option(ui, name, "", &mut settings.across);
        let name = "Show zones on all monitors while dragging";
        option(ui, name, "", &mut settings.all_monitors);
        let about = if window::can_span(&self.screens) {
            ""
        } else {
            "They need the same scaling in Windows"
        };
        let name = "One layout across all monitors";
        option(ui, name, about, &mut settings.span);
        let name = "Open windows on the monitor with the mouse";
        option(ui, name, "", &mut settings.open_here);
        let about = "Hold Alt + X and press left or right";
        let name = "Rotate windows between monitors";
        option(ui, name, about, &mut settings.rotate);
        for (name, tall) in [
            ("First layout on a horizontal monitor", false),
            ("First layout on a vertical monitor", true),
        ] {
            let now = if tall {
                settings.start_tall
            } else {
                settings.start
            };
            let mut chosen = now;
            item(ui, name, "", |ui| {
                ComboBox::from_id_salt(name)
                    .width(170.0)
                    .selected_text(settings.layout_name(now))
                    .show_ui(ui, |ui| {
                        for number in settings.layout_order() {
                            let name = settings.layout_name(number);
                            ui.selectable_value(&mut chosen, number, name);
                        }
                    });
            });
            if tall {
                settings.start_tall = chosen;
            } else {
                settings.start = chosen;
            }
        }
    }

    fn administrator(&mut self, ui: &mut Ui, settings: &mut Settings) {
        let about = match (settings.administrator, self.is_administrator) {
            (true, false) => "Not yet. It needs to start again, and Windows asks you first.",
            (false, true) => "It is still on until you quit the app and start it again.",
            _ => "Also changes apps that run as administrator. Windows asks each time.",
        };
        let mut restart = false;
        item(ui, "Run as administrator", about, |ui| {
            switch(ui, &mut settings.administrator);
            if settings.administrator && !self.is_administrator {
                restart = ui.button("Restart now").clicked();
            }
        });
        if restart {
            // the new one closes this one
            store::save(settings);
            let owner = self.own.map(Window::hwnd);
            if admin::start(owner, "--replace settings") {
                // it cannot talk to an app that runs as administrator
                std::process::exit(0);
            }
        }
    }

    fn shortcuts(&mut self, ui: &mut Ui, settings: &mut Settings) {
        self.listen(ui, settings);
        part(ui, "Active window");
        card(ui, |ui| {
            for (action, about) in ACTIVE_WINDOW {
                self.shortcut(ui, settings, action, about);
            }
            self.series(ui, settings, Series::Swap);
            self.series(ui, settings, Series::Stretch);
            self.series(ui, settings, Series::Switch);
        });
        part(ui, "Global");
        card(ui, |ui| {
            for (action, about) in GLOBAL {
                self.shortcut(ui, settings, action, about);
            }
            self.series(ui, settings, Series::Layout);
        });
        part(ui, "Open an app");
        card(ui, |ui| {
            let numbers: Vec<usize> = settings.openers().map(|(number, _)| number).collect();
            if numbers.is_empty() {
                let about = "An app gets its shortcut on the Profiles page";
                item(ui, "No shortcuts for apps yet", about, |_| {});
            }
            for number in numbers {
                let mut profile = settings.profiles[number].clone();
                let name = match profile.title.as_str() {
                    "" => short(&profile.app).to_owned(),
                    title => format!("{}: {title}", short(&profile.app)),
                };
                if ui.min_rect().height() > 0.0 {
                    rule(ui);
                }
                self.app_keys(ui, settings, Some(number), &mut profile, &name);
                settings.profiles[number] = profile;
            }
        });
        if !settings.setups.is_empty() {
            part(ui, "Start a setup");
            card(ui, |ui| {
                for number in 0..settings.setups.len() {
                    if number > 0 {
                        rule(ui);
                    }
                    self.setup_keys(ui, settings, number, None);
                }
            });
        }
        let standard = standard_shortcuts();
        let series = Series::ALL.map(|series| Some(series.standard()));
        let is_standard = settings.shortcuts == standard && settings.series == series;
        if !is_standard && ui.button("Reset shortcuts").clicked() {
            settings.shortcuts = standard;
            settings.series = series;
        }
        ui.add_space(8.0);
        card(ui, |ui| {
            let about = "For zones and layouts, with the keyboard and with the mouse";
            fold(ui, &mut self.more[2], "All other shortcuts", about);
            if self.more[2] {
                other_shortcuts(ui, settings);
            }
        });
    }

    /// One with all arrow keys or numbers.
    fn series(&mut self, ui: &mut Ui, settings: &mut Settings, series: Series) {
        rule(ui);
        let about = match series {
            Series::Layout => "Of the monitor with the mouse",
            Series::Switch => "The one in the direction of the arrow. Nothing moves",
            _ if !settings.snapping => "Only works while snapping is on",
            Series::Swap => "It trades places with the window in that zone",
            Series::Stretch => "The window grows in the direction of the arrow",
        };
        let now = settings.held(series);
        let now = now.map(|held| format!("{} + {}", held.name(), series.end()));
        if self.recorder(ui, Target::Series(series), (series.title(), about), now) {
            settings.series[series as usize] = None;
        }
    }

    /// The keys that were pressed for the shortcut that waits for them.
    fn pressed(&mut self, ui: &Ui) -> Option<Keys> {
        let keys = record::found();
        if self.waits(ui, keys.is_none()) {
            return None;
        }
        let keys = keys?;
        if keys.key == u32::from(b'\x1B') {
            self.stop_recording();
            return None;
        }
        Some(keys)
    }

    /// The same, if they can be used for anything but all arrow keys or numbers.
    fn heard(&mut self, ui: &Ui) -> Option<Keys> {
        let keys = self.pressed(ui)?;
        if keys.is_usable() {
            return Some(keys);
        } else {
            let note = "Use Win, Ctrl or Alt with a letter, number or F key.";
            self.recording.note = Some(note.into());
        }
        None
    }

    /// If nothing was pressed yet. It also ends when the user does something else.
    fn waits(&mut self, ui: &Ui, nothing: bool) -> bool {
        // the keys come from another thread
        ui.ctx().request_repaint_after_secs(0.03);
        let is_over = ui.input(|input| !input.focused || input.key_pressed(Key::Escape));
        if nothing && is_over {
            self.stop_recording();
        }
        nothing
    }

    fn listen(&mut self, ui: &Ui, settings: &mut Settings) {
        match self.recording.target {
            Some(Target::Action(action)) => {
                let Some(keys) = self.heard(ui) else {
                    return;
                };
                if let Some(taken) = shortcut::opens(settings, keys, None) {
                    self.recording.note = Some(taken);
                } else {
                    settings.set_keys(action, Some(keys));
                    self.stop_recording();
                }
            }
            Some(Target::Series(series)) => {
                let Some(keys) = self.pressed(ui) else {
                    return;
                };
                let note = if series.has(keys.key) {
                    shortcut::series_problem(settings, series, keys.held())
                } else {
                    Some(series_hint(series).into())
                };
                if note.is_some() {
                    self.recording.note = note;
                } else {
                    settings.series[series as usize] = Some(keys.held());
                    self.stop_recording();
                }
            }
            Some(target @ (Target::Drag | Target::Size)) => {
                let grab = record::found_grab();
                if self.waits(ui, grab.is_none()) {
                    return;
                }
                let (to, other, taken) = if target == Target::Drag {
                    (
                        &mut settings.drag,
                        settings.size,
                        "This one is for resizing.",
                    )
                } else {
                    (
                        &mut settings.size,
                        settings.drag,
                        "This one is for dragging.",
                    )
                };
                let note = grab.and_then(Grab::problem);
                let note = note.or((other == grab).then_some(taken));
                if let Some(note) = note {
                    self.recording.note = Some(note.into());
                } else {
                    *to = grab;
                    self.stop_recording();
                }
            }
            Some(Target::App(_)) | None => {}
        }
    }

    /// A shortcut and the button that changes it.
    fn shortcut(&mut self, ui: &mut Ui, settings: &mut Settings, action: Action, about: &str) {
        let now = settings.keys(action);
        let text = now.map(|keys: Keys| keys.name().replace('+', " + "));
        let target = Target::Action(action);
        if ui.min_rect().height() > 0.0 {
            rule(ui);
        }
        if self.recorder(ui, target, (action.title(), about), text) {
            settings.set_keys(action, None);
        }
    }

    /// The same for one with a mouse button.
    fn grab(&mut self, ui: &mut Ui, settings: &mut Settings, target: Target, texts: (&str, &str)) {
        let (to, standard) = if target == Target::Drag {
            // the usual one can be in use for resizing
            let standard = Some(Grab::standard()).filter(|grab| settings.size != Some(*grab));
            (&mut settings.drag, standard)
        } else {
            let standard = Grab::standard_size(settings.drag);
            (&mut settings.size, Some(standard))
        };
        if to.is_none()
            && self.recording.target != Some(target)
            && let Some(standard) = standard
        {
            item(ui, texts.0, texts.1, |ui| {
                let button = Button::new("Turn on").min_size(vec2(150.0, 32.0));
                let about = format!("With {}, which you can change", standard.name());
                if ui.add(button).on_hover_text(about).clicked() {
                    *to = Some(standard);
                    self.stop_recording();
                }
            });
        } else {
            if ui.min_rect().height() > 0.0 {
                rule(ui);
            }
            if self.recorder(ui, target, texts, to.map(Grab::name)) {
                *to = None;
            }
        }
    }

    /// The shortcut that opens the app of a profile. The profile has this number, or is a new one.
    pub fn app_keys(
        &mut self,
        ui: &mut Ui,
        settings: &Settings,
        number: Option<usize>,
        profile: &mut Profile,
        name: &str,
    ) {
        let id = Id::new((&profile.app, &profile.title, number));
        let own = number.map(Owner::Profile);
        let about = "Or brings it to the front if it is open";
        self.own_keys(ui, settings, (id, own), &mut profile.keys, (name, about));
    }

    /// The shortcut of a profile or a setup. The second text shows while there is none.
    pub fn own_keys(
        &mut self,
        ui: &mut Ui,
        settings: &Settings,
        (id, own): (Id, Option<Owner>),
        now: &mut Option<Keys>,
        (name, about): (&str, &str),
    ) {
        let target = Target::App(id);
        if self.recording.target == Some(target)
            && let Some(keys) = self.heard(ui)
        {
            let taken = shortcut::used(settings, keys, own);
            if shortcut::is_reserved(keys) {
                self.recording.note = Some("Windows keeps this one for itself.".into());
            } else if taken.is_some() {
                self.recording.note = taken;
            } else {
                *now = Some(keys);
                self.stop_recording();
            }
        }
        let about = now.map_or_else(|| Some(about.into()), shortcut::warning);
        let text = now.map(|keys| keys.name().replace('+', " + "));
        let texts = (name, about.as_deref().unwrap_or_default());
        if self.recorder(ui, target, texts, text) {
            *now = None;
        }
    }

    /// One line with the button that waits for a shortcut. True if the shortcut is to be removed.
    fn recorder(
        &mut self,
        ui: &mut Ui,
        target: Target,
        (name, about): (&str, &str),
        now: Option<String>,
    ) -> bool {
        let with_mouse = matches!(target, Target::Drag | Target::Size);
        let recording = self.recording.target == Some(target);
        self.recording.shown |= recording;
        let hint = match target {
            Target::Drag | Target::Size => Some("Hold the keys, then press a mouse button."),
            Target::Series(series) => Some(series_hint(series)),
            _ => None,
        };
        let note = self.recording.note.clone();
        let note = note.or(hint.map(str::to_owned)).filter(|_| recording);
        let mut removes = false;
        line(ui, name, note.as_deref().unwrap_or(about), |ui| {
            let text = match &now {
                _ if recording && with_mouse => "Press a mouse button…",
                _ if recording => "Press the keys…",
                Some(now) => now,
                None => "None",
            };
            let button = Button::new(text)
                .selected(recording)
                .min_size(vec2(150.0, 32.0));
            if ui.add(button).clicked() {
                self.stop_recording();
                if !recording {
                    self.recording.target = Some(target);
                    self.recording.shown = true;
                    record::start(with_mouse);
                    if let Some(own) = self.own.filter(|_| with_mouse) {
                        tell(RECORDS, own.0 as usize, 0);
                    }
                }
            }
            // a shortcut that is not there cannot be removed
            if now.is_some() && bare_icon(ui, icons::CLOSE, "Remove this shortcut").clicked() {
                self.stop_recording();
                removes = true;
            }
        });
        removes
    }

    /// Else the keys would go nowhere after the button is gone.
    pub fn check_recording(&mut self) {
        if self.recording.target.is_some() && !self.recording.shown {
            self.stop_recording();
        }
        self.recording.shown = false;
    }

    pub fn stop_recording(&mut self) {
        if self.recording.target.is_some() {
            tell(RECORDS, 0, 0);
        }
        self.recording = Recording::default();
        record::stop();
    }

    fn mouse(&mut self, ui: &mut Ui, settings: &mut Settings) {
        self.listen(ui, settings);
        part(ui, "Move and resize");
        card(ui, |ui| {
            let texts = (
                "Drag from anywhere in a window",
                "Moves it, and drops it in a zone",
            );
            self.grab(ui, settings, Target::Drag, texts);
            let texts = (
                "Resize from anywhere in a window",
                "By its nearest side or corner",
            );
            self.grab(ui, settings, Target::Size, texts);
            let name = "Only show an outline while resizing";
            let about = "With the shortcut above, and at the edge between two windows. Not when \
                         you drag a window's own edge.";
            option(ui, name, about, &mut settings.outline);
        });
        let roles = Roles::of(settings.drag);
        part(ui, "While you drag a window");
        card(ui, |ui| {
            let about = "Some apps flicker with this";
            option(ui, "See-through window", about, &mut settings.see_through);
            let name = "Show zones with every drag";
            let about = if roles.zones.is_empty() {
                "Also when you drag a title bar".into()
            } else {
                let keys = roles.zones.name();
                format!("Also when you drag a title bar. {keys} hides them then.")
            };
            option_if(
                ui,
                settings.snapping,
                name,
                &about,
                &mut settings.every_drag,
            );
        });
        if settings.snapping {
            let more = roles.more.map(|key| (key, "takes more than one zone"));
            let free = roles.free.filter(|_| settings.drag.is_some());
            let free = free.map(|key| (key, "drops it without a zone"));
            let mut keys = String::new();
            for (key, does) in more.into_iter().chain(free) {
                keys += &format!("{} {does}, ", key.name());
            }
            let text = format!("Hold a key as well: {keys}and a number changes the layout.");
            ui.label(RichText::new(text).color(DIM).size(13.0));
        }
    }
}

/// What the keys do during a drag, which depends on the ones that are held for it.
fn dragging(settings: &Settings) -> Vec<(&'static str, String)> {
    let roles = Roles::of(settings.drag);
    let mut all = Vec::new();
    if !roles.zones.is_empty() {
        let name = if settings.every_drag {
            "Hide the zones"
        } else {
            "Show the zones"
        };
        let keys = roles.zones.name();
        all.push((name, format!("{keys}, when you drag a title bar")));
    }
    let more = roles.more.map(Modifier::name);
    all.extend(more.map(|key| ("Take more than one zone", key.into())));
    let free = roles.free.filter(|_| settings.drag.is_some());
    all.extend(free.map(|key| ("Drop without a zone", key.name().into())));
    all.push(("Change the layout", "A number".into()));
    all
}

fn overlapping(ui: &mut Ui, settings: &mut Settings) {
    let about = "The zone that a window goes to in a canvas layout";
    item(ui, "When zones overlap", about, |ui| {
        let name = |overlap| match overlap {
            Overlap::Smallest => "Smallest",
            Overlap::Largest => "Largest",
            Overlap::Split => "Split the common part",
            Overlap::Nearest => "Nearest middle",
        };
        ComboBox::from_id_salt("overlap")
            .width(180.0)
            .selected_text(name(settings.overlap))
            .show_ui(ui, |ui| {
                for overlap in [
                    Overlap::Smallest,
                    Overlap::Largest,
                    Overlap::Split,
                    Overlap::Nearest,
                ] {
                    ui.selectable_value(&mut settings.overlap, overlap, name(overlap));
                }
            });
    });
}

fn other_shortcuts(ui: &mut Ui, settings: &Settings) {
    let owned = |all: &[(&'static str, &str)]| -> Vec<(&'static str, String)> {
        all.iter()
            .map(|(name, keys)| (*name, (*keys).to_owned()))
            .collect()
    };
    let mut keyboard = owned(&KEYBOARD);
    if settings.rotate {
        let keys = "Alt + X, then left or right".into();
        keyboard.push(("Rotate windows between monitors", keys));
    }
    let grabs = [
        ("Drag any window to a zone", settings.drag),
        ("Resize any window", settings.size),
    ];
    let grabs = grabs.into_iter();
    let grabs = grabs.filter_map(|(name, grab)| Some((name, grab?.name())));
    let mouse = grabs.chain(owned(&MOUSE)).collect();
    for (name, shortcuts) in [
        ("With the keyboard", keyboard),
        ("With the mouse", mouse),
        ("While dragging a window", dragging(settings)),
    ] {
        rule(ui);
        ui.label(RichText::new(name).color(DIM).size(13.0));
        for (name, keys) in shortcuts {
            ui.horizontal(|ui| {
                ui.label(name);
                let right = Flow::right_to_left(Align::Center);
                ui.with_layout(right, |ui| ui.label(RichText::new(keys).color(DIM)));
            });
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Automatic,
    Light,
    Dark,
    Custom,
}

impl Mode {
    fn of(colors: &Colors) -> Self {
        match colors.light {
            _ if colors.is_custom() => Self::Custom,
            None => Self::Automatic,
            Some(true) => Self::Light,
            Some(false) => Self::Dark,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Automatic => "Automatic",
            Self::Light => "Light",
            Self::Dark => "Dark",
            Self::Custom => "Custom",
        }
    }
}

fn colors(ui: &mut Ui, colors: &mut Colors) {
    let now = Theme::new(theme::is_light(), *colors);
    let mode = Mode::of(colors);
    let mut picked = mode;
    let about = match mode {
        Mode::Automatic => "Light or dark, like Windows. Also for the tray menu and layout panel.",
        Mode::Light | Mode::Dark => "Also for the tray menu and layout panel",
        Mode::Custom => "The tray menu and layout panel are light or dark, like Windows",
    };
    item(ui, "Colours", about, |ui| {
        ComboBox::from_id_salt("colors")
            .width(130.0)
            .selected_text(mode.name())
            .show_ui(ui, |ui| {
                for mode in [Mode::Automatic, Mode::Light, Mode::Dark, Mode::Custom] {
                    ui.selectable_value(&mut picked, mode, mode.name());
                }
            });
    });
    if mode == Mode::Custom {
        ui.horizontal(|ui| {
            for (name, now, color) in [
                ("Zone", now.zone, &mut colors.zone),
                ("Chosen zone", now.chosen, &mut colors.chosen),
                ("Edge", now.edge, &mut colors.edge),
                ("Number", now.number, &mut colors.number),
            ] {
                let [_, red, green, blue] = now.to_be_bytes();
                let mut parts = [red, green, blue];
                if ui.color_edit_button_srgb(&mut parts).changed() {
                    *color = Some(u32::from_be_bytes([0, parts[0], parts[1], parts[2]]));
                }
                ui.label(RichText::new(name).color(DIM).size(12.0));
                ui.add_space(8.0);
            }
        });
    }
    if picked == mode {
        return;
    }
    let light = match picked {
        Mode::Light => Some(true),
        Mode::Dark => Some(false),
        Mode::Automatic | Mode::Custom => None,
    };
    *colors = Colors {
        light,
        ..Colors::default()
    };
    if picked == Mode::Custom {
        // from the ones that were there
        *colors = Colors {
            light,
            zone: Some(now.zone),
            chosen: Some(now.chosen),
            edge: Some(now.edge),
            number: Some(now.number),
        };
    }
}
