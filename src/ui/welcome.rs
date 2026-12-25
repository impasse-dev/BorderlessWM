//! The introduction, for the first time that the app starts.

use eframe::egui::{
    Align2, Color32, CornerRadius, FontId, Rect, RichText, Sense, Shape, Stroke, StrokeKind, Ui,
    UiBuilder, Vec2, pos2, vec2,
};

use super::{ACCENT, CARD, DIM, LINE, Page, TEXT, View, icons, keys, paint_icon, primary, scroll};
use crate::grab::{Grab, Series};
use crate::settings::Action;

const SCREEN: Vec2 = vec2(224.0, 126.0);
const BACK: Color32 = Color32::from_rgb(0x17, 0x21, 0x2E);
const WINDOW: Color32 = Color32::from_rgb(0x5B, 0x6B, 0x82);
const ZONE: Color32 = Color32::from_rgb(0x26, 0x36, 0x4A);
const NEXT: Color32 = Color32::from_rgb(0x1D, 0x6F, 0x9C);

fn part(screen: Rect, left: f32, top: f32, width: f32, height: f32) -> Rect {
    Rect::from_min_size(screen.min + vec2(left, top), vec2(width, height))
}

/// What the step does, on a small screen.
fn picture(ui: &Ui, screen: Rect, step: usize) {
    let painter = ui.painter();
    painter.rect_filled(screen, 6.0, BACK);
    let arrow = |x: f32| {
        let place = Rect::from_center_size(pos2(x, screen.center().y), Vec2::ZERO);
        paint_icon(ui, place, icons::RIGHT, 22.0, ACCENT);
    };
    if step == 0 {
        let window = part(screen, 14.0, 30.0, 84.0, 66.0);
        painter.rect_filled(window, 4.0, WINDOW);
        let title = window.with_max_y(window.top() + 12.0);
        let corners = CornerRadius {
            nw: 4,
            ne: 4,
            sw: 0,
            se: 0,
        };
        painter.rect_filled(title, corners, Color32::from_rgb(0xC9, 0xD3, 0xE0));
        painter.rect_filled(part(screen, 126.0, 30.0, 84.0, 66.0), 0.0, WINDOW);
        arrow(screen.center().x);
        return;
    }
    let zones = [6.0, 78.0, 150.0].map(|left| part(screen, left, 6.0, 68.0, 114.0));
    let (from, to) = if step == 1 { (0, 1) } else { (1, 2) };
    for (index, zone) in zones.into_iter().enumerate() {
        let fill = match index {
            _ if index == to => NEXT,
            _ if index == from && step == 1 => WINDOW,
            _ => ZONE,
        };
        let line = if index == to {
            Stroke::new(1.5, ACCENT)
        } else {
            Stroke::NONE
        };
        painter.rect(zone, 4.0, fill, line, StrokeKind::Inside);
    }
    if step == 1 {
        arrow(zones[0].right() + 2.0);
    } else {
        let window = part(screen, 104.0, 34.0, 82.0, 62.0);
        painter.rect_filled(window, 4.0, Color32::from_rgb(0x87, 0x96, 0xAB));
        // a mouse
        let mouse = Rect::from_center_size(window.center(), vec2(15.0, 24.0));
        let line = Stroke::new(1.8, Color32::BLACK);
        let clear = Color32::TRANSPARENT;
        painter.rect(mouse, 7.5, clear, line, StrokeKind::Inside);
        let wheel = mouse.center_top();
        let wheel = [wheel + vec2(0.0, 5.0), wheel + vec2(0.0, 10.0)];
        painter.add(Shape::line_segment(wheel, line));
    }
}

