//! What GitHub says about the newest release, and what the user did with that news. No Windows
//! functions, and nothing in here trusts what it reads.

use std::fmt;

/// The asset of a release that has the app, with the version in the middle.
const ZIP: (&str, &str) = ("BorderlessWM-", "-windows-x64.zip");
/// The page of a release, before its version. Never a link from the answer.
const PAGE: &str = "https://github.com/impasse-dev/BorderlessWM/releases/tag/v";
/// As much as fits on the screen for a new version.
const MOST: usize = 6;
const LONGEST: usize = 240;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u16, pub u16, pub u16);

impl Version {
    pub fn own() -> Self {
        Self::parse(env!("CARGO_PKG_VERSION")).unwrap_or_default()
    }

    /// Only three numbers, so nothing such as 1.0.0-beta.
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split('.').map(|part| {
            let is_number = part.bytes().all(|digit| digit.is_ascii_digit());
            part.parse().ok().filter(|_| is_number)
        });
        let version = Self(parts.next()??, parts.next()??, parts.next()??);
        parts.next().is_none().then_some(version)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(to, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// Something that is new, from the notes of a release.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Point {
    /// the start in bold, or nothing
    pub name: String,
    pub text: String,
}

/// A version that the user can get.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    pub points: Vec<Point>,
}

impl Release {
    pub fn page(&self) -> String {
        format!("{PAGE}{}", self.version)
    }
}

/// The release in the answer of GitHub, if it has all that is needed.
pub fn read(answer: &str) -> Option<Release> {
    let answer = Json::parse(answer)?;
    let is = |name: &str| matches!(answer.get(name), Some(Json::Bool(true)));
    if is("draft") || is("prerelease") {
        return None;
    }
    let tag = answer.get("tag_name")?.text()?;
    let version = Version::parse(tag.strip_prefix('v')?)?;
    // the page of a release is there before its files
    let name = format!("{}{version}{}", ZIP.0, ZIP.1);
    let Json::List(files) = answer.get("assets")? else {
        return None;
    };
    let same = |file: &Json| file.get("name").and_then(Json::text) == Some(&name);
    files.iter().any(same).then(|| Release {
        version,
        points: points(answer.get("body").and_then(Json::text).unwrap_or_default()),
    })
}

/// The first list in the notes of a release.
fn points(notes: &str) -> Vec<Point> {
    let point = |line: &str| {
        let line = line.trim();
        let line = line.strip_prefix("- ").or(line.strip_prefix("* "))?;
        let line = line.trim();
        let bold = line
            .strip_prefix("**")
            .and_then(|line| line.split_once("**"));
        let (name, text) = bold.unwrap_or(("", line));
        let (name, text) = (plain(name), plain(text));
        (!name.is_empty() || !text.is_empty()).then_some(Point { name, text })
    };
    let lines = notes.lines().map(point);
    let list = lines.skip_while(Option::is_none).map_while(|point| point);
    list.take(MOST).collect()
}

/// Without the signs of Markdown, on one line and not too long. Of a link, only its words stay.
fn plain(text: &str) -> String {
    let mut plain = String::new();
    let mut rest = text;
    while let Some((before, link)) = rest.split_once('[') {
        plain += before;
        let parts = link.split_once("](").and_then(|(words, rest)| {
            let (_, rest) = rest.split_once(')')?;
            (!words.contains('[')).then_some((words, rest))
        });
        let Some((words, after)) = parts else {
            plain.push('[');
            rest = link;
            continue;
        };
        plain += words;
        rest = after;
    }
    plain += rest;
    let plain = plain.replace("**", "").replace('`', "");
    let words: Vec<&str> = plain
        .split(|c: char| c.is_whitespace() || c.is_control())
        .collect();
    let words: Vec<&str> = words.into_iter().filter(|word| !word.is_empty()).collect();
    let plain = words.join(" ");
    if plain.chars().count() <= LONGEST {
        return plain;
    }
    let start: String = plain.chars().take(LONGEST - 1).collect();
    format!("{}…", start.trim_end())
}

/// What is kept in update.txt, which the window of the app reads too.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct News {
    /// the newest one, if it is newer than this app
    pub release: Option<Release>,
    /// the screen for this version was open
    pub shown: Option<Version>,
    /// the user does not want this version
    pub skip: Option<Version>,
}

