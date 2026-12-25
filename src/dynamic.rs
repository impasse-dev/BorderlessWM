//! Dynamic zones: when a window needs more room than its zone has, the lines around the zone move and
//! the zones next to it get smaller. The layout itself stays as it is. No Windows calls, so it can be
//! tested anywhere.

use crate::edit::{self, Line, Side, turned};
use crate::zones::{FULL, Rect, around};

/// A window in zones.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Need {
    pub zones: Vec<usize>,
    /// the width and height that it does not get smaller than
    pub size: (i32, i32),
    /// how much of what it needs more is on its left and at its top, if there is room
    pub before: (i32, i32),
}

/// All lines between the zones of a layout, which can be moved.
fn lines(parts: &[Rect], upright: bool) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    for part in parts {
        let [_, end, from, to] = turned(*part, upright);
        let line = edit::line(parts, upright, end, i32::midpoint(from, to), 0);
        if let Some(line) = line.filter(|line| !lines.contains(line)) {
            lines.push(line);
        }
    }
    lines
}

fn length(place: Rect, upright: bool) -> i32 {
    if upright {
        place.width()
    } else {
        place.height()
    }
}

fn along<T>(both: (T, T), upright: bool) -> T {
    if upright { both.0 } else { both.1 }
}

/// One direction of the zones, while its lines move.
struct Axis<'a> {
    parts: &'a [Rect],
    needs: &'a [Need],
    upright: bool,
    /// the smallest zone
    least: i32,
}

impl Axis<'_> {
    /// How far the line can go before a zone or a window on that side is too small.
    fn room(&self, now: &[Rect], line: &Line, to_end: bool) -> i32 {
        let (shrinks, at_side) = if to_end {
            (&line.after, 0)
        } else {
            (&line.before, 1)
        };
        let size = |zone: Rect| length(zone, self.upright);
        let zones = shrinks.iter().map(|zone| size(now[*zone]) - self.least);
        let windows = self.needs.iter().filter_map(|need| {
            let part = turned(around(self.parts, &need.zones)?, self.upright);
            // one over both sides of the line keeps its size
            let is_at = part[at_side] == line.at && need.zones.iter().any(|z| shrinks.contains(z));
            let place = around(now, &need.zones).filter(|_| is_at)?;
            Some(size(place) - along(need.size, self.upright))
        });
        zones.chain(windows).min().unwrap_or(0).max(0)
    }

    /// Gives how far the line went.
    fn push(&self, now: &mut [Rect], line: Option<&Line>, by: i32, to_end: bool) -> i32 {
        let Some(line) = line.filter(|_| by > 0) else {
            return 0;
        };
        let by = by.min(self.room(now, line, to_end));
        let step = if to_end { by } else { -by };
        for zone in &line.before {
            *(if self.upright {
                &mut now[*zone].right
            } else {
                &mut now[*zone].bottom
            }) += step;
        }
        for zone in &line.after {
            *(if self.upright {
                &mut now[*zone].left
            } else {
                &mut now[*zone].top
            }) += step;
        }
        by
    }

    /// Gives if anything moved.
    fn make_room(&self, now: &mut [Rect], lines: &[Line], need: &Need) -> bool {
        let (Some(part), Some(place)) = (around(self.parts, &need.zones), around(now, &need.zones))
        else {
            return false;
        };
        let lacks = along(need.size, self.upright) - length(place, self.upright);
        if lacks <= 0 {
            return false;
        }
        let [start, end, ..] = turned(part, self.upright);
        let has = |zones: &[usize]| need.zones.iter().any(|zone| zones.contains(zone));
        let first = lines.iter().find(|l| l.at == start && has(&l.after));
        let last = lines.iter().find(|l| l.at == end && has(&l.before));
        let before = along(need.before, self.upright).clamp(0, lacks);
        let mut done = self.push(now, first, before, false);
        done += self.push(now, last, lacks - done, true);
        // the other side can have no room, such as the edge of the screen
        done += self.push(now, first, lacks - done, false);
        done > 0
    }
}

