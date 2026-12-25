//! The screen for a new version. It looks like the introduction, and opens once for each version.

use eframe::egui::{
    Align2, FontId, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder,
    ViewportCommand, pos2, vec2,
};

use super::{ACCENT, BACK, CARD, DIM, LINE, Page, TEXT, View, card, primary, tell};
use crate::release::{Point, Version};
use crate::{launch, update};

const STEPS: [(&str, &str); 3] = [
    ("Download it", "Get the zip from the release page."),
    (
        "Quit this version",
        "Right-click its icon next to the clock, and then click Quit.",
    ),
    (
        "Replace the file",
        "Put the new BorderlessWM.exe in the place of the old one, and open it.",
    ),
];

fn point(ui: &mut Ui, point: &Point) {
    ui.horizontal_top(|ui| {
        ui.label(RichText::new("•").color(ACCENT));
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            if !point.name.is_empty() {
                ui.label(RichText::new(&point.name).strong());
            }
            if !point.text.is_empty() {
                let color = if point.name.is_empty() { TEXT } else { DIM };
                ui.label(RichText::new(&point.text).color(color));
            }
        });
    });
}

/// How the new version gets in.
fn steps(ui: &mut Ui) {
    let width = (ui.available_width() - 28.0) / 3.0;
    let (all, _) = ui.allocate_exact_size(vec2(ui.available_width(), 104.0), Sense::hover());
    for (index, (name, about)) in STEPS.into_iter().enumerate() {
        let left = all.left() + index as f32 * (width + 14.0);
        let rect = Rect::from_min_size(pos2(left, all.top()), vec2(width, all.height()));
        let line = Stroke::new(1.0, LINE);
        ui.painter().rect(rect, 8.0, CARD, line, StrokeKind::Inside);
        let number = rect.min + vec2(27.0, 27.0);
        ui.painter().circle_filled(number, 11.0, ACCENT);
        let center = Align2::CENTER_CENTER;
        let font = FontId::proportional(13.0);
        let text = (index + 1).to_string();
        ui.painter().text(number, center, text, font, BACK);
        let at = number + vec2(20.0, 0.0);
        let font = FontId::proportional(15.0);
        ui.painter().text(at, Align2::LEFT_CENTER, name, font, TEXT);
        let below = rect.shrink(16.0).with_min_y(number.y + 19.0);
        let mut below = ui.new_child(UiBuilder::new().max_rect(below));
        below.label(RichText::new(about).color(DIM).size(13.0));
    }
}

impl View {
    /// With the page that it goes back to. Without one, the window was opened for this only.
    pub fn open_news(&mut self, from: Option<Page>) {
        let from = from.filter(|from| *from != Page::News);
        self.news_from = from.or(self.news_from);
        self.news = update::news();
        self.page = Page::News;
        tell(update::ASK, update::SHOWN, 0);
    }

    fn close_news(&mut self, ui: &Ui) {
        match self.news_from.take() {
            Some(page) => {
                self.page = page;
                self.list_windows();
            }
            None => ui.ctx().send_viewport_cmd(ViewportCommand::Close),
        }
    }

    pub fn news_page(&mut self, ui: &mut Ui) {
        let Some(release) = self.news.release.clone() else {
            // it was put in or taken back in the meantime
            self.news_from = Some(self.news_from.unwrap_or(Page::Windows));
            self.close_news(ui);
            return;
        };
        ui.add_space(28.0);
        ui.vertical_centered(|ui| {
            let title = format!("BorderlessWM {} is here", release.version);
            ui.label(RichText::new(title).strong().size(26.0));
            let own = format!("You have {} now", Version::own());
            ui.label(RichText::new(own).color(DIM));
        });
        ui.add_space(20.0);
        // the steps and the buttons stay in sight
        let most = (ui.available_height() - 240.0).max(90.0);
        if !release.points.is_empty() {
            card(ui, |ui| {
                ui.label(RichText::new("What is new").color(DIM).size(13.0));
                ui.add_space(2.0);
                let list = ScrollArea::vertical().max_height(most - 50.0);
                list.show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 10.0;
                    for new in &release.points {
                        point(ui, new);
                    }
                });
            });
            ui.add_space(14.0);
        }
        steps(ui);
        ui.add_space(12.0);
        ui.vertical_centered(|ui| {
            let about = "Your settings, layouts and profiles stay.";
            ui.label(RichText::new(about).color(DIM).size(12.0));
        });
        ui.add_space(12.0);
        let (mut skips, mut later, mut opens) = (false, false, false);
        ui.horizontal(|ui| {
            // about as wide as the three buttons
            ui.add_space((ui.available_width() - 370.0) / 2.0);
            let skip = ui.button("Skip this version");
            skips = skip
                .on_hover_text("You can still find it in Settings > General")
                .clicked();
            let wait = ui.button("Later");
            later = wait
                .on_hover_text("It stays in the menu of the icon next to the clock")
                .clicked();
            opens = ui.add(primary("Open the release page")).clicked();
        });
        if opens {
            launch::browse(release.page());
        }
        if skips {
            tell(update::ASK, update::SKIP, 0);
        }
        if skips || later {
            self.close_news(ui);
        }
    }
}
