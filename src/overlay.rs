//! The see-through window that shows the zones. The graphics card draws it, or if that fails, GDI.

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWM_BB_BLURREGION, DWM_BB_ENABLE, DWM_BLURBEHIND, DwmEnableBlurBehindWindow,
};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

use crate::painter::{Painter, Scene};
use crate::panel::Panel;
use crate::settings::Colors;
use crate::theme::{self, Theme};
use crate::zones::{Rect, back_to_front};

/// drawn as nothing at all
const NOTHING: COLORREF = COLORREF(0x030201);

#[derive(Clone, PartialEq)]
struct Picture {
    area: Rect,
    zones: Vec<Rect>,
    chosen: Vec<usize>,
    /// how many zones each monitor has, as the numbers start again on each
    counts: Vec<usize>,
    /// The monitor that the text is made for. The area can be all monitors.
    screen: Rect,
    numbers: bool,
    panel: Option<Panel>,
    /// the name of a layout that was just chosen
    title: Option<String>,
    theme: Theme,
}

thread_local! {
    static GRAPHICS: Cell<bool> = const { Cell::new(false) };
    static NUMBERS: Cell<bool> = const { Cell::new(true) };
    static TITLE: RefCell<Option<String>> = const { RefCell::new(None) };
    static COLORS: Cell<Option<Colors>> = const { Cell::new(None) };
    /// for as long as the overlay shows
    static THEME: Cell<Option<Theme>> = const { Cell::new(None) };
    static PICTURE: RefCell<Option<Picture>> = const { RefCell::new(None) };
}

/// How the pictures were drawn since the overlay showed up, for the log.
#[derive(Clone, Copy, Default)]
struct Pace {
    pictures: u32,
    longest: Duration,
}

pub struct Overlay {
    window: HWND,
    painter: RefCell<Option<Painter>>,
    opacity: Cell<i32>,
    pace: Cell<Pace>,
}

/// GDI has the colors the other way around.
fn gdi(color: u32) -> COLORREF {
    COLORREF((color & 0xFF) << 16 | color & 0xFF00 | color >> 16)
}

