//! Layouts and the choice of the next zone. No Windows calls, so it can be tested anywhere.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn covers(self, other: Self) -> bool {
        self.left <= other.left
            && self.top <= other.top
            && self.right >= other.right
            && self.bottom >= other.bottom
    }

    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    /// If no side is further away than this.
    pub fn is_near(self, other: Self, most: i32) -> bool {
        let near = |a: i32, b: i32| (a - b).abs() <= most;
        near(self.left, other.left)
            && near(self.top, other.top)
            && near(self.right, other.right)
            && near(self.bottom, other.bottom)
    }

    pub fn width(self) -> i32 {
        self.right - self.left
    }

    pub fn height(self) -> i32 {
        self.bottom - self.top
    }

    pub fn offset(self, x: i32, y: i32) -> Self {
        Self::new(self.left + x, self.top + y, self.right + x, self.bottom + y)
    }

    fn union(self, other: Self) -> Self {
        Self::new(
            self.left.min(other.left),
            self.top.min(other.top),
            self.right.max(other.right),
            self.bottom.max(other.bottom),
        )
    }

    fn contains(self, other: Self) -> bool {
        self.union(other) == self
    }

    fn has(self, x: i32, y: i32, margin: i32) -> bool {
        x >= self.left - margin
            && x < self.right + margin
            && y >= self.top - margin
            && y < self.bottom + margin
    }

    pub fn center(self) -> (f64, f64) {
        (
            f64::from(self.left + self.right) / 2.0,
            f64::from(self.top + self.bottom) / 2.0,
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Left,
    Up,
    Right,
    Down,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Layout {
    Columns(Vec<i32>),
    Rows(Vec<i32>),
    Grid(usize),
    Priority(usize),
    /// one half is split into two zones: the left one, or else the right one
    Split {
        left: bool,
    },
    /// drawn by the user, in parts of FULL
    Custom(Vec<Rect>),
    /// drawn by the user too, but the zones can overlap and leave parts of the screen free
    Canvas(Vec<Rect>),
}

/// The zone that wins where some are over each other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Overlap {
    #[default]
    Smallest,
    Largest,
    /// the common part is split between them
    Split,
    /// the one with its middle nearest to the mouse
    Nearest,
}

/// the size of the screen in a custom layout
pub const FULL: i32 = 10_000;

pub const MOST_ZONES: usize = 40;
/// how close to its edge the cursor may be to count as in a zone
const REACH: i32 = 20;

/// Zones 0 to 9 and a, as rows of cells. A zone can take more than one cell.
const PRIORITY: [(&[i32], &[&str]); 11] = [
    (&[100], &["0"]),
    (&[67, 33], &["01"]),
    (&[25, 50, 25], &["012"]),
    (&[25, 50, 25], &["012", "013"]),
    (&[25, 50, 25], &["012", "314"]),
    (&[25, 50, 25], &["012", "013", "415"]),
    (&[25, 50, 25], &["012", "314", "516"]),
    (&[25, 25, 25, 25], &["0123", "4125", "6127"]),
    (&[25, 25, 25, 25], &["0123", "4125", "6178"]),
    (&[25, 25, 25, 25], &["0123", "4156", "7189"]),
    (&[25, 25, 25, 25], &["0123", "4156", "789a"]),
];

impl Layout {
    /// "columns 3" is three equal columns, "columns 30 40 30" gives their shares
    pub fn parse(text: &str) -> Option<Self> {
        let mut words = text.split_whitespace();
        let kind = words.next()?.to_ascii_lowercase();
        if kind == "zones" || kind == "canvas" {
            let make = if kind == "zones" {
                Self::Custom
            } else {
                Self::Canvas
            };
            let zones: Vec<Rect> = words.map(custom_zone).collect::<Option<_>>()?;
            return (1..=MOST_ZONES).contains(&zones.len()).then(|| make(zones));
        }
        if kind == "split" {
            let left = match words.next()?.to_ascii_lowercase().as_str() {
                "left" => true,
                "right" => false,
                _ => return None,
            };
            return words.next().is_none().then_some(Self::Split { left });
        }
        let numbers: Vec<i32> = words.map(|word| word.parse().ok()).collect::<Option<_>>()?;
        if numbers.iter().any(|number| !(1..=10_000).contains(number)) {
            return None;
        }
        let shares = || match numbers[..] {
            [] => None,
            [count] if count as usize <= MOST_ZONES => Some(vec![1; count as usize]),
            [_] => None,
            _ => (numbers.len() <= MOST_ZONES).then(|| numbers.clone()),
        };
        let count = || match numbers[..] {
            [count] if count as usize <= MOST_ZONES => Some(count as usize),
            _ => None,
        };
        match kind.as_str() {
            "columns" => shares().map(Self::Columns),
            "rows" => shares().map(Self::Rows),
            "grid" => count().map(Self::Grid),
            "priority" => count().map(Self::Priority),
            _ => None,
        }
    }

    pub fn name(&self) -> String {
        let shares = |one: &str, shares: &[i32]| {
            if shares.iter().all(|share| *share == shares[0]) {
                let many = if shares.len() == 1 { "" } else { "s" };
                format!("{} {one}{many}", shares.len())
            } else {
                let shares: Vec<String> = shares.iter().map(i32::to_string).collect();
                format!("{one}s {}", shares.join(" / "))
            }
        };
        match self {
            Self::Columns(columns) => shares("column", columns),
            Self::Rows(rows) => shares("row", rows),
            Self::Grid(4) => "Quarters".into(),
            Self::Priority(3) => "Wide middle".into(),
            Self::Priority(5) => "Wide middle, split sides".into(),
            Self::Split { left: true } => "2 left, 1 right".into(),
            Self::Split { left: false } => "1 left, 2 right".into(),
            Self::Grid(count) => format!("Grid of {count}"),
            Self::Priority(count) => format!("Priority grid of {count}"),
            Self::Custom(zones) => format!("Custom, {} zones", zones.len()),
            Self::Canvas(zones) => format!("Canvas, {} zones", zones.len()),
        }
    }

    pub fn is_own(&self) -> bool {
        matches!(self, Self::Custom(_) | Self::Canvas(_))
    }

    pub fn is_canvas(&self) -> bool {
        matches!(self, Self::Canvas(_))
    }

    /// If the zones are the same, however the layout is written.
    pub fn is_like(&self, other: &Self) -> bool {
        self.is_canvas() == other.is_canvas() && self.parts() == other.parts()
    }

    /// The zones in parts of FULL.
    pub fn parts(&self) -> Vec<Rect> {
        match self {
            Self::Custom(zones) | Self::Canvas(zones) => zones.clone(),
            _ => self.zones(Rect::new(0, 0, FULL, FULL), 0),
        }
    }

    pub fn zones(&self, area: Rect, space: i32) -> Vec<Rect> {
        match self {
            Self::Columns(columns) => {
                let cells = vec![(0..columns.len()).collect()];
                grid(area, space, columns, &[1], &cells)
            }
            Self::Rows(rows) => {
                let cells: Vec<Vec<usize>> = (0..rows.len()).map(|row| vec![row]).collect();
                grid(area, space, &[1], rows, &cells)
            }
            Self::Priority(count) if *count <= PRIORITY.len() => {
                let (columns, cells) = PRIORITY[count - 1];
                let cells: Vec<Vec<usize>> = cells
                    .iter()
                    .map(|row| row.chars().filter_map(|zone| zone.to_digit(16)))
                    .map(|row| row.map(|zone| zone as usize).collect())
                    .collect();
                grid(area, space, columns, &vec![1; cells.len()], &cells)
            }
            Self::Split { left } => {
                let cells = if *left {
                    [vec![0, 2], vec![1, 2]]
                } else {
                    [vec![0, 1], vec![0, 2]]
                };
                grid(area, space, &[1, 1], &[1, 1], &cells)
            }
            Self::Custom(zones) | Self::Canvas(zones) => {
                // the zones of a canvas are exactly where the user put them
                let space = if self.is_canvas() { 0 } else { space };
                let line = |size: i32, at: i32, inward: i32| {
                    let gap = if at == 0 || at == FULL {
                        space
                    } else {
                        space / 2
                    };
                    (i64::from(size) * i64::from(at) / i64::from(FULL)) as i32 + inward * gap
                };
                let (width, height) = (area.width(), area.height());
                let place = |zone: &Rect| {
                    Rect::new(
                        line(width, zone.left, 1),
                        line(height, zone.top, 1),
                        line(width, zone.right, -1),
                        line(height, zone.bottom, -1),
                    )
                };
                let places = zones.iter().map(place);
                places
                    .map(|zone| zone.offset(area.left, area.top))
                    .collect()
            }
            Self::Grid(count) | Self::Priority(count) => {
                let rows = count.isqrt();
                let columns = count.div_ceil(rows);
                // the last zone fills what is left of the last row
                let cells: Vec<Vec<usize>> = (0..rows)
                    .map(|row| (0..columns).map(move |column| row * columns + column))
                    .map(|row| row.map(|zone| zone.min(count - 1)).collect())
                    .collect();
                grid(area, space, &vec![1; columns], &vec![1; rows], &cells)
            }
        }
    }
}

/// "0,0,5000,10000" is the left half
fn custom_zone(text: &str) -> Option<Rect> {
    let sides: Vec<i32> = text
        .split(',')
        .map(|side| side.parse().ok())
        .collect::<Option<_>>()?;
    let [left, top, right, bottom] = sides[..] else {
        return None;
    };
    let inside = sides.iter().all(|side| (0..=FULL).contains(side));
    (inside && left < right && top < bottom).then(|| Rect::new(left, top, right, bottom))
}

fn edges(size: i32, shares: &[i32]) -> Vec<i32> {
    let total: i64 = shares.iter().map(|share| i64::from(*share)).sum();
    let mut sum = 0;
    let mut edges = vec![0];
    for share in shares {
        sum += i64::from(*share);
        edges.push((i64::from(size) * sum / total) as i32);
    }
    edges
}

fn grid(area: Rect, space: i32, columns: &[i32], rows: &[i32], cells: &[Vec<usize>]) -> Vec<Rect> {
    let (x, y) = (edges(area.width(), columns), edges(area.height(), rows));
    let count = cells.iter().flatten().max().map_or(0, |most| most + 1);
    let mut zones: Vec<Option<Rect>> = vec![None; count];
    let gap = |edge: usize, last: usize| {
        if edge == 0 || edge == last {
            space
        } else {
            space / 2
        }
    };
    for (row, line) in cells.iter().enumerate() {
        for (column, zone) in line.iter().enumerate() {
            let cell = Rect::new(
                x[column] + gap(column, columns.len()),
                y[row] + gap(row, rows.len()),
                x[column + 1] - gap(column + 1, columns.len()),
                y[row + 1] - gap(row + 1, rows.len()),
            );
            let zone = &mut zones[*zone];
            *zone = Some(zone.map_or(cell, |zone| zone.union(cell)));
        }
    }
    zones
        .into_iter()
        .flatten()
        .map(|zone| zone.offset(area.left, area.top))
        .collect()
}

/// If the sides around the content of a window are an even frame: the same at the left, the right and the
/// bottom, and at the top the same or nothing.
pub fn is_frame(sides: [i32; 4]) -> bool {
    const MOST: i32 = 24;
    let [left, top, right, bottom] = sides;
    let is_even = left == right && left == bottom && (top == 0 || top == left);
    is_even && (1..=MOST).contains(&left)
}

/// If at least one corner of a window is still where it was, or nearly. An app that only gets wider or narrower
/// keeps one, and one that gets out of being maximized does not.
pub fn keeps_corner(before: Rect, now: Rect) -> bool {
    const NEAR: i32 = 3;
    let near = |a: i32, b: i32| (a - b).abs() <= NEAR;
    (near(before.left, now.left) || near(before.right, now.right))
        && (near(before.top, now.top) || near(before.bottom, now.bottom))
}

/// The rectangle around some zones.
pub fn around(zones: &[Rect], chosen: &[usize]) -> Option<Rect> {
    let chosen = chosen.iter().filter_map(|zone| zones.get(*zone).copied());
    chosen.reduce(Rect::union)
}

/// The place for a window that does not get as small as its zone: it goes over the edges of the
/// zone that are inside the monitor, not over the edge of the monitor.
pub fn fit(zone: Rect, width: i32, height: i32, area: Rect) -> Rect {
    let start = |from: i32, to: i32, size: i32, first: i32, last: i32| {
        if from + size <= last {
            from
        } else {
            (to - size).max(first)
        }
    };
    let left = start(zone.left, zone.right, width, area.left, area.right);
    let top = start(zone.top, zone.bottom, height, area.top, area.bottom);
    Rect::new(left, top, left + width, top + height)
}

/// All zones inside the rectangle around these zones.
pub fn range(zones: &[Rect], from: &[usize], to: &[usize]) -> Vec<usize> {
    let Some(all) = around(zones, &[from, to].concat()) else {
        return Vec::new();
    };
    (0..zones.len())
        .filter(|zone| all.contains(zones[*zone]))
        .collect()
}

/// The zones for a window that is dragged to an edge or a corner of the screen: a corner gives
/// the zone there, the left and right give all zones on that side, and the top gives all zones.
pub fn edge(zones: &[Rect], screen: Rect, x: i32, y: i32) -> Option<Vec<usize>> {
    /// the cursor cannot go past the last pixel
    const NEAR: i32 = 2;
    let left = (screen.left..=screen.left + NEAR).contains(&x);
    let right = (screen.right - 1 - NEAR..screen.right).contains(&x);
    if !left && !right {
        let top = (screen.top..=screen.top + NEAR).contains(&y);
        return (top && (screen.left..screen.right).contains(&x))
            .then(|| (0..zones.len()).collect());
    }
    if !(screen.top..screen.bottom).contains(&y) {
        return None;
    }
    let all = around(zones, &(0..zones.len()).collect::<Vec<_>>())?;
    let on_side = |zone: &Rect| {
        if left {
            zone.left == all.left
        } else {
            zone.right == all.right
        }
    };
    let side: Vec<usize> = (0..zones.len()).filter(|z| on_side(&zones[*z])).collect();
    let corner = screen.height() / 5;
    if y < screen.top + corner {
        let first = side.into_iter().min_by_key(|zone| zones[*zone].top);
        return first.map(|zone| vec![zone]);
    }
    if y >= screen.bottom - corner {
        let last = side.into_iter().max_by_key(|zone| zones[*zone].bottom);
        return last.map(|zone| vec![zone]);
    }
    // rows go from one side to the other, so together they are the whole screen
    if side.len() > 1 && around(zones, &side)?.width() == all.width() {
        let near = side
            .into_iter()
            .min_by_key(|zone| (zones[*zone].center().1 - f64::from(y)).abs() as i32);
        return near.map(|zone| vec![zone]);
    }
    Some(range(zones, &side, &[]))
}

/// The corner or the middle of a side that is nearest, as -1, 0 or 1 across and down.
pub fn nearest_side(window: Rect, x: i32, y: i32) -> (i32, i32) {
    let middle = window.center();
    let far = |(across, down): &(i32, i32)| {
        let left = middle.0 + f64::from(across * window.width()) / 2.0 - f64::from(x);
        let top = middle.1 + f64::from(down * window.height()) / 2.0 - f64::from(y);
        left.hypot(top)
    };
    let sides = [-1, 0, 1].map(|across| [-1, 0, 1].map(|down| (across, down)));
    let sides = sides.into_iter().flatten().filter(|side| *side != (0, 0));
    sides
        .min_by(|a, b| far(a).total_cmp(&far(b)))
        .unwrap_or((1, 1))
}

/// Moves these sides of a window. The other sides stay, also at the smallest size.
pub fn with_side_moved(
    window: Rect,
    (across, down): (i32, i32),
    (x, y): (i32, i32),
    (width, height): (i32, i32),
) -> Rect {
    let mut place = window;
    match across {
        -1 => place.left = (window.left + x).min(window.right - width),
        1 => place.right = (window.right + x).max(window.left + width),
        _ => {}
    }
    match down {
        -1 => place.top = (window.top + y).min(window.bottom - height),
        1 => place.bottom = (window.bottom + y).max(window.top + height),
        _ => {}
    }
    place
}

/// The common part of all of these zones.
fn common(zones: &[Rect]) -> Option<Rect> {
    let both = |a: Rect, b: Rect| {
        Rect::new(
            a.left.max(b.left),
            a.top.max(b.top),
            a.right.min(b.right),
            a.bottom.min(b.bottom),
        )
    };
    zones.iter().copied().reduce(both)
}

/// The order to draw zones in, so that a small one is not behind a large one.
pub fn back_to_front(zones: &[Rect]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..zones.len()).collect();
    order.sort_by_key(|zone| -size(zones[*zone]));
    order
}

