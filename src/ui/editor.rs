//! Drawing the zones of one layout.

use eframe::egui::{
    Align, Align2, Button, CentralPanel, Color32, Context, CursorIcon, Event, FontId, Frame, Id,
    Key, Layout as Flow, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, TextEdit, Ui,
    ViewportBuilder, ViewportCommand, ViewportId, Window, pos2, vec2,
};

use super::{ACCENT, CHOSEN, DIM, LINE, TEXT, primary};
use crate::edit::{self, Line, Pull};
use crate::window::Monitor;
use crate::zones::{self, FULL, Layout, MOST_ZONES};

/// a zone, with the screen shining through a little
const FILL: Color32 = Color32::from_rgba_premultiplied(0x24, 0x2B, 0x36, 0xE6);
/// a zone of a canvas, which shows the ones behind it
const FREE: Color32 = Color32::from_rgba_premultiplied(0x28, 0x32, 0x42, 0xB4);
const FREE_CHOSEN: Color32 = Color32::from_rgba_premultiplied(0x00, 0x46, 0x78, 0xB4);
const GRIP: Color32 = Color32::from_rgb(0x3A, 0x42, 0x50);

pub enum Done {
    Save,
    /// as another layout
    Copy,
    Cancel,
}

enum Drag {
    Line(Line),
    /// over zones, from this one
    Zones(usize),
    /// a zone of a canvas, and where the mouse started
    Free(Pull, (i32, i32)),
}

/// how close to a line the mouse has to be, in points
const REACH: f32 = 8.0;

pub struct Editor {
    pub number: usize,
    pub name: String,
    pub zones: Vec<zones::Rect>,
    pub monitor: Monitor,
    /// its shortcut, or nothing
    keys: String,
    exists: bool,
    /// a canvas, where zones can be over each other
    pub free: bool,
    /// how often the window was put over the whole monitor
    placed: u8,
    /// a click splits the zone into left and right, else into top and bottom
    upright: bool,
    undo: Vec<Vec<zones::Rect>>,
    drag: Option<Drag>,
    chosen: Vec<usize>,
}

impl Editor {
    pub fn new(number: usize, layout: &Layout, name: String, monitor: Monitor) -> Self {
        Self {
            number,
            name,
            zones: layout.parts(),
            monitor,
            keys: String::new(),
            exists: true,
            free: layout.is_canvas(),
            placed: 0,
            upright: true,
            undo: Vec::new(),
            drag: None,
            // the only zone of a new canvas
            chosen: if layout.is_canvas() {
                vec![0]
            } else {
                Vec::new()
            },
        }
    }

    pub fn with(self, keys: Option<String>) -> Self {
        let keys = keys.unwrap_or_default();
        Self { keys, ..self }
    }

    /// Of a layout that is not in the settings yet.
    pub fn unsaved(self) -> Self {
        Self {
            exists: false,
            ..self
        }
    }

    pub fn exists(&self) -> bool {
        self.exists
    }

    /// Before a change.
    fn remember(&mut self) {
        self.undo.push(self.zones.clone());
    }

    fn step_back(&mut self) {
        if let Some(zones) = self.undo.pop() {
            self.zones = zones;
            self.chosen.clear();
        }
    }

    /// Over the whole monitor, so that the zones have their real size.
    pub fn show(&mut self, context: &Context, space: i32, copies: bool) -> Option<Done> {
        let area = self.monitor.area;
        let scale = context.pixels_per_point();
        let size = vec2(area.width() as f32, area.height() as f32) / scale;
        let window = ViewportBuilder::default()
            .with_title("Edit layout")
            .with_position(pos2(area.left as f32, area.top as f32) / scale)
            .with_inner_size(size)
            .with_decorations(false)
            .with_resizable(false)
            .with_transparent(true)
            .with_taskbar(false);
        let id = ViewportId::from_hash_of("editor");
        context.show_viewport_immediate(id, window, |ui, _| {
            CentralPanel::default()
                .frame(Frame::new().fill(Color32::from_black_alpha(120)))
                .show(ui, |ui| {
                    if self.free {
                        self.free_zones(ui);
                    } else {
                        self.canvas(ui, space);
                    }
                });
            self.keep_over(ui.ctx(), area);
            let context = ui.ctx().clone();
            let mut done = self.controls(&context, copies);
            let typing = context.memory(|memory| memory.focused().is_some());
            let (escape, undo, close) = context.input(|input| {
                let undo = input.modifiers.ctrl && input.key_pressed(Key::Z);
                let close = input.viewport().close_requested();
                (input.key_pressed(Key::Escape), undo, close)
            });
            if undo && !typing {
                self.step_back();
            }
            if self.free && !typing {
                self.keys(&context);
            }
            if escape && !typing {
                if self.chosen.is_empty() {
                    done = Some(Done::Cancel);
                }
                self.chosen.clear();
            }
            if close { Some(Done::Cancel) } else { done }
        })
    }

