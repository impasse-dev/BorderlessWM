//! What this app has learned about the borders of other apps, in frames.txt. Some with a title bar of their own
//! leave room for the frame of Windows after that is gone, which is then grey, so they keep it. Some put their
//! border back just after they open. Only the running app writes the file, and it can be deleted: the app then
//! finds out again.

/// When there are more, the ones that were used longest ago go.
const MOST: usize = 1000;
const KEEPS: &str = "keeps its frame";
const LOSES: &str = "loses its frame";
const RETURNS: &str = "puts its border back";

#[derive(Clone, Debug, PartialEq, Eq)]
struct App {
    /// the name of its file
    name: String,
    /// None if it has not been tried
    keeps: Option<bool>,
    /// it puts its border back when it opens
    returns: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Frames {
    /// the one that was used last is at the end
    apps: Vec<App>,
    /// something is not in the file yet
    is_new: bool,
}

impl Frames {
    pub fn parse(text: &str) -> Self {
        let mut frames = Self::default();
        for line in text.lines() {
            let Some((name, facts)) = line.split_once('|') else {
                continue;
            };
            let name = name.trim();
            for fact in facts.split(',').map(str::trim).filter(|_| !name.is_empty()) {
                match fact {
                    KEEPS | LOSES => frames.set_keeps(name, fact == KEEPS),
                    RETURNS => frames.set_returns(name, true),
                    _ => {}
                }
            }
        }
        frames.is_new = false;
        frames
    }

    pub fn text(&self) -> String {
        let line = |app: &App| {
            let keeps = app.keeps.map(|keeps| if keeps { KEEPS } else { LOSES });
            let returns = app.returns.then_some(RETURNS);
            let facts: Vec<&str> = keeps.into_iter().chain(returns).collect();
            format!("{} | {}\n", app.name, facts.join(", "))
        };
        self.apps.iter().map(line).collect()
    }

    /// This also counts as using it, so it is the last one then.
    fn of(&mut self, name: &str) -> Option<&mut App> {
        let same = |app: &App| app.name.eq_ignore_ascii_case(name);
        let index = self.apps.iter().position(same)?;
        if index + 1 != self.apps.len() {
            self.apps[index..].rotate_left(1);
            self.is_new = true;
        }
        self.apps.last_mut()
    }

    /// If this app keeps its frame, when that is known.
    pub fn keeps(&mut self, name: &str) -> Option<bool> {
        self.of(name)?.keeps
    }

    /// If this app puts its border back when it opens.
    pub fn returns(&mut self, name: &str) -> bool {
        self.of(name).is_some_and(|app| app.returns)
    }

    pub fn set_keeps(&mut self, name: &str, keeps: bool) {
        self.set(name, |app| app.keeps = Some(keeps));
    }

    pub fn set_returns(&mut self, name: &str, returns: bool) {
        self.set(name, |app| app.returns = returns);
    }

    fn set(&mut self, name: &str, change: impl FnOnce(&mut App)) {
        let old = self.of(name).cloned();
        let mut app = old.clone().unwrap_or(App {
            name: name.to_owned(),
            keeps: None,
            returns: false,
        });
        change(&mut app);
        if old.as_ref() == Some(&app) {
            return;
        }
        if old.is_some() {
            self.apps.pop();
        }
        self.is_new |= old.is_some();
        if app.keeps.is_some() || app.returns {
            self.apps.push(app);
            let extra = self.apps.len().saturating_sub(MOST);
            self.apps.drain(..extra);
            self.is_new = true;
        }
    }

    /// If there is something to save. It then counts as saved.
    pub fn take_new(&mut self) -> bool {
        std::mem::take(&mut self.is_new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_what_apps_do() {
        let mut frames = Frames::default();
        assert_eq!(frames.keeps("a.exe"), None);
        frames.set_keeps("A.exe", true);
        assert!(frames.take_new() && !frames.take_new());
        frames.set_keeps("a.exe", true);
        assert!(!frames.take_new());
        frames.set_returns("b.exe", true);
        frames.set_keeps("a.exe", false);
        frames.set_returns("a.exe", true);
        assert_eq!(frames.keeps("A.EXE"), Some(false));
        assert!(frames.returns("b.exe") && frames.keeps("b.exe").is_none());
        let text = "A.exe | loses its frame, puts its border back\nb.exe | puts its border back\n";
        assert_eq!(frames.text(), text);
        assert_eq!(Frames::parse(text).text(), text);
        let odd = Frames::parse("x\n | keeps its frame\nc.exe | what\nd.exe | loses its frame, x");
        assert_eq!(odd.text(), "d.exe | loses its frame\n");
    }

    #[test]
    fn forgets_what_is_no_longer_so() {
        let mut frames = Frames::default();
        frames.set_returns("a.exe", false);
        assert!(!frames.take_new());
        frames.set_returns("a.exe", true);
        frames.set_returns("a.exe", false);
        assert_eq!(frames.text(), "");
        assert!(frames.take_new());
    }

    #[test]
    fn forgets_the_one_that_was_used_longest_ago() {
        let mut frames = Frames::default();
        for number in 0..MOST {
            frames.set_keeps(&format!("{number}.exe"), number % 2 == 0);
        }
        // this one is in use, so the next one goes
        assert_eq!(frames.keeps("0.exe"), Some(true));
        frames.set_keeps("new.exe", true);
        assert_eq!(frames.apps.len(), MOST);
        assert_eq!(frames.keeps("0.exe"), Some(true));
        assert_eq!(frames.keeps("1.exe"), None);
        assert_eq!(frames.keeps("2.exe"), Some(true));
    }
}
