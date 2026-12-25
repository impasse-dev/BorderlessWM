//! The window of the panel that opens from the icon next to the clock.

use std::cell::RefCell;

use windows::Win32::Foundation::{D2DERR_RECREATE_TARGET, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D_SIZE_U, D2D1_COLOR_F};
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dwm::{
    DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{InvalidateRect, UpdateWindow, ValidateRect};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

use crate::flyout::{self, Choice, Item, Now, WIDTH};
use crate::theme::Theme;
use crate::window::{self, Monitor, Window};
use crate::zones::{Direction, Rect};

struct Popup {
    window: HWND,
    now: Now,
    items: Vec<Item>,
    monitor: Monitor,
    theme: Theme,
    /// under the mouse
    hovered: Option<usize>,
    /// where the mouse button went down
    pressed: Option<usize>,
    /// from the keys
    focus: Option<usize>,
    /// of the mouse, because Windows also says that it moved when it did not
    mouse: Option<LPARAM>,
    painter: Option<Painter>,
    choose: fn(&Monitor, Choice),
}

thread_local! {
    static POPUP: RefCell<Option<Popup>> = const { RefCell::new(None) };
}

struct Painter {
    target: ID2D1HwndRenderTarget,
    small: IDWriteTextFormat,
    left: IDWriteTextFormat,
    middle: IDWriteTextFormat,
}

fn color(rgb: u32) -> D2D1_COLOR_F {
    let part = |shift: u32| (rgb >> shift & 0xFF) as f32 / 255.0;
    D2D1_COLOR_F {
        r: part(16),
        g: part(8),
        b: part(0),
        a: 1.0,
    }
}

fn shape(place: Rect, less: f32, round: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: place.left as f32 + less,
            top: place.top as f32 + less,
            right: place.right as f32 - less,
            bottom: place.bottom as f32 - less,
        },
        radiusX: round,
        radiusY: round,
    }
}

