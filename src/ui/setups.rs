//! Setups on the page with profiles: a few windows with their places.

use eframe::egui::text::{CCursor, CCursorRange};
use eframe::egui::{
    Align, Align2, Button, Checkbox, ComboBox, FontId, Frame, Id, Layout as Flow, Margin, Modal,
    Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui, Vec2, vec2,
};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{SMTO_ABORTIFHUNG, SendMessageTimeoutW};

use super::apps::{Listed, paint_app, rule, short};
use super::profiles::Entry;
use super::{
    BACK, CARD, DIM, TEXT, View, ZONE, bare_icon, icons, line, main_window, paint_icon, primary,
    tell,
};
use crate::settings::{Place, Settings};
use crate::setups::{self, Open, Setup, Shown, Slot, Spot};
use crate::shortcut::{Owner, STORE_FRAME};
use crate::window::Window;
use crate::{START_SETUP, ZONES_OF, zones};

/// In the dialog that saves the open windows.
pub struct Saving {
    name: String,
    /// the windows that the user does not want in it
    without: Vec<Window>,
    /// it has just opened, so the name can be typed at once
    is_new: bool,
}

const LONGEST: usize = 40;

/// The zones that the window is in, which only the background part knows for sure.
fn zones_of(window: Window) -> Vec<usize> {
    let Some(main) = main_window() else {
        return Vec::new();
    };
    let mut zones = 0;
    let (window, none) = (WPARAM(window.0 as usize), LPARAM(0));
    let flags = SMTO_ABORTIFHUNG;
    unsafe { SendMessageTimeoutW(main, ZONES_OF, window, none, flags, 200, Some(&mut zones)) };
    (0..62).filter(|zone| zones >> zone & 1 == 1).collect()
}

fn spot_name(spot: &Spot) -> String {
    match spot {
        Spot::Zones(zones) => {
            let numbers: Vec<String> = zones.iter().map(|zone| (zone + 1).to_string()).collect();
            let word = if zones.len() > 1 { "Zones" } else { "Zone" };
            format!("{word} {}", setups::list(&numbers))
        }
        Spot::Screen => "Fullscreen".into(),
        Spot::At(at) => format!("{} × {}", at.width(), at.height()),
    }
}

/// Below the name of a setup in the list.
pub fn about(setup: &Setup) -> String {
    let mut apps: Vec<String> = setup.slots.iter().map(|s| s.app.to_lowercase()).collect();
    apps.sort();
    apps.dedup();
    let count = match apps.len() {
        1 => "1 app".to_owned(),
        count => format!("{count} apps"),
    };
    match setup.keys {
        Some(keys) => format!("{count} · {}", keys.name().replace('+', " + ")),
        None => count,
    }
}

fn others(minimises: bool) -> &'static str {
    if minimises { "Minimise" } else { "Send behind" }
}

impl View {
    /// How the window is now, for a setup.
    fn slot_of(&self, listed: &Listed) -> Option<Slot> {
        let window = listed.window();
        let profile = self.settings.profile_for(&listed.app, &listed.title);
        let is_frame = listed.app.eq_ignore_ascii_case(STORE_FRAME);
        let known = zones_of(window);
        let spot = match listed.place {
            Place::Screen => Spot::Screen,
            _ if !known.is_empty() => Spot::Zones(known),
            Place::Zone(zone) => Spot::Zones(vec![zone]),
            _ => Spot::At(listed.exact_place()?),
        };
        let monitor = if matches!(spot, Spot::Zones(_)) {
            window.monitor()
        } else {
            window.screen()
        };
        Some(Slot {
            app: listed.app.clone(),
            title: profile.map_or(String::new(), |profile| profile.title.clone()),
            start: window
                .starts_with()
                .filter(|_| is_frame)
                .unwrap_or_default(),
            monitor: monitor?.name,
            spot,
            borderless: listed.borderless,
        })
    }

