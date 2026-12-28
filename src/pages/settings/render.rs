use thiserror::Error;
use winsafe::{self as w, co, gui, prelude::*};

use crate::{
    lib::{
        font,
        raster::{average_block, premultiplied_pixel},
        rect::Rect,
        settings_layout,
    },
    services::win32::{DibSection, Win32Error},
    theme::tokens::{
        Rgb, SettingsPalette, ThemeMode, render as render_tokens, settings, typography,
    },
};

const TITLE_TEXT: &str = "Settings";
const LOGIN_TITLE_TEXT: &str = "Start at login";
const LOGIN_DESCRIPTION_TEXT: &str = "Open the app automatically when you sign in.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingsView {
    pub theme: ThemeMode,
    pub start_at_login: bool,
}

#[derive(Debug, Error)]
pub enum SettingsRenderError {
    #[error("invalid {name} dimension {value}")]
    InvalidDimension { name: &'static str, value: i32 },
    #[error("failed to create {name} DIB section")]
    DibSection {
        name: &'static str,
        #[source]
        source: Win32Error,
    },
    #[error("GDI operation {operation} failed")]
    Gdi {
        operation: &'static str,
        #[source]
        source: co::ERROR,
    },
    #[error("failed to draw settings text")]
    Text {
        #[source]
        source: co::ERROR,
    },
}

pub struct SettingsRenderer {
    output_dib: DibSection,
    shape_dib: DibSection,
    dc: w::guard::DeleteDCGuard,
    header_font: w::guard::DeleteObjectGuard<w::HFONT>,
    card_title_font: w::guard::DeleteObjectGuard<w::HFONT>,
    body_font: w::guard::DeleteObjectGuard<w::HFONT>,
    rendered_view: Option<SettingsView>,
}

impl SettingsRenderer {
    pub fn new() -> Result<Self, SettingsRenderError> {
        let width = positive_u32("settings width", settings::WIDTH)?;
        let height = positive_u32("settings height", settings::HEIGHT)?;
        let scale = render_tokens::SHAPE_SCALE;
        let shape_width = positive_u32("settings shape width", settings::WIDTH * scale)?;
        let shape_height = positive_u32("settings shape height", settings::HEIGHT * scale)?;
        let output_dib =
            DibSection::new(width, height).map_err(|source| SettingsRenderError::DibSection {
                name: "output",
                source,
            })?;
        let shape_dib = DibSection::new(shape_width, shape_height).map_err(|source| {
            SettingsRenderError::DibSection {
                name: "shape",
                source,
            }
        })?;
        let dc = gdi("CreateCompatibleDC", w::HDC::NULL.CreateCompatibleDC())?;
        let header_font = gdi(
            "CreateFont",
            font::create_font(
                gui::dpi_y(settings::HEADER_FONT_SIZE),
                typography::TITLE_WEIGHT,
            ),
        )?;
        let card_title_font = gdi(
            "CreateFont",
            font::create_font(
                gui::dpi_y(settings::CARD_TITLE_FONT_SIZE),
                typography::TITLE_WEIGHT,
            ),
        )?;
        let body_font = gdi(
            "CreateFont",
            font::create_font(
                gui::dpi_y(settings::BODY_FONT_SIZE),
                typography::PERCENT_WEIGHT,
            ),
        )?;
        Ok(Self {
            output_dib,
            shape_dib,
            dc,
            header_font,
            card_title_font,
            body_font,
            rendered_view: None,
        })
    }

    pub fn paint(
        &mut self,
        hdc: &w::HDC,
        client_size: w::SIZE,
        view: SettingsView,
        app_name: &str,
        version: &str,
    ) -> Result<(), SettingsRenderError> {
        if self.rendered_view != Some(view) {
            self.render_shapes(view)?;
            self.rendered_view = Some(view);
        }
        self.blit(hdc, client_size)?;
        self.draw_texts(hdc, view, app_name, version)
    }