fn size(zone: Rect) -> i64 {
    i64::from(zone.width()) * i64::from(zone.height())
}

/// One of these zones, which are over each other at this place.
fn pick(zones: &[Rect], under: &[usize], x: i32, y: i32, overlap: Overlap) -> Option<usize> {
    let of = |zone: &usize| zones[*zone];
    match overlap {
        Overlap::Smallest => under.iter().min_by_key(|zone| size(of(zone))).copied(),
        // of equal ones the first
        Overlap::Largest => under
            .iter()
            .rev()
            .max_by_key(|zone| size(of(zone)))
            .copied(),
        Overlap::Split => {
            let grown = under.iter().map(|zone| {
                let zone = of(zone);
                let more = REACH / 2;
                Rect::new(
                    zone.left - more,
                    zone.top - more,
                    zone.right + more,
                    zone.bottom + more,
                )
            });
            let part = common(&grown.collect::<Vec<_>>())?;
            let (at, length) = if part.height() > part.width() {
                (y - part.top, part.height())
            } else {
                (x - part.left, part.width())
            };
            let count = under.len() as i32;
            let index = (at.max(0) * count / length.max(1)).min(count - 1);
            under.get(index as usize).copied()
        }
        Overlap::Nearest => {
            let far = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).powi(2) + (a.1 - b.1).powi(2);
            let mouse = (f64::from(x), f64::from(y));
            under.iter().copied().reduce(|best, zone| {
                let (a, b) = (of(&best), of(&zone));
                let closer = if far(a.center(), b.center()) > 75.0 {
                    far(b.center(), mouse) < far(a.center(), mouse)
                } else {
                    size(b) < size(a)
                };
                if closer { zone } else { best }
            })
        }
    }
}