    /// The layouts that show now.
    fn shown_now(&self) -> Vec<Shown> {
        let shown = |monitor: &crate::window::Monitor| {
            let number = self.settings.number(&monitor.name);
            let layout = self.settings.layouts[number].clone()?;
            let now = self.settings.layout(&monitor.name);
            Some(Shown {
                monitor: monitor.name.clone(),
                number,
                resized: now.filter(|now| **now != layout).cloned(),
                layout,
            })
        };
        self.monitors.iter().filter_map(shown).collect()
    }

    /// The open windows that a setup can have, the one that was used last first.
    fn can_save(&self) -> Vec<&Listed> {
        let all = Window::all();
        let mut windows: Vec<&Listed> = self
            .windows
            .iter()
            .filter(|listed| !listed.excluded && !listed.minimized)
            .collect();
        windows.sort_by_key(|listed| all.iter().position(|window| *window == listed.window()));
        windows
    }

    pub fn save_open(&mut self) {
        let has = |name: &String| self.settings.setups.iter().any(|setup| setup.name == *name);
        let mut names = (1..).map(|number| format!("Setup {number}"));
        self.saving = Some(Saving {
            name: names.find(|name| !has(name)).unwrap_or_default(),
            without: Vec::new(),
            is_new: true,
        });
    }

