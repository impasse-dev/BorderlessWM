//! What a right click on the icon next to the clock opens: all layouts, the setups, two switches and
//! three buttons. This has the places of everything and the keys, and no Windows calls.

use crate::zones::{Direction, Layout, Rect};

/// All sizes are for a screen at 100 %.
pub const WIDTH: i32 = 312;
const PAD: i32 = 14;
const GAP: i32 = 6;
const COLUMNS: usize = 3;
const TILE: (i32, i32) = (90, 70);
const LINE: i32 = 34;
const BUTTON: i32 = 32;
/// the rest is in the window of the app
pub const MOST_SETUPS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Layout(usize),
    Setup(usize),
    Snapping(bool),
    All(bool),
    /// the screen for the new version
    News,
    Open,
    Settings,
    Quit,
}

pub struct Tile {
    pub number: usize,
    pub name: String,
    pub layout: Layout,
}

/// What the panel shows.
pub struct Now {
    pub tiles: Vec<Tile>,
    /// their names
    pub setups: Vec<String>,
    /// on the monitor that the panel is on
    pub layout: usize,
    pub snapping: bool,
    pub all: bool,
    /// a new version that the user can get
    pub news: Option<String>,
}

pub struct Item {
    pub place: Rect,
    pub choice: Choice,
}

impl Now {
    /// From the top to the bottom.
    pub fn items(&self) -> Vec<Item> {
        let mut items = Vec::new();
        let mut add = |place, choice| items.push(Item { place, choice });
        for (index, tile) in self.tiles.iter().enumerate() {
            let (column, row) = (index % COLUMNS, index / COLUMNS);
            let left = PAD + column as i32 * (TILE.0 + GAP + 1);
            let top = PAD + row as i32 * (TILE.1 + GAP);
            let place = Rect::new(left, top, left + TILE.0, top + TILE.1);
            add(place, Choice::Layout(tile.number));
        }
        for number in 0..self.setups.len() {
            // two next to each other
            let width = (WIDTH - 2 * PAD - GAP) / 2;
            let left = PAD + (number % 2) as i32 * (width + GAP);
            let top = self.under_tiles() + (number / 2) as i32 * (BUTTON + GAP);
            let place = Rect::new(left, top, left + width, top + BUTTON);
            add(place, Choice::Setup(number));
        }
        let mut top = self.switches();
        for choice in [Choice::Snapping(!self.snapping), Choice::All(!self.all)] {
            add(Rect::new(PAD, top, WIDTH - PAD, top + LINE), choice);
            top += LINE;
        }
        if self.news.is_some() {
            add(
                Rect::new(PAD, top + 6, WIDTH - PAD, top + 6 + BUTTON),
                Choice::News,
            );
        }
        let top = self.line() + 9;
        // all three are as wide, so that the words stand under the columns
        for (column, choice) in [Choice::Open, Choice::Settings, Choice::Quit]
            .into_iter()
            .enumerate()
        {
            let left = PAD + column as i32 * (TILE.0 + GAP + 1);
            add(Rect::new(left, top, left + TILE.0, top + BUTTON), choice);
        }
        items
    }

    fn under_tiles(&self) -> i32 {
        let rows = self.tiles.len().div_ceil(COLUMNS) as i32;
        PAD + rows * (TILE.1 + GAP)
    }

    fn switches(&self) -> i32 {
        self.under_tiles() + self.setups.len().div_ceil(2) as i32 * (BUTTON + GAP) + 4
    }

    /// The line over the buttons.
    pub fn line(&self) -> i32 {
        let news = if self.news.is_some() { BUTTON + 8 } else { 0 };
        self.switches() + 2 * LINE + news + 8
    }

    pub fn news_name(&self) -> String {
        format!(
            "See what is new in {}",
            self.news.as_deref().unwrap_or_default()
        )
    }

    pub fn height(&self) -> i32 {
        self.line() + 9 + BUTTON + PAD
    }

    /// The panel stays open, and shows what was chosen.
    pub fn choose(&mut self, choice: Choice) {
        match choice {
            Choice::Layout(number) => self.layout = number,
            Choice::Snapping(on) => self.snapping = on,
            Choice::All(on) => self.all = on,
            Choice::Setup(_) | Choice::News | Choice::Open | Choice::Settings | Choice::Quit => {}
        }
    }
}

pub fn item_at(items: &[Item], x: i32, y: i32) -> Option<usize> {
    let is_in = |place: Rect| {
        (place.left..place.right).contains(&x) && (place.top..place.bottom).contains(&y)
    };
    items.iter().position(|item| is_in(item.place))
}

/// The item for an arrow key: in the same row, or in the next one.
pub fn step(items: &[Item], from: Option<usize>, direction: Direction) -> usize {
    let Some((from, old)) = from.and_then(|from| Some((from, items.get(from)?.place))) else {
        return 0;
    };
    let away = |place: Rect| {
        let across = (place.left + place.right - old.left - old.right).abs();
        match direction {
            Direction::Left if place.top == old.top => (old.left - place.left, 0),
            Direction::Right if place.top == old.top => (place.left - old.left, 0),
            Direction::Up => (old.top - place.top, across),
            Direction::Down => (place.top - old.top, across),
            _ => (0, 0),
        }
    };
    let ways = items.iter().map(|item| away(item.place)).enumerate();
    let next = ways
        .filter(|(_, (far, _))| *far > 0)
        .min_by_key(|way| way.1);
    next.map_or(from, |next| next.0)
}