/// Only the zone right under this place.
pub fn strictly_at(zones: &[Rect], x: i32, y: i32, overlap: Overlap) -> Option<usize> {
    let under: Vec<usize> = (0..zones.len())
        .filter(|zone| zones[*zone].has(x, y, 0))
        .collect();
    if under.is_empty() {
        return None;
    }
    pick(zones, &under, x, y, overlap)
}

/// Near the edge between zones this gives all of them, but only one of zones that overlap.
pub fn at(zones: &[Rect], x: i32, y: i32, overlap: Overlap) -> Vec<usize> {
    let near = |margin| -> Vec<usize> {
        (0..zones.len())
            .filter(|zone| zones[*zone].has(x, y, margin))
            .collect()
    };
    let close = near(REACH);
    if close.len() < 2 {
        return near(0);
    }
    let over = |a: usize, b: usize| {
        common(&[zones[a], zones[b]])
            .is_some_and(|part| part.width() > REACH && part.height() > REACH)
    };
    let overlaps = (0..close.len()).any(|a| (0..a).any(|b| over(close[a], close[b])));
    if overlaps {
        return pick(zones, &close, x, y, overlap).into_iter().collect();
    }
    close
}

/// Lower is better, None is not in this direction. Zones off to the side count as farther away.
pub fn cost(direction: Direction, from: (f64, f64), to: (f64, f64)) -> Option<f64> {
    let (x, y) = (to.0 - from.0, to.1 - from.1);
    let (ahead, aside) = match direction {
        Direction::Left => (-x, y),
        Direction::Up => (-y, x),
        Direction::Right => (x, y),
        Direction::Down => (y, x),
    };
    let slope = (aside / ahead).abs();
    (ahead > 0.0 && slope <= 10.0).then(|| ahead * (1.0 + 4.0 * slope * slope) / 4.0)
}