impl Overlay {
    pub fn new(instance: HINSTANCE) -> windows::core::Result<Self> {
        let name = w!("BorderlessZones_Overlay");
        let class = WNDCLASSW {
            lpfnWndProc: Some(on_message),
            hInstance: instance,
            lpszClassName: name,
            ..Default::default()
        };
        let style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE;
        let style = style | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
        unsafe {
            RegisterClassW(&class);
            let window = CreateWindowExW(
                style,
                name,
                name,
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance),
                None,
            )?;
            Ok(Self {
                window,
                painter: RefCell::new(None),
                opacity: Cell::new(100),
                pace: Cell::default(),
            })
        }
    }

    /// The opacity is in percent.
    pub fn set_look(&self, opacity: i32, colors: Colors, numbers: bool, graphics: bool) {
        COLORS.set(Some(colors));
        NUMBERS.set(numbers);
        let opacity = opacity.clamp(0, 100);
        self.opacity.set(opacity);
        let mut painter = self.painter.borrow_mut();
        if !graphics {
            *painter = None;
        } else if painter.is_none() {
            // now, because the first time takes a while
            *painter = self.new_painter((64, 64));
            let first = Scene {
                size: (64, 64),
                screen: Rect::new(0, 0, 64, 64),
                counts: &[1],
                zones: &[Rect::new(0, 0, 64, 64)],
                chosen: &[],
                numbers: true,
                opacity: 1.0,
                panel: None,
                title: None,
                theme: Theme::new(false, colors),
            };
            if let Some(Err(error)) = painter.as_mut().map(|painter| painter.draw(&first)) {
                crate::log(&format!("graphics card: {error}"));
                *painter = None;
            }
        }
        self.set_graphics(painter.is_some());
    }

    /// The window becomes see-through in another way for the graphics card than for GDI.
    fn set_graphics(&self, on: bool) {
        GRAPHICS.set(on);
        let (color, opacity, flags) = if on {
            // each pixel has its own opacity
            (COLORREF(0), 255, LWA_ALPHA)
        } else {
            let opacity = (self.opacity.get() * 255 / 100) as u8;
            (NOTHING, opacity, LWA_COLORKEY | LWA_ALPHA)
        };
        let _ = unsafe { SetLayeredWindowAttributes(self.window, color, opacity, flags) };
        see_through(self.window, on);
    }

    fn new_painter(&self, size: (i32, i32)) -> Option<Painter> {
        match Painter::new(self.window, size) {
            Ok(painter) => Some(painter),
            Err(error) => {
                crate::log(&format!("graphics card: {error}"));
                None
            }
        }
    }

    /// With the graphics card, if it is used.
    fn paint(&self, picture: &Picture) -> bool {
        let mut painter = self.painter.borrow_mut();
        if painter.is_none() {
            return false;
        }
        let area = picture.area;
        let zones: Vec<Rect> = picture
            .zones
            .iter()
            .map(|zone| zone.offset(-area.left, -area.top))
            .collect();
        let scene = Scene {
            size: (area.width(), area.height()),
            screen: picture.screen.offset(-area.left, -area.top),
            counts: &picture.counts,
            zones: &zones,
            chosen: &picture.chosen,
            numbers: picture.numbers,
            opacity: self.opacity.get() as f32 / 100.0,
            title: picture.title.as_deref(),
            theme: picture.theme,
            panel: picture
                .panel
                .as_ref()
                .map(|panel| (panel, (area.left, area.top))),
        };
        let started = Instant::now();
        // the driver can have started again since
        for _ in 0..2 {
            let drawn = painter.as_mut().map(|painter| painter.draw(&scene));
            match drawn {
                Some(Ok(())) => break,
                Some(Err(error)) => crate::log(&format!("graphics card: {error}")),
                None => break,
            }
            *painter = self.new_painter(scene.size);
        }
        if painter.is_none() {
            self.set_graphics(false);
            return false;
        }
        self.count(started.elapsed());
        true
    }

    fn count(&self, took: Duration) {
        let mut pace = self.pace.get();
        pace.pictures += 1;
        pace.longest = pace.longest.max(took);
        self.pace.set(pace);
    }

    /// Shows with the next pictures.
    pub fn set_title(&self, title: Option<String>) {
        TITLE.set(title);
    }

    pub fn show(&self, area: Rect, zones: &[Rect], chosen: &[usize], panel: Option<&Panel>) {
        self.show_all(&[(area, zones.to_vec())], 0, chosen, panel);
    }

    /// The zones of several monitors. The chosen ones are on the one with this number.
    pub fn show_all(
        &self,
        monitors: &[(Rect, Vec<Rect>)],
        now: usize,
        chosen: &[usize],
        panel: Option<&Panel>,
    ) {
        let areas = monitors.iter().map(|monitor| monitor.0);
        let around = areas.reduce(|a, b| {
            Rect::new(
                a.left.min(b.left),
                a.top.min(b.top),
                a.right.max(b.right),
                a.bottom.max(b.bottom),
            )
        });
        let counts: Vec<usize> = monitors.iter().map(|monitor| monitor.1.len()).collect();
        let before: usize = counts.iter().take(now).sum();
        self.draw(Picture {
            area: around.unwrap_or_default(),
            zones: monitors.iter().flat_map(|m| m.1.clone()).collect(),
            chosen: chosen.iter().map(|zone| before + zone).collect(),
            counts,
            screen: monitors.get(now).map(|m| m.0).unwrap_or_default(),
            numbers: NUMBERS.get(),
            panel: panel.cloned(),
            title: TITLE.with_borrow(Clone::clone),
            theme: Self::theme(),
        });
    }

    /// Only the place where a window will go.
    pub fn show_place(&self, area: Rect, place: Option<Rect>, panel: Option<&Panel>) {
        self.draw(Picture {
            area,
            zones: place.into_iter().collect(),
            chosen: vec![0],
            counts: vec![1],
            screen: area,
            numbers: false,
            panel: panel.cloned(),
            title: TITLE.with_borrow(Clone::clone),
            theme: Self::theme(),
        });
    }

    /// The places that windows will get, which look like zones.
    pub fn show_places(&self, area: Rect, places: Vec<Rect>) {
        self.draw(Picture {
            area,
            counts: vec![places.len()],
            zones: places,
            chosen: Vec::new(),
            screen: area,
            numbers: false,
            panel: None,
            title: None,
            theme: Self::theme(),
        });
    }

    fn theme() -> Theme {
        THEME.get().unwrap_or_else(|| {
            let theme = Theme::new(theme::is_light(), COLORS.get().unwrap_or_default());
            THEME.set(Some(theme));
            theme
        })
    }

    fn draw(&self, picture: Picture) {
        let area = picture.area;
        let picture = Some(picture);
        let before = PICTURE.replace(picture.clone());
        if before == picture {
            return;
        }
        let (width, height) = (area.width(), area.height());
        let top = Some(HWND_TOPMOST);
        let place = |flags| unsafe {
            let flags = SWP_NOACTIVATE | flags;
            let _ = SetWindowPos(self.window, top, area.left, area.top, width, height, flags);
        };
        if before.is_none_or(|before| before.area != area) {
            // drawn before it shows, so that there is no old picture for a moment
            place(SET_WINDOW_POS_FLAGS(0));
            if let Some(picture) = &picture {
                self.paint(picture);
            }
            place(SWP_SHOWWINDOW);
        }
        if picture.is_some_and(|picture| self.paint(&picture)) {
            return;
        }
        let started = Instant::now();
        unsafe {
            let _ = InvalidateRect(Some(self.window), None, false);
            let _ = UpdateWindow(self.window);
        }
        self.count(started.elapsed());
    }

    pub fn is_shown(&self) -> bool {
        PICTURE.with_borrow(Option::is_some)
    }

    pub fn hide(&self) {
        THEME.set(None);
        if PICTURE.take().is_some() {
            let _ = unsafe { ShowWindow(self.window, SW_HIDE) };
            let pace = self.pace.take();
            crate::log(&format!(
                "zones: {} pictures, {:.1} ms at most",
                pace.pictures,
                pace.longest.as_secs_f32() * 1000.0
            ));
        }
    }
}