    fn render_shapes(&mut self, view: SettingsView) -> Result<(), SettingsRenderError> {
        let palette = SettingsPalette::for_mode(view.theme);
        let scale = render_tokens::SHAPE_SCALE;
        self.shape_dib.pixels_mut().fill(0);
        {
            let bitmap = self.shape_dib.bitmap();
            let _selected = gdi("SelectObject(shape)", self.dc.SelectObject(&bitmap))?;
            let window_brush = solid_brush(palette.window)?;
            let titlebar_brush = solid_brush(palette.titlebar)?;
            let divider_brush = solid_brush(palette.divider)?;
            let border_brush = solid_brush(palette.border)?;
            let card_brush = solid_brush(palette.card)?;
            let shadow_brush = solid_brush(palette.shadow)?;
            let toggle_brush = solid_brush(if view.start_at_login {
                palette.toggle_on
            } else {
                palette.toggle_off
            })?;
            let knob_brush = solid_brush(palette.knob)?;
            let card_border_pen =
                solid_pen(settings::CARD_BORDER_WIDTH * scale, palette.card_border)?;
            let icon_pen = solid_pen(scale, palette.text)?;
            let null_pen = gdi(
                "GetStockObject(null pen)",
                w::HPEN::GetStockObject(co::STOCK_PEN::NULL),
            )?;

            self.draw_background(
                &window_brush,
                &titlebar_brush,
                &divider_brush,
                &border_brush,
            )?;
            for card in [
                settings_layout::login_card_rect(),
                settings_layout::app_card_rect(),
            ] {
                draw_card(
                    &self.dc,
                    card,
                    &shadow_brush,
                    &card_brush,
                    &card_border_pen,
                    &null_pen,
                )?;
            }
            draw_toggle(
                &self.dc,
                view.start_at_login,
                &toggle_brush,
                &knob_brush,
                &null_pen,
            )?;
            draw_titlebar_icons(&self.dc, &icon_pen)?;
            gdi("GdiFlush(shape)", w::GdiFlush())?;
        }
        self.downscale()
    }

    fn draw_background(
        &self,
        window_brush: &w::HBRUSH,
        titlebar_brush: &w::HBRUSH,
        divider_brush: &w::HBRUSH,
        border_brush: &w::HBRUSH,
    ) -> Result<(), SettingsRenderError> {
        let scale = render_tokens::SHAPE_SCALE;
        fill_rect(&self.dc, scale_rect(full_rect(), scale), window_brush)?;
        fill_rect(
            &self.dc,
            scale_rect(settings_layout::titlebar_rect(), scale),
            titlebar_brush,
        )?;
        fill_rect(
            &self.dc,
            scale_rect(
                Rect {
                    left: 0,
                    top: settings::TITLEBAR_HEIGHT,
                    right: settings::WIDTH,
                    bottom: settings::TITLEBAR_HEIGHT + 1,
                },
                scale,
            ),
            divider_brush,
        )?;
        let border = settings::BORDER_WIDTH;
        for rect in [
            Rect {
                left: 0,
                top: 0,
                right: settings::WIDTH,
                bottom: border,
            },
            Rect {
                left: 0,
                top: settings::HEIGHT - border,
                right: settings::WIDTH,
                bottom: settings::HEIGHT,
            },
            Rect {
                left: 0,
                top: 0,
                right: border,
                bottom: settings::HEIGHT,
            },
            Rect {
                left: settings::WIDTH - border,
                top: 0,
                right: settings::WIDTH,
                bottom: settings::HEIGHT,
            },
        ] {
            fill_rect(&self.dc, scale_rect(rect, scale), border_brush)?;
        }
        Ok(())
    }

    fn downscale(&mut self) -> Result<(), SettingsRenderError> {
        let scale_i32 = render_tokens::SHAPE_SCALE;
        let scale =
            usize::try_from(scale_i32).map_err(|_| SettingsRenderError::InvalidDimension {
                name: "shape scale",
                value: scale_i32,
            })?;
        let width = usize::try_from(settings::WIDTH).unwrap_or(0);
        let height = usize::try_from(settings::HEIGHT).unwrap_or(0);
        let shape_width = usize::try_from(self.shape_dib.width()).unwrap_or(0);
        let shape_pixels = self.shape_dib.pixels_mut();
        let output = self.output_dib.pixels_mut();
        for y in 0..height {
            for x in 0..width {
                let rgb = average_block(shape_pixels, shape_width, x, y, scale);
                if let Some(dst) = output.get_mut(y * width + x) {
                    *dst = premultiplied_pixel(rgb, u8::MAX);
                }
            }
        }
        Ok(())
    }

    fn blit(&mut self, hdc: &w::HDC, client_size: w::SIZE) -> Result<(), SettingsRenderError> {
        let bitmap = self.output_dib.bitmap();
        let _selected = gdi("SelectObject(output)", self.dc.SelectObject(&bitmap))?;
        let logical_size = w::SIZE::with(settings::WIDTH, settings::HEIGHT);
        if client_size == logical_size {
            gdi(
                "BitBlt(output)",
                hdc.BitBlt(
                    w::POINT::new(),
                    logical_size,
                    &self.dc,
                    w::POINT::new(),
                    co::ROP::SRCCOPY,
                ),
            )
        } else {
            gdi(
                "SetStretchBltMode(output)",
                hdc.SetStretchBltMode(co::STRETCH_MODE::HALFTONE),
            )?;
            gdi(
                "StretchBlt(output)",
                hdc.StretchBlt(
                    w::POINT::new(),
                    client_size,
                    &self.dc,
                    w::POINT::new(),
                    logical_size,
                    co::ROP::SRCCOPY,
                ),
            )
        }
    }