    /// Windows can give the window another place or size than it asked for.
    fn keep_over(&mut self, context: &Context, area: zones::Rect) {
        const TRIES: u8 = 3;
        if self.placed > TRIES {
            return;
        }
        let Some(now) = context.input(|input| input.viewport().inner_rect) else {
            return;
        };
        let scale = context.pixels_per_point();
        let wanted = Rect::from_min_size(
            pos2(area.left as f32, area.top as f32) / scale,
            vec2(area.width() as f32, area.height() as f32) / scale,
        );
        let is_right = now.min.distance(wanted.min) < 2.0 && now.max.distance(wanted.max) < 2.0;
        self.placed += 1;
        if is_right || self.placed > TRIES {
            crate::log(&format!("editor: {now:?} of {wanted:?}"));
            self.placed = TRIES + 1;
            context.send_viewport_cmd(ViewportCommand::Focus);
            return;
        }
        context.send_viewport_cmd(ViewportCommand::OuterPosition(wanted.min));
        context.send_viewport_cmd(ViewportCommand::InnerSize(wanted.size()));
        context.request_repaint_after_secs(0.1);
    }

    /// A small window over the zones, which can be moved out of the way.
    fn controls(&mut self, context: &Context, copies: bool) -> Option<Done> {
        let mut done = None;
        let frame = Frame::window(&context.global_style()).inner_margin(16);
        Window::new("Edit layout")
            .frame(frame)
            .collapsible(false)
            .resizable(false)
            .pivot(Align2::CENTER_BOTTOM)
            .default_pos(context.content_rect().center_bottom() - vec2(0.0, 48.0))
            .show(context, |ui| {
                ui.set_width(430.0);
                ui.horizontal(|ui| {
                    ui.add(
                        TextEdit::singleline(&mut self.name)
                            .desired_width(230.0)
                            .margin(vec2(8.0, 6.0))
                            .char_limit(40),
                    );
                    ui.label(RichText::new(&self.keys).color(DIM));
                });
                if self.free {
                    self.free_controls(ui);
                } else {
                    self.split_controls(ui);
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let is_usable = !self.zones.is_empty();
                    if ui.add_enabled(is_usable, primary("Save")).clicked() {
                        done = Some(Done::Save);
                    }
                    let copy = Button::new("Save as new");
                    if self.exists && copies && ui.add_enabled(is_usable, copy).clicked() {
                        done = Some(Done::Copy);
                    }
                    if ui.button("Cancel").clicked() {
                        done = Some(Done::Cancel);
                    }
                    ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
                        let undo = ui.add_enabled(!self.undo.is_empty(), Button::new("Undo"));
                        if undo.clicked() {
                            self.step_back();
                        }
                    });
                });
            });
        done
    }

    fn split_controls(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label("Click to split");
            ui.selectable_value(&mut self.upright, true, "Side by side");
            ui.selectable_value(&mut self.upright, false, "Stacked");
            ui.label(
                RichText::new("or hold Shift for the other")
                    .color(DIM)
                    .size(12.0),
            );
        });
        let help = "Drag a line to move it. Drag across zones to merge them.";
        ui.label(RichText::new(help).color(DIM));
    }

    fn free_controls(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let room = self.zones.len() < MOST_ZONES;
            if ui.add_enabled(room, Button::new("Add zone")).clicked() {
                self.remember();
                self.zones.push(edit::another(&self.zones));
                self.chosen = vec![self.zones.len() - 1];
            }
            let remove = Button::new("Delete zone");
            if ui.add_enabled(!self.chosen.is_empty(), remove).clicked() {
                self.remove_chosen();
            }
        });
        let help = "Drag a zone to move it, or its edges to resize it. Zones can overlap.\n\
                    Arrow keys move the chosen zone, with Shift they resize it. Hold Ctrl for \
                    1 pixel. A number chooses a zone.";
        ui.label(RichText::new(help).color(DIM));
    }

    fn remove_chosen(&mut self) {
        if let Some(zone) = self.chosen.pop().filter(|zone| *zone < self.zones.len()) {
            self.remember();
            self.zones.remove(zone);
        }
        self.chosen.clear();
    }

    /// In the parts that zones are measured in.
    fn pixels(&self, x: i32, y: i32) -> (i32, i32) {
        let area = self.monitor.area;
        let part = |pixels: i32, all: i32| (pixels * FULL + all / 2) / all.max(1);
        (part(x, area.width()), part(y, area.height()))
    }

    /// The smallest zone.
    fn least(&self) -> (i32, i32) {
        self.pixels(64, 72)
    }

    /// The keys for a canvas.
    fn keys(&mut self, context: &Context) {
        const NUMBERS: [Key; 9] = [
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
            Key::Num7,
            Key::Num8,
            Key::Num9,
        ];
        let (number, delete) = context.input(|input| {
            let number = NUMBERS.iter().position(|key| input.key_pressed(*key));
            (number, input.key_pressed(Key::Delete))
        });
        if let Some(number) = number.filter(|number| *number < self.zones.len()) {
            self.chosen = vec![number];
        }
        if delete {
            self.remove_chosen();
        }
        let Some(zone) = self.chosen.first().copied() else {
            return;
        };
        // Shift can be up again before the next picture, so it has to come from the key itself
        let arrow = context.input(|input| {
            input.events.iter().find_map(|event| match event {
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => {
                    let (x, y) = match key {
                        Key::ArrowLeft => (-1, 0),
                        Key::ArrowRight => (1, 0),
                        Key::ArrowUp => (0, -1),
                        Key::ArrowDown => (0, 1),
                        _ => return None,
                    };
                    // up makes it larger
                    Some((x, if modifiers.shift { -y } else { y }, *modifiers))
                }
                _ => None,
            })
        });
        let Some((x, y, held)) = arrow else {
            return;
        };
        let step = if held.ctrl { 1 } else { 10 };
        let (width, height) = self.pixels(step, step);
        let by = (x * width.max(1), y * height.max(1));
        self.remember();
        let least = self.least();
        if held.shift {
            edit::stretch(&mut self.zones[zone], by, least);
        } else {
            let pull = Pull {
                zone,
                start: self.zones[zone],
                sides: (0, 0),
            };
            // without stopping at other zones
            edit::pull(&mut self.zones, pull, by, (0, 0), least);
        }
    }

    /// The zone under the mouse, and the sides of it that the mouse can take.
    fn free_at(&self, drawn: &[Rect], at: Pos2) -> Option<(usize, (i32, i32))> {
        let mut order = zones::back_to_front(&self.zones);
        order.reverse();
        let sides = |zone: Rect| {
            let side = |at: f32, from: f32, to: f32| {
                if (at - from).abs() <= REACH {
                    -1
                } else {
                    i32::from((at - to).abs() <= REACH)
                }
            };
            (
                side(at.x, zone.left(), zone.right()),
                side(at.y, zone.top(), zone.bottom()),
            )
        };
        // the chosen one first, as its sides can be behind a smaller zone
        let chosen = self.chosen.first().copied();
        let chosen = chosen.filter(|zone| {
            let zone = drawn.get(*zone);
            zone.is_some_and(|zone| zone.expand(REACH).contains(at) && sides(*zone) != (0, 0))
        });
        let under = order
            .into_iter()
            .find(|zone| drawn[*zone].expand(REACH / 2.0).contains(at));
        chosen.or(under).map(|zone| (zone, sides(drawn[zone])))
    }

    fn free_zones(&mut self, ui: &mut Ui) {
        let rect = ui.available_rect_before_wrap();
        let size = rect.size();
        let canvas = ui.allocate_rect(rect, Sense::click_and_drag());
        let unit = |at: Pos2| {
            let at = (at - rect.min) / size * FULL as f32;
            (at.x.round() as i32, at.y.round() as i32)
        };
        let place = |zone: &zones::Rect| {
            let corner = |x: i32, y: i32| rect.min + vec2(x as f32, y as f32) / FULL as f32 * size;
            Rect::from_two_pos(corner(zone.left, zone.top), corner(zone.right, zone.bottom))
        };
        let mut lines = (None, None);
        if canvas.drag_started()
            && let Some(at) = ui.input(|input| input.pointer.press_origin())
        {
            let drawn: Vec<Rect> = self.zones.iter().map(place).collect();
            self.drag = self.free_at(&drawn, at).map(|(zone, sides)| {
                let start = self.zones[zone];
                self.undo.push(self.zones.clone());
                self.chosen = vec![zone];
                Drag::Free(Pull { zone, start, sides }, unit(at))
            });
        }
        if let Some(Drag::Free(pull, from)) = &self.drag
            && canvas.dragged()
            && let Some(at) = canvas.interact_pointer_pos().map(unit)
        {
            let by = (at.0 - from.0, at.1 - from.1);
            // Ctrl lets it go past the other zones without stopping
            let reach = if ui.input(|input| input.modifiers.ctrl) {
                (0, 0)
            } else {
                self.pixels(12, 12)
            };
            let least = self.least();
            lines = edit::pull(&mut self.zones, *pull, by, reach, least);
        }
        if canvas.drag_stopped() {
            if self.undo.last() == Some(&self.zones) {
                self.undo.pop();
            }
            self.drag = None;
        }
        let drawn: Vec<Rect> = self.zones.iter().map(place).collect();
        let pointer = ui.ctx().pointer_latest_pos().filter(|_| canvas.hovered());
        let under = pointer.and_then(|at| self.free_at(&drawn, at));
        if canvas.clicked() {
            self.chosen = under.map(|under| under.0).into_iter().collect();
        }
        let sides = match &self.drag {
            Some(Drag::Free(pull, _)) => Some(pull.sides),
            _ => under.map(|under| under.1),
        };
        if let Some(sides) = sides {
            ui.ctx().set_cursor_icon(match sides {
                (0, 0) => CursorIcon::Move,
                (_, 0) => CursorIcon::ResizeHorizontal,
                (0, _) => CursorIcon::ResizeVertical,
                (x, y) if x == y => CursorIcon::ResizeNwSe,
                _ => CursorIcon::ResizeNeSw,
            });
        }
        let mut order = zones::back_to_front(&self.zones);
        if let Some(chosen) = self.chosen.first() {
            order.retain(|zone| zone != chosen);
            order.push(*chosen);
        }
        let mut remove = None;
        for zone in order {
            let is_chosen = self.chosen.contains(&zone);
            if self.free_zone(ui, zone, drawn[zone], is_chosen) {
                remove = Some(zone);
            }
        }
        if let Some(zone) = remove {
            self.chosen = vec![zone];
            self.remove_chosen();
        }
        let pen = Stroke::new(1.5, ACCENT);
        if let Some(x) = lines.0 {
            let x = rect.left() + x as f32 / FULL as f32 * size.x;
            ui.painter().vline(x, rect.y_range(), pen);
        }
        if let Some(y) = lines.1 {
            let y = rect.top() + y as f32 / FULL as f32 * size.y;
            ui.painter().hline(rect.x_range(), y, pen);
        }
    }

    /// Draws it. Gives if its cross was clicked.
    fn free_zone(&self, ui: &mut Ui, zone: usize, rect: Rect, is_chosen: bool) -> bool {
        let (fill, line) = if is_chosen {
            (FREE_CHOSEN, Stroke::new(2.0, ACCENT))
        } else {
            (FREE, Stroke::new(1.0, DIM))
        };
        let painter = ui.painter();
        painter.rect(rect, 3.0, fill, line, StrokeKind::Inside);
        let center = rect.center();
        let is_low = rect.height() < 100.0;
        let size = if is_low { 20.0 } else { 44.0 };
        let up = if is_low { 0.0 } else { 14.0 };
        painter.text(
            center - vec2(0.0, up),
            Align2::CENTER_CENTER,
            zone + 1,
            FontId::proportional(size),
            TEXT,
        );
        if !is_low {
            let (area, zone) = (self.monitor.area, self.zones[zone]);
            let pixels = |parts: i32, all: i32| (parts * all + FULL / 2) / FULL;
            painter.text(
                center + vec2(0.0, 22.0),
                Align2::CENTER_CENTER,
                format!(
                    "{} × {}",
                    pixels(zone.width(), area.width()),
                    pixels(zone.height(), area.height())
                ),
                FontId::proportional(15.0),
                TEXT,
            );
        }
        let corner = rect.right_top() + vec2(-24.0, 24.0);
        let button = Rect::from_center_size(corner, vec2(28.0, 28.0));
        let response = ui.interact(button, Id::new(("remove", zone)), Sense::click());
        if response.hovered() {
            ui.painter().rect_filled(button, 5.0, GRIP);
        }
        super::paint_icon(ui, button, super::icons::CLOSE, 18.0, TEXT);
        response
            .on_hover_text("Delete this zone")
            .on_hover_cursor(CursorIcon::PointingHand)
            .clicked()
    }

    fn canvas(&mut self, ui: &mut Ui, space: i32) {
        let area = self.monitor.area;
        let (width, height) = (area.width().max(1) as f32, area.height().max(1) as f32);
        let room = ui.available_size();
        let scale = (room.x / width).min(room.y / height);
        let size = vec2(width, height) * scale;
        let left = ui.cursor().left() + (room.x - size.x) / 2.0;
        let rect = Rect::from_min_size(pos2(left, ui.cursor().top()), size);
        let canvas = ui.allocate_rect(rect, Sense::click_and_drag());
        let painter = ui.painter_at(rect);

        let unit = |at: Pos2| {
            let at = (at - rect.min) / size * FULL as f32;
            (at.x as i32, at.y as i32)
        };
        let reach = (
            (9.0 / size.x * FULL as f32) as i32,
            (9.0 / size.y * FULL as f32) as i32,
        );
        let over = |zones: &[zones::Rect], (x, y): (i32, i32)| {
            zones.iter().position(|zone| {
                (zone.left..zone.right).contains(&x) && (zone.top..zone.bottom).contains(&y)
            })
        };
        let pointer = ui
            .ctx()
            .pointer_latest_pos()
            .filter(|at| rect.contains(*at));
        let hover = pointer.filter(|_| canvas.hovered()).map(unit);
        let line = hover.and_then(|(x, y)| edit::line_at(&self.zones, x, y, reach));

        if canvas.drag_started() {
            let from = ui.input(|input| input.pointer.press_origin()).map(unit);
            let grabbed = from.and_then(|(x, y)| edit::line_at(&self.zones, x, y, reach));
            self.chosen.clear();
            self.drag = if let Some(line) = grabbed {
                self.remember();
                Some(Drag::Line(line))
            } else {
                from.and_then(|from| over(&self.zones, from))
                    .map(Drag::Zones)
            };
        }
        if canvas.dragged()
            && let Some(at) = canvas
                .interact_pointer_pos()
                .map(|at| unit(at.clamp(rect.min, rect.max)))
        {
            match &mut self.drag {
                Some(Drag::Line(line)) => {
                    let to = if line.upright { at.0 } else { at.1 };
                    // the line itself is not one to hit
                    let others: Vec<zones::Rect> = self.undo.last().cloned().unwrap_or_default();
                    let to = edit::snap(&others, line.upright, to);
                    edit::move_line(&mut self.zones, line, to);
                }
                Some(Drag::Zones(from)) => {
                    let last = at.0.min(FULL - 1);
                    if let Some(to) = over(&self.zones, (last, at.1.min(FULL - 1))) {
                        self.chosen = edit::closure(&self.zones, &[*from, to]);
                    }
                }
                _ => {}
            }
        }
        if canvas.drag_stopped() {
            if matches!(self.drag, Some(Drag::Line(_))) && self.undo.last() == Some(&self.zones) {
                self.undo.pop();
            }
            self.drag = None;
            if self.chosen.len() < 2 {
                self.chosen.clear();
            }
        }

        // the zones as they will be, with the gaps
        let full = zones::Rect::new(0, 0, area.width(), area.height());
        let places = Layout::Custom(self.zones.clone()).zones(full, space);
        let drawn = |zone: &zones::Rect| {
            let corner = |x: i32, y: i32| rect.min + vec2(x as f32, y as f32) * scale;
            Rect::from_two_pos(corner(zone.left, zone.top), corner(zone.right, zone.bottom))
        };
        for (number, place) in places.iter().enumerate() {
            let zone = drawn(place).shrink(1.0);
            let fill = if self.chosen.contains(&number) {
                CHOSEN
            } else {
                FILL
            };
            painter.rect_filled(zone, 3.0, fill);
            let center = zone.center();
            // in a low zone the buttons take the middle
            let is_low = zone.height() <= 110.0;
            let (at, align, size) = if is_low {
                (zone.min + vec2(8.0, 4.0), Align2::LEFT_TOP, 14.0)
            } else {
                (center - vec2(0.0, 26.0), Align2::CENTER_CENTER, 44.0)
            };
            painter.text(at, align, number + 1, FontId::proportional(size), TEXT);
            if zone.width() > 90.0 && !is_low {
                painter.text(
                    center + vec2(0.0, 8.0),
                    Align2::CENTER_CENTER,
                    format!("{} × {}", place.width(), place.height()),
                    FontId::proportional(15.0),
                    TEXT,
                );
            }
        }

        // something to grab in the middle of each line
        for side in edit::sides(&self.zones) {
            let (across, along) = (side.at, i32::midpoint(side.from, side.to));
            let (x, y) = if side.upright {
                (across, along)
            } else {
                (along, across)
            };
            let center = rect.min + vec2(x as f32, y as f32) / FULL as f32 * size;
            painter.circle(center, 14.0, GRIP, Stroke::new(1.0, DIM));
            for apart in [-3.0, 3.0] {
                let (from, to) = if side.upright {
                    (vec2(apart, -5.0), vec2(apart, 5.0))
                } else {
                    (vec2(-5.0, apart), vec2(5.0, apart))
                };
                painter.line_segment([center + from, center + to], Stroke::new(2.0, TEXT));
            }
        }

        let mark = |upright: bool, at: i32, from: i32, to: i32| {
            let place = |across: i32, along: i32| {
                let (x, y) = if upright {
                    (across, along)
                } else {
                    (along, across)
                };
                rect.min + vec2(x as f32, y as f32) / FULL as f32 * size
            };
            painter.line_segment([place(at, from), place(at, to)], Stroke::new(3.0, ACCENT));
        };
        if self.chosen.len() > 1 && self.drag.is_none() {
            let around = zones::around(&places, &self.chosen).map(|zone| drawn(&zone));
            if let Some(around) = around {
                let button = Rect::from_center_size(around.center(), vec2(90.0, 34.0));
                if super::add_at(ui, button, primary("Merge")).clicked() {
                    self.remember();
                    edit::merge(&mut self.zones, &std::mem::take(&mut self.chosen));
                } else if canvas.clicked() {
                    self.chosen.clear();
                }
            }
        } else if let Some(Drag::Line(line)) = &self.drag {
            mark(line.upright, line.at, line.from, line.to);
            ui.ctx().set_cursor_icon(resize(line.upright));
        } else if self.drag.is_none() {
            let mut split = None;
            for (number, place) in places.iter().enumerate() {
                if self.zones.len() >= MOST_ZONES {
                    break;
                }
                for (upright, button) in split_buttons(drawn(place)) {
                    let zone = self.zones[number];
                    let (at, from, to) = if upright {
                        (i32::midpoint(zone.left, zone.right), zone.top, zone.bottom)
                    } else {
                        (i32::midpoint(zone.top, zone.bottom), zone.left, zone.right)
                    };
                    let mut tried = self.zones.clone();
                    if !edit::split(&mut tried, number, upright, at) {
                        continue;
                    }
                    let response = split_button(ui, button, number, upright);
                    if response.hovered() {
                        mark(upright, at, from, to);
                    }
                    if response.clicked() {
                        split = Some(tried);
                        self.upright = upright;
                    }
                }
            }
            if let Some(split) = split {
                self.remember();
                self.zones = split;
            } else if let Some(line) = line {
                mark(line.upright, line.at, line.from, line.to);
                ui.ctx().set_cursor_icon(resize(line.upright));
            } else if let Some((x, y)) = hover
                && let Some(zone) = over(&self.zones, (x, y))
                && self.zones.len() < MOST_ZONES
            {
                let upright = self.upright != ui.input(|input| input.modifiers.shift);
                let at = edit::snap(&self.zones, upright, if upright { x } else { y });
                let place = self.zones[zone];
                let mut tried = self.zones.clone();
                if edit::split(&mut tried, zone, upright, at) {
                    let (from, to) = if upright {
                        (place.top, place.bottom)
                    } else {
                        (place.left, place.right)
                    };
                    mark(upright, at, from, to);
                    if canvas.clicked() {
                        self.remember();
                        self.zones = tried;
                    }
                }
            }
        }
    }
}