/// Lets the opacity of each pixel count. Nothing is blurred, as the region is off the screen.
fn see_through(window: HWND, on: bool) {
    unsafe {
        let nowhere = CreateRectRgn(-2, -2, -1, -1);
        let blur = DWM_BLURBEHIND {
            dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION,
            fEnable: on.into(),
            hRgnBlur: nowhere,
            ..Default::default()
        };
        let _ = DwmEnableBlurBehindWindow(window, &blur);
        let _ = DeleteObject(nowhere.into());
    }
}

fn paint(window: HWND, picture: &Picture) {
    let (width, height) = (picture.area.width(), picture.area.height());
    unsafe {
        let mut paint = PAINTSTRUCT::default();
        let screen = BeginPaint(window, &mut paint);
        // drawn off the screen first, so that it does not flicker
        let canvas = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        let old_bitmap = SelectObject(canvas, bitmap.into());
        let nothing = CreateSolidBrush(NOTHING);
        let all = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };
        FillRect(canvas, &all, nothing);
        let theme = picture.theme;
        let edge = CreatePen(PS_INSIDEFRAME, 1, gdi(theme.edge));
        let old_pen = SelectObject(canvas, edge.into());
        let (plain, chosen) = (
            CreateSolidBrush(gdi(theme.zone)),
            CreateSolidBrush(gdi(theme.chosen)),
        );
        let old_brush = SelectObject(canvas, plain.into());
        let mut font = LOGFONTW {
            lfHeight: picture.screen.height() / 18,
            lfWeight: FW_SEMIBOLD.0 as i32,
            lfQuality: NONANTIALIASED_QUALITY,
            ..Default::default()
        };
        for (to, from) in font.lfFaceName.iter_mut().zip("Segoe UI".encode_utf16()) {
            *to = from;
        }
        let font = CreateFontIndirectW(&font);
        let old_font = SelectObject(canvas, font.into());
        SetBkMode(canvas, TRANSPARENT);
        SetTextColor(canvas, gdi(theme.number));
        let mut order = back_to_front(&picture.zones);
        order.sort_by_key(|zone| picture.chosen.contains(zone));
        for number in order {
            let zone = picture.zones[number].offset(-picture.area.left, -picture.area.top);
            let zone = inset(zone);
            let is_chosen = picture.chosen.contains(&number);
            SelectObject(canvas, if is_chosen { chosen } else { plain }.into());
            let round = 2 * ROUND;
            let _ = RoundRect(
                canvas,
                zone.left,
                zone.top,
                zone.right,
                zone.bottom,
                round,
                round,
            );
            if !picture.numbers {
                continue;
            }
            let mut text: Vec<u16> = number_on_monitor(number, &picture.counts)
                .to_string()
                .encode_utf16()
                .collect();
            let mut place = RECT {
                left: zone.left,
                top: zone.top,
                right: zone.right,
                bottom: zone.bottom,
            };
            let format = DT_CENTER | DT_VCENTER | DT_SINGLELINE;
            DrawTextW(canvas, &mut text, &mut place, format);
        }
        if let Some(panel) = &picture.panel {
            paint_panel(canvas, panel, (picture.area.left, picture.area.top), &theme);
        }
        if let Some(title) = &picture.title {
            let mut text: Vec<u16> = title.encode_utf16().collect();
            let mut place =
                title_place(picture.screen.offset(-picture.area.left, -picture.area.top));
            let back = CreateSolidBrush(gdi(theme.panel));
            FillRect(canvas, &place, back);
            let _ = DeleteObject(back.into());
            SetTextColor(canvas, gdi(theme.text));
            let format = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
            DrawTextW(canvas, &mut text, &mut place, format);
        }
        let _ = BitBlt(screen, 0, 0, width, height, Some(canvas), 0, 0, SRCCOPY);
        for old in [old_bitmap, old_pen, old_brush, old_font] {
            SelectObject(canvas, old);
        }
        for made in [
            HGDIOBJ::from(bitmap),
            nothing.into(),
            edge.into(),
            plain.into(),
            chosen.into(),
            font.into(),
        ] {
            let _ = DeleteObject(made);
        }
        let _ = DeleteDC(canvas);
        let _ = EndPaint(window, &paint);
    }
}

