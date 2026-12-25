//! Draws the zones with the graphics card, in the way that PowerToys does, see NOTICE.

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_PRESENT_OPTIONS_IMMEDIATELY,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_ROUNDED_RECT, D2D1CreateFactory, ID2D1Factory,
    ID2D1HwndRenderTarget,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_WORD_WRAPPING_NO_WRAP, DWriteCreateFactory,
    IDWriteFactory, IDWriteTextFormat,
};
use windows::core::{Result, w};

use crate::overlay::{ROUND, inset, number_on_monitor, title_place};
use crate::panel::Panel;
use crate::theme::{Strength, Theme};
use crate::zones::{Rect, back_to_front};

pub struct Painter {
    target: ID2D1HwndRenderTarget,
    text: IDWriteFactory,
    size: (i32, i32),
}

/// What to draw, inside of an area that starts at 0.
pub struct Scene<'a> {
    pub size: (i32, i32),
    /// the monitor that the text is made for
    pub screen: Rect,
    /// how many zones each monitor has
    pub counts: &'a [usize],
    pub zones: &'a [Rect],
    pub chosen: &'a [usize],
    pub numbers: bool,
    /// from 0 to 1
    pub opacity: f32,
    /// with the corner of the area
    pub panel: Option<(&'a Panel, (i32, i32))>,
    pub title: Option<&'a str>,
    pub theme: Theme,
}

fn size_of((width, height): (i32, i32)) -> D2D_SIZE_U {
    D2D_SIZE_U {
        width: width.max(1) as u32,
        height: height.max(1) as u32,
    }
}

fn color(rgb: u32, a: f32) -> D2D1_COLOR_F {
    let part = |shift: u32| (rgb >> shift & 0xFF) as f32 / 255.0;
    D2D1_COLOR_F {
        r: part(16),
        g: part(8),
        b: part(0),
        a,
    }
}