impl Painter {
    fn new(window: HWND, size: (i32, i32), dpi: u32) -> Result<Self> {
        let about = D2D1_RENDER_TARGET_PROPERTIES {
            // so that a unit is a pixel at 100 %
            dpiX: dpi as f32,
            dpiY: dpi as f32,
            ..Default::default()
        };
        let place = D2D1_HWND_RENDER_TARGET_PROPERTIES {
            hwnd: window,
            pixelSize: D2D_SIZE_U {
                width: size.0 as u32,
                height: size.1 as u32,
            },
            presentOptions: D2D1_PRESENT_OPTIONS_NONE,
        };
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let text: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let font = |size: f32, side| -> Result<IDWriteTextFormat> {
                let font = text.CreateTextFormat(
                    w!("Segoe UI"),
                    None,
                    DWRITE_FONT_WEIGHT_NORMAL,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("en-us"),
                )?;
                font.SetTextAlignment(side)?;
                font.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                font.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                // a long name ends in dots
                let dots = text.CreateEllipsisTrimmingSign(&font)?;
                let trimming = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    ..Default::default()
                };
                font.SetTrimming(&trimming, &dots)?;
                Ok(font)
            };
            Ok(Self {
                target: factory.CreateHwndRenderTarget(&about, &place)?,
                small: font(11.0, DWRITE_TEXT_ALIGNMENT_CENTER)?,
                left: font(13.0, DWRITE_TEXT_ALIGNMENT_LEADING)?,
                middle: font(13.0, DWRITE_TEXT_ALIGNMENT_CENTER)?,
            })
        }
    }

    fn fill(&self, place: Rect, rgb: u32, round: f32) -> Result<()> {
        unsafe {
            let brush = self.target.CreateSolidColorBrush(&color(rgb), None)?;
            let shape = shape(place, 0.0, round);
            self.target.FillRoundedRectangle(&shape, &brush);
        }
        Ok(())
    }

    fn outline(&self, place: Rect, rgb: u32, round: f32, wide: f32) -> Result<()> {
        unsafe {
            let brush = self.target.CreateSolidColorBrush(&color(rgb), None)?;
            let shape = shape(place, wide / 2.0, round);
            self.target.DrawRoundedRectangle(&shape, &brush, wide, None);
        }
        Ok(())
    }

    fn write(&self, text: &str, font: &IDWriteTextFormat, place: Rect, rgb: u32) -> Result<()> {
        let text: Vec<u16> = text.encode_utf16().collect();
        let place = shape(place, 0.0, 0.0).rect;
        unsafe {
            let brush = self.target.CreateSolidColorBrush(&color(rgb), None)?;
            let options = D2D1_DRAW_TEXT_OPTIONS_CLIP;
            let mode = DWRITE_MEASURING_MODE_NATURAL;
            self.target
                .DrawText(&text, font, &place, &brush, options, mode);
        }
        Ok(())
    }

    fn draw(&self, popup: &Popup) -> Result<()> {
        let theme = &popup.theme;
        unsafe {
            self.target.BeginDraw();
            self.target.Clear(Some(&color(theme.panel)));
        }
        for (index, item) in popup.items.iter().enumerate() {
            let place = item.place;
            let is_hovered = popup.hovered == Some(index);
            match item.choice {
                Choice::Layout(number) => {
                    let back = if is_hovered {
                        theme.panel_hover
                    } else {
                        theme.panel_tile
                    };
                    self.fill(place, back, 6.0)?;
                    let is_now = number == popup.now.layout;
                    if is_now {
                        self.outline(place, theme.panel_now, 6.0, 2.0)?;
                    }
                    let Some(tile) = popup.now.tiles.get(index) else {
                        continue;
                    };
                    let zone = if is_now {
                        theme.panel_now
                    } else {
                        theme.panel_zone
                    };
                    let (left, top) = (place.left + 8, place.top + 8);
                    let picture = Rect::new(left, top, place.right - 8, top + 34);
                    for part in tile.layout.zones(picture, 2) {
                        self.fill(part, zone, 1.5)?;
                        if tile.layout.is_canvas() {
                            self.outline(part, back, 1.5, 1.0)?;
                        }
                    }
                    let under = Rect::new(
                        place.left + 5,
                        picture.bottom + 3,
                        place.right - 5,
                        place.bottom - 4,
                    );
                    self.write(&tile.name, &self.small, under, theme.text)?;
                }
                Choice::Snapping(other) | Choice::All(other) => {
                    let name = match item.choice {
                        Choice::Snapping(_) => "Snap windows to zones",
                        _ => "All windows borderless",
                    };
                    self.write(name, &self.left, place, theme.text)?;
                    self.switch(place, !other, is_hovered, theme)?;
                }
                Choice::Setup(_)
                | Choice::Open
                | Choice::Settings
                | Choice::Quit
                | Choice::News => {
                    if is_hovered {
                        self.fill(place, theme.panel_hover, 4.0)?;
                    } else if matches!(item.choice, Choice::Setup(_) | Choice::Open | Choice::News)
                    {
                        self.fill(place, theme.panel_tile, 4.0)?;
                    }
                    let name = match item.choice {
                        Choice::Open => "Open",
                        Choice::Settings => "Settings",
                        Choice::Setup(number) => &popup.now.setups[number],
                        Choice::News => &popup.now.news_name(),
                        _ => "Quit",
                    };
                    self.write(name, &self.middle, place, theme.text)?;
                }
            }
            if popup.focus == Some(index) {
                let around = Rect::new(place.left - 3, place.top, place.right + 3, place.bottom);
                self.outline(around, theme.text, 5.0, 2.0)?;
            }
        }
        let line = popup.now.line();
        let line = Rect::new(14, line, WIDTH - 14, line + 1);
        self.fill(line, theme.panel_edge, 0.0)?;
        unsafe { self.target.EndDraw(None, None) }
    }

    fn switch(&self, line: Rect, on: bool, is_hovered: bool, theme: &Theme) -> Result<()> {
        let top = line.top + (line.height() - 18) / 2;
        let place = Rect::new(line.right - 36, top, line.right, top + 18);
        let dot = |left: i32| Rect::new(left, top + 4, left + 10, top + 14);
        if on {
            self.fill(place, theme.panel_now, 9.0)?;
            self.fill(dot(place.right - 14), theme.panel, 5.0)
        } else {
            if is_hovered {
                self.fill(place, theme.panel_hover, 9.0)?;
            }
            self.outline(place, theme.panel_dim, 9.0, 1.0)?;
            self.fill(dot(place.left + 4), theme.panel_dim, 5.0)
        }
    }
}

/// A new target, if the graphics driver started again.
fn paint(popup: &mut Popup) {
    for _ in 0..2 {
        if popup.painter.is_none() {
            let (place, dpi) = (Window(popup.window.0 as isize).outside(), popup.monitor.dpi);
            let size = (place.width(), place.height());
            popup.painter = Painter::new(popup.window, size, dpi)
                .inspect_err(|error| crate::log(&format!("panel: {error}")))
                .ok();
        }
        let Some(painter) = &popup.painter else {
            return;
        };
        match painter.draw(popup) {
            Ok(()) => return,
            Err(error) => {
                if error.code() != D2DERR_RECREATE_TARGET {
                    crate::log(&format!("panel: {error}"));
                }
                popup.painter = None;
            }
        }
    }
}

