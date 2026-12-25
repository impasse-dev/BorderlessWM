//! The files next to the app.

use std::path::PathBuf;
use std::time::SystemTime;
use std::{env, fs};

use crate::desktop;
use crate::frames::Frames;
use crate::log;
use crate::places::Places;
use crate::settings::Settings;
use crate::shortcut::Known;
use crate::window::{self, Monitor};

pub fn file(name: &str) -> PathBuf {
    let app = env::current_exe().unwrap_or_default();
    app.with_file_name(name)
}

/// When the settings file was written.
pub fn saved() -> Option<SystemTime> {
    fs::metadata(file("settings.txt")).ok()?.modified().ok()
}

pub fn load() -> Settings {
    let mut settings = read();
    look(&mut settings);
    settings
}

/// What the layouts depend on besides the file: the monitors and the desktop.
pub fn look(settings: &mut Settings) {
    window::set_span(settings.span);
    settings.desktop = desktop::now();
    settings.has_desktops = desktop::all().len() > 1;
    let tall = |screen: &Monitor| screen.full.height() > screen.full.width();
    let screens = window::screens().into_iter();
    settings.tall = screens.filter(tall).map(|screen| screen.name).collect();
}

fn read() -> Settings {
    let path = file("settings.txt");
    let Ok(text) = fs::read_to_string(&path) else {
        let settings = Settings {
            introduced: false,
            ..Settings::default()
        };
        let _ = fs::write(path, settings.text());
        return settings;
    };
    let (settings, bad) = Settings::parse(&text);
    for line in bad {
        log(&format!("settings: cannot read \"{line}\""));
    }
    settings
}

pub fn save(settings: &Settings) {
    if let Err(error) = fs::write(file("settings.txt"), settings.text()) {
        log(&format!("settings: {error}"));
    }
}

const PLACES: &str = "places.txt";

pub fn places() -> Places {
    Places::parse(&fs::read_to_string(file(PLACES)).unwrap_or_default())
}

pub fn save_places(places: &Places) {
    if let Err(error) = fs::write(file(PLACES), places.text()) {
        log(&format!("{PLACES}: {error}"));
    }
}

const APPS: &str = "apps.txt";

pub fn known() -> Known {
    Known::parse(&fs::read_to_string(file(APPS)).unwrap_or_default())
}

pub fn save_known(known: &Known) {
    if let Err(error) = fs::write(file(APPS), known.text()) {
        log(&format!("{APPS}: {error}"));
    }
}

const FRAMES: &str = "frames.txt";

pub fn frames() -> Frames {
    Frames::parse(&fs::read_to_string(file(FRAMES)).unwrap_or_default())
}

pub fn save_frames(frames: &Frames) {
    if let Err(error) = fs::write(file(FRAMES), frames.text()) {
        log(&format!("{FRAMES}: {error}"));
    }
}