/// how round the corners of a zone are, in pixels
pub const ROUND: i32 = 10;

/// Zones that touch each other are drawn a little apart.
pub fn inset(zone: Rect) -> Rect {
    const GAP: i32 = 3;
    Rect::new(
        zone.left + GAP,
        zone.top + GAP,
        zone.right - GAP,
        zone.bottom - GAP,
    )
}

/// The number of a zone on its own monitor.
pub fn number_on_monitor(mut index: usize, counts: &[usize]) -> usize {
    for count in counts {
        if index < *count {
            break;
        }
        index -= count;
    }
    index + 1
}

/// Where the name of a layout goes: under the panel with layouts.
pub fn title_place(screen: Rect) -> RECT {
    let (width, height) = (screen.width(), screen.height());
    let half = (height / 3).min(width / 2);
    RECT {
        left: screen.left + width / 2 - half,
        top: screen.top + height / 5,
        right: screen.left + width / 2 + half,
        bottom: screen.top + height / 5 + height / 11,
    }
}

fn paint_panel(canvas: HDC, panel: &Panel, (left, top): (i32, i32), theme: &Theme) {
    let draw = |place: Rect, fill: u32, line: u32, round: i32| unsafe {
        let place = place.offset(-left, -top);
        let (fill, line) = (
            CreateSolidBrush(gdi(fill)),
            CreatePen(PS_INSIDEFRAME, 2, gdi(line)),
        );
        let old = [
            SelectObject(canvas, fill.into()),
            SelectObject(canvas, line.into()),
        ];
        let _ = RoundRect(
            canvas,
            place.left,
            place.top,
            place.right,
            place.bottom,
            round,
            round,
        );
        for old in old {
            SelectObject(canvas, old);
        }
        let _ = DeleteObject(fill.into());
        let _ = DeleteObject(line.into());
    };
    draw(panel.place, theme.panel, theme.panel_edge, 16);
    for (index, tile) in panel.tiles.iter().enumerate() {
        if tile.number == panel.now {
            draw(tile.around(), theme.panel, theme.panel_now, 10);
        }
        for (zone, place) in tile.zones.iter().enumerate() {
            let is_chosen = panel.chosen == Some((index, zone));
            let fill = if is_chosen {
                theme.chosen
            } else {
                theme.panel_zone
            };
            draw(
                *place,
                fill,
                if tile.is_canvas {
                    theme.panel_edge
                } else {
                    fill
                },
                6,
            );
        }
    }
}

unsafe extern "system" fn on_message(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_PAINT && GRAPHICS.get() {
        // Windows keeps the picture
        let _ = unsafe { ValidateRect(Some(window), None) };
        return LRESULT(0);
    }
    if message == WM_PAINT
        && let Some(picture) = PICTURE.with_borrow(Clone::clone)
    {
        paint(window, &picture);
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}
