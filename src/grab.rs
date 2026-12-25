//! The shortcuts with a mouse button, which move a window or change its size from anywhere in it.

/// The keys that can be held with a button, in the order in which they are written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modifier {
    Win,
    Ctrl,
    Alt,
    Shift,
}

impl Modifier {
    pub const ALL: [Self; 4] = [Self::Win, Self::Ctrl, Self::Alt, Self::Shift];

    pub fn name(self) -> &'static str {
        match self {
            Self::Win => "Win",
            Self::Ctrl => "Ctrl",
            Self::Alt => "Alt",
            Self::Shift => "Shift",
        }
    }
}

/// Which of the keys are held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Held(pub [bool; 4]);

impl Held {
    pub fn of(keys: &[Modifier]) -> Self {
        Self(Modifier::ALL.map(|key| keys.contains(&key)))
    }

    pub fn has(self, key: Modifier) -> bool {
        self.0[key as usize]
    }

    pub fn is_empty(self) -> bool {
        self == Self::default()
    }

    pub fn keys(self) -> impl Iterator<Item = Modifier> {
        Modifier::ALL.into_iter().filter(move |key| self.has(*key))
    }

    /// For the settings file, such as "Win+Shift".
    pub fn parse(text: &str) -> Option<Self> {
        let mut held = Self::default();
        for part in text.split('+').map(str::trim) {
            let mut all = Modifier::ALL.into_iter();
            let key = all.find(|key| key.name().eq_ignore_ascii_case(part))?;
            held.0[key as usize] = true;
        }
        Some(held)
    }

    pub fn text(self) -> String {
        self.name().replace(' ', "")
    }

    /// Such as "Win + Shift".
    pub fn name(self) -> String {
        let names: Vec<_> = self.keys().map(Modifier::name).collect();
        names.join(" + ")
    }
}

/// Shortcuts with all arrow keys or all numbers. The user chooses what is held with them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Series {
    /// the active window and the one in the next zone
    Swap,
    /// the active window over more zones
    Stretch,
    Layout,
    /// the window beside the active one becomes the active one
    Switch,
}

impl Series {
    pub const ALL: [Self; 4] = [Self::Swap, Self::Stretch, Self::Layout, Self::Switch];
    /// With the arrow keys. If two have the same keys, the first one keeps them.
    pub const ARROWS: [Self; 3] = [Self::Swap, Self::Stretch, Self::Switch];

    /// For the settings file.
    pub fn name(self) -> &'static str {
        match self {
            Self::Swap => "swap windows",
            Self::Stretch => "stretch windows",
            Self::Layout => "change layout",
            Self::Switch => "switch windows",
        }
    }

    /// For the user.
    pub fn title(self) -> &'static str {
        match self {
            Self::Swap => "Swap with the next zone",
            Self::Stretch => "Stretch over more zones",
            Self::Layout => "Change the layout",
            Self::Switch => "Switch to the window beside it",
        }
    }

    /// What is pressed while the keys are held.
    pub fn end(self) -> &'static str {
        match self {
            Self::Swap | Self::Stretch | Self::Switch => "arrows",
            Self::Layout => "number",
        }
    }

    /// If it has the key with this code, also one of the numbers at the right of the keyboard.
    pub fn has(self, key: u32) -> bool {
        match self {
            Self::Swap | Self::Stretch | Self::Switch => matches!(key, 0x25..=0x28),
            Self::Layout => matches!(key, 0x30..=0x39 | 0x60..=0x69),
        }
    }

    /// For everyone who has not chosen other keys.
    pub fn standard(self) -> Held {
        use Modifier::{Alt, Ctrl, Shift, Win};
        Held::of(match self {
            Self::Swap => &[Win, Alt],
            Self::Stretch => &[Win, Ctrl, Alt],
            Self::Layout => &[Win, Ctrl],
            Self::Switch => &[Win, Ctrl, Shift],
        })
    }

    /// Why these keys cannot be held for it.
    pub fn problem(self, held: Held) -> Option<&'static str> {
        let is_layout = self == Self::Layout;
        if held.is_empty() || held == Held::of(&[Modifier::Shift]) {
            Some(if is_layout {
                "Hold Win, Ctrl or Alt with a number."
            } else {
                "Hold Win, Ctrl or Alt with an arrow key."
            })
        } else if !is_layout && held == Held::of(&[Modifier::Win]) {
            Some("This one is for moving windows.")
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Middle,
    Right,
    /// the two at the side
    Fourth,
    Fifth,
}