/// Opens at the mouse.
pub fn show(now: Now, monitor: Monitor, theme: Theme, choose: fn(&Monitor, Choice)) -> Result<()> {
    close();
    let name = w!("BorderlessZones_Panel");
    let scaled = |size: i32| size * monitor.dpi as i32 / 96;
    let size = (scaled(WIDTH), scaled(now.height()));
    let mouse = window::cursor();
    let place = flyout::place(monitor.area, (mouse.x, mouse.y), size, scaled(12));
    unsafe {
        let instance = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            style: CS_DROPSHADOW,
            lpfnWndProc: Some(on_message),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: name,
            ..Default::default()
        };
        RegisterClassW(&class);
        let window = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            name,
            w!("BorderlessWM"),
            WS_POPUP,
            place.left,
            place.top,
            place.width(),
            place.height(),
            None,
            None,
            Some(instance),
            None,
        )?;
        let set = |what, value: u32| {
            let size = size_of::<u32>() as u32;
            let _ = DwmSetWindowAttribute(window, what, (&raw const value).cast(), size);
        };
        set(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND.0 as u32);
        let edge = theme.panel_edge.swap_bytes() >> 8;
        set(DWMWA_BORDER_COLOR, edge);
        POPUP.set(Some(Popup {
            window,
            items: now.items(),
            now,
            monitor,
            theme,
            hovered: None,
            pressed: None,
            focus: None,
            mouse: None,
            painter: None,
            choose,
        }));
        let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        let _ = UpdateWindow(window);
        // so that a click elsewhere closes it, and the keys work
        Window(window.0 as isize).activate();
    }
    Ok(())
}

pub fn is_open() -> bool {
    POPUP.with_borrow(Option::is_some)
}

pub fn close() {
    // it is taken first, because the window says once more that it is not active
    let popup = POPUP.with_borrow_mut(Option::take);
    if let Some(popup) = popup {
        let _ = unsafe { DestroyWindow(popup.window) };
    }
}

fn change(act: impl FnOnce(&mut Popup)) {
    let window = POPUP.with_borrow_mut(|popup| {
        let popup = popup.as_mut()?;
        let before = (popup.hovered, popup.focus, popup.now.layout);
        let switches = (popup.now.snapping, popup.now.all);
        act(popup);
        let after = (popup.hovered, popup.focus, popup.now.layout);
        let same = before == after && switches == (popup.now.snapping, popup.now.all);
        (!same).then_some(popup.window)
    });
    if let Some(window) = window {
        let _ = unsafe { InvalidateRect(Some(window), None, false) };
    }
}

/// The popup is not borrowed while the app does it.
fn choose(index: usize) {
    let chosen = POPUP.with_borrow(|popup| {
        let popup = popup.as_ref()?;
        let choice = popup.items.get(index)?.choice;
        Some((popup.choose, popup.monitor.clone(), choice))
    });
    let Some((act, monitor, choice)) = chosen else {
        return;
    };
    match choice {
        Choice::Setup(_) | Choice::Open | Choice::Settings | Choice::Quit | Choice::News => close(),
        _ => change(|popup| {
            popup.now.choose(choice);
            popup.items = popup.now.items();
        }),
    }
    act(&monitor, choice);
}

fn on_key(key: u16) {
    let is_back = unsafe { GetKeyState(VK_SHIFT.0.into()) } < 0;
    let direction = match VIRTUAL_KEY(key) {
        VK_LEFT => Direction::Left,
        VK_RIGHT => Direction::Right,
        VK_UP => Direction::Up,
        VK_DOWN => Direction::Down,
        VK_TAB => {
            return change(|popup| {
                let count = popup.items.len();
                let next = popup.focus.map(|focus| {
                    let step = if is_back { count - 1 } else { 1 };
                    (focus + step) % count
                });
                popup.focus = Some(next.unwrap_or(0));
            });
        }
        VK_RETURN | VK_SPACE => {
            let focus = POPUP.with_borrow(|popup| popup.as_ref()?.focus);
            return focus.into_iter().for_each(choose);
        }
        VK_ESCAPE => return close(),
        _ => return,
    };
    change(|popup| popup.focus = Some(flyout::step(&popup.items, popup.focus, direction)));
}

unsafe extern "system" fn on_message(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let under = |popup: &Popup| {
        let part = |shift: u32| i32::from((lparam.0 >> shift) as i16);
        let scaled = |at: i32| at * 96 / popup.monitor.dpi as i32;
        flyout::item_at(&popup.items, scaled(part(0)), scaled(part(16)))
    };
    match message {
        WM_PAINT => {
            POPUP.with_borrow_mut(|popup| popup.iter_mut().for_each(paint));
            let _ = unsafe { ValidateRect(Some(window), None) };
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_ACTIVATE if wparam.0 & 0xFFFF == WA_INACTIVE as usize => close(),
        WM_MOUSEMOVE => {
            change(|popup| {
                if popup.mouse.replace(lparam) != Some(lparam) {
                    popup.hovered = under(popup);
                    popup.focus = None;
                }
            });
            let mut track = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: window,
                dwHoverTime: 0,
            };
            let _ = unsafe { TrackMouseEvent(&mut track) };
        }
        WM_MOUSELEAVE => change(|popup| popup.hovered = None),
        WM_LBUTTONDOWN => change(|popup| popup.pressed = under(popup)),
        WM_LBUTTONUP => {
            let hit = POPUP.with_borrow(|popup| {
                let popup = popup.as_ref()?;
                under(popup).filter(|item| popup.pressed == Some(*item))
            });
            hit.into_iter().for_each(choose);
        }
        WM_KEYDOWN => on_key(wparam.0 as u16),
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}
