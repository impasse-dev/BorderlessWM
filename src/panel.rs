//! The panel at the top of the screen, with all layouts to drop a window on. No Windows calls.

use crate::zones::{self, Layout, Overlap, Rect};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tile {
    /// of the layout
    pub number: usize,
    pub place: Rect,
    pub zones: Vec<Rect>,
    /// without the lines between them, so that each place in a grid leads to a zone
    whole: Vec<Rect>,
    /// zones that are over each other need a line around them
    pub is_canvas: bool,
}

impl Tile {
    /// For the line around the layout that is in use.
    pub fn around(&self) -> Rect {
        let Rect {
            left,
            top,
            right,
            bottom,
        } = self.place;
        Rect::new(left - 4, top - 4, right + 4, bottom + 4)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Panel {
    pub place: Rect,
    pub tiles: Vec<Tile>,
    /// the layout that the monitor has now
    pub now: usize,
    /// the tile and the zone in it under the mouse
    pub chosen: Option<(usize, usize)>,
}

impl Panel {
    pub fn new<'a>(
        area: Rect,
        now: usize,
        layouts: impl Iterator<Item = (usize, &'a Layout)>,
    ) -> Self {
        let layouts: Vec<_> = layouts.collect();
        let count = layouts.len().max(1) as i32;
        let shape = f64::from(area.width()) / f64::from(area.height().max(1));
        let shape = shape.clamp(0.6, 2.4);
        // a tile, and a sixth of its height between tiles
        let most = f64::from(area.width()) * 0.94 / (f64::from(count) * (shape + 1.0 / 6.0) + 0.2);
        let height = (f64::from(area.height()) / 18.0)
            .clamp(48.0, 120.0)
            .min(most);
        let gap = (height / 6.0) as i32;
        let (width, height) = ((height * shape) as i32, height as i32);
        let all = count * (width + gap) + gap;
        let left = area.left + (area.width() - all) / 2;
        let top = area.top + gap;
        let place = Rect::new(left, top, left + all, top + height + 2 * gap);
        let tiles = layouts
            .into_iter()
            .enumerate()
            .map(|(index, (number, layout))| {
                let left = left + gap + index as i32 * (width + gap);
                let place = Rect::new(left, top + gap, left + width, top + gap + height);
                Tile {
                    number,
                    place,
                    zones: layout.zones(place, 2),
                    whole: layout.zones(place, 0),
                    is_canvas: layout.is_canvas(),
                }
            });
        Self {
            place,
            tiles: tiles.collect(),
            now,
            chosen: None,
        }
    }

    /// The panel shows before the mouse gets to it.
    pub fn is_near(&self, x: i32, y: i32) -> bool {
        let near = self.place.height();
        (self.place.left - near..self.place.right + near).contains(&x)
            && y < self.place.bottom + near
    }

    /// Also between the panel and the edge of the screen.
    pub fn has(&self, x: i32, y: i32) -> bool {
        (self.place.left..self.place.right).contains(&x) && y < self.place.bottom
    }

    pub fn choose(&mut self, x: i32, y: i32) {
        // zones are small here, so all of the panel leads to one
        let tile = self.tiles.iter().position(|tile| {
            let place = tile.place;
            (place.left..place.right).contains(&x) && y < self.place.bottom
        });
        self.chosen = tile.and_then(|tile| {
            let place = self.tiles[tile].place;
            let y = y.clamp(place.top, place.bottom - 1);
            let zone = zones::strictly_at(&self.tiles[tile].whole, x, y, Overlap::Smallest)?;
            Some((tile, zone))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zone_in_a_tile() {
        let layouts = [
            "columns 2",
            "rows 2",
            "canvas 0,0,10000,10000 2500,2500,7500,7500",
        ];
        let layouts: Vec<Layout> = layouts.into_iter().filter_map(Layout::parse).collect();
        let area = Rect::new(0, 0, 3440, 1400);
        let mut panel = Panel::new(area, 1, layouts.iter().enumerate());
        assert_eq!(panel.tiles.len(), 3);
        assert!((panel.place.left + panel.place.right - 3440).abs() <= 1);
        let mut hit = |tile: usize, x: i32, y: i32| {
            let place = panel.tiles[tile].place;
            let (x, y) = (place.width() * x / 100, place.height() * y / 100);
            panel.choose(place.left + x, place.top + y);
            panel.chosen
        };
        assert_eq!(hit(0, 80, 50), Some((0, 1)));
        assert_eq!(hit(1, 50, 90), Some((1, 1)));
        assert_eq!(hit(2, 50, 50), Some((2, 1)));
        assert_eq!(hit(2, 5, 50), Some((2, 0)));
        // at the top of the screen, over the panel
        assert_eq!(hit(0, 10, -30), Some((0, 0)));
    }

    #[test]
    fn many_layouts_fit() {
        let layout = Layout::Columns(vec![1, 1]);
        let area = Rect::new(0, 0, 1280, 700);
        let panel = Panel::new(area, 0, (0..10).map(|number| (number, &layout)));
        assert!(panel.place.left >= 0 && panel.place.right <= 1280);
    }
}