/// Where the two buttons go in a zone: next to each other, or over each other in a narrow one.
fn split_buttons(zone: Rect) -> [(bool, Rect); 2] {
    let wide = zone.width() >= 280.0;
    let size = if wide {
        vec2(122.0, 32.0)
    } else {
        vec2(38.0, 30.0)
    };
    let apart = size + vec2(8.0, 6.0);
    // under the number and the size
    let below = if zone.height() > 108.0 { 42.0 } else { 0.0 };
    let center = zone.center() + vec2(0.0, below);
    if zone.width() >= apart.x * 2.0 {
        let half = vec2(apart.x / 2.0, 0.0);
        return [
            (true, Rect::from_center_size(center - half, size)),
            (false, Rect::from_center_size(center + half, size)),
        ];
    }
    let half = vec2(0.0, apart.y / 2.0);
    let center = center + vec2(0.0, if below > 0.0 { 14.0 } else { 0.0 });
    [
        (true, Rect::from_center_size(center - half, size)),
        (false, Rect::from_center_size(center + half, size)),
    ]
}

/// Shows a zone with the line that it will get.
fn split_button(ui: &Ui, rect: Rect, zone: usize, upright: bool) -> Response {
    let response = ui.interact(rect, Id::new(("split", zone, upright)), Sense::click());
    let (fill, line) = if response.hovered() {
        (CHOSEN, ACCENT)
    } else {
        (Color32::from_rgb(0x2B, 0x34, 0x42), LINE)
    };
    let painter = ui.painter();
    painter.rect(rect, 5.0, fill, Stroke::new(1.0, line), StrokeKind::Inside);
    let (name, about) = if upright {
        ("Side by side", "Split into left and right")
    } else {
        ("Stacked", "Split into top and bottom")
    };
    let text = rect.width() > 60.0;
    let middle = if text {
        rect.left_center() + vec2(20.0, 0.0)
    } else {
        rect.center()
    };
    let icon = Rect::from_center_size(middle, vec2(18.0, 14.0));
    let pen = Stroke::new(1.5, TEXT);
    painter.rect_stroke(icon, 2.0, pen, StrokeKind::Inside);
    if upright {
        painter.vline(icon.center().x, icon.y_range(), pen);
    } else {
        painter.hline(icon.x_range(), icon.center().y, pen);
    }
    if text {
        let at = rect.left_center() + vec2(36.0, 0.0);
        let font = FontId::proportional(13.0);
        painter.text(at, Align2::LEFT_CENTER, name, font, TEXT);
    }
    response
        .on_hover_text(about)
        .on_hover_cursor(CursorIcon::PointingHand)
}

fn resize(upright: bool) -> CursorIcon {
    if upright {
        CursorIcon::ResizeHorizontal
    } else {
        CursorIcon::ResizeVertical
    }
}