/// The zones with room for what the windows need, as far as the windows next to them allow it. The
/// parts are the same zones in parts of FULL. Zones that share a line move together, as when the user
/// drags it.
pub fn adapt(parts: &[Rect], zones: &[Rect], area: Rect, needs: &[Need]) -> Vec<Rect> {
    let mut now = zones.to_vec();
    if parts.len() != zones.len() {
        return now;
    }
    for upright in [true, false] {
        let lines = lines(parts, upright);
        let least = i64::from(length(area, upright)) * i64::from(edit::LEAST) / i64::from(FULL);
        let axis = Axis {
            parts,
            needs,
            upright,
            least: least as i32,
        };
        // room for one window can also be room for another
        for _ in 0..4 {
            let mut moved = false;
            for need in needs {
                moved |= axis.make_room(&mut now, &lines, need);
            }
            if !moved {
                break;
            }
        }
    }
    now
}

/// How far each side of the zones moved.
pub fn offsets(zones: &[Rect], now: &[Rect]) -> Vec<Rect> {
    let both = zones.iter().zip(now);
    both.map(|(zone, now)| {
        Rect::new(
            now.left - zone.left,
            now.top - zone.top,
            now.right - zone.right,
            now.bottom - zone.bottom,
        )
    })
    .collect()
}

pub fn with_offsets(zones: &[Rect], offsets: &[Rect]) -> Vec<Rect> {
    let both = zones.iter().zip(offsets);
    both.map(|(zone, by)| {
        Rect::new(
            zone.left + by.left,
            zone.top + by.top,
            zone.right + by.right,
            zone.bottom + by.bottom,
        )
    })
    .collect()
}

/// This line stays where the layout has it.
pub fn forget_line(offsets: &mut [Rect], line: &Line) {
    for zone in &line.before {
        if let Some(by) = offsets.get_mut(*zone) {
            *(if line.upright {
                &mut by.right
            } else {
                &mut by.bottom
            }) = 0;
        }
    }
    for zone in &line.after {
        if let Some(by) = offsets.get_mut(*zone) {
            *(if line.upright {
                &mut by.left
            } else {
                &mut by.top
            }) = 0;
        }
    }
}

/// How far a side between windows moved: across, and its two ends.
pub fn side_offset(parts: &[Rect], offsets: &[Rect], side: &Side) -> (i32, i32, i32) {
    let all = || {
        let both = parts.iter().zip(offsets);
        both.map(|(part, by)| (turned(*part, side.upright), turned(*by, side.upright)))
    };
    // the two numbers of a zone that are across the side, and the two along it
    let across = all()
        .filter(|(part, _)| part[2] < side.to && part[3] > side.from)
        .find_map(|(part, by)| (0..2).find(|n| part[*n] == side.at).map(|n| by[n]));
    let end = |at: i32| {
        all()
            .filter(|(part, _)| part[0] == side.at || part[1] == side.at)
            .find_map(|(part, by)| (2..4).find(|n| part[*n] == at).map(|n| by[n]))
    };
    (
        across.unwrap_or(0),
        end(side.from).unwrap_or(0),
        end(side.to).unwrap_or(0),
    )
}

/// What a window did that has another place than it was given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// nothing, or less than one can see
    None,
    /// it got larger or smaller where it is
    Size,
    /// it is somewhere else
    Moved,
}

/// the most that counts as the same place
pub const NEAR: i32 = 3;

pub fn change(before: Rect, now: Rect) -> Change {
    if now.is_near(before, NEAR) {
        return Change::None;
    }
    let is_in = |a: [i32; 4], b: [i32; 4]| a[0] >= b[0] - NEAR && a[1] <= b[1] + NEAR;
    let stays = [true, false].iter().all(|upright| {
        let (a, b) = (turned(before, *upright), turned(now, *upright));
        is_in(a, b) || is_in(b, a)
    });
    if stays { Change::Size } else { Change::Moved }
}

