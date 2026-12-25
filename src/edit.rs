//! Changes to the zones of a layout. All sizes are in parts of 10000 of the screen.

use crate::zones::{FULL, Rect, around, with_side_moved};

/// the smallest side of a zone
pub const LEAST: i32 = 500;

pub fn split(zones: &mut Vec<Rect>, zone: usize, upright: bool, at: i32) -> bool {
    let Some(old) = zones.get(zone).copied() else {
        return false;
    };
    let (start, end) = if upright {
        (old.left, old.right)
    } else {
        (old.top, old.bottom)
    };
    if at - start < LEAST || end - at < LEAST {
        return false;
    }
    let (mut first, mut second) = (old, old);
    if upright {
        (first.right, second.left) = (at, at);
    } else {
        (first.bottom, second.top) = (at, at);
    }
    zones[zone] = first;
    zones.insert(zone + 1, second);
    true
}

fn overlap(a: Rect, b: Rect) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

/// These zones, and the ones that it takes to make a rectangle of them.
pub fn closure(zones: &[Rect], chosen: &[usize]) -> Vec<usize> {
    let mut chosen = chosen.to_vec();
    loop {
        let Some(all) = around(zones, &chosen) else {
            return Vec::new();
        };
        let more: Vec<usize> = (0..zones.len())
            .filter(|zone| overlap(zones[*zone], all))
            .collect();
        if more.len() == chosen.len() {
            return more;
        }
        chosen = more;
    }
}

pub fn merge(zones: &mut Vec<Rect>, chosen: &[usize]) {
    let chosen = closure(zones, chosen);
    let (Some(all), Some(first)) = (around(zones, &chosen), chosen.first()) else {
        return;
    };
    zones[*first] = all;
    let mut index = 0;
    zones.retain(|_| {
        index += 1;
        index - 1 == *first || !chosen.contains(&(index - 1))
    });
}

/// A line between zones that can be moved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub upright: bool,
    pub at: i32,
    /// where it starts and ends
    pub from: i32,
    pub to: i32,
    /// the zones that end at it, and the ones that start there
    pub before: Vec<usize>,
    pub after: Vec<usize>,
}

/// The place of a zone across a line, and along it.
pub fn turned(zone: Rect, upright: bool) -> [i32; 4] {
    if upright {
        [zone.left, zone.right, zone.top, zone.bottom]
    } else {
        [zone.top, zone.bottom, zone.left, zone.right]
    }
}

pub fn line_at(zones: &[Rect], x: i32, y: i32, reach: (i32, i32)) -> Option<Line> {
    line(zones, true, x, y, reach.0).or_else(|| line(zones, false, y, x, reach.1))
}

/// The line at that place across it and along it.
pub fn line(zones: &[Rect], upright: bool, across: i32, along: i32, reach: i32) -> Option<Line> {
    let turned: Vec<[i32; 4]> = zones.iter().map(|zone| turned(*zone, upright)).collect();
    let near = |zone: &&[i32; 4]| {
        zone[1] < FULL && (zone[1] - across).abs() <= reach && (zone[2]..zone[3]).contains(&along)
    };
    let start = turned.iter().find(near)?;
    let (at, mut from, mut to) = (start[1], start[2], start[3]);
    // zones that share a part of the line have to move with it
    loop {
        let touching = turned
            .iter()
            .filter(|zone| (zone[0] == at || zone[1] == at) && zone[2] <= to && zone[3] >= from);
        let (a, b) = touching.fold((from, to), |(a, b), zone| (a.min(zone[2]), b.max(zone[3])));
        if (a, b) == (from, to) {
            break;
        }
        (from, to) = (a, b);
    }
    let side = |side: usize| {
        (0..turned.len())
            .filter(|zone| turned[*zone][side] == at)
            .filter(|zone| turned[*zone][2] <= to && turned[*zone][3] >= from)
            .collect()
    };
    Some(Line {
        upright,
        at,
        from,
        to,
        before: side(1),
        after: side(0),
    })
}

/// A side of a window that is between zones.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Side {
    pub upright: bool,
    pub at: i32,
    pub from: i32,
    pub to: i32,
}

impl Side {
    pub fn has(&self, other: &Self) -> bool {
        (self.upright, self.at) == (other.upright, other.at)
            && self.from <= other.from
            && self.to >= other.to
    }
}

/// The sides of windows that are not at the edge of the screen. Windows next to each other
/// share a side.
pub fn sides(windows: &[Rect]) -> Vec<Side> {
    let mut all = Vec::new();
    for upright in [true, false] {
        for window in windows {
            let [start, end, from, to] = turned(*window, upright);
            for at in [start, end] {
                if at > 0 && at < FULL {
                    all.push(Side {
                        upright,
                        at,
                        from,
                        to,
                    });
                }
            }
        }
    }
    all.sort_unstable();
    all.dedup_by(|next, last| {
        let same = (next.upright, next.at) == (last.upright, last.at) && next.from <= last.to;
        if same {
            last.to = last.to.max(next.to);
        }
        same
    });
    all
}