/// Three cards next to each other, with what `add` puts on each.
fn cards(ui: &mut Ui, height: f32, mut add: impl FnMut(&mut Ui, usize, Rect)) {
    let width = (ui.available_width() - 28.0) / 3.0;
    let (all, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    for index in 0..3 {
        let left = all.left() + index as f32 * (width + 14.0);
        let rect = Rect::from_min_size(pos2(left, all.top()), vec2(width, height));
        let line = Stroke::new(1.0, LINE);
        ui.painter().rect(rect, 8.0, CARD, line, StrokeKind::Inside);
        add(ui, index, rect);
    }
}

impl View {
    pub fn introduction(&mut self, ui: &mut Ui) {
        // it is higher than the smallest size of the window
        scroll(ui, 1, |ui| self.steps(ui));
    }

    fn steps(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("Three things to know").strong().size(26.0));
            ui.label(RichText::new("Everything else is optional.").color(DIM));
        });
        ui.add_space(8.0);
        let border = self.settings.keys(Action::Border);
        let border = border.map_or("Settings".into(), |keys| keys.name());
        let grab = self.settings.drag;
        let grab_name = grab.map_or("Settings".into(), Grab::name);
        let mut zones = "Zones are the places in your layout.".to_owned();
        if let Some(held) = self.settings.held(Series::Layout) {
            zones += &format!(" {} + number changes the layout.", held.name());
        }
        let steps = [
            (
                "Take the border off",
                border.as_str(),
                "Press it again to put the border back.",
            ),
            ("Move to the next zone", "Win+Arrow", zones.as_str()),
            (
                "Or drag it there",
                grab_name.as_str(),
                "Hold it and drag from anywhere in the window. You can choose other keys in Settings > Mouse.",
            ),
        ];
        // a small window has no room for the pictures, and needs more lines
        let wide = (ui.available_width() - 28.0) / 3.0 >= SCREEN.x + 36.0;
        let (step, top, more_height) = if wide {
            (286.0, 168.0, 98.0)
        } else {
            (180.0, 30.0, 122.0)
        };
        cards(ui, step, |ui, index, rect| {
            let (name, combo, about) = steps[index];
            if wide {
                let middle = rect.center_top() + vec2(0.0, 18.0 + SCREEN.y / 2.0);
                picture(ui, Rect::from_center_size(middle, SCREEN), index);
            }
            let at = rect.center_top() + vec2(0.0, top);
            let font = FontId::proportional(16.0);
            let center = Align2::CENTER_CENTER;
            ui.painter().text(at, center, name, font, TEXT);
            keys(ui, center, at + vec2(0.0, 34.0), combo, 14.0);
            let below = rect.shrink(16.0).with_min_y(at.y + 60.0);
            let mut below = ui.new_child(UiBuilder::new().max_rect(below));
            below.vertical_centered(|ui| ui.label(RichText::new(about).color(DIM)));
        });
        ui.add_space(8.0);
        ui.label(RichText::new("Good to know").color(DIM).size(13.0));
        let swap = self.settings.held(Series::Swap).map_or_else(
            || "Choose keys for it in Settings > Shortcuts.".into(),
            |held| {
                let held = held.name();
                format!("{held} + arrow keys swap the active window with the one in the next zone.")
            },
        );
        let room = if self.settings.dynamic {
            "When an app needs more room, such as for a side panel, the windows next to it shrink."
        } else {
            "Turn on Dynamic zones in Settings, and windows make room for an app that needs more."
        };
        let more = [
            ("Swap two windows", swap.as_str()),
            ("Zones make room", room),
            (
                "Open an app with a shortcut",
                "Give it one on the Profiles page, and choose the zone that it opens in.",
            ),
        ];
        cards(ui, more_height, |ui, index, rect| {
            let (name, about) = more[index];
            let mut card = ui.new_child(UiBuilder::new().max_rect(rect.shrink2(vec2(16.0, 13.0))));
            card.spacing_mut().item_spacing.y = 4.0;
            card.label(RichText::new(name).size(15.0));
            card.label(RichText::new(about).color(DIM).size(13.0));
        });
        ui.add_space(8.0);
        self.all_borderless(ui, "You can leave out single apps later");
        ui.add_space(8.0);
        ui.vertical_centered(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let about =
                "The app keeps running next to the clock. Click its icon to open this window.";
            ui.label(RichText::new(about).color(DIM).size(12.0));
            let about = "It looks for new versions on GitHub once a day, and tells you about them. \
                         You can turn this off in Settings > General.";
            ui.label(RichText::new(about).color(DIM).size(12.0));
        });
        ui.add_space(4.0);
        let (mut layouts, mut start) = (false, false);
        ui.horizontal(|ui| {
            // about as wide as the two buttons
            ui.add_space((ui.available_width() - 210.0) / 2.0);
            layouts = ui.button("Choose a layout").clicked();
            start = ui.add(primary("Start")).clicked();
        });
        if layouts || start {
            self.welcome = false;
            self.settings.introduced = true;
            self.save();
            self.page = if layouts {
                Page::Layouts
            } else {
                Page::Windows
            };
            self.list_windows();
        }
    }
}