/// What the window asks for from now on in one direction, after it changed its own size: the size, and
/// how much of it is before the zone. A size of 0 asks for nothing. The zone is the one of the layout.
pub fn wish(old: (i32, i32), given: i32, now: (i32, i32), zone: (i32, i32)) -> (i32, i32) {
    let size = now.1 - now.0;
    if size > given + NEAR {
        (size, (zone.0 - now.0).max(0))
    } else if size < given - NEAR && old.0 > 0 {
        if size > zone.1 - zone.0 + NEAR {
            (size, (zone.0 - now.0).max(0))
        } else {
            (0, 0)
        }
    } else {
        old
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zones::Layout;

    const AREA: Rect = Rect::new(0, 0, 3440, 1440);

    fn adapted(layout: &str, space: i32, needs: &[Need]) -> Vec<Rect> {
        let layout = Layout::parse(layout).unwrap();
        adapt(&layout.parts(), &layout.zones(AREA, space), AREA, needs)
    }

    fn need(zones: &[usize], size: (i32, i32), before: (i32, i32)) -> Need {
        Need {
            zones: zones.to_vec(),
            size,
            before,
        }
    }

    #[test]
    fn neighbours_make_room_for_a_panel() {
        // two windows on the left, and a game on the right that opens its panel
        let needs = [
            need(&[0], (500, 400), (0, 0)),
            need(&[1], (500, 400), (0, 0)),
            need(&[2], (2130, 755), (410, 0)),
        ];
        assert_eq!(
            adapted("split left", 0, &needs),
            [
                Rect::new(0, 0, 1310, 720),
                Rect::new(0, 720, 1310, 1440),
                Rect::new(1310, 0, 3440, 1440),
            ]
        );
        // the gap stays
        let zones = adapted("split left", 16, &needs);
        assert_eq!(zones[2].width(), 2130);
        assert_eq!(zones[2].left - zones[0].right, 16);
        assert_eq!(zones[2].left - zones[1].right, 16);
    }

    #[test]
    fn a_smallest_height_moves_the_line_above() {
        let zones = adapted("grid 4", 0, &[need(&[3], (0, 755), (0, 0))]);
        assert_eq!(zones[3], Rect::new(1720, 685, 3440, 1440));
        assert_eq!(zones[1], Rect::new(1720, 0, 3440, 685));
        // as when that line is dragged
        assert_eq!(zones[0].bottom, 685);
    }

    #[test]
    fn a_neighbour_keeps_its_smallest_size() {
        let needs = [
            need(&[0], (1500, 0), (0, 0)),
            need(&[1], (2130, 0), (410, 0)),
        ];
        let zones = adapted("columns 2", 0, &needs);
        assert_eq!(zones[0], Rect::new(0, 0, 1500, 1440));
        // both are too large, so nothing moves
        let needs = [need(&[0], (1800, 0), (0, 0)), need(&[1], (1900, 0), (0, 0))];
        assert_eq!(adapted("columns 2", 0, &needs)[0].right, 1720);
        // a zone without a window does not go away
        let zones = adapted("columns 2", 0, &[need(&[1], (3440, 0), (1720, 0))]);
        assert_eq!(zones[0].width(), 172);
    }

    #[test]
    fn a_window_in_the_middle_grows_to_its_side() {
        let zones = adapted("columns 1 2 1", 0, &[need(&[1], (1820, 0), (0, 0))]);
        assert_eq!((zones[1].left, zones[1].right), (860, 2680));
        let zones = adapted("columns 1 2 1", 0, &[need(&[1], (1820, 0), (60, 0))]);
        assert_eq!((zones[1].left, zones[1].right), (800, 2620));
        // the rest goes to the other side if a neighbour has no more room
        let needs = [need(&[1], (1820, 0), (0, 0)), need(&[2], (820, 0), (0, 0))];
        let zones = adapted("columns 1 2 1", 0, &needs);
        assert_eq!((zones[1].left, zones[1].right), (800, 2620));
    }

    #[test]
    fn windows_over_more_zones() {
        // the right half of quarters
        let zones = adapted("grid 4", 0, &[need(&[1, 3], (2000, 0), (280, 0))]);
        assert_eq!(
            around(&zones, &[1, 3]),
            Some(Rect::new(1440, 0, 3440, 1440))
        );
        assert_eq!((zones[0].right, zones[2].right), (1440, 1440));
        // one over the whole top has no side in the middle, and is not in the way
        let needs = [
            need(&[0, 1], (3440, 0), (0, 0)),
            need(&[3], (2000, 0), (280, 0)),
        ];
        let zones = adapted("grid 4", 0, &needs);
        assert_eq!(around(&zones, &[0, 1]).unwrap().width(), 3440);
        assert_eq!(zones[3].left, 1440);
    }

    #[test]
    fn nothing_moves_without_a_need() {
        for layout in ["columns 3", "grid 5", "priority 7", "split right", "rows 2"] {
            let all = Layout::parse(layout).unwrap().zones(AREA, 9);
            let needs: Vec<Need> = (0..all.len())
                .map(|z| need(&[z], (90, 90), (0, 0)))
                .collect();
            assert_eq!(adapted(layout, 9, &needs), all, "{layout}");
        }
    }

    #[test]
    fn offsets_of_lines() {
        let layout = Layout::parse("grid 4").unwrap();
        let (parts, zones) = (layout.parts(), layout.zones(AREA, 0));
        let needs = [need(&[3], (2000, 755), (280, 0))];
        let now = adapt(&parts, &zones, AREA, &needs);
        let mut by = offsets(&zones, &now);
        assert_eq!(with_offsets(&zones, &by), now);
        let side = |upright, from, to| Side {
            upright,
            at: 5000,
            from,
            to,
        };
        assert_eq!(side_offset(&parts, &by, &side(true, 0, FULL)), (-280, 0, 0));
        let half = side(true, 5000, FULL);
        assert_eq!(side_offset(&parts, &by, &half), (-280, -35, 0));
        let level = side(false, 5000, FULL);
        assert_eq!(side_offset(&parts, &by, &level), (-35, -280, 0));
        let line = edit::line(&parts, true, 5000, 2000, 0).unwrap();
        forget_line(&mut by, &line);
        let now = with_offsets(&zones, &by);
        assert_eq!(now[3], Rect::new(1720, 685, 3440, 1440));
    }

    #[test]
    fn what_a_window_did() {
        let zone = Rect::new(1720, 720, 3440, 1440);
        assert_eq!(change(zone, zone.offset(2, 0)), Change::None);
        assert_eq!(change(zone, zone.offset(90, 0)), Change::Moved);
        let grown = Rect::new(1310, 720, 3440, 1440);
        assert_eq!(change(zone, grown), Change::Size);
        // it closes its panel, but stays at the left
        let closed = Rect::new(1310, 720, 3030, 1440);
        assert_eq!(change(grown, closed), Change::Size);
        assert_eq!(change(zone, closed), Change::Moved);
    }

    #[test]
    fn what_a_window_asks_for() {
        let zone = (1720, 3440);
        let grown = wish((0, 0), 1720, (1310, 3440), zone);
        assert_eq!(grown, (2130, 410));
        // some of it goes again, and then all of it
        assert_eq!(wish(grown, 2130, (1500, 3440), zone), (1940, 220));
        assert_eq!(wish(grown, 2130, (1310, 3030), zone), (0, 0));
        assert_eq!(wish(grown, 2130, (1310, 3440), zone), grown);
        // one that only gets smaller than its zone stays like that
        assert_eq!(wish((0, 0), 1720, (1720, 3000), zone), (0, 0));
    }
}
