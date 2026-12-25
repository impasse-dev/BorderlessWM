//! The layouts to choose from.

use eframe::egui::{
    Align2, Button, Color32, Context, CursorIcon, FontId, Frame, Grid, Id, Key, Modal, Popup, Rect,
    RichText, Sense, Shape, Stroke, StrokeKind, TextEdit, Ui, Vec2, pos2, vec2,
};

use super::editor::{Done, Editor};
use super::{
    ACCENT, CARD, CARD_HOVER, DIM, LINE, TEXT, View, ZONE, add_at, icons, keys, paint_icon,
    primary, shorter,
};
use crate::edit;
use crate::grab::Series;
use crate::settings::{LAYOUT_ORDER, Settings};
use crate::window::Monitor;
use crate::zones::{self, Layout};

pub fn preview(ui: &Ui, rect: Rect, layout: &Layout, monitor: &Monitor, space: i32) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 3.0, Color32::from_rgb(0x1A, 0x1A, 0x1A));
    let scale = rect.width() / monitor.area.width().max(1) as f32;
    // small enough gaps would not show at this size
    let space = if space > 0 {
        (3.0 / scale) as i32
    } else {
        (1.5 / scale) as i32
    };
    let area = zones::Rect::new(0, 0, monitor.area.width(), monitor.area.height());
    let places = layout.zones(area, space);
    for number in zones::back_to_front(&places) {
        let zone = places[number];
        let corner = |x: i32, y: i32| rect.min + vec2(x as f32, y as f32) * scale;
        let zone = Rect::from_two_pos(corner(zone.left, zone.top), corner(zone.right, zone.bottom));
        painter.rect(zone, 2.0, ZONE, line_around(layout), StrokeKind::Inside);
        painter.text(
            zone.center(),
            Align2::CENTER_CENTER,
            number + 1,
            FontId::proportional(13.0),
            TEXT,
        );
    }
}

/// Zones over each other need a line to tell them apart.
fn line_around(layout: &Layout) -> Stroke {
    if layout.is_canvas() {
        Stroke::new(1.0, CARD)
    } else {
        Stroke::NONE
    }
}

/// Only the shapes, for where there is no room for numbers.
pub fn small_preview(ui: &Ui, rect: Rect, layout: &Layout) {
    let part = |at: i32, size: f32| at as f32 / zones::FULL as f32 * size;
    let parts = layout.parts();
    for zone in zones::back_to_front(&parts) {
        let zone = parts[zone];
        let corner =
            |x: i32, y: i32| rect.min + vec2(part(x, rect.width()), part(y, rect.height()));
        let zone = Rect::from_two_pos(corner(zone.left, zone.top), corner(zone.right, zone.bottom));
        let line = line_around(layout);
        ui.painter()
            .rect(zone.shrink(0.75), 1.0, ZONE, line, StrokeKind::Inside);
    }
}

/// as the button that deletes in Windows
const RED: Color32 = Color32::from_rgb(0xC4, 0x2B, 0x1C);

const STARTS: [&str; 6] = [
    "columns 1",
    "columns 2",
    "columns 3",
    "rows 2",
    "grid 4",
    "priority 3",
];

/// The answers in the dialog for a new layout.
pub struct NewLayout {
    name: String,
    /// one of STARTS, for a grid
    start: usize,
    canvas: bool,
}

/// The two kinds of layouts, side by side.
fn kinds(ui: &mut Ui, canvas: &mut bool) {
    const KINDS: [(bool, &str, &str, &str); 2] = [
        (
            false,
            "Grid",
            "Zones fill the screen and share edges",
            "zones 0,0,3000,10000 3000,0,10000,5500 3000,5500,10000,10000",
        ),
        (
            true,
            "Canvas",
            "Zones go anywhere and can overlap",
            "canvas 300,900,5600,7400 4300,3300,9700,9200 6300,700,9300,4600",
        ),
    ];
    ui.horizontal(|ui| {
        for (is_canvas, name, about, picture) in KINDS {
            let (rect, response) = ui.allocate_exact_size(vec2(246.0, 72.0), Sense::click());
            let line = if is_canvas == *canvas {
                Stroke::new(2.0, ACCENT)
            } else {
                Stroke::new(1.0, LINE)
            };
            let fill = if response.hovered() { CARD_HOVER } else { CARD };
            ui.painter().rect(rect, 6.0, fill, line, StrokeKind::Inside);
            let place = Rect::from_min_size(rect.min + vec2(12.0, 18.0), vec2(56.0, 36.0));
            if let Some(layout) = Layout::parse(picture) {
                small_preview(ui, place, &layout);
            }
            let text = Rect::from_min_max(pos2(place.right() + 12.0, rect.top()), rect.max);
            let font = FontId::proportional(15.0);
            let at = text.left_top() + vec2(0.0, 20.0);
            ui.painter().text(at, Align2::LEFT_CENTER, name, font, TEXT);
            let font = FontId::proportional(12.0);
            let width = text.width() - 10.0;
            let about = ui.painter().layout(about.to_owned(), font, DIM, width);
            ui.painter().galley(at + vec2(0.0, 11.0), about, DIM);
            if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                *canvas = is_canvas;
            }
        }
    });
}