/// Where the panel opens: over the mouse, and never outside of the area.
pub fn place(area: Rect, (x, y): (i32, i32), (width, height): (i32, i32), margin: i32) -> Rect {
    let left = (x - width / 2)
        .min(area.right - margin - width)
        .max(area.left + margin);
    let over = y.min(area.bottom) - margin - height;
    let top = if over >= area.top {
        over
    } else {
        // the taskbar is at the top or at a side
        y.max(area.top) + margin
    };
    let top = top.min(area.bottom - margin - height).max(area.top);
    Rect::new(left, top, left + width, top + height)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now(count: usize) -> Now {
        let tile = |number| Tile {
            number,
            name: "Layout".into(),
            layout: Layout::Columns(vec![1, 1]),
        };
        Now {
            tiles: (0..count).map(tile).collect(),
            setups: Vec::new(),
            layout: 1,
            snapping: true,
            all: false,
            news: None,
        }
    }

    #[test]
    fn everything_has_its_place() {
        for count in [1, 3, 7, 10] {
            let now = now(count);
            let items = now.items();
            assert_eq!(items.len(), count + 5);
            for (index, item) in items.iter().enumerate() {
                let place = item.place;
                assert!(place.left >= PAD && place.right <= WIDTH - PAD);
                assert!(place.bottom <= now.height() - PAD);
                let (x, y) = place.center();
                assert_eq!(item_at(&items, x as i32, y as i32), Some(index));
            }
        }
    }

    #[test]
    fn setups_go_below_the_layouts() {
        let mut now = now(7);
        let height = now.height();
        now.setups = ["One", "Two", "Three"].map(String::from).into();
        let items = now.items();
        assert_eq!(items[9].choice, Choice::Setup(2));
        assert_eq!(now.height(), height + 2 * (BUTTON + GAP));
        assert!(items[6].place.bottom < items[7].place.top);
        assert!(items[8].place.right <= WIDTH - PAD);
        assert!(items[9].place.bottom < items[10].place.top);
        assert_eq!(step(&items, Some(6), Direction::Down), 7);
        assert_eq!(step(&items, Some(7), Direction::Right), 8);
        assert_eq!(step(&items, Some(7), Direction::Down), 9);
    }

    #[test]
    fn news_goes_over_the_buttons() {
        let mut now = now(7);
        let height = now.height();
        now.news = Some("1.2.3".into());
        let items = now.items();
        assert_eq!((items.len(), items[9].choice), (13, Choice::News));
        assert_eq!(now.news_name(), "See what is new in 1.2.3");
        assert_eq!(now.height(), height + items[9].place.height() + 8);
        assert!(items[8].place.bottom <= items[9].place.top);
        assert!(items[9].place.bottom <= now.line() && now.line() < items[10].place.top);
        assert_eq!(step(&items, Some(8), Direction::Down), 9);
        assert_eq!(step(&items, Some(9), Direction::Down), 11);
    }

    #[test]
    fn a_choice_shows() {
        let mut now = now(3);
        now.choose(Choice::Snapping(false));
        now.choose(Choice::Layout(2));
        assert_eq!((now.snapping, now.layout), (false, 2));
        assert_eq!(now.items()[3].choice, Choice::Snapping(true));
    }

    #[test]
    fn the_arrow_keys_reach_everything() {
        let items = now(7).items();
        let go = |from, direction| step(&items, Some(from), direction);
        assert_eq!(step(&items, None, Direction::Down), 0);
        assert_eq!(go(0, Direction::Right), 1);
        assert_eq!(go(0, Direction::Down), 3);
        assert_eq!(go(6, Direction::Down), 7);
        assert_eq!(go(7, Direction::Down), 8);
        assert_eq!(go(8, Direction::Down), 10);
        assert_eq!(go(10, Direction::Right), 11);
        assert_eq!(go(11, Direction::Down), 11);
        assert_eq!(go(8, Direction::Up), 7);
    }

    #[test]
    fn it_stays_on_the_screen() {
        let area = Rect::new(0, 0, 3440, 1392);
        // the taskbar is at the bottom
        let at = place(area, (3300, 1420), (312, 400), 12);
        assert_eq!(at, Rect::new(3116, 980, 3428, 1380));
        // at the top
        let area = Rect::new(0, 48, 3440, 1440);
        let at = place(area, (3300, 20), (312, 400), 12);
        assert_eq!(at, Rect::new(3116, 60, 3428, 460));
        // on a small screen
        let at = place(Rect::new(0, 0, 600, 380), (590, 390), (312, 400), 12);
        assert_eq!(at, Rect::new(276, 0, 588, 400));
    }
}