pub fn move_line(zones: &mut [Rect], line: &mut Line, to: i32) {
    let place = |zone: &usize| turned(zones[*zone], line.upright);
    let least = line.before.iter().map(|zone| place(zone)[0]).max();
    let most = line.after.iter().map(|zone| place(zone)[1]).min();
    let (least, most) = (least.unwrap_or(0) + LEAST, most.unwrap_or(FULL) - LEAST);
    if least > most {
        return;
    }
    line.at = to.clamp(least, most);
    for zone in &line.before {
        let zone = &mut zones[*zone];
        *(if line.upright {
            &mut zone.right
        } else {
            &mut zone.bottom
        }) = line.at;
    }
    for zone in &line.after {
        let zone = &mut zones[*zone];
        *(if line.upright {
            &mut zone.left
        } else {
            &mut zone.top
        }) = line.at;
    }
}

/// Halves, thirds, quarters and lines that are there already are easy to hit.
pub fn snap(zones: &[Rect], upright: bool, at: i32) -> i32 {
    let even = (0..=12).map(|part| FULL * part / 12);
    let lines = zones.iter().flat_map(|zone| {
        let zone = turned(*zone, upright);
        [zone[0], zone[1]]
    });
    let near = even.chain(lines).min_by_key(|line| (line - at).abs());
    match near {
        Some(near) if (near - at).abs() <= 100 => near,
        _ => (at + 25) / 50 * 50,
    }
}

/// The nearest line within reach, and how far it is from this place.
fn magnet(lines: &[i32], at: i32, reach: i32) -> Option<(i32, i32)> {
    let near = lines.iter().map(|line| (*line, line - at));
    near.filter(|line| line.1.abs() <= reach)
        .min_by_key(|line| line.1.abs())
}

/// How a zone of a canvas moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pull {
    pub zone: usize,
    /// where the zone was
    pub start: Rect,
    /// the sides that move, as -1, 0 or 1 across and down. With (0, 0) all of it moves.
    pub sides: (i32, i32),
}

/// Moves a zone, or some of its sides. The sides of other zones and of the screen pull it
/// towards them. Gives the lines that it stopped at, across and down.
pub fn pull(
    zones: &mut [Rect],
    pull: Pull,
    by: (i32, i32),
    reach: (i32, i32),
    least: (i32, i32),
) -> (Option<i32>, Option<i32>) {
    let lines = |upright: bool| -> Vec<i32> {
        let others = zones.iter().enumerate().filter(|zone| zone.0 != pull.zone);
        let others = others.flat_map(|zone| {
            let [start, end, ..] = turned(*zone.1, upright);
            [start, end]
        });
        others.chain([0, FULL / 2, FULL]).collect()
    };
    let axis = |upright: bool, side: i32, by: i32, reach: i32, least: i32| {
        let [start, end, ..] = turned(pull.start, upright);
        let lines = lines(upright);
        let (low, high) = match side {
            0 => (-start, FULL - end),
            1 => (start + least - end, FULL - end),
            _ => (-start, end - least - start),
        };
        let by = by.clamp(low.min(high), high.max(low));
        let first = (side <= 0).then(|| magnet(&lines, start + by, reach));
        let last = (side >= 0).then(|| magnet(&lines, end + by, reach));
        let near = [first, last].into_iter().flatten().flatten();
        let near = near
            .filter(|line| (low..=high).contains(&(by + line.1)))
            .min_by_key(|line| line.1.abs());
        (by + near.map_or(0, |line| line.1), near.map(|line| line.0))
    };
    let (x, upright) = axis(true, pull.sides.0, by.0, reach.0, least.0);
    let (y, level) = axis(false, pull.sides.1, by.1, reach.1, least.1);
    if let Some(zone) = zones.get_mut(pull.zone) {
        *zone = if pull.sides == (0, 0) {
            pull.start.offset(x, y)
        } else {
            with_side_moved(pull.start, pull.sides, (x, y), least)
        };
    }
    // a side that does not move has no line
    let is_used = |side: i32, other: i32| side != 0 || other == 0;
    (
        upright.filter(|_| is_used(pull.sides.0, pull.sides.1)),
        level.filter(|_| is_used(pull.sides.1, pull.sides.0)),
    )
}

/// Makes a zone larger or smaller on all of these sides, around its middle.
pub fn stretch(zone: &mut Rect, (x, y): (i32, i32), least: (i32, i32)) {
    let next = Rect::new(
        (zone.left - x).max(0),
        (zone.top - y).max(0),
        (zone.right + x).min(FULL),
        (zone.bottom + y).min(FULL),
    );
    if next.width() >= least.0 && next.height() >= least.1 {
        *zone = next;
    }
}