impl Painter {
    pub fn new(window: HWND, size: (i32, i32)) -> Result<Self> {
        let about = D2D1_RENDER_TARGET_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                ..Default::default()
            },
            // so that a unit is a pixel
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        };
        let place = D2D1_HWND_RENDER_TARGET_PROPERTIES {
            hwnd: window,
            pixelSize: size_of(size),
            // else drawing waits for the screen
            presentOptions: D2D1_PRESENT_OPTIONS_IMMEDIATELY,
        };
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            Ok(Self {
                target: factory.CreateHwndRenderTarget(&about, &place)?,
                text: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
                size,
            })
        }
    }

    pub fn draw(&mut self, scene: &Scene) -> Result<()> {
        let target = &self.target;
        unsafe {
            if self.size != scene.size {
                target.Resize(&size_of(scene.size))?;
                self.size = scene.size;
            }
            let theme = &scene.theme;
            let brush = |rgb, opacity| target.CreateSolidColorBrush(&color(rgb, opacity), None);
            let strength = Strength::new(scene.opacity);
            let plain = brush(theme.zone, strength.zone)?;
            let chosen = brush(theme.chosen, strength.chosen)?;
            let edge = brush(theme.edge, strength.edge)?;
            let number = brush(theme.number, strength.number)?;
            let plate = brush(theme.zone, strength.plate)?;
            let chosen_plate = brush(theme.chosen, strength.plate)?;
            let size = (scene.screen.height() as f32 / 24.0).max(12.0);
            let font = self.font(size)?;
            target.BeginDraw();
            target.Clear(Some(&color(0, 0.0)));
            let mut order = back_to_front(scene.zones);
            order.sort_by_key(|zone| scene.chosen.contains(zone));
            for index in order {
                let zone = inset(scene.zones[index]);
                // the middle of a line that is 1 wide
                let place = D2D_RECT_F {
                    left: zone.left as f32 + 0.5,
                    top: zone.top as f32 + 0.5,
                    right: zone.right as f32 - 0.5,
                    bottom: zone.bottom as f32 - 0.5,
                };
                let shape = D2D1_ROUNDED_RECT {
                    rect: place,
                    radiusX: ROUND as f32,
                    radiusY: ROUND as f32,
                };
                let is_chosen = scene.chosen.contains(&index);
                let fill = if is_chosen { &chosen } else { &plain };
                target.FillRoundedRectangle(&shape, fill);
                target.DrawRoundedRectangle(&shape, &edge, 1.0, None);
                if scene.numbers {
                    let (x, y) = (
                        (place.left + place.right) / 2.0,
                        (place.top + place.bottom) / 2.0,
                    );
                    let back = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: x - size * 0.8,
                            top: y - size * 0.8,
                            right: x + size * 0.8,
                            bottom: y + size * 0.8,
                        },
                        radiusX: size * 0.3,
                        radiusY: size * 0.3,
                    };
                    let plate = if is_chosen { &chosen_plate } else { &plate };
                    target.FillRoundedRectangle(&back, plate);
                    let text: Vec<u16> = number_on_monitor(index, scene.counts)
                        .to_string()
                        .encode_utf16()
                        .collect();
                    let (options, mode) =
                        (D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
                    target.DrawText(&text, &font, &place, &number, options, mode);
                }
            }
            if let Some((panel, corner)) = scene.panel {
                self.draw_panel(panel, corner, theme)?;
            }
            if let Some(title) = scene.title {
                let place = title_place(scene.screen);
                let shape = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: place.left as f32,
                        top: place.top as f32,
                        right: place.right as f32,
                        bottom: place.bottom as f32,
                    },
                    radiusX: 8.0,
                    radiusY: 8.0,
                };
                let back = target.CreateSolidColorBrush(&color(theme.panel, 0.95), None)?;
                let white = target.CreateSolidColorBrush(&color(theme.text, 1.0), None)?;
                target.FillRoundedRectangle(&shape, &back);
                let font = self.font(scene.screen.height() as f32 / 26.0)?;
                let text: Vec<u16> = title.encode_utf16().collect();
                let (options, mode) = (D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
                target.DrawText(&text, &font, &shape.rect, &white, options, mode);
            }
            target.EndDraw(None, None)
        }
    }

    /// Text in the middle.
    fn font(&self, size: f32) -> Result<IDWriteTextFormat> {
        unsafe {
            let font = self.text.CreateTextFormat(
                w!("Segoe UI"),
                None,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("en-us"),
            )?;
            font.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            font.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            font.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            Ok(font)
        }
    }

    fn draw_panel(&self, panel: &Panel, (left, top): (i32, i32), theme: &Theme) -> Result<()> {
        let target = &self.target;
        let draw = |place: Rect, fill: u32, line: u32, round: f32| -> Result<()> {
            let place = place.offset(-left, -top);
            let shape = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: place.left as f32 + 0.5,
                    top: place.top as f32 + 0.5,
                    right: place.right as f32 - 0.5,
                    bottom: place.bottom as f32 - 0.5,
                },
                radiusX: round,
                radiusY: round,
            };
            unsafe {
                let fill = target.CreateSolidColorBrush(&color(fill, 1.0), None)?;
                let line = target.CreateSolidColorBrush(&color(line, 1.0), None)?;
                target.FillRoundedRectangle(&shape, &fill);
                target.DrawRoundedRectangle(&shape, &line, 1.0, None);
            }
            Ok(())
        };
        draw(panel.place, theme.panel, theme.panel_edge, 8.0)?;
        for (index, tile) in panel.tiles.iter().enumerate() {
            if tile.number == panel.now {
                draw(tile.around(), theme.panel, theme.panel_now, 6.0)?;
            }
            for (zone, place) in tile.zones.iter().enumerate() {
                let is_chosen = panel.chosen == Some((index, zone));
                let fill = if is_chosen {
                    theme.chosen
                } else {
                    theme.panel_zone
                };
                let line = if tile.is_canvas {
                    theme.panel_edge
                } else {
                    fill
                };
                draw(*place, fill, line, 3.0)?;
            }
        }
        Ok(())
    }
}