impl Button {
    const ALL: [(Self, &str, &str); 5] = [
        (Self::Left, "Left", "Left mouse"),
        (Self::Middle, "Middle", "Middle mouse"),
        (Self::Right, "Right", "Right mouse"),
        (Self::Fourth, "Mouse4", "Mouse 4"),
        (Self::Fifth, "Mouse5", "Mouse 5"),
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grab {
    pub held: Held,
    pub button: Button,
}

impl Grab {
    pub fn new(keys: &[Modifier], button: Button) -> Self {
        let held = Held::of(keys);
        Self { held, button }
    }

    /// Moves a window, for everyone who has not chosen another one.
    pub fn standard() -> Self {
        Self::new(&[Modifier::Win], Button::Middle)
    }

    /// Changes the size, when that is turned on. Not the same as the one that moves.
    pub fn standard_size(other: Option<Self>) -> Self {
        let first = Self::new(&[Modifier::Win, Modifier::Shift], Button::Middle);
        if other == Some(first) {
            Self::new(&[Modifier::Win, Modifier::Alt], Button::Middle)
        } else {
            first
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        let mut held = Held::default();
        let mut button = None;
        for part in text.split('+').map(str::trim) {
            let is = |name: &str| name.eq_ignore_ascii_case(part);
            if let Some(key) = Modifier::ALL.into_iter().find(|key| is(key.name())) {
                held.0[key as usize] = true;
            } else if button.is_none() {
                button = Some(Button::ALL.iter().find(|button| is(button.1))?.0);
            } else {
                return None;
            }
        }
        let grab = Self {
            held,
            button: button?,
        };
        grab.problem().is_none().then_some(grab)
    }

    fn write(self, plus: &str, name: impl Fn(&(Button, &str, &str)) -> String) -> String {
        let keys = self.held.keys().map(|key| key.name().to_owned());
        let button = Button::ALL.iter().find(|button| button.0 == self.button);
        let parts: Vec<_> = keys.chain(button.map(name)).collect();
        parts.join(plus)
    }

    /// For the settings file.
    pub fn text(self) -> String {
        self.write("+", |button| button.1.into())
    }

    /// For the user.
    pub fn name(self) -> String {
        self.write(" + ", |button| button.2.into())
    }

    /// Why it cannot be used: it would take normal clicks away from apps.
    pub fn problem(self) -> Option<&'static str> {
        let is_side = matches!(self.button, Button::Fourth | Button::Fifth);
        if !is_side && self.held.is_empty() {
            return Some("Hold Win, Ctrl, Alt or Shift with this button.");
        }
        let only_shift = self.held == Held::of(&[Modifier::Shift]);
        let selects = matches!(self.button, Button::Left | Button::Right);
        (only_shift && selects).then_some("Hold Win, Ctrl or Alt with this button.")
    }
}

/// What the keys do while a window is dragged. The ones that are held for the drag itself cannot do
/// anything else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Roles {
    /// all of them, during a drag of a title bar
    pub zones: Held,
    /// more than one zone
    pub more: Option<Modifier>,
    /// no zone at all
    pub free: Option<Modifier>,
}

impl Roles {
    pub fn of(drag: Option<Grab>) -> Self {
        use Modifier::{Alt, Ctrl, Shift, Win};
        let held = drag.map(|drag| drag.held).unwrap_or_default();
        let zones = if held.is_empty() && drag.is_some() {
            Held::of(&[Win])
        } else {
            held
        };
        let first = |keys: [Modifier; 4], other| {
            let mut keys = keys.into_iter();
            keys.find(|key| !zones.has(*key) && Some(*key) != other)
        };
        let more = first([Ctrl, Shift, Win, Alt], None);
        let free = first([Alt, Shift, Win, Ctrl], more);
        Self { zones, more, free }
    }
}

#[cfg(test)]
mod tests {
    use super::Modifier::{Alt, Ctrl, Shift, Win};
    use super::*;

    #[test]
    fn a_shortcut_is_written_as_it_is_read() {
        for text in [
            "Win+Middle",
            "Ctrl+Alt+Shift+Left",
            "Mouse4",
            "Shift+Mouse5",
        ] {
            let grab = Grab::parse(text).unwrap();
            assert_eq!(grab.text(), text);
        }
        let grab = Grab::parse("shift + win+RIGHT").unwrap();
        assert_eq!(grab, Grab::new(&[Win, Shift], Button::Right));
        assert_eq!(grab.name(), "Win + Shift + Right mouse");
        assert_eq!(Grab::parse("Mouse5").unwrap().name(), "Mouse 5");
        for bad in [
            "",
            "Win",
            "Win+Q",
            "Win+Left+Right",
            "+Left",
            "Win+Middle mouse",
        ] {
            assert_eq!(Grab::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn normal_clicks_stay_with_the_apps() {
        for bad in ["Left", "Middle", "Right", "Shift+Left", "Shift+Right"] {
            assert_eq!(Grab::parse(bad), None, "{bad}");
        }
        for good in ["Shift+Middle", "Ctrl+Left", "Alt+Right", "Mouse4"] {
            assert!(Grab::parse(good).is_some(), "{good}");
        }
    }

    #[test]
    fn each_key_does_one_thing_in_a_drag() {
        let roles = |text| {
            let roles = Roles::of(Grab::parse(text));
            (roles.zones, roles.more, roles.free)
        };
        assert_eq!(
            roles("Win+Middle"),
            (Held::of(&[Win]), Some(Ctrl), Some(Alt))
        );
        assert_eq!(
            roles("Alt+Middle"),
            (Held::of(&[Alt]), Some(Ctrl), Some(Shift))
        );
        assert_eq!(
            roles("Ctrl+Left"),
            (Held::of(&[Ctrl]), Some(Shift), Some(Alt))
        );
        let both = Held::of(&[Ctrl, Alt]);
        assert_eq!(roles("Ctrl+Alt+Left"), (both, Some(Shift), Some(Win)));
        // the zones can still show for a title bar
        assert_eq!(roles("Mouse4"), (Held::of(&[Win]), Some(Ctrl), Some(Alt)));
        let all = Held::of(&Modifier::ALL);
        assert_eq!(roles("Win+Ctrl+Alt+Shift+Left"), (all, None, None));
        // turned off
        assert_eq!(roles(""), (Held::default(), Some(Ctrl), Some(Alt)));
    }

    #[test]
    fn the_two_are_not_the_same() {
        let first = Grab::standard_size(Some(Grab::standard()));
        assert_eq!(first.text(), "Win+Shift+Middle");
        assert_eq!(Grab::standard_size(Some(first)).text(), "Win+Alt+Middle");
    }
}