impl News {
    /// Lines of the versions that installed updates by themselves are left out.
    pub fn parse(text: &str) -> Self {
        let lines = || text.lines().filter_map(|line| line.split_once('='));
        let find = |name: &str| {
            let line = lines().find(|line| line.0.trim() == name)?;
            Version::parse(line.1.trim())
        };
        let points = lines().filter(|line| line.0.trim() == "new").map(|line| {
            let (name, text) = line.1.split_once('|').unwrap_or(("", line.1));
            Point {
                name: plain(name),
                text: plain(text),
            }
        });
        Self {
            release: find("version").map(|version| Release {
                version,
                points: points.take(MOST).collect(),
            }),
            shown: find("shown"),
            skip: find("skip"),
        }
    }

    pub fn text(&self) -> String {
        let mut text = String::new();
        let mut add = |name: &str, value: &str| text += &format!("{name} = {value}\n");
        if let Some(release) = &self.release {
            add("version", &release.version.to_string());
            for point in &release.points {
                let name = point.name.replace('|', "/");
                add("new", &format!("{name} | {}", point.text));
            }
        }
        for (name, version) in [("shown", self.shown), ("skip", self.skip)] {
            if let Some(version) = version {
                add(name, &version.to_string());
            }
        }
        text
    }

    pub fn is_skipped(&self) -> bool {
        let version = self.release.as_ref().map(|release| release.version);
        version.is_some() && version == self.skip
    }

    /// If the screen opens by itself: once for each version.
    pub fn is_due(&self) -> bool {
        let version = self.release.as_ref().map(|release| release.version);
        version.is_some() && version != self.shown && !self.is_skipped()
    }
}

#[derive(Debug, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    /// none are needed
    Number,
    Text(String),
    List(Vec<Json>),
    Map(Vec<(String, Json)>),
}

impl Json {
    fn parse(text: &str) -> Option<Self> {
        let mut rest = text;
        let value = value(&mut rest, 0)?;
        rest.trim_ascii().is_empty().then_some(value)
    }

    fn get(&self, name: &str) -> Option<&Self> {
        let Self::Map(parts) = self else {
            return None;
        };
        parts.iter().find(|part| part.0 == name).map(|part| &part.1)
    }

    fn text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }
}

/// If the text goes on with this, which is then skipped.
fn skip(rest: &mut &str, wanted: &str) -> bool {
    let next = rest.trim_ascii_start().strip_prefix(wanted);
    *rest = next.unwrap_or(rest);
    next.is_some()
}

fn value(rest: &mut &str, depth: u8) -> Option<Json> {
    if depth > 32 {
        return None;
    }
    for (word, value) in [
        ("null", Json::Null),
        ("true", Json::Bool(true)),
        ("false", Json::Bool(false)),
    ] {
        if skip(rest, word) {
            return Some(value);
        }
    }
    if skip(rest, "\"") {
        return text(rest).map(Json::Text);
    }
    if skip(rest, "[") {
        let mut list = Vec::new();
        if skip(rest, "]") {
            return Some(Json::List(list));
        }
        loop {
            list.push(value(rest, depth + 1)?);
            if !skip(rest, ",") {
                return skip(rest, "]").then_some(Json::List(list));
            }
        }
    }
    if skip(rest, "{") {
        let mut map = Vec::new();
        if skip(rest, "}") {
            return Some(Json::Map(map));
        }
        loop {
            let name = skip(rest, "\"").then(|| text(rest))??;
            if !skip(rest, ":") {
                return None;
            }
            map.push((name, value(rest, depth + 1)?));
            if !skip(rest, ",") {
                return skip(rest, "}").then_some(Json::Map(map));
            }
        }
    }
    *rest = rest.trim_ascii_start();
    let is_part = |letter: char| letter.is_ascii_digit() || "+-.eE".contains(letter);
    let end = rest.find(|letter| !is_part(letter)).unwrap_or(rest.len());
    let is_number = end > 0;
    *rest = &rest[end..];
    is_number.then_some(Json::Number)
}