    pub fn save_dialog(&mut self, ui: &Ui) {
        let Some(mut saving) = self.saving.take() else {
            return;
        };
        let frame = Frame::popup(ui.style()).inner_margin(22);
        let modal = Modal::new(Id::new("new setup")).frame(frame);
        let (mut save, mut cancel) = (false, false);
        let listed: Vec<(Window, String, String, String)> = self
            .can_save()
            .iter()
            .map(|l| (l.window(), l.app.clone(), l.path.clone(), l.title.clone()))
            .collect();
        let is_in = |saving: &Saving, window: &Window| !saving.without.contains(window);
        let shown = modal.show(ui.ctx(), |ui| {
            ui.set_width(400.0);
            ui.label(RichText::new("New setup").strong().size(20.0));
            let about =
                "Saves the open windows and their places. One shortcut then brings them all back.";
            ui.label(RichText::new(about).color(DIM));
            ui.add_space(4.0);
            ui.label("Name");
            let length = saving.name.chars().count();
            let mut edit = TextEdit::singleline(&mut saving.name)
                .margin(Margin::symmetric(10, 7))
                .desired_width(f32::INFINITY)
                .char_limit(LONGEST)
                .show(ui);
            if std::mem::take(&mut saving.is_new) {
                let all = CCursorRange::two(CCursor::new(0), CCursor::new(length));
                edit.state.cursor.set_char_range(Some(all));
                edit.state.store(ui.ctx(), edit.response.id);
                edit.response.request_focus();
            }
            ui.add_space(4.0);
            if listed.is_empty() {
                let about =
                    "No windows are open. Minimised and excluded ones cannot be in a setup.";
                ui.label(RichText::new(about).color(DIM));
            }
            ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                for (window, app, path, title) in &listed {
                    ui.horizontal(|ui| {
                        let mut on = is_in(&saving, window);
                        if ui.add(Checkbox::without_text(&mut on)).changed() {
                            saving.without.retain(|other| other != window);
                            if !on {
                                saving.without.push(*window);
                            }
                        }
                        let icon = self.icons.get(ui, path);
                        let (place, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
                        paint_app(ui, place, icon.as_ref());
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.label(short(app));
                            let title = RichText::new(title).color(DIM).size(12.0);
                            ui.add(eframe::egui::Label::new(title).truncate());
                        });
                    });
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let has_any = listed.iter().any(|listed| is_in(&saving, &listed.0));
                let is_named = !saving.name.trim().is_empty();
                let button = ui.add_enabled(has_any && is_named, primary("Save"));
                save = button.clicked();
                cancel = ui.button("Cancel").clicked();
            });
        });
        if save {
            let windows = self.can_save().into_iter();
            let windows = windows.filter(|listed| is_in(&saving, &listed.window()));
            let slots = windows.filter_map(|listed| self.slot_of(listed)).collect();
            let setup = Setup {
                name: saving.name.trim().to_owned(),
                shown: self.shown_now(),
                slots,
                ..Setup::default()
            };
            self.settings.setups.push(setup);
            self.entry = Some(Entry::Setup(self.settings.setups.len() - 1));
            self.save();
        } else if !cancel && !shown.should_close() {
            self.saving = Some(saving);
        }
    }

    /// The shortcut of a setup, here and in the settings. None for the name is that of the setup.
    pub fn setup_keys(
        &mut self,
        ui: &mut Ui,
        settings: &mut Settings,
        number: usize,
        name: Option<&str>,
    ) {
        let mut keys = settings.setups[number].keys;
        let own = settings.setups[number].name.clone();
        let who = (Id::new(("setup", number)), Some(Owner::Setup(number)));
        let texts = (
            name.unwrap_or(&own),
            "Press it again to put everything back in place",
        );
        self.own_keys(ui, settings, who, &mut keys, texts);
        settings.setups[number].keys = keys;
    }

    pub fn setup_panel(&mut self, ui: &mut Ui, number: usize) {
        let mut setup = self.settings.setups[number].clone();
        let (mut start, mut remove, mut again) = (false, false, false);
        let mut added = None;
        ui.horizontal(|ui| {
            let (place, _) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
            paint_icon(ui, place, icons::ZONES, 24.0, TEXT);
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.set_max_width(ui.available_width() - 130.0);
                let name = RichText::new(&setup.name).strong().size(18.0);
                ui.add(eframe::egui::Label::new(name).truncate());
                ui.label(
                    RichText::new("When you start it, do this")
                        .color(DIM)
                        .size(12.0),
                );
            });
            ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
                ui.menu_button(icons::text(icons::MORE, 20.0), |ui| {
                    remove = ui.button("Remove this setup").clicked();
                });
                start = ui.add(primary("Start")).clicked();
            });
        });
        ui.add_space(4.0);
        self.setup_pictures(ui, &setup);
        self.setup_rows(ui, &mut setup);
        let more: Vec<(String, Slot)> = self
            .can_add(&setup)
            .into_iter()
            .filter_map(|listed| Some((listed.title.clone(), self.slot_of(listed)?)))
            .collect();
        ui.add_enabled_ui(!more.is_empty(), |ui| {
            let menu = ui.menu_button("Add an open window", |ui| {
                for (title, slot) in more {
                    let text = format!("{}: {}", short(&slot.app), super::shorter(&title, 40));
                    if ui.button(text).clicked() {
                        added = Some(slot);
                    }
                }
            });
            let about = "All open windows are in it. Minimised and excluded ones cannot be added.";
            menu.response.on_disabled_hover_text(about);
        });
        rule(ui);
        let mut settings = self.settings.clone();
        self.setup_keys(ui, &mut settings, number, Some("Shortcut to start it"));
        setup.keys = settings.setups[number].keys;
        let about = if setup.minimises {
            "Only the setup stays on the screen"
        } else {
            "They stay open, behind the setup"
        };
        line(ui, "Other windows", about, |ui| {
            ComboBox::from_id_salt("others")
                .width(170.0)
                .selected_text(others(setup.minimises))
                .show_ui(ui, |ui| {
                    for on in [false, true] {
                        ui.selectable_value(&mut setup.minimises, on, others(on));
                    }
                });
        });
        line(
            ui,
            "Places",
            "Replaces them with where the windows are now",
            |ui| {
                again = ui.button("Save again").clicked();
            },
        );
        line(ui, "Name", "", |ui| {
            let edit = TextEdit::singleline(&mut setup.name)
                .margin(Margin::symmetric(10, 7))
                .char_limit(LONGEST)
                .desired_width(180.0);
            ui.add(edit);
        });
        setup.slots.extend(added);
        if again {
            self.save_again(&mut setup);
        }
        if remove {
            self.settings.setups.remove(number);
            self.entry = None;
            self.unsaved = true;
            return;
        }
        if self.settings.setups[number] != setup {
            self.settings.setups[number] = setup;
            self.unsaved = true;
        }
        if start {
            self.save();
            tell(START_SETUP, number, 0);
            self.list_soon();
        }
    }

    /// The window that each part of the setup would have now.
    fn windows_of(&self, setup: &Setup) -> (Vec<&Listed>, Vec<Option<usize>>) {
        let windows = self.can_save();
        let open = windows.iter().map(|listed| {
            let slot = self.slot_of(listed);
            let same = |own: &Slot| {
                slot.as_ref()
                    .is_some_and(|slot| slot.spot == own.spot && slot.monitor == own.monitor)
            };
            let there = setup.slots.iter().enumerate();
            Open {
                app: listed.app.clone(),
                title: listed.title.clone(),
                start: listed.window().starts_with().unwrap_or_default(),
                there: there
                    .filter(|(_, slot)| same(slot))
                    .map(|(at, _)| at)
                    .collect(),
            }
        });
        let open: Vec<Open> = open.collect();
        let chosen = setups::assign(&setup.slots, &open);
        (windows, chosen)
    }

    fn can_add(&self, setup: &Setup) -> Vec<&Listed> {
        let (windows, chosen) = self.windows_of(setup);
        let is_free = |at: &usize| !chosen.contains(&Some(*at));
        (0..windows.len())
            .filter(is_free)
            .map(|at| windows[at])
            .collect()
    }

    fn save_again(&self, setup: &mut Setup) {
        let (windows, chosen) = self.windows_of(setup);
        for (at, window) in chosen.into_iter().enumerate() {
            if let Some(now) = window.and_then(|window| self.slot_of(windows[window])) {
                let slot = &mut setup.slots[at];
                (slot.spot, slot.monitor) = (now.spot, now.monitor);
                slot.borderless = now.borderless;
            }
        }
        setup.shown = self.shown_now();
    }

    /// The zones of each monitor that the setup uses, with the names of the apps in them.
    fn setup_pictures(&self, ui: &mut Ui, setup: &Setup) {
        let uses = |name: &str| {
            let mut slots = setup.slots.iter();
            slots.any(|s| matches!(s.spot, Spot::Zones(_)) && s.monitor.eq_ignore_ascii_case(name))
        };
        let used = self.monitors.iter().filter(|monitor| uses(&monitor.name));
        for monitor in used {
            let Some(layout) = setup
                .shown_on(&monitor.name)
                .and_then(|s| s.now(&self.settings))
            else {
                continue;
            };
            let (wide, high) = (monitor.area.width().max(1), monitor.area.height().max(1));
            let width = ui.available_width();
            let scale = ((width - 28.0) / wide as f32).min(150.0 / high as f32);
            let picture = vec2(wide as f32, high as f32) * scale;
            let size = vec2(width, picture.y + 28.0);
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            ui.painter().rect_filled(rect, 6.0, BACK);
            let picture = Rect::from_center_size(rect.center(), picture);
            let area = zones::Rect::new(0, 0, wide, high);
            let places = layout.zones(area, (6.0 / scale) as i32);
            for at in zones::back_to_front(&places) {
                let zone = places[at];
                let corner = |x: i32, y: i32| picture.min + vec2(x as f32, y as f32) * scale;
                let zone = Rect::from_two_pos(
                    corner(zone.left, zone.top),
                    corner(zone.right, zone.bottom),
                );
                let edge = Stroke::new(1.0, CARD);
                ui.painter().rect(zone, 4.0, ZONE, edge, StrokeKind::Inside);
                let names = setup.slots.iter().filter(|slot| {
                    slot.monitor.eq_ignore_ascii_case(&monitor.name)
                        && matches!(&slot.spot, Spot::Zones(zones) if zones.contains(&at))
                });
                let names: Vec<String> = names.map(|slot| short(&slot.app).to_owned()).collect();
                let painter = ui.painter().with_clip_rect(zone);
                let text = |down: f32, text: String, size: f32, color| {
                    let font = FontId::proportional(size);
                    let at = zone.center() + vec2(0.0, down);
                    painter.text(at, Align2::CENTER_CENTER, text, font, color);
                };
                let down = if names.is_empty() { 0.0 } else { 9.0 };
                text(-down, (at + 1).to_string(), 16.0, TEXT);
                text(down, names.join(", "), 12.0, TEXT);
            }
            ui.add_space(2.0);
        }
    }

    /// One line for each window.
    fn setup_rows(&mut self, ui: &mut Ui, setup: &mut Setup) {
        let (mut gone, mut first) = (None, None);
        let before = setup.clone();
        for (at, slot) in setup.slots.iter_mut().enumerate() {
            let icon = self.icon_of(ui, &slot.app);
            let is_lost = before.is_lost(&self.settings, slot);
            let about = if self.settings.is_never(&slot.app) {
                "Excluded, so the setup leaves it alone"
            } else if is_lost {
                "Its zone is no longer there. Choose another one"
            } else if slot.borderless {
                "Borderless"
            } else {
                "Has a border"
            };
            ui.push_id(("slot", at), |ui| {
                ui.horizontal(|ui| {
                    ui.set_min_height(38.0);
                    let (place, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
                    paint_app(ui, place, icon.as_ref());
                    let name = match slot.title.as_str() {
                        "" => short(&slot.app).to_owned(),
                        title => format!("{}: {title}", short(&slot.app)),
                    };
                    super::name_and_about(ui, &name, about);
                    ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
                        if bare_icon(ui, icons::CLOSE, "Remove it from the setup").clicked() {
                            gone = Some(at);
                        }
                        self.spot_choice(ui, &before, slot);
                        let hint = "Make this the active window when the setup starts";
                        if at > 0 && bare_icon(ui, icons::UP, hint).clicked() {
                            first = Some(at);
                        }
                    });
                });
            });
        }
        if let Some(at) = first {
            let slot = setup.slots.remove(at);
            setup.slots.insert(0, slot);
        }
        if let Some(at) = gone {
            setup.slots.remove(at);
        }
    }

    fn spot_choice(&self, ui: &mut Ui, setup: &Setup, slot: &mut Slot) {
        // the monitor of a window over the whole screen has no zones if there is one layout for all
        let has_zones = |name: &str| setup.zone_count(&self.settings, name) > 0;
        let monitor = if has_zones(&slot.monitor) {
            slot.monitor.clone()
        } else {
            let first = self.monitors.first();
            first.map_or(String::new(), |monitor| monitor.name.clone())
        };
        let count = setup.zone_count(&self.settings, &monitor);
        let now = slot.spot.clone();
        let mut spots: Vec<Spot> = (0..count).map(|zone| Spot::Zones(vec![zone])).collect();
        spots.push(Spot::Screen);
        if !spots.contains(&now) && !setup.is_lost(&self.settings, slot) {
            spots.push(now.clone());
        }
        let mut chosen = now.clone();
        ComboBox::from_id_salt("spot")
            .width(130.0)
            .selected_text(spot_name(&now))
            .show_ui(ui, |ui| {
                for spot in spots {
                    let name = spot_name(&spot);
                    ui.selectable_value(&mut chosen, spot, name);
                }
            });
        if chosen != now {
            match chosen {
                Spot::Zones(_) => slot.monitor = monitor,
                // it covers everything only without one
                Spot::Screen => slot.borderless = true,
                Spot::At(_) => {}
            }
            slot.spot = chosen;
        }
    }

    /// The buttons below the list.
    pub fn below_profiles(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 8.0;
        let size = vec2(ui.available_width(), 36.0);
        if ui.add_sized(size, Button::new("New profile")).clicked() {
            self.adding = Some(String::new());
        }
        let save = ui.add_sized(size, Button::new("New setup"));
        let about = "Saves the open windows, which one shortcut then brings back";
        if save.on_hover_text(about).clicked() {
            self.save_open();
        }
    }
}