fn nearest(
    zones: &[Rect],
    skip: &[usize],
    from: (f64, f64),
    direction: Direction,
) -> Option<usize> {
    let costs = zones.iter().enumerate().filter_map(|(zone, rect)| {
        // the small part keeps zones apart that have the same center
        let (x, y) = rect.center();
        let center = (x + 0.001 * (zone + 1) as f64, y);
        let cost = cost(direction, from, center)?;
        (!skip.contains(&zone)).then_some((zone, cost))
    });
    costs.min_by(|a, b| a.1.total_cmp(&b.1)).map(|best| best.0)
}

/// Another zone instead of this one, which is the nearest, if both are next to the window and only
/// this one is taken. A zone that is straight ahead stays the one.
fn or_free(
    zones: &[Rect],
    skip: &[usize],
    taken: &[usize],
    from: Rect,
    nearest: usize,
    direction: Direction,
) -> usize {
    let is_flat = matches!(direction, Direction::Left | Direction::Right);
    // where it is on the way aside
    let span = |rect: Rect| {
        if is_flat {
            (rect.top, rect.bottom)
        } else {
            (rect.left, rect.right)
        }
    };
    // the side that faces the window
    let side = |rect: Rect| match direction {
        Direction::Left => rect.right,
        Direction::Up => rect.bottom,
        Direction::Right => rect.left,
        Direction::Down => rect.top,
    };
    let common = |a: Rect, b: Rect| {
        let (a, b) = (span(a), span(b));
        a.1.min(b.1) - a.0.max(b.0)
    };
    let length = |rect| span(rect).1 - span(rect).0;
    let is_next =
        |rect: Rect| 2 * common(rect, from) >= length(rect).min(length(from)) && length(from) > 0;
    let first = zones[nearest];
    let aside = (span(first).0 + span(first).1 - span(from).0 - span(from).1).abs() / 2;
    let is_ahead = 10 * aside <= length(from);
    if !taken.contains(&nearest) || is_ahead || !is_next(first) {
        return nearest;
    }
    let mut skip = skip.to_vec();
    skip.extend((0..zones.len()).filter(|zone| {
        let rect = zones[*zone];
        taken.contains(zone)
            || !is_next(rect)
            || (side(rect) - side(first)).abs() > REACH
            || common(rect, first) > 0
    }));
    self::nearest(zones, &skip, from.center(), direction).unwrap_or(nearest)
}

