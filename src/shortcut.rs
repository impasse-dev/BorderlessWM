//! Shortcuts that open an app: what they start, and what else uses the same keys.

use std::path::PathBuf;

use crate::grab::{Held, Modifier, Series};
use crate::settings::{Action, Keys, Settings};

/// what the shell calls the apps from the Store, before their names
pub const STORE: &str = r"shell:AppsFolder\";
/// All windows of older apps from the Store are in this one, so its name says nothing.
pub const STORE_FRAME: &str = "ApplicationFrameHost.exe";

/// An entry in the Start menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub file: PathBuf,
    pub target: String,
    pub words: String,
}

/// What is known about the app that is to open.
#[derive(Clone, Debug, Default)]
pub struct ToOpen {
    /// the name of its file
    pub app: String,
    /// a file that the user chose for it, or an app from the Store
    pub chosen: String,
    /// where its file was when it was open last
    pub known: String,
}

pub fn name_of(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// None for something that Windows knows by its name alone.
pub fn folder_of(file: &str) -> Option<&str> {
    let folder = file.rsplit_once('\\').map(|parts| parts.0);
    folder.filter(|_| !file.starts_with(STORE))
}

/// What to start, the best first.
pub fn pick(wanted: &ToOpen, links: &[Link], exists: impl Fn(&str) -> bool) -> String {
    if !wanted.chosen.is_empty() {
        return wanted.chosen.clone();
    }
    if wanted.known.starts_with(STORE) {
        return wanted.known.clone();
    }
    // with other words it can be something else in the app, such as a page of a browser
    let plain = |link: &&Link| link.words.trim().is_empty();
    let same = |link: &&Link| link.target.eq_ignore_ascii_case(&wanted.known);
    // these apps have a folder for each version, and start with a file that stays
    let starts = |link: &&Link| {
        let words = link.words.to_lowercase();
        let mut words = words.split_whitespace();
        let next = words.find(|word| *word == "--processstart");
        let app = next.and_then(|_| words.next());
        app.is_some_and(|app| app.trim_matches('"') == wanted.app.to_lowercase())
    };
    let named = |link: &&Link| name_of(&link.target).eq_ignore_ascii_case(&wanted.app);
    let found = links.iter().find(|link| plain(link) && same(link));
    let found = found.or_else(|| links.iter().find(starts));
    if let Some(link) = found {
        return link.file.to_string_lossy().into_owned();
    }
    if exists(&wanted.known) {
        return wanted.known.clone();
    }
    let found = links.iter().find(|link| plain(link) && named(link));
    found.map_or(wanted.app.clone(), |link| {
        link.file.to_string_lossy().into_owned()
    })
}

/// Where the files of apps with a shortcut were last, in apps.txt. Only the running app writes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Known(Vec<(String, String)>);

impl Known {
    pub fn parse(text: &str) -> Self {
        let lines = text.lines().filter_map(|line| line.split_once('='));
        let apps = lines.map(|(app, file)| (app.trim().to_owned(), file.trim().to_owned()));
        Self(apps.collect())
    }

    pub fn text(&self) -> String {
        let lines = self.0.iter().map(|(app, file)| format!("{app} = {file}\n"));
        lines.collect()
    }

    pub fn of(&self, app: &str) -> Option<&str> {
        let mut apps = self.0.iter();
        let found = apps.find(|known| known.0.eq_ignore_ascii_case(app))?;
        Some(&found.1)
    }

    /// Gives if anything changed.
    pub fn set(&mut self, app: &str, file: &str) -> bool {
        if self.of(app) == Some(file) {
            return false;
        }
        self.0.retain(|known| !known.0.eq_ignore_ascii_case(app));
        self.0.push((app.to_owned(), file.to_owned()));
        true
    }

    /// Forgets the apps that have no shortcut anymore.
    pub fn keep(&mut self, is_used: impl Fn(&str) -> bool) -> bool {
        let before = self.0.len();
        self.0.retain(|known| is_used(&known.0));
        self.0.len() != before
    }
}

/// What a shortcut opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    /// the app of the profile with this number
    Profile(usize),
    Setup(usize),
}

const DIGITS: std::ops::RangeInclusive<u32> = 0x30..=0x39;

