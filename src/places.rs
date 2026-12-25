//! The zones that apps were in last, in places.txt. Only the running app writes it.

use crate::settings;
use crate::zones::Layout;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub app: String,
    pub monitor: String,
    /// as in the settings. In another layout the same numbers are other places.
    pub layout: String,
    pub zones: Vec<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Places(Vec<Place>);

impl Places {
    pub fn parse(text: &str) -> Self {
        let place = |line: &str| {
            let mut parts = line.split('|').map(str::trim);
            let (app, monitor, layout) = (parts.next()?, parts.next()?, parts.next()?);
            let zones = parts.next()?.split_whitespace();
            let zones = zones.map(|zone| zone.parse::<usize>().ok()?.checked_sub(1));
            let zones: Vec<usize> = zones.collect::<Option<_>>()?;
            (!app.is_empty() && !zones.is_empty()).then(|| Place {
                app: app.into(),
                monitor: monitor.into(),
                layout: layout.into(),
                zones,
            })
        };
        Self(text.lines().filter_map(place).collect())
    }

    pub fn text(&self) -> String {
        let line = |place: &Place| {
            let zones = place.zones.iter().map(|zone| (zone + 1).to_string());
            let zones: Vec<String> = zones.collect();
            let zones = zones.join(" ");
            format!(
                "{} | {} | {} | {zones}\n",
                place.app, place.monitor, place.layout
            )
        };
        self.0.iter().map(line).collect()
    }

    fn is_for(place: &Place, app: &str) -> bool {
        place.app.eq_ignore_ascii_case(app)
    }

    pub fn of(&self, app: &str) -> Option<&Place> {
        self.0.iter().find(|place| Self::is_for(place, app))
    }

    /// Gives if anything changed.
    pub fn set(&mut self, app: &str, monitor: &str, layout: &Layout, zones: &[usize]) -> bool {
        let new = Place {
            app: app.into(),
            monitor: monitor.into(),
            layout: settings::value(layout),
            zones: zones.to_vec(),
        };
        if self.of(app) == Some(&new) {
            return false;
        }
        self.forget(app);
        self.0.push(new);
        true
    }

    pub fn forget(&mut self, app: &str) -> bool {
        let before = self.0.len();
        self.0.retain(|place| !Self::is_for(place, app));
        self.0.len() != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_zone_of_an_app() {
        let layout = Layout::parse("columns 3").unwrap();
        let mut places = Places::default();
        assert!(places.set("Notes.exe", "DISPLAY1", &layout, &[0, 1]));
        assert!(!places.set("Notes.exe", "DISPLAY1", &layout, &[0, 1]));
        assert!(places.set("notes.exe", "DISPLAY1", &layout, &[2]));
        let read = Places::parse(&places.text());
        assert_eq!(read, places);
        let place = read.of("NOTES.EXE").unwrap();
        assert_eq!(
            (place.layout.as_str(), &place.zones[..]),
            ("columns 3", &[2][..])
        );
        assert!(places.forget("Notes.exe"));
        assert_eq!(
            Places::parse("a | b\n| x | columns 2 | 1\nc | d | rows 2 | 0"),
            places
        );
    }
}