/// The same place on another monitor. Without its size it gets the same part of it.
pub fn between(place: Rect, from: Rect, to: Rect, keeps_size: bool) -> Rect {
    let part = |at: i32, old: i32, new: i32| {
        (i64::from(at) * i64::from(new) / i64::from(old.max(1))) as i32
    };
    let across = |at: i32| to.left + part(at - from.left, from.width(), to.width());
    let down = |at: i32| to.top + part(at - from.top, from.height(), to.height());
    let (left, top) = (across(place.left), down(place.top));
    if !keeps_size {
        return Rect::new(left, top, across(place.right), down(place.bottom));
    }
    let width = place.width().min(to.width());
    let height = place.height().min(to.height());
    let left = left.min(to.right - width).max(to.left);
    let top = top.min(to.bottom - height).max(to.top);
    Rect::new(left, top, left + width, top + height)
}

/// The next zone for an arrow key, if there is one on that side. Of two that are next to the window
/// it is one without other windows, which are in the zones that are taken.
pub fn step(
    zones: &[Rect],
    window: Rect,
    current: &[usize],
    taken: &[usize],
    direction: Direction,
) -> Option<usize> {
    let nearest = nearest(zones, current, window.center(), direction)?;
    let from = around(zones, current).unwrap_or(window);
    Some(or_free(zones, current, taken, from, nearest, direction))
}