/// What this app does with the keys already, if it is not this one that has them.
pub fn used(settings: &Settings, keys: Keys, own: Option<Owner>) -> Option<String> {
    let action = Action::ALL
        .into_iter()
        .find(|action| settings.keys(*action) == Some(keys));
    if let Some(action) = action {
        return Some(format!("{} uses this one.", action.title()));
    }
    let held = keys.held();
    let mut all = Series::ALL.into_iter();
    let series = all.find(|series| settings.held(*series) == Some(held) && series.has(keys.key));
    let fixed = match series {
        Some(Series::Layout) => "Changing the layout",
        Some(Series::Switch) => "Switching windows",
        Some(Series::Stretch) if settings.snapping => "Stretching windows",
        Some(Series::Swap) if settings.snapping => "Swapping windows",
        // X
        _ if settings.rotate && keys.key == 0x58 && held == Held::of(&[Modifier::Alt]) => {
            "Rotating windows"
        }
        _ => return opens(settings, keys, own),
    };
    Some(format!("{fixed} uses this one."))
}

/// Why these keys cannot be held for all arrow keys or numbers.
pub fn series_problem(settings: &Settings, series: Series, held: Held) -> Option<String> {
    if let Some(problem) = series.problem(held) {
        return Some(problem.into());
    }
    if series == Series::Layout {
        // a single number can be in use, and would go before this
        let mut actions = Action::ALL.into_iter();
        let is = |keys: Keys| series.has(keys.key) && keys.held() == held;
        if let Some(action) = actions.find(|action| settings.keys(*action).is_some_and(is)) {
            return Some(format!("{} uses one of these.", action.title()));
        }
        let apps = settings.openers().filter_map(|(_, profile)| profile.keys);
        let setups = settings.setups.iter().filter_map(|setup| setup.keys);
        return apps
            .chain(setups)
            .find(|keys| is(*keys))
            .and_then(|keys| opens(settings, keys, None));
    }
    let mut others = Series::ARROWS.into_iter().filter(|other| *other != series);
    let does = match others.find(|other| settings.held(*other) == Some(held))? {
        Series::Swap => "swapping",
        Series::Stretch => "stretching",
        Series::Switch | Series::Layout => "switching between",
    };
    Some(format!("This one is for {does} windows."))
}

/// The other app or setup that these keys open.
pub fn opens(settings: &Settings, keys: Keys, own: Option<Owner>) -> Option<String> {
    let mut setups = settings.setups.iter().enumerate();
    let is_setup =
        setups.find(|(at, setup)| Some(Owner::Setup(*at)) != own && setup.keys == Some(keys));
    if let Some((_, setup)) = is_setup {
        return Some(format!("This one starts the setup {}.", setup.name));
    }
    let mut others = settings.openers();
    let (_, other) =
        others.find(|(at, other)| Some(Owner::Profile(*at)) != own && other.keys == Some(keys))?;
    let end = other.app.len().saturating_sub(4);
    let name = match other.app.get(end..) {
        Some(last) if last.eq_ignore_ascii_case(".exe") => &other.app[..end],
        _ => &other.app,
    };
    Some(format!("This one opens {name}."))
}

/// What Windows does with keys, going by the list of Microsoft. They can be used for something else.
const WINDOWS: [(&str, &str); 48] = [
    ("Win+A", "the quick settings"),
    ("Win+B", "the icons next to the clock"),
    ("Win+C", "Copilot"),
    ("Win+D", "the desktop"),
    ("Win+E", "File Explorer"),
    ("Win+F", "the Feedback Hub"),
    ("Win+G", "the Game Bar"),
    ("Win+H", "voice typing"),
    ("Win+I", "the settings of Windows"),
    ("Win+K", "casting"),
    ("Win+M", "minimising all windows"),
    ("Win+N", "the notifications"),
    ("Win+O", "locking the rotation"),
    ("Win+P", "the displays"),
    ("Win+Q", "the search"),
    ("Win+R", "Run"),
    ("Win+S", "the search"),
    ("Win+T", "the taskbar"),
    ("Win+U", "the accessibility settings"),
    ("Win+V", "the clipboard history"),
    ("Win+W", "the widgets"),
    ("Win+X", "the menu of the Start button"),
    ("Win+Z", "the snap layouts"),
    ("Win+Space", "the keyboard language"),
    ("Win+Pause", "the system settings"),
    ("Win+Home", "minimising the other windows"),
    ("Win+Shift+S", "screenshots"),
    ("Win+Shift+M", "bringing back minimised windows"),
    ("Win+Shift+Space", "the keyboard language"),
    ("Win+Ctrl+D", "a new desktop"),
    ("Win+Ctrl+F4", "closing a desktop"),
    ("Win+Ctrl+C", "colour filters"),
    ("Win+Ctrl+F", "finding computers"),
    ("Win+Ctrl+L", "Live Captions"),
    ("Win+Ctrl+N", "the Narrator settings"),
    ("Win+Ctrl+O", "the on-screen keyboard"),
    ("Win+Ctrl+Q", "Quick Assist"),
    ("Win+Ctrl+S", "speech recognition"),
    ("Win+Ctrl+V", "the sound output"),
    ("Win+Ctrl+Space", "the keyboard language"),
    ("Win+Ctrl+Shift+B", "restarting the screen"),
    ("Win+Alt+B", "HDR"),
    ("Win+Alt+D", "the date and time"),
    ("Win+Alt+G", "recording the last moments"),
    ("Win+Alt+K", "muting the microphone"),
    ("Win+Alt+R", "recording the screen"),
    ("Alt+F4", "closing the window"),
    ("Alt+Space", "the menu of the window"),
];