    fn draw_texts(
        &self,
        hdc: &w::HDC,
        view: SettingsView,
        app_name: &str,
        version: &str,
    ) -> Result<(), SettingsRenderError> {
        let palette = SettingsPalette::for_mode(view.theme);
        gdi("SetBkMode", hdc.SetBkMode(co::BKMODE::TRANSPARENT))?;
        let login = settings_layout::login_card_rect();
        let app = settings_layout::app_card_rect();
        let toggle = settings_layout::toggle_rect();
        let minimize = settings_layout::minimize_button_rect();
        draw_text(
            hdc,
            &self.header_font,
            TITLE_TEXT,
            Rect {
                left: settings::TITLE_LEFT,
                top: 0,
                right: minimize.left - 8,
                bottom: settings::TITLEBAR_HEIGHT,
            },
            co::DT::LEFT,
            palette.text,
        )?;
        draw_text(
            hdc,
            &self.card_title_font,
            LOGIN_TITLE_TEXT,
            Rect {
                left: login.left + settings::CARD_PADDING_X,
                top: login.top + settings::LOGIN_TITLE_TOP,
                right: toggle.left - 12,
                bottom: login.top + settings::LOGIN_TITLE_TOP + settings::LOGIN_TITLE_HEIGHT,
            },
            co::DT::LEFT,
            palette.text,
        )?;
        draw_text(
            hdc,
            &self.body_font,
            LOGIN_DESCRIPTION_TEXT,
            Rect {
                left: login.left + settings::CARD_PADDING_X,
                top: login.top + settings::LOGIN_DESC_TOP,
                right: toggle.left - 10,
                bottom: login.top + settings::LOGIN_DESC_TOP + settings::LOGIN_DESC_HEIGHT,
            },
            co::DT::LEFT,
            palette.secondary,
        )?;
        draw_text(
            hdc,
            &self.card_title_font,
            app_name,
            Rect {
                left: app.left + settings::CARD_PADDING_X,
                top: app.top,
                right: app.right - settings::CARD_PADDING_X,
                bottom: app.bottom,
            },
            co::DT::LEFT,
            palette.text,
        )?;
        let version_text = format!("Version {version}");
        draw_text(
            hdc,
            &self.body_font,
            &version_text,
            Rect {
                left: app.left + settings::CARD_PADDING_X,
                top: app.top,
                right: app.right - settings::CARD_PADDING_X,
                bottom: app.bottom,
            },
            co::DT::RIGHT,
            palette.secondary,
        )
    }
}

fn draw_card(
    dc: &w::HDC,
    card: Rect,
    shadow_brush: &w::HBRUSH,
    card_brush: &w::HBRUSH,
    border_pen: &w::HPEN,
    null_pen: &w::HPEN,
) -> Result<(), SettingsRenderError> {
    let scale = render_tokens::SHAPE_SCALE;
    let radius = w::SIZE::with(
        settings::CARD_RADIUS * scale * 2,
        settings::CARD_RADIUS * scale * 2,
    );
    let shadow = Rect {
        left: card.left,
        top: card.top + 1,
        right: card.right,
        bottom: card.bottom + 3,
    };
    {
        let _null_pen = gdi("SelectObject(null pen)", dc.SelectObject(null_pen))?;
        let _shadow_brush = gdi("SelectObject(shadow)", dc.SelectObject(shadow_brush))?;
        gdi(
            "RoundRect(shadow)",
            dc.RoundRect(scale_rect(shadow, scale), radius),
        )?;
    }
    let _pen = gdi("SelectObject(card pen)", dc.SelectObject(border_pen))?;
    let _brush = gdi("SelectObject(card)", dc.SelectObject(card_brush))?;
    gdi(
        "RoundRect(card)",
        dc.RoundRect(scale_rect(card, scale), radius),
    )
}

fn draw_toggle(
    dc: &w::HDC,
    enabled: bool,
    toggle_brush: &w::HBRUSH,
    knob_brush: &w::HBRUSH,
    null_pen: &w::HPEN,
) -> Result<(), SettingsRenderError> {
    let scale = render_tokens::SHAPE_SCALE;
    let toggle = settings_layout::toggle_rect();
    let corner = w::SIZE::with(
        settings::TOGGLE_HEIGHT * scale,
        settings::TOGGLE_HEIGHT * scale,
    );
    let _pen = gdi("SelectObject(null pen)", dc.SelectObject(null_pen))?;
    let _toggle_brush = gdi("SelectObject(toggle)", dc.SelectObject(toggle_brush))?;
    gdi(
        "RoundRect(toggle)",
        dc.RoundRect(scale_rect(toggle, scale), corner),
    )?;
    let _knob_brush = gdi("SelectObject(knob)", dc.SelectObject(knob_brush))?;
    gdi(
        "Ellipse(knob)",
        dc.Ellipse(scale_rect(
            settings_layout::toggle_knob_rect(enabled),
            scale,
        )),
    )
}

fn draw_titlebar_icons(dc: &w::HDC, pen: &w::HPEN) -> Result<(), SettingsRenderError> {
    let scale = render_tokens::SHAPE_SCALE;
    let half = settings::BUTTON_GLYPH_SIZE / 2;
    let minimize = settings_layout::minimize_button_rect();
    let min_center = w::POINT::with(
        i32::midpoint(minimize.left, minimize.right),
        i32::midpoint(minimize.top, minimize.bottom),
    );
    let close = settings_layout::close_button_rect();
    let close_center = w::POINT::with(
        i32::midpoint(close.left, close.right),
        i32::midpoint(close.top, close.bottom),
    );

    let _pen = gdi("SelectObject(icon pen)", dc.SelectObject(pen))?;
    gdi(
        "MoveToEx(minimize)",
        dc.MoveToEx((min_center.x - half) * scale, min_center.y * scale, None),
    )?;
    gdi(
        "LineTo(minimize)",
        dc.LineTo((min_center.x + half) * scale, min_center.y * scale),
    )?;
    for (x0, y0, x1, y1) in [
        (
            close_center.x - half,
            close_center.y - half,
            close_center.x + half,
            close_center.y + half,
        ),
        (
            close_center.x - half,
            close_center.y + half,
            close_center.x + half,
            close_center.y - half,
        ),
    ] {
        gdi("MoveToEx(close)", dc.MoveToEx(x0 * scale, y0 * scale, None))?;
        gdi("LineTo(close)", dc.LineTo(x1 * scale, y1 * scale))?;
    }
    Ok(())
}

fn draw_text(
    hdc: &w::HDC,
    font: &w::HFONT,
    text: &str,
    rect: Rect,
    align: co::DT,
    color: Rgb,
) -> Result<(), SettingsRenderError> {
    let _font = gdi("SelectObject(font)", hdc.SelectObject(font))?;
    gdi(
        "SetTextColor",
        hdc.SetTextColor(w::COLORREF::from_rgb(color.r, color.g, color.b)),
    )?;
    let mut bounds = scaled_text_rect(rect);
    let format = co::DT::SINGLELINE | co::DT::VCENTER | co::DT::NOPREFIX | align;
    hdc.DrawText(text, &mut bounds, format)
        .map(|_| ())
        .map_err(|source| SettingsRenderError::Text { source })
}

fn fill_rect(dc: &w::HDC, rect: w::RECT, brush: &w::HBRUSH) -> Result<(), SettingsRenderError> {
    gdi("FillRect", dc.FillRect(rect, brush))
}

fn solid_brush(rgb: Rgb) -> Result<w::guard::DeleteObjectGuard<w::HBRUSH>, SettingsRenderError> {
    gdi(
        "CreateSolidBrush",
        w::HBRUSH::CreateSolidBrush(w::COLORREF::from_rgb(rgb.r, rgb.g, rgb.b)),
    )
}

fn solid_pen(
    width: i32,
    rgb: Rgb,
) -> Result<w::guard::DeleteObjectGuard<w::HPEN>, SettingsRenderError> {
    gdi(
        "CreatePen",
        w::HPEN::CreatePen(
            co::PS::SOLID,
            width,
            w::COLORREF::from_rgb(rgb.r, rgb.g, rgb.b),
        ),
    )
}

fn gdi<T>(operation: &'static str, result: w::SysResult<T>) -> Result<T, SettingsRenderError> {
    result.map_err(|source| SettingsRenderError::Gdi { operation, source })
}

fn full_rect() -> Rect {
    Rect {
        left: 0,
        top: 0,
        right: settings::WIDTH,
        bottom: settings::HEIGHT,
    }
}

fn scale_rect(rect: Rect, scale: i32) -> w::RECT {
    w::RECT {
        left: rect.left * scale,
        top: rect.top * scale,
        right: rect.right * scale,
        bottom: rect.bottom * scale,
    }
}

fn scaled_text_rect(rect: Rect) -> w::RECT {
    w::RECT {
        left: gui::dpi_x(rect.left),
        top: gui::dpi_y(rect.top),
        right: gui::dpi_x(rect.right),
        bottom: gui::dpi_y(rect.bottom),
    }
}

fn positive_u32(name: &'static str, value: i32) -> Result<u32, SettingsRenderError> {
    u32::try_from(value)
        .ok()
        .filter(|v| *v > 0)
        .ok_or(SettingsRenderError::InvalidDimension { name, value })
}