/// The zone further down for a window in these zones. None if no zone reaches lower than they do.
pub fn lower(zones: &[Rect], current: &[usize], taken: &[usize]) -> Option<usize> {
    let from = around(zones, current)?;
    let skip = |zone: &usize| zones[*zone].bottom <= from.bottom + REACH;
    let skip: Vec<usize> = (0..zones.len()).filter(skip).collect();
    let nearest = nearest(zones, &skip, from.center(), Direction::Down)?;
    Some(or_free(zones, &skip, taken, from, nearest, Direction::Down))
}

/// The first zone on the other side of the area, for a window at its end.
pub fn again(
    zones: &[Rect],
    area: Rect,
    window: Rect,
    taken: &[usize],
    direction: Direction,
) -> Option<usize> {
    let (width, height) = (area.width(), area.height());
    let from = match direction {
        Direction::Left => window.offset(width, 0),
        Direction::Up => window.offset(0, height),
        Direction::Right => window.offset(-width, 0),
        Direction::Down => window.offset(0, -height),
    };
    step(zones, from, &[], taken, direction)
}

/// The zone for an arrow key. At the end it starts again on the other side.
pub fn next(
    zones: &[Rect],
    area: Rect,
    window: Rect,
    current: &[usize],
    taken: &[usize],
    direction: Direction,
) -> Option<usize> {
    step(zones, window, current, taken, direction).or_else(|| {
        let from = around(zones, current).unwrap_or(window);
        again(zones, area, from, taken, direction)
    })
}

/// A window that grows over more zones with the keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Growth {
    first: Vec<usize>,
    last: usize,
}