/// Windows does not let an app have these.
pub fn is_reserved(keys: Keys) -> bool {
    let delete = keys.ctrl && keys.alt && keys.name().ends_with("+Delete");
    delete || keys.win && keys.name().ends_with("+L") && !keys.ctrl && !keys.alt && !keys.shift
}

/// What else the keys are for, which they do not do anymore then.
pub fn warning(keys: Keys) -> Option<String> {
    let name = keys.name();
    let known = WINDOWS.iter().find(|known| known.0 == name);
    let is_digit = DIGITS.contains(&keys.key) && keys.win && !(keys.ctrl && keys.alt);
    let does = known.map(|known| known.1);
    if let Some(does) = does.or(is_digit.then_some("the taskbar")) {
        return Some(format!("Replaces the shortcut of Windows for {does}"));
    }
    let is_common = !keys.win && !(keys.ctrl && keys.alt);
    is_common.then(|| "Other apps no longer get these keys".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Profile;
    use crate::setups::Setup;

    fn link(file: &str, target: &str, words: &str) -> Link {
        Link {
            file: file.into(),
            target: target.into(),
            words: words.into(),
        }
    }

    fn to_open(app: &str, known: &str) -> ToOpen {
        ToOpen {
            app: app.into(),
            known: known.into(),
            ..ToOpen::default()
        }
    }

    #[test]
    fn the_start_menu_goes_first() {
        let links = [
            link("Other.lnk", r"D:\old\Browser.exe", ""),
            link("Mail.lnk", r"C:\Browser.exe", "--app=mail"),
            link("Browser.lnk", r"C:\Browser.exe", ""),
            link("Chat.lnk", r"C:\Chat\Update.exe", "--processStart Chat.exe"),
        ];
        let go = |app, known| pick(&to_open(app, known), &links, |path| path.contains(':'));
        assert_eq!(go("Browser.exe", r"c:\browser.exe"), "Browser.lnk");
        // only its folder for this version is known
        assert_eq!(go("Chat.exe", r"C:\Chat\app-1.2\Chat.exe"), "Chat.lnk");
        // another copy of the app than the one in the menu
        assert_eq!(go("Browser.exe", r"E:\Browser.exe"), r"E:\Browser.exe");
        // it was never open
        assert_eq!(go("browser.exe", ""), "Other.lnk");
        assert_eq!(go("Game.exe", ""), "Game.exe");
        assert_eq!(go("Update.exe", ""), "Update.exe");
    }

    #[test]
    fn what_the_user_chose_is_what_opens() {
        let links = [link("Game.lnk", r"C:\Game.exe", "")];
        let mut game = to_open("Game.exe", r"C:\Game.exe");
        game.chosen = r"D:\Launcher.exe".into();
        assert_eq!(pick(&game, &links, |_| true), r"D:\Launcher.exe");
        let store = to_open("Game.exe", r"shell:AppsFolder\Game_1!App");
        assert_eq!(pick(&store, &links, |_| false), store.known);
    }

    #[test]
    fn only_a_file_has_a_folder() {
        assert_eq!(folder_of(r"C:\Games\Game.exe"), Some(r"C:\Games"));
        assert_eq!(folder_of("Game.exe"), None);
        assert_eq!(folder_of(r"shell:AppsFolder\Game_1!App"), None);
    }

    #[test]
    fn known_apps_stay_known() {
        let mut known = Known::default();
        assert!(known.set("Game.exe", r"C:\a = b\Game.exe"));
        assert!(!known.set("game.exe", r"C:\a = b\Game.exe"));
        known.set("Other.exe", r"C:\Other.exe");
        assert_eq!(Known::parse(&known.text()), known);
        assert!(known.keep(|app| app == "Game.exe"));
        assert_eq!(known.of("GAME.exe"), Some(r"C:\a = b\Game.exe"));
        assert_eq!(known.of("Other.exe"), None);
    }

    #[test]
    fn a_shortcut_does_one_thing() {
        let mut settings = Settings::default();
        let mut game = Profile::new("Game.exe");
        game.keys = Keys::parse("Win+Alt+G");
        settings.profiles = vec![game];
        let used = |settings: &Settings, text: &str, profile| {
            used(settings, Keys::parse(text).unwrap(), profile)
        };
        let action = used(&settings, "Win+Space", None);
        assert_eq!(action.unwrap(), "Fullscreen uses this one.");
        assert!(used(&settings, "Win+Ctrl+3", None).is_some());
        assert!(used(&settings, "Win+Ctrl+Alt+3", None).is_none());
        assert!(used(&settings, "Win+Alt+3", None).is_none());
        let other = used(&settings, "Win+Alt+G", None);
        assert_eq!(other.unwrap(), "This one opens Game.");
        assert_eq!(used(&settings, "Win+Alt+G", Some(Owner::Profile(0))), None);
        assert!(used(&settings, "Win+Alt+G", Some(Owner::Setup(0))).is_some());
        settings.setups = vec![Setup::parse("Work | shortcut Win+Alt+W")];
        let other = used(&settings, "Win+Alt+W", Some(Owner::Profile(0)));
        assert_eq!(other.unwrap(), "This one starts the setup Work.");
        assert_eq!(used(&settings, "Win+Alt+W", Some(Owner::Setup(0))), None);
        settings.exclude("Game.exe", true);
        assert_eq!(used(&settings, "Win+Alt+G", None), None);
    }

    #[test]
    fn keys_for_arrows_and_numbers_do_one_thing() {
        let mut settings = Settings::default();
        let mut game = Profile::new("Game.exe");
        game.keys = Keys::parse("Win+Alt+3");
        settings.profiles = vec![game];
        settings.set_keys(Action::Open, Keys::parse("Win+Shift+5"));
        let problem = |series, held: &str| {
            series_problem(&settings, series, Held::parse(held).unwrap()).unwrap_or_default()
        };
        assert!(problem(Series::Swap, "Win+Ctrl+Alt").contains("stretching"));
        assert!(problem(Series::Stretch, "Win+Alt").contains("swapping"));
        assert!(problem(Series::Stretch, "Win").contains("moving"));
        assert!(problem(Series::Swap, "Win+Ctrl+Shift").contains("switching"));
        assert!(problem(Series::Switch, "Win+Alt").contains("swapping"));
        assert!(problem(Series::Switch, "Win").contains("moving"));
        assert_eq!(problem(Series::Switch, "Win+Ctrl"), "");
        assert_eq!(problem(Series::Swap, "Win+Alt"), "");
        assert_eq!(problem(Series::Stretch, "Win+Ctrl"), "");
        // the arrow keys and the numbers do not get in each other's way
        assert_eq!(problem(Series::Layout, "Win+Ctrl+Alt"), "");
        assert_eq!(problem(Series::Layout, "Win+Alt"), "This one opens Game.");
        assert!(problem(Series::Layout, "Win+Shift").starts_with("Open"));
        assert!(problem(Series::Layout, "Shift").contains("a number"));
    }

    #[test]
    fn what_windows_does_with_keys() {
        let keys = |text| Keys::parse(text).unwrap();
        for (known, _) in WINDOWS {
            assert_eq!(keys(known).name(), known);
        }
        assert!(warning(keys("Win+E")).unwrap().contains("File Explorer"));
        assert!(warning(keys("Win+2")).unwrap().contains("taskbar"));
        assert!(warning(keys("Ctrl+C")).is_some());
        for free in ["Win+Alt+J", "Ctrl+Alt+J", "Win+Ctrl+J"] {
            assert_eq!(warning(keys(free)), None, "{free}");
        }
        assert!(is_reserved(keys("Win+L")) && is_reserved(keys("Ctrl+Alt+Delete")));
        assert!(!is_reserved(keys("Win+Ctrl+L")));
    }
}
