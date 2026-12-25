//! The colors of what shows over the screen, for the light and the dark mode of Windows.

use crate::settings::Colors;

/// All as 0xRRGGBB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    pub zone: u32,
    pub chosen: u32,
    pub edge: u32,
    pub number: u32,
    /// the panel with layouts, and the name of a layout
    pub panel: u32,
    pub panel_edge: u32,
    /// behind a layout, and under the mouse
    pub panel_tile: u32,
    pub panel_hover: u32,
    /// a switch that is off
    pub panel_dim: u32,
    pub panel_zone: u32,
    /// around the layout that is used now
    pub panel_now: u32,
    pub text: u32,
}

const DARK: Theme = Theme {
    zone: 0x2B3440,
    chosen: 0x3F9BE0,
    edge: 0x8FA3BA,
    number: 0xE8EEF5,
    panel: 0x2B2B2B,
    panel_edge: 0x454545,
    panel_tile: 0x383838,
    panel_hover: 0x474747,
    panel_dim: 0xA0A0A0,
    panel_zone: 0x6F86A6,
    panel_now: 0x4CC2FF,
    text: 0xFFFFFF,
};

const LIGHT: Theme = Theme {
    zone: 0xEEF3F9,
    chosen: 0x7DBBF0,
    edge: 0x9DB0C6,
    number: 0x34465A,
    panel: 0xF9F9F9,
    panel_edge: 0xD6D6D6,
    panel_tile: 0xECECEC,
    panel_hover: 0xDFDFDF,
    panel_dim: 0x767676,
    panel_zone: 0x8FA5C0,
    panel_now: 0x0067C0,
    text: 0x1B1B1B,
};

/// How much of the parts of a zone shows, from 0 to 1. The zone itself has the opacity from the
/// settings. The rest has more, so that it is still clear when the zones are hardly there.
#[derive(Clone, Copy)]
pub struct Strength {
    pub zone: f32,
    pub chosen: f32,
    pub edge: f32,
    pub number: f32,
    /// behind the number, in the color of the zone, for what is under it
    pub plate: f32,
}

impl Strength {
    pub fn new(opacity: f32) -> Self {
        let at_least = |least: f32| least + (1.0 - least) * opacity;
        Self {
            zone: opacity,
            chosen: at_least(0.25),
            edge: at_least(0.4),
            number: at_least(0.85),
            plate: at_least(0.6),
        }
    }
}

impl Theme {
    /// The mode and the colors that the user picked come first.
    pub fn new(is_light: bool, picked: Colors) -> Self {
        let is_light = picked.light.unwrap_or(is_light);
        let theme = if is_light { LIGHT } else { DARK };
        Self {
            zone: picked.zone.unwrap_or(theme.zone),
            chosen: picked.chosen.unwrap_or(theme.chosen),
            edge: picked.edge.unwrap_or(theme.edge),
            number: picked.number.unwrap_or(theme.number),
            ..theme
        }
    }
}

/// The mode for apps in the settings of Windows. An old Windows only has the light one.
#[cfg(windows)]
pub fn is_light() -> bool {
    use windows::core::w;
    is_on(w!("AppsUseLightTheme"))
}

/// The mode of the taskbar can be another one.
#[cfg(windows)]
pub fn is_taskbar_light() -> bool {
    use windows::core::w;
    is_on(w!("SystemUsesLightTheme"))
}

#[cfg(windows)]
fn is_on(name: windows::core::PCWSTR) -> bool {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    use windows::core::w;

    let mut light = 1u32;
    let mut size = size_of::<u32>() as u32;
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let to = Some((&raw mut light).cast());
    let size = Some(&raw mut size);
    let kind = RRF_RT_REG_DWORD;
    let result = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, kind, None, to, size) };
    result.is_err() || light != 0
}