pub fn grow(
    zones: &[Rect],
    window: Rect,
    current: &[usize],
    growth: Option<Growth>,
    direction: Direction,
) -> Option<(Vec<usize>, Growth)> {
    let (from, skip) = match &growth {
        Some(growth) => (*zones.get(growth.last)?, vec![growth.last]),
        None => (window, current.to_vec()),
    };
    let last = nearest(zones, &skip, from.center(), direction)?;
    let first = match growth {
        Some(growth) => growth.first,
        None if current.is_empty() => vec![last],
        None => current.to_vec(),
    };
    let zones = range(zones, &first, &[last]);
    Some((zones, Growth { first, last }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use Direction::*;

    #[test]
    fn a_window_goes_to_another_monitor() {
        let (left, right) = (Rect::new(0, 0, 1000, 1000), Rect::new(1000, 0, 3000, 500));
        let window = Rect::new(500, 500, 1000, 1000);
        assert_eq!(
            between(window, left, right, false),
            Rect::new(2000, 250, 3000, 500)
        );
        assert_eq!(
            between(window, left, right, true),
            Rect::new(2000, 0, 2500, 500)
        );
        assert_eq!(
            between(Rect::new(2000, 250, 3000, 500), right, left, false),
            window
        );
    }

    #[test]
    fn one_of_the_zones_that_overlap() {
        let canvas = "canvas 0,0,6000,6000 4000,4000,10000,10000 4500,4500,5500,5500";
        let zones = zones(canvas, 16);
        // no space around the zones of a canvas
        assert_eq!((zones[0].left, zones[0].top), (0, 0));
        let (x, y) = zones[2].center();
        let (x, y) = (x as i32, y as i32);
        assert_eq!(at(&zones, x, y, Overlap::Smallest), [2]);
        assert_eq!(at(&zones, x, y, Overlap::Largest), [0]);
        assert_eq!(at(&zones, x + 5, y, Overlap::Nearest), [2]);
        assert_eq!(at(&zones, x, y, Overlap::Split), [1]);
        assert_eq!(at(&zones, 5, 5, Overlap::Largest), [0]);
        // a part of the screen without a zone
        assert!(at(&zones, zones[1].right - 9, 9, Overlap::Smallest).is_empty());
    }

    const AREA: Rect = Rect::new(0, 0, 3440, 1440);

    fn zones(layout: &str, space: i32) -> Vec<Rect> {
        Layout::parse(layout).unwrap().zones(AREA, space)
    }

    #[test]
    fn a_window_that_only_got_wider_keeps_a_corner() {
        let before = Rect::new(0, 0, 3440, 1392);
        for right in [3460, 3076] {
            assert!(keeps_corner(before, Rect::new(0, 0, right, 1392)));
        }
        assert!(keeps_corner(before, Rect::new(364, 0, 3440, 1392)));
        assert!(!keeps_corner(before, Rect::new(300, 200, 1500, 900)));
        assert!(!keeps_corner(before, Rect::new(300, 0, 1500, 900)));
    }

    #[test]
    fn a_frame_is_even() {
        assert!(is_frame([7, 0, 7, 7]) && is_frame([8; 4]));
        // a toolbar, a title bar, a line or nothing
        for other in [[0, 30, 0, 0], [7, 31, 7, 7], [0, 0, 0, 1], [0; 4], [90; 4]] {
            assert!(!is_frame(other));
        }
    }

    #[test]
    fn quarters_fill_the_screen() {
        let zones = zones("grid 4", 0);
        assert_eq!(
            zones,
            [
                Rect::new(0, 0, 1720, 720),
                Rect::new(1720, 0, 3440, 720),
                Rect::new(0, 720, 1720, 1440),
                Rect::new(1720, 720, 3440, 1440),
            ]
        );
    }

    #[test]
    fn space_is_the_same_everywhere() {
        let zones = zones("priority 3", 16);
        assert_eq!(
            zones,
            [
                Rect::new(16, 16, 852, 1424),
                Rect::new(868, 16, 2572, 1424),
                Rect::new(2588, 16, 3424, 1424),
            ]
        );
    }

    #[test]
    fn every_layout_has_its_zones() {
        for kind in ["columns", "rows", "grid", "priority"] {
            for count in 1..=12 {
                let zones = zones(&format!("{kind} {count}"), 16);
                assert_eq!(zones.len(), count, "{kind} {count}");
                assert!(zones.iter().all(|z| z.width() > 0 && z.height() > 0));
            }
        }
        assert_eq!(zones("columns 1 2 1", 0)[1], Rect::new(860, 0, 2580, 1440));
        let same = zones("zones 0,0,5000,10000 5000,0,10000,10000", 16);
        assert_eq!(same, zones("columns 2", 16));
        for bad in [
            "zones",
            "zones 1,2,3",
            "zones 5,0,1,9",
            "",
            "columns",
            "grid 0",
            "grid 2 2",
            "circle 3",
            "rows -1",
        ] {
            assert_eq!(Layout::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn arrows_go_around_the_quarters() {
        let zones = zones("grid 4", 0);
        let go = |from: usize, key| next(&zones, AREA, zones[from], &[from], &[], key);
        assert_eq!(go(1, Down), Some(3));
        assert_eq!(go(3, Up), Some(1));
        assert_eq!(go(1, Left), Some(0));
        assert_eq!(go(0, Down), Some(2));
        // from the edge to the other side
        assert_eq!(go(0, Left), Some(1));
        assert_eq!(go(3, Down), Some(1));
    }

    #[test]
    fn down_ends_at_the_lowest_zone() {
        let quarters = zones("grid 4", 0);
        assert_eq!(lower(&quarters, &[1], &[]), Some(3));
        assert_eq!(lower(&quarters, &[0, 1], &[]), Some(2));
        for lowest in [&[3][..], &[2, 3], &[0, 2], &[0, 1, 2, 3]] {
            assert_eq!(lower(&quarters, lowest, &[]), None);
        }
        // a high zone next to two others
        let split = zones("split left", 16);
        assert_eq!(lower(&split, &[0], &[]), Some(1));
        assert_eq!(
            (lower(&split, &[1], &[]), lower(&split, &[2], &[])),
            (None, None)
        );
        assert_eq!(lower(&zones("columns 3", 0), &[1], &[]), None);
    }

    #[test]
    fn a_free_zone_goes_first() {
        let split = zones("split left", 16);
        let go = |taken: &[usize], key| next(&split, AREA, split[2], &[2], taken, key);
        let usual = go(&[], Left).unwrap();
        let other = 1 - usual;
        assert_eq!(go(&[usual], Left), Some(other));
        assert_eq!(go(&[other], Left), Some(usual));
        assert_eq!(go(&[0, 1], Left), Some(usual));
        // also around the end
        let usual = go(&[], Right).unwrap();
        assert_eq!(go(&[usual], Right), Some(1 - usual));

        // straight ahead, or farther away
        let quarters = zones("grid 4", 16);
        let go = |from: usize, taken: &[usize], key| {
            next(&quarters, AREA, quarters[from], &[from], taken, key)
        };
        assert_eq!(go(0, &[1], Right), Some(1));
        assert_eq!(go(0, &[2], Down), Some(2));
        let columns = zones("columns 3", 0);
        let last = next(&columns, AREA, columns[0], &[0], &[1], Right);
        assert_eq!(last, Some(1));
        let rows = zones(
            "zones 0,0,5000,10000 5000,0,10000,3300 5000,3300,10000,6700 5000,6700,10000,10000",
            0,
        );
        assert_eq!(next(&rows, AREA, rows[0], &[0], &[2], Right), Some(2));

        // over both rows, and of another size
        let both = around(&quarters, &[0, 2]).unwrap();
        let usual = step(&quarters, both, &[0, 2], &[], Right).unwrap();
        let other = 4 - usual;
        assert_eq!(step(&quarters, both, &[0, 2], &[usual], Right), Some(other));
        let uneven = zones(
            "zones 0,0,5000,10000 5000,0,10000,6000 5000,6000,10000,10000",
            0,
        );
        assert_eq!(step(&uneven, uneven[0], &[0], &[], Right), Some(1));
        assert_eq!(step(&uneven, uneven[0], &[0], &[1], Right), Some(2));

        // down
        let top = zones(
            "zones 0,0,10000,5000 0,5000,5000,10000 5000,5000,10000,10000",
            0,
        );
        let usual = lower(&top, &[0], &[]).unwrap();
        assert_eq!(lower(&top, &[0], &[usual]), Some(3 - usual));
        // a window over the whole screen
        let usual = step(&split, AREA, &[], &[], Left).unwrap();
        assert_eq!(step(&split, AREA, &[], &[usual], Left), Some(1 - usual));
    }

    #[test]
    fn a_loose_window_goes_to_a_zone_in_that_direction() {
        let zones = zones("grid 4", 0);
        let window = Rect::new(1200, 100, 2200, 500);
        assert_eq!(next(&zones, AREA, window, &[], &[], Left), Some(0));
        assert_eq!(next(&zones, AREA, window, &[], &[], Right), Some(1));
    }

    #[test]
    fn a_window_grows_and_shrinks_again() {
        let zones = zones("grid 4", 0);
        let (chosen, growth) = grow(&zones, zones[1], &[1], None, Down).unwrap();
        assert_eq!(chosen, [1, 3]);
        assert_eq!(
            around(&zones, &chosen),
            Some(Rect::new(1720, 0, 3440, 1440))
        );
        let (chosen, growth) = grow(&zones, zones[1], &chosen, Some(growth), Left).unwrap();
        assert_eq!(chosen, [0, 1, 2, 3]);
        let (chosen, _) = grow(&zones, zones[1], &chosen, Some(growth), Right).unwrap();
        assert_eq!(chosen, [1, 3]);
    }

    #[test]
    fn a_window_that_is_too_tall_stays_on_the_monitor() {
        let area = Rect::new(0, 0, 3440, 1440);
        let zones = Layout::parse("grid 4").unwrap().zones(area, 16);
        let fit = |zone: usize| fit(zones[zone], 1696, 755, area);
        assert_eq!(fit(1), Rect::new(1728, 16, 3424, 771));
        assert_eq!(fit(2), Rect::new(16, 669, 1712, 1424));
    }

    #[test]
    fn edges_and_corners_of_the_screen() {
        let screen = Rect::new(0, 0, 3440, 1440);
        let at = |layout: &str, x, y| {
            let zones = Layout::parse(layout).unwrap().zones(screen, 16);
            edge(&zones, screen, x, y)
        };
        assert_eq!(at("grid 4", 0, 700), Some(vec![0, 2]));
        assert_eq!(at("grid 4", 0, 0), Some(vec![0]));
        assert_eq!(at("grid 4", 3439, 1439), Some(vec![3]));
        assert_eq!(at("grid 4", 1700, 0), Some(vec![0, 1, 2, 3]));
        assert_eq!(at("grid 4", 1700, 700), None);
        assert_eq!(at("grid 4", 1700, 1439), None);
        assert_eq!(at("columns 2", 3439, 0), Some(vec![1]));
        assert_eq!(at("columns 2", 3439, 700), Some(vec![1]));
        assert_eq!(at("rows 2", 0, 900), Some(vec![1]));
        assert_eq!(at("priority 3", 0, 700), Some(vec![0]));
    }

    #[test]
    fn the_nearest_side_moves() {
        let window = Rect::new(100, 100, 900, 700);
        assert_eq!(nearest_side(window, 120, 130), (-1, -1));
        assert_eq!(nearest_side(window, 880, 400), (1, 0));
        assert_eq!(nearest_side(window, 500, 690), (0, 1));
        let least = (200, 100);
        let moved = |sides, by| with_side_moved(window, sides, by, least);
        assert_eq!(moved((1, 0), (50, 50)), Rect::new(100, 100, 950, 700));
        assert_eq!(moved((-1, -1), (900, 20)), Rect::new(700, 120, 900, 700));
    }

    #[test]
    fn the_cursor_between_zones_takes_both() {
        let zones = zones("columns 2", 16);
        assert_eq!(at(&zones, 100, 700, Overlap::Smallest), [0]);
        assert_eq!(at(&zones, 1720, 700, Overlap::Smallest), [0, 1]);
        assert!(at(&zones, 5, 700, Overlap::Smallest).is_empty());
    }
}