/// A new zone for a canvas, a bit further than the last one.
pub fn another(zones: &[Rect]) -> Rect {
    const SIZE: i32 = FULL * 4 / 10;
    let is_free = |at: &i32| zones.iter().all(|zone| (zone.left, zone.top) != (*at, *at));
    let at = (1..=11).map(|step| step * 500).find(is_free).unwrap_or(500);
    Rect::new(at, at, at + SIZE, at + SIZE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zone_of_a_canvas_moves_and_stops_at_others() {
        let mut zones = vec![
            Rect::new(0, 0, 4000, 4000),
            Rect::new(5000, 5000, 9000, 9000),
        ];
        let (reach, least) = ((60, 60), (300, 300));
        let start = zones[1];
        let whole = Pull {
            zone: 1,
            start,
            sides: (0, 0),
        };
        let lines = pull(&mut zones, whole, (-960, 300), reach, least);
        assert_eq!(zones[1], Rect::new(4000, 5300, 8000, 9300));
        assert_eq!(lines, (Some(4000), None));
        // it stays on the screen
        pull(&mut zones, whole, (9000, 9000), reach, least);
        assert_eq!(zones[1], Rect::new(6000, 6000, FULL, FULL));
        let left = Pull {
            sides: (-1, 0),
            ..whole
        };
        let lines = pull(&mut zones, left, (-990, 400), reach, least);
        assert_eq!(zones[1], Rect::new(4000, 5000, 9000, 9000));
        assert_eq!(lines, (Some(4000), None));
        pull(&mut zones, left, (9000, 0), reach, least);
        assert_eq!(zones[1].width(), 300);
        assert_ne!(another(&[another(&[])]), another(&[]));
    }

    const ALL: Rect = Rect::new(0, 0, FULL, FULL);

    fn quarters() -> Vec<Rect> {
        let mut zones = vec![ALL];
        assert!(split(&mut zones, 0, true, 5000));
        assert!(split(&mut zones, 1, false, 5000));
        assert!(split(&mut zones, 0, false, 5000));
        zones
    }

    #[test]
    fn split_and_merge() {
        let mut zones = quarters();
        assert_eq!(zones.len(), 4);
        assert!(!split(&mut zones, 0, true, 100));
        merge(&mut zones, &[0, 1]);
        assert_eq!(zones[0], Rect::new(0, 0, 5000, FULL));
        assert_eq!(zones.len(), 3);
        // the left half and a quarter make a rectangle only with the other quarter
        merge(&mut zones, &[0, 2]);
        assert_eq!(zones, [ALL]);
    }

    #[test]
    fn a_line_moves_all_zones_along_it() {
        let mut zones = quarters();
        let mut line = line_at(&zones, 5010, 2000, (50, 50)).unwrap();
        assert!(line.upright);
        assert_eq!((line.from, line.to), (0, FULL));
        move_line(&mut zones, &mut line, 3000);
        assert!(
            zones
                .iter()
                .all(|zone| zone.left == 3000 || zone.right == 3000)
        );
        move_line(&mut zones, &mut line, -900);
        assert_eq!(line.at, LEAST);
        // the line across ends at the other line
        let mut columns = vec![ALL];
        split(&mut columns, 0, true, 5000);
        split(&mut columns, 1, false, 5000);
        let line = line_at(&columns, 7000, 5000, (50, 50)).unwrap();
        assert_eq!((line.upright, line.from, line.to), (false, 5000, FULL));
        assert_eq!(line_at(&columns, 2000, 5000, (50, 50)), None);
    }

    #[test]
    fn windows_share_a_side() {
        let left = Rect::new(0, 0, 5000, FULL);
        let (above, below) = (
            Rect::new(5000, 0, FULL, 5000),
            Rect::new(5000, 5000, FULL, FULL),
        );
        let side = |upright, from, to| Side {
            upright,
            at: 5000,
            from,
            to,
        };
        let both = [side(false, 5000, FULL), side(true, 0, FULL)];
        assert_eq!(sides(&[left, above, below]), both);
        assert_eq!(
            sides(&[above]),
            [side(false, 5000, FULL), side(true, 0, 5000)]
        );
        assert_eq!(sides(&[ALL]), []);
        // a window over both columns has no side in the middle
        let top = Rect::new(0, 0, FULL, 5000);
        let sides = sides(&[top, below]);
        assert_eq!(sides, [side(false, 0, FULL), side(true, 5000, FULL)]);
        let line = line(&quarters(), true, 5000, 7500, 0).unwrap();
        assert_eq!((line.from, line.to), (0, FULL));
    }

    #[test]
    fn thirds_are_easy_to_hit() {
        assert_eq!(snap(&[ALL], true, 3300), 3333);
        assert_eq!(snap(&[ALL], true, 3512), 3500);
    }
}