/// Gives if it was clicked. It says why if there is no number left for a new layout.
fn new_card(ui: &Ui, rect: Rect, is_free: bool) -> bool {
    let sense = if is_free {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, Id::new("new layout card"), sense);
    let color = match (is_free, response.hovered()) {
        (true, true) => ACCENT,
        (true, false) => DIM,
        (false, _) => LINE,
    };
    let edge = rect.shrink(1.0);
    let corners = [
        edge.left_top(),
        edge.right_top(),
        edge.right_bottom(),
        edge.left_bottom(),
        edge.left_top(),
    ];
    let line = Stroke::new(1.5, color);
    ui.painter()
        .extend(Shape::dashed_line(&corners, line, 6.0, 4.0));
    if !is_free {
        let about =
            "All ten numbers are in use. To make room, delete a layout that you do not need.";
        let width = rect.width() - 40.0;
        let font = FontId::proportional(13.0);
        let title = FontId::proportional(14.0);
        let title = ui
            .painter()
            .layout_no_wrap("New layout".into(), title, TEXT);
        let about = ui.painter().layout(about.into(), font, DIM, width);
        let top = rect.center().y - (title.size().y + 8.0 + about.size().y) / 2.0;
        let left = rect.left() + 20.0;
        let below = pos2(left, top + title.size().y + 8.0);
        ui.painter().galley(pos2(left, top), title, TEXT);
        ui.painter().galley(below, about, DIM);
        return false;
    }
    let middle = rect.center();
    let place = Rect::from_center_size(middle - vec2(0.0, 14.0), Vec2::ZERO);
    paint_icon(ui, place, icons::ADD, 24.0, ACCENT);
    let font = FontId::proportional(14.0);
    let at = middle + vec2(0.0, 14.0);
    let center = Align2::CENTER_CENTER;
    ui.painter().text(at, center, "New layout", font, TEXT);
    response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// One of the layouts that the app came with. Gives if it was clicked.
fn deleted_tile(ui: &mut Ui, layout: &Layout) -> bool {
    let font = FontId::proportional(13.0);
    let name = ui.painter().layout_no_wrap(layout.name(), font, TEXT);
    let size = vec2(name.size().x + 64.0, 34.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let fill = if response.hovered() { CARD_HOVER } else { CARD };
    let line = Stroke::new(1.0, LINE);
    ui.painter().rect(rect, 6.0, fill, line, StrokeKind::Inside);
    let left = rect.left_center();
    let picture = Rect::from_center_size(left + vec2(28.0, 0.0), vec2(34.0, 20.0));
    small_preview(ui, picture, layout);
    let at = left + vec2(54.0, -name.size().y / 2.0);
    ui.painter().galley(at, name, TEXT);
    response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// The order after one of the layouts goes to another place.
fn drop_order(order: &[usize], number: usize, at: usize) -> Vec<usize> {
    let mut order: Vec<usize> = order.iter().copied().filter(|n| *n != number).collect();
    order.insert(at.min(order.len()), number);
    order
}

impl View {
    fn monitor_tiles(&mut self, ui: &mut Ui) {
        if self.monitors.len() < 2 {
            return;
        }
        ui.horizontal(|ui| {
            for (index, monitor) in self.monitors.iter().enumerate() {
                let size = format!("{} × {}", monitor.area.width(), monitor.area.height());
                let text = format!("Monitor {}\n{size}", index + 1);
                if ui.selectable_label(self.monitor == index, text).clicked() {
                    self.monitor = index;
                }
            }
        });
        ui.add_space(4.0);
    }

    pub fn layouts(&mut self, ui: &mut Ui) {
        self.monitor_tiles(ui);
        let Some(monitor) = self.monitors.get(self.monitor).cloned() else {
            return;
        };
        let size = vec2(ui.available_width(), 26.0);
        let (line, _) = ui.allocate_exact_size(size, Sense::hover());
        let left = Align2::LEFT_CENTER;
        let (start, about) = if let Some(held) = self.settings.held(Series::Layout) {
            let combo = held.text() + "+Number";
            let end = keys(ui, left, line.left_center(), &combo, 13.0);
            let about = "switches to the layout with that number. Drag one to change its number.";
            (end + 10.0, about)
        } else {
            (line.left(), "Drag a layout to change its number.")
        };
        let (at, font) = (pos2(start, line.center().y), FontId::proportional(14.0));
        ui.painter().text(at, left, about, font, DIM);
        ui.add_space(4.0);
        let picked = self.layout_cards(ui, &monitor);
        match picked {
            Some((number, false)) => {
                self.settings.choose(&monitor.name, number);
                self.save();
            }
            Some((number, true)) => {
                let name = self.settings.layout_name(number);
                let combo = self.settings.layout_keys(number);
                if let Some(layout) = &self.settings.layouts[number] {
                    self.editor = Some(Editor::new(number, layout, name, monitor).with(combo));
                }
            }
            None => {}
        }
    }

    /// Gives the layout that was clicked, and if it was on its pencil. The last card is the one for
    /// a new layout.
    fn layout_cards(&mut self, ui: &mut Ui, monitor: &Monitor) -> Option<(usize, bool)> {
        let now = self.settings.number(&monitor.name);
        let order = self.settings.layout_order();
        let columns = ((ui.available_width() + 12.0) / 290.0).floor().max(1.0);
        let width = ((ui.available_width() + 12.0) / columns - 12.0).floor();
        let shape = monitor.area.height() as f32 / monitor.area.width().max(1) as f32;
        let picture = vec2(width - 28.0, ((width - 28.0) * shape).min(150.0));
        let picture = vec2(picture.y / shape, picture.y).min(picture);
        let size = vec2(width, picture.y + 60.0);
        let step = size + vec2(12.0, 12.0);
        let rows = (order.len() + 1).div_ceil(columns as usize);
        let all = vec2(ui.available_width(), rows as f32 * step.y - 12.0);
        let (all, _) = ui.allocate_exact_size(all, Sense::hover());
        let card = |index: usize| {
            let (column, row) = (index % columns as usize, index / columns as usize);
            Rect::from_min_size(all.min + vec2(column as f32, row as f32) * step, size)
        };

        let mouse = ui.input(|input| input.pointer.interact_pos());
        if ui.input(|input| input.key_pressed(Key::Escape)) {
            self.dragged = None;
            self.deleting = None;
        }
        // the card stays below the mouse in the way that it was taken
        let dragged = self.dragged.zip(mouse).map(|((number, held), mouse)| {
            let place = Rect::from_min_size(mouse - held, size);
            let far = |index: &usize| card(*index).center().distance(place.center());
            let nearest = (0..order.len()).min_by(|a, b| far(a).total_cmp(&far(b)));
            (number, place, nearest.unwrap_or(0))
        });
        let shown = match dragged {
            Some((number, _, at)) => drop_order(&order, number, at),
            None => order.clone(),
        };
        if let Some(mouse) = mouse.filter(|_| dragged.is_some()) {
            // to a card that is further up or down
            let view = ui.clip_rect();
            let (above, below) = (view.top() + 40.0 - mouse.y, mouse.y - view.bottom() + 40.0);
            let speed = above.max(0.0) - below.max(0.0);
            if speed != 0.0 {
                ui.scroll_with_delta(vec2(0.0, speed.clamp(-40.0, 40.0) * 0.4));
                ui.ctx().request_repaint();
            }
        }

        // the list of numbers can go outside of its card
        let is_choosing = Popup::is_any_open(ui.ctx());
        let mut picked = None;
        let mut moved = None;
        let mut dropped = false;
        let mut deleted = None;
        let is_dragged = |number: usize| dragged.is_some_and(|dragged| dragged.0 == number);
        let mut cards: Vec<(usize, usize)> = shown.iter().copied().enumerate().collect();
        // over the others
        cards.sort_by_key(|(_, number)| is_dragged(*number));
        for (index, number) in cards {
            let Some(layout) = &self.settings.layouts[number] else {
                continue;
            };
            let id = Id::new(("layout", number));
            let mut rect = card(index);
            // the others move to make room
            let time = if dragged.is_some() { 0.12 } else { 0.0 };
            let from = rect.min - all.min;
            let left = ui.ctx().animate_value_with_time(id.with("x"), from.x, time);
            let top = ui.ctx().animate_value_with_time(id.with("y"), from.y, time);
            rect = Rect::from_min_size(all.min + vec2(left, top), size);
            if let Some((_, place, _)) = dragged.filter(|_| is_dragged(number)) {
                rect = place;
            }
            let response = ui.interact(rect, id, Sense::click_and_drag());
            if response.drag_started()
                && let Some(start) = ui.input(|input| input.pointer.press_origin())
            {
                self.dragged = Some((number, start - rect.min));
                self.deleting = None;
            }
            dropped |= response.drag_stopped();
            let over = match dragged {
                Some(_) => is_dragged(number),
                None if is_choosing => self.card == Some(number),
                None => ui.rect_contains_pointer(rect),
            };
            if over {
                self.card = Some(number);
            }
            let line = match (number == now, over) {
                (true, _) => Stroke::new(2.0, ACCENT),
                (false, true) => Stroke::new(1.0, DIM),
                (false, false) => Stroke::new(1.0, CARD),
            };
            let fill = if over { CARD_HOVER } else { CARD };
            ui.painter().rect(rect, 8.0, fill, line, StrokeKind::Inside);
            let inside = rect.shrink2(vec2(14.0, 10.0));
            // while one moves, the numbers that they will have
            let shown_number = if shown == order {
                number
            } else {
                LAYOUT_ORDER[index]
            };
            let plate = Rect::from_min_size(inside.min + vec2(0.0, 3.0), Vec2::splat(22.0));
            if let Some(at) = self.number_plate(ui, plate, number, shown_number) {
                moved = Some((number, at));
            }
            let most = if number == now { 16 } else { 19 };
            ui.painter().text(
                inside.left_top() + vec2(31.0, 14.0),
                Align2::LEFT_CENTER,
                shorter(&self.settings.layout_name(number), most),
                FontId::proportional(14.0),
                TEXT,
            );
            let top = pos2(inside.center().x - picture.x / 2.0, inside.top() + 36.0);
            let place = Rect::from_min_size(top, picture);
            if self.deleting == Some(number) {
                match self.ask_to_delete(ui, place, layout, number == now) {
                    Some(true) => deleted = Some(number),
                    Some(false) => self.deleting = None,
                    None => {}
                }
            } else {
                preview(ui, place, layout, monitor, self.settings.space);
            }
            let right = inside.right_top();
            if number == now {
                let at = right + vec2(-93.0, 14.0);
                let place = Rect::from_center_size(at, Vec2::splat(20.0));
                paint_icon(ui, place, icons::CHECK, 16.0, ACCENT);
                let id = Id::new("layout in use");
                ui.interact(place, id, Sense::hover())
                    .on_hover_text("In use");
            }
            let button = Rect::from_min_max(right - vec2(32.0, 0.0), right + vec2(0.0, 28.0));
            let pencil = Button::new(icons::text(icons::EDIT, 17.0));
            let pencil = add_at(ui, button, pencil).on_hover_text("Edit this layout");
            let button = button.translate(vec2(-45.0, 0.0));
            let bin = Button::new(icons::text(icons::DELETE, 17.0));
            let bin = ui.add_enabled_ui(order.len() > 1, |ui| add_at(ui, button, bin));
            let bin = bin.inner.on_hover_text("Delete this layout");
            let bin = bin.on_disabled_hover_text("The last layout stays");
            if pencil.clicked() {
                picked = Some((number, true));
            } else if bin.clicked() {
                self.deleting = (self.deleting != Some(number)).then_some(number);
            } else if response.clicked() && self.deleting != Some(number) {
                picked = Some((number, false));
            }
            let hand = if is_dragged(number) {
                CursorIcon::Grabbing
            } else {
                CursorIcon::PointingHand
            };
            if over && !pencil.hovered() && !bin.hovered() && self.deleting != Some(number) {
                response.on_hover_cursor(hand);
            }
        }
        if picked.is_some() {
            self.deleting = None;
        }
        if let Some(number) = deleted {
            self.deleting = None;
            self.settings.delete_layout(number);
            self.save();
        }
        if dropped {
            self.dragged = None;
            if shown != order {
                self.settings.arrange_layouts(&shown);
                self.save();
            }
        }
        let is_free = self.free_layout().is_some();
        if new_card(ui, card(order.len()), is_free) {
            self.new_layout();
        }
        if let Some((number, at)) = moved {
            let order = drop_order(&order, number, at);
            self.settings.arrange_layouts(&order);
            self.save();
        }
        picked
    }

    /// In the place of the picture on a card. Gives the answer, if there is one.
    fn ask_to_delete(
        &self,
        ui: &mut Ui,
        place: Rect,
        layout: &Layout,
        is_used: bool,
    ) -> Option<bool> {
        let middle = place.center();
        let line = |text: &str, up: f32, size: f32, color| {
            let at = middle - vec2(0.0, up);
            let font = FontId::proportional(size);
            ui.painter()
                .text(at, Align2::CENTER_CENTER, text, font, color);
        };
        line("Delete this layout?", 38.0, 14.0, TEXT);
        let ready = Settings::default().layouts;
        let about = if is_used {
            "It is in use. Another one takes its place."
        } else if ready.iter().flatten().any(|ready| ready.is_like(layout)) {
            "New layout can bring it back."
        } else {
            "It cannot be brought back."
        };
        line(about, 17.0, 12.0, DIM);
        let button = |left: f32| Rect::from_min_size(middle + vec2(left, 4.0), vec2(84.0, 30.0));
        let delete = Button::new(RichText::new("Delete").color(Color32::WHITE)).fill(RED);
        let delete = add_at(ui, button(-88.0), delete).clicked();
        let cancel = add_at(ui, button(4.0), Button::new("Cancel")).clicked();
        (delete || cancel).then_some(delete)
    }

    /// The number of a layout. A click on it opens a list to choose another place, which it gives.
    fn number_plate(&self, ui: &Ui, place: Rect, number: usize, shown: usize) -> Option<usize> {
        let response = ui.interact(place, Id::new(("number", number)), Sense::click());
        let is_open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&response));
        let (fill, line) = if response.hovered() || is_open {
            (LINE, Stroke::new(1.0, DIM))
        } else {
            (super::BACK, Stroke::NONE)
        };
        ui.painter()
            .rect(place, 4.0, fill, line, StrokeKind::Inside);
        let font = FontId::proportional(13.0);
        let middle = Align2::CENTER_CENTER;
        ui.painter().text(place.center(), middle, shown, font, TEXT);
        let mut chosen = None;
        Popup::menu(&response).show(|ui| {
            for (index, other) in self.settings.layout_order().into_iter().enumerate() {
                let name = shorter(&self.settings.layout_name(other), 24);
                let text = format!("{other}   {name}");
                if ui.selectable_label(other == number, text).clicked() && other != number {
                    chosen = Some(index);
                }
            }
        });
        if !is_open {
            let about = "Click to change the number";
            let about = match self.settings.layout_keys(number) {
                Some(keys) => format!("{keys}\n{about}"),
                None => about.into(),
            };
            response
                .on_hover_text(about)
                .on_hover_cursor(CursorIcon::PointingHand);
        }
        chosen
    }

    /// A number that has no layout.
    pub fn free_layout(&self) -> Option<usize> {
        let mut order = LAYOUT_ORDER.into_iter();
        order.find(|number| self.settings.layouts[*number].is_none())
    }

    pub fn new_layout(&mut self) {
        let count = self.settings.layouts.iter().flatten();
        let count = count.filter(|layout| layout.is_own());
        self.new_layout = Some(NewLayout {
            name: format!("Custom layout {}", count.count() + 1),
            start: 0,
            canvas: false,
        });
    }

    pub fn layout_dialog(&mut self, context: &Context) {
        let Some(NewLayout {
            mut name,
            mut start,
            mut canvas,
        }) = self.new_layout.take()
        else {
            return;
        };
        let monitor = self.monitors.get(self.monitor).cloned();
        let (Some(number), Some(monitor)) = (self.free_layout(), monitor) else {
            return;
        };
        let starts: Vec<Layout> = STARTS.into_iter().filter_map(Layout::parse).collect();
        let deleted = self.settings.deleted_layouts();
        let mut back = None;
        let (mut create, mut cancel) = (false, false);
        let frame = Frame::popup(&context.global_style()).inner_margin(22);
        let modal = Modal::new(Id::new("new layout")).frame(frame);
        let shown = modal.show(context, |ui| {
            ui.set_width(500.0);
            ui.label(RichText::new("New layout").strong().size(20.0));
            ui.add_space(4.0);
            ui.label("Name");
            ui.add(
                TextEdit::singleline(&mut name)
                    .margin(vec2(10.0, 7.0))
                    .desired_width(f32::INFINITY)
                    .char_limit(40),
            );
            ui.add_space(4.0);
            ui.label("Type");
            kinds(ui, &mut canvas);
            ui.add_space(4.0);
            if canvas {
                let about = "It starts with one zone. You add more in the editor.";
                ui.label(RichText::new(about).color(DIM));
            } else {
                ui.label("Start from");
                Grid::new("starts")
                    .spacing(vec2(10.0, 10.0))
                    .show(ui, |ui| {
                        for (index, layout) in starts.iter().enumerate() {
                            let shape =
                                monitor.area.height() as f32 / monitor.area.width().max(1) as f32;
                            let picture = vec2(136.0, (136.0 * shape).min(100.0));
                            let size = picture + vec2(20.0, 42.0);
                            let (rect, response) = ui.allocate_exact_size(size, Sense::click());
                            let line = if index == start {
                                Stroke::new(2.0, ACCENT)
                            } else {
                                Stroke::new(1.0, LINE)
                            };
                            let fill = if response.hovered() { CARD_HOVER } else { CARD };
                            ui.painter().rect(rect, 6.0, fill, line, StrokeKind::Inside);
                            let place = Rect::from_min_size(rect.min + vec2(10.0, 10.0), picture);
                            preview(ui, place, layout, &monitor, self.settings.space);
                            let text = if index == 0 {
                                "Empty".into()
                            } else {
                                layout.name()
                            };
                            ui.painter().text(
                                rect.center_bottom() - vec2(0.0, 16.0),
                                Align2::CENTER_CENTER,
                                text,
                                FontId::proportional(13.0),
                                TEXT,
                            );
                            if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                start = index;
                            }
                            if index % 3 == 2 {
                                ui.end_row();
                            }
                        }
                    });
            }
            if !deleted.is_empty() {
                ui.add_space(4.0);
                ui.label("Or bring back one that you deleted");
                ui.horizontal_wrapped(|ui| {
                    for layout in &deleted {
                        if deleted_tile(ui, layout) {
                            back = Some(layout.clone());
                        }
                    }
                });
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                create = ui.add(primary("Create")).clicked();
                cancel = ui.button("Cancel").clicked();
            });
        });
        let free = Layout::Canvas(vec![edit::another(&[])]);
        let layout = if canvas {
            Some(&free)
        } else {
            starts.get(start)
        };
        if let Some(layout) = back {
            self.settings.layouts[number] = Some(layout);
            self.save();
        } else if create && let Some(layout) = layout {
            let editor = Editor::new(number, layout, name, monitor);
            let combo = self.settings.layout_keys(number);
            self.editor = Some(editor.with(combo).unsaved());
        } else if !cancel && !shown.should_close() {
            self.new_layout = Some(NewLayout {
                name,
                start,
                canvas,
            });
        }
    }

    pub fn end_edit(&mut self, done: Done) {
        let Some(editor) = self.editor.take() else {
            return;
        };
        let mut number = editor.number;
        if matches!(done, Done::Copy) {
            match self.free_layout() {
                Some(free) => number = free,
                None => return,
            }
        }
        self.settings.forget_resized(number);
        match done {
            Done::Save | Done::Copy => {
                let old = self.settings.layouts[number].as_ref();
                // a layout that nobody changed keeps its short form in the file
                if !editor.exists() || old.is_none_or(|old| old.parts() != editor.zones) {
                    self.settings.layouts[number] = Some(if editor.free {
                        Layout::Canvas(editor.zones)
                    } else {
                        Layout::Custom(editor.zones)
                    });
                }
                self.settings.names[number] =
                    Some(editor.name.trim().to_owned()).filter(|name| !name.is_empty());
                self.settings.choose(&editor.monitor.name, number);
            }
            Done::Cancel => return,
        }
        // the ones after a layout that is gone move up
        let order = self.settings.layout_order();
        self.settings.arrange_layouts(&order);
        self.save();
    }
}