/// Up to the quote at its end.
fn text(rest: &mut &str) -> Option<String> {
    let mut text = String::new();
    let mut letters = rest.char_indices();
    loop {
        match letters.next()? {
            (at, '"') => {
                *rest = &rest[at + 1..];
                return Some(text);
            }
            (_, '\\') => text.push(match letters.next()?.1 {
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                'b' | 'f' => ' ',
                'u' => {
                    let mut code = 0;
                    for _ in 0..4 {
                        code = code * 16 + letters.next()?.1.to_digit(16)?;
                    }
                    // half of a letter in two parts, which none of the names here have
                    char::from_u32(code).unwrap_or('?')
                }
                letter => letter,
            }),
            (_, letter) => text.push(letter),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(tag: &str, file: &str, more: &str) -> String {
        format!(
            r##"{{"tag_name": "{tag}", "body": "Some \"words\"\r\n\r\n## New\r\n\r\n- **Caf\u00e9.** One\r\n- Two\r\n\r\n- Three", {more}
            "id": 1.5e3, "assets": [{{"name": "source.zip"}}, {{"size": 2, "name": "{file}"}}]}}"##
        )
    }

    fn point(name: &str, text: &str) -> Point {
        Point {
            name: name.into(),
            text: text.into(),
        }
    }

    #[test]
    fn a_release_is_read() {
        let file = "BorderlessWM-0.26.0-windows-x64.zip";
        let good = answer("v0.26.0", file, "");
        let release = read(&good).unwrap();
        assert_eq!(release.version, Version(0, 26, 0));
        assert_eq!(release.points, [point("Café.", "One"), point("", "Two")]);
        assert!(release.page().ends_with("/releases/tag/v0.26.0"));
        for (tag, file, more) in [
            ("v0.26.0", file, r#""draft": true,"#),
            ("v0.26.0", file, r#""prerelease": true,"#),
            ("v0.26.0-beta", file, ""),
            ("v0.26.0/../..", file, ""),
            ("0.26.0", file, ""),
            ("latest", file, ""),
            // the zip of another version, or none
            ("v0.27.0", file, ""),
            ("v0.26.0", "BorderlessWM.zip", ""),
        ] {
            assert_eq!(read(&answer(tag, file, more)), None);
        }
        for (from, to) in [
            ("\"assets\"", "\"files\""),
            ("}]}", "}]"),
            ("}]}", "}]} more"),
        ] {
            assert_eq!(read(&good.replace(from, to)), None, "{to}");
        }
        // whatever is wrong with it, it does not crash
        for at in (0..good.len()).filter(|at| good.is_char_boundary(*at)) {
            read(&good[..at]);
        }
    }

    #[test]
    fn notes_get_plain() {
        for (from, to) in [
            (
                "a [link](https://example.org/a) and `code`",
                "a link and code",
            ),
            ("[one](1)[two](2)", "onetwo"),
            ("[x] is [no link]", "[x] is [no link]"),
            ("[open](never", "[open](never"),
            ("**bold**\tand\u{7}  more ", "bold and more"),
        ] {
            assert_eq!(plain(from), to);
        }
        assert_eq!(plain(&"é".repeat(500)).chars().count(), LONGEST);
        assert_eq!(points(&"- a\n".repeat(20)).len(), MOST);
        assert_eq!(points("No list\n-- \n- \n"), []);
    }

    #[test]
    fn news_shows_once() {
        let mut news = News::default();
        assert!(!news.is_due() && !news.is_skipped());
        let points = vec![point("A | b.", "One = two | three"), point("", "Four")];
        let version = Version(0, 30, 0);
        news.release = Some(Release { version, points });
        assert!(news.is_due());
        let read = News::parse(&news.text());
        let points = &read.release.as_ref().unwrap().points;
        assert_eq!(points[0], point("A / b.", "One = two | three"));
        assert_eq!(points[1], point("", "Four"));
        news.shown = Some(version);
        assert!(!news.is_due() && !news.is_skipped());
        news.shown = Some(Version(0, 29, 0));
        news.skip = Some(version);
        assert!(!news.is_due() && News::parse(&news.text()).is_skipped());
        news.skip = Some(Version(0, 29, 0));
        assert!(news.is_due());
        // from a version that installed updates
        let old = News::parse("installed = 0.30.0\nskip = 0.29.0\nwhy = It ended\n");
        assert_eq!((old.release, old.skip), (None, Some(Version(0, 29, 0))));
    }

    #[test]
    fn newer_is_newer() {
        let parse = |text| Version::parse(text).unwrap();
        assert!(parse("0.25.0") > parse("0.9.12"));
        assert!(parse("1.0.0") > parse("0.99.99"));
        assert_eq!(parse("0.25.1").to_string(), "0.25.1");
        for bad in ["", "1", "1.2", "1.2.3.4", "1.2.x", "1.+2.3", "1.2.70000"] {
            assert_eq!(Version::parse(bad), None, "{bad}");
        }
        assert_ne!(Version::own(), Version::default());
    }
}
