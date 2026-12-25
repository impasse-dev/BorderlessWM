//! The window that is next to another one, for the keys that switch between windows. No Windows functions.

use crate::zones::{self, Direction, Rect};

/// Less than this is as good as the same place.
const NEAR: i32 = 20;
/// A window that shows less than one part in this many is behind the others.
const LEAST_SHOWN: i64 = 20;

/// A window on the screen.
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    pub place: Rect,
    /// nothing behind it shows through
    pub hides: bool,
}

fn size(place: Rect) -> i64 {
    i64::from(place.width().max(0)) * i64::from(place.height().max(0))
}

/// What is left of a place next to another one.
fn without(place: Rect, other: Rect) -> Vec<Rect> {
    let top = place.top.max(other.top).min(place.bottom);
    let bottom = place.bottom.min(other.bottom).max(top);
    let left = place.left.max(other.left).min(place.right);
    let right = place.right.min(other.right).max(left);
    let parts = [
        Rect::new(place.left, place.top, place.right, top),
        Rect::new(place.left, top, left, bottom),
        Rect::new(right, top, place.right, bottom),
        Rect::new(place.left, bottom, place.right, place.bottom),
    ];
    parts.into_iter().filter(|part| size(*part) > 0).collect()
}

/// If one can see the window with this number. The first one is in front.
fn shows(windows: &[Seen], window: usize) -> bool {
    let place = windows[window].place;
    let mut parts = vec![place];
    for other in windows[..window].iter().filter(|other| other.hides) {
        parts = parts
            .into_iter()
            .flat_map(|part| without(part, other.place))
            .collect();
    }
    let shown: i64 = parts.into_iter().map(size).sum();
    shown > 0 && shown * LEAST_SHOWN >= size(place)
}

/// The one in front that can be seen.
pub fn first(windows: &[Seen]) -> Option<usize> {
    (0..windows.len()).find(|window| shows(windows, *window))
}

/// The next window from this place in a direction. The first of them is in front, and those that cannot be seen
/// do not count. If several are equally near, it is the one that was in front last. None if there is none on
/// that side.
pub fn next(windows: &[Seen], from: Rect, direction: Direction) -> Option<usize> {
    let is_flat = matches!(direction, Direction::Left | Direction::Right);
    // where it is on the way aside
    let span = |place: Rect| {
        if is_flat {
            (place.top, place.bottom)
        } else {
            (place.left, place.right)
        }
    };
    // how far it is from the side of the first one that faces it
    let gap = |place: Rect| match direction {
        Direction::Left => from.left - place.right,
        Direction::Up => from.top - place.bottom,
        Direction::Right => place.left - from.right,
        Direction::Down => place.top - from.bottom,
    };
    let rank = |window: usize| {
        let place = windows[window].place;
        let cost = zones::cost(direction, from.center(), place.center())?;
        let (a, b) = (span(from), span(place));
        let common = a.1.min(b.1) - a.0.max(b.0);
        if 2 * common >= (a.1 - a.0).min(b.1 - b.0) {
            // all that are about as near are the same, and then the order counts
            return Some((0, f64::from(gap(place).max(0) / NEAR)));
        }
        // one that is off to the side has to be past this one
        (gap(place) >= -NEAR).then_some((1, cost))
    };
    let found = (0..windows.len()).filter_map(|window| Some((window, rank(window)?)));
    let found = found.filter(|(window, _)| shows(windows, *window));
    let nearest = found.min_by(|a, b| a.1.0.cmp(&b.1.0).then(a.1.1.total_cmp(&b.1.1)));
    nearest.map(|nearest| nearest.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Direction::*;

    fn seen(places: &[[i32; 4]]) -> Vec<Seen> {
        let place = |p: &[i32; 4]| Seen {
            place: Rect::new(p[0], p[1], p[2], p[3]),
            hides: true,
        };
        places.iter().map(place).collect()
    }

    /// From the first one.
    fn go(windows: &[Seen]) -> [Option<usize>; 4] {
        [Left, Up, Right, Down].map(|direction| next(windows, windows[0].place, direction))
    }

    #[test]
    fn goes_to_the_next_column() {
        let columns = seen(&[
            [1000, 0, 2000, 1000],
            [3000, 0, 4000, 1000],
            [2000, 0, 3000, 1000],
            [0, 0, 1000, 1000],
        ]);
        assert_eq!(go(&columns), [Some(3), None, Some(2), None]);
        // it does not start again at the other side
        let last = columns[1].place;
        assert_eq!(next(&columns, last, Right), None);
        assert_eq!(next(&columns, last, Left), Some(2));
    }

    #[test]
    fn of_two_it_is_the_one_from_before() {
        let (tall, top, bottom) = (
            [0, 0, 1000, 1000],
            [1000, 0, 2000, 600],
            [1000, 600, 2000, 1000],
        );
        let windows = seen(&[tall, bottom, top]);
        assert_eq!(go(&windows), [None, None, Some(1), None]);
        let windows = seen(&[tall, top, bottom]);
        assert_eq!(go(&windows), [None, None, Some(1), None]);
        let windows = seen(&[top, bottom, tall]);
        assert_eq!(go(&windows), [Some(2), None, None, Some(1)]);
    }

    #[test]
    fn straight_ahead_goes_first() {
        let from = [0, 500, 1000, 1000];
        let (above, beside, corner) = (
            [0, 0, 1000, 500],
            [1000, 500, 2000, 1000],
            [1000, 0, 2000, 500],
        );
        let windows = seen(&[from, corner, above, beside]);
        assert_eq!(go(&windows), [None, Some(2), Some(3), None]);
        // else the one off to the side is better than none
        let windows = seen(&[from, corner]);
        assert_eq!(go(&windows), [None, Some(1), Some(1), None]);
        // one that is only a bit higher is not above
        let windows = seen(&[from, [1000, 300, 2000, 1000]]);
        assert_eq!(go(&windows), [None, None, Some(1), None]);
    }

    #[test]
    fn windows_behind_others_do_not_count() {
        let mut windows = seen(&[
            [1000, 0, 2000, 1000],
            [0, 0, 1000, 500],
            [0, 500, 1000, 1000],
            // only a thin line of it is to be seen
            [0, 0, 1010, 1000],
            [2000, 0, 3000, 1000],
        ]);
        assert_eq!(go(&windows), [Some(1), None, Some(4), None]);
        assert!(!shows(&windows, 3));
        // one that lets it show through
        windows[1].hides = false;
        assert!(shows(&windows, 3));
        // all others are behind one that fills the screen
        let full = seen(&[
            [0, 0, 3000, 1000],
            [0, 0, 1000, 1000],
            [2000, 0, 3000, 1000],
        ]);
        assert_eq!(go(&full), [None; 4]);
        assert_eq!((first(&full), first(&[])), (Some(0), None));
    }

    #[test]
    fn windows_can_overlap() {
        // one that does not get as small as its zone
        let windows = seen(&[[1000, 0, 2000, 1000], [0, 0, 1200, 1000]]);
        assert_eq!(go(&windows), [Some(1), None, None, None]);
        // a small one over a large one
        let windows = seen(&[[1500, 200, 1900, 600], [0, 0, 2000, 1000]]);
        assert_eq!(go(&windows)[0], Some(1));
    }
}
