use thiserror::Error;
use winsafe::{self as w, co, prelude::*};

use crate::{
    lib::{
        font, popup_layout,
        raster::{
            average_block, composite_over, ellipse_alpha, mask_coverage, mul_255,
            premultiplied_pixel, rounded_rect_alpha,
        },
        rect::Rect,
    },
    services::win32::{DibSection, Win32Error},
    theme::tokens::{
        Palette, Rgb, ThemeMode, popup, render as render_tokens, slider, sun, title, typography,
    },
};

const RAY_DIRECTIONS: [(i32, i32); 8] = [
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];

#[derive(Debug, Error)]
pub enum RenderError {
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
}

pub struct PopupRenderer {
    palette: Palette,
    popup_alpha: Vec<u8>,
    output_dib: DibSection,
    shape_dib: DibSection,
    mask_dib: DibSection,
    dc: w::guard::DeleteDCGuard,
    background_brush: w::guard::DeleteObjectGuard<w::HBRUSH>,
    track_brush: w::guard::DeleteObjectGuard<w::HBRUSH>,
    fill_brush: w::guard::DeleteObjectGuard<w::HBRUSH>,
    knob_brush: w::guard::DeleteObjectGuard<w::HBRUSH>,
    null_brush: w::HBRUSH,
    null_pen: w::HPEN,
    border_pen: w::guard::DeleteObjectGuard<w::HPEN>,
    knob_pen: w::guard::DeleteObjectGuard<w::HPEN>,
    sun_pen: w::guard::DeleteObjectGuard<w::HPEN>,
    shadow_pens: Vec<w::guard::DeleteObjectGuard<w::HPEN>>,
    title_font: w::guard::DeleteObjectGuard<w::HFONT>,
    percent_font: w::guard::DeleteObjectGuard<w::HFONT>,
    static_output: Vec<u32>,
}

impl PopupRenderer {
    pub fn new(mode: ThemeMode) -> Result<Self, RenderError> {
        let palette = Palette::for_mode(mode);
        let scale = render_tokens::SHAPE_SCALE;
        let width = positive_u32("popup width", popup::WIDTH)?;
        let height = positive_u32("popup height", popup::HEIGHT)?;
        let shape_width = positive_u32("shape width", popup::WIDTH * scale)?;
        let shape_height = positive_u32("shape height", popup::HEIGHT * scale)?;
        let output_dib = new_dib("output", width, height)?;
        let shape_dib = new_dib("shape", shape_width, shape_height)?;
        let mask_dib = new_dib("mask", width, height)?;
        let dc = gdi("CreateCompatibleDC", w::HDC::NULL.CreateCompatibleDC())?;
        let popup_alpha = build_popup_alpha(popup::WIDTH, popup::HEIGHT);

        let baseline_pen = popup::BORDER_WIDTH * scale;
        let knob_pen_width = slider::KNOB_BORDER_WIDTH * scale;
        let sun_pen_width = sun::STROKE_WIDTH * scale;

        let mut renderer = Self {
            palette,
            popup_alpha,
            output_dib,
            shape_dib,
            mask_dib,
            dc,
            background_brush: solid_brush(palette.background)?,
            track_brush: solid_brush(palette.track)?,
            fill_brush: solid_brush(palette.fill)?,
            knob_brush: solid_brush(palette.knob)?,
            null_brush: gdi(
                "GetStockObject(null brush)",
                w::HBRUSH::GetStockObject(co::STOCK_BRUSH::NULL),
            )?,
            null_pen: gdi(
                "GetStockObject(null pen)",
                w::HPEN::GetStockObject(co::STOCK_PEN::NULL),
            )?,
            border_pen: solid_pen(baseline_pen, palette.border)?,
            knob_pen: solid_pen(knob_pen_width, palette.border)?,
            sun_pen: solid_pen(sun_pen_width, palette.secondary)?,
            shadow_pens: create_shadow_pens()?,
            title_font: gdi(
                "CreateFont",
                font::create_font(typography::FONT_SIZE, typography::TITLE_WEIGHT),
            )?,
            percent_font: gdi(
                "CreateFont",
                font::create_font(typography::FONT_SIZE, typography::PERCENT_WEIGHT),
            )?,
            static_output: Vec::new(),
        };
        renderer.build_static_output()?;
        Ok(renderer)
    }

    pub fn render(&mut self, percent: u8) -> Result<(), RenderError> {
        self.output_dib
            .pixels_mut()
            .copy_from_slice(&self.static_output);
        let scale = render_tokens::SHAPE_SCALE;
        let slider_region = slider_dynamic_region();
        clear_dib_region(&mut self.shape_dib, scale_popup_rect(slider_region, scale));
        {
            let bitmap = self.shape_dib.bitmap();
            let _bitmap_guard = gdi("SelectObject(shape)", self.dc.SelectObject(&bitmap))?;
            self.draw_dynamic_base(percent, slider_region)?;
            gdi("GdiFlush(shape)", w::GdiFlush())?;
        }
        self.downscale_region(slider_region)?;

        let shadow_bounds = shadow_region(percent);
        clear_dib_region(&mut self.shape_dib, scale_popup_rect(shadow_bounds, scale));
        {
            let bitmap = self.shape_dib.bitmap();
            let _bitmap_guard = gdi("SelectObject(shape)", self.dc.SelectObject(&bitmap))?;
            self.draw_shadow(percent)?;
            gdi("GdiFlush(shape)", w::GdiFlush())?;
        }
        self.composite_shadow(percent, shadow_bounds);

        let secondary_color = self.palette.secondary;
        let percent_text = format!("{percent} %");
        self.render_text(
            &percent_text,
            popup_layout::percent_rect(),
            false,
            co::DT::RIGHT,
            secondary_color,
        )?;
        Ok(())
    }

    fn build_static_output(&mut self) -> Result<(), RenderError> {
        self.shape_dib.pixels_mut().fill(0);
        {
            let bitmap = self.shape_dib.bitmap();
            let _bitmap_guard = gdi("SelectObject(shape)", self.dc.SelectObject(&bitmap))?;
            self.draw_static_base()?;
            gdi("GdiFlush(shape)", w::GdiFlush())?;
        }
        self.downscale_region(full_region())?;

        let text_color = self.palette.text;
        self.render_text(
            title::TEXT,
            popup_layout::title_rect(),
            true,
            co::DT::LEFT,
            text_color,
        )?;
        self.static_output = self.output_dib.pixels_mut().to_vec();
        Ok(())
    }

    pub fn bitmap(&self) -> w::HBITMAP {
        self.output_dib.bitmap()
    }

    pub fn width(&self) -> u32 {
        self.output_dib.width()
    }

    pub fn height(&self) -> u32 {
        self.output_dib.height()
    }

    fn draw_static_base(&self) -> Result<(), RenderError> {
        let scale = render_tokens::SHAPE_SCALE;
        let shape_width = popup::WIDTH * scale;
        let shape_height = popup::HEIGHT * scale;
        let background_bounds = w::RECT {
            left: 0,
            top: 0,
            right: shape_width,
            bottom: shape_height,
        };
        self.fill_background(background_bounds)?;

        let border_inset = popup::BORDER_WIDTH * scale / 2;
        let border_bounds = w::RECT {
            left: border_inset,
            top: border_inset,
            right: shape_width - border_inset,
            bottom: shape_height - border_inset,
        };
        let border_corner = (popup::CORNER_RADIUS * scale - border_inset) * 2;
        {
            let _pen = gdi(
                "SelectObject(border pen)",
                self.dc.SelectObject(&*self.border_pen),
            )?;
            let _brush = gdi(
                "SelectObject(background brush)",
                self.dc.SelectObject(&*self.background_brush),
            )?;
            gdi(
                "RoundRect(border)",
                self.dc
                    .RoundRect(border_bounds, w::SIZE::with(border_corner, border_corner)),
            )?;
        }

        self.draw_track()?;
        self.draw_sun(
            popup_layout::left_sun_rect(),
            sun::SMALL_SIZE,
            sun::SMALL_RING_SIZE,
        )?;
        self.draw_sun(
            popup_layout::right_sun_rect(),
            sun::LARGE_SIZE,
            sun::LARGE_RING_SIZE,
        )
    }

    fn draw_dynamic_base(&self, percent: u8, region: Rect) -> Result<(), RenderError> {
        let scale = render_tokens::SHAPE_SCALE;
        self.fill_background(scaled_rect(region, scale))?;
        self.draw_track()?;
        self.draw_fill(percent)?;
        self.draw_knob(percent)
    }

    fn fill_background(&self, bounds: w::RECT) -> Result<(), RenderError> {
        gdi(
            "FillRect(background)",
            self.dc.FillRect(bounds, &self.background_brush),
        )
    }

    fn draw_track(&self) -> Result<(), RenderError> {
        let track = scaled_rect(popup_layout::track_rect(), render_tokens::SHAPE_SCALE);
        let _pen_guard = gdi(
            "SelectObject(null pen)",
            self.dc.SelectObject(&self.null_pen),
        )?;
        let _brush = gdi(
            "SelectObject(track brush)",
            self.dc.SelectObject(&*self.track_brush),
        )?;
        gdi(
            "RoundRect(track)",
            self.dc.RoundRect(track, track_corner_size()),
        )
    }

    fn draw_fill(&self, percent: u8) -> Result<(), RenderError> {
        let fill_bounds = scaled_rect(popup_layout::fill_rect(percent), render_tokens::SHAPE_SCALE);
        let _pen_guard = gdi(
            "SelectObject(null pen)",
            self.dc.SelectObject(&self.null_pen),
        )?;
        let _brush = gdi(
            "SelectObject(fill brush)",
            self.dc.SelectObject(&*self.fill_brush),
        )?;
        gdi(
            "RoundRect(fill)",
            self.dc.RoundRect(fill_bounds, track_corner_size()),
        )
    }

    fn draw_knob(&self, percent: u8) -> Result<(), RenderError> {
        let knob = scaled_rect(popup_layout::knob_rect(percent), render_tokens::SHAPE_SCALE);
        let _pen = gdi(
            "SelectObject(knob pen)",
            self.dc.SelectObject(&*self.knob_pen),
        )?;
        let _brush = gdi(
            "SelectObject(knob brush)",
            self.dc.SelectObject(&*self.knob_brush),
        )?;
        gdi("Ellipse(knob)", self.dc.Ellipse(knob))
    }

    fn draw_sun(&self, rect: Rect, size: i32, ring_size: i32) -> Result<(), RenderError> {
        let scale = render_tokens::SHAPE_SCALE;
        let center_x = rect.left + rect.width() / 2;
        let center_y = rect.top + rect.height() / 2;
        let half_ring = ring_size / 2;
        let ring = Rect {
            left: center_x - half_ring,
            top: center_y - half_ring,
            right: center_x - half_ring + ring_size,
            bottom: center_y - half_ring + ring_size,
        };
        let scaled_center_x = center_x * scale;
        let scaled_center_y = center_y * scale;
        let inner = (half_ring + sun::RAY_GAP) * scale;
        let outer = (size / 2) * scale;

        let _pen = gdi(
            "SelectObject(sun pen)",
            self.dc.SelectObject(&*self.sun_pen),
        )?;
        let _brush = gdi(
            "SelectObject(null brush)",
            self.dc.SelectObject(&self.null_brush),
        )?;
        gdi(
            "Ellipse(sun ring)",
            self.dc.Ellipse(scaled_rect(ring, scale)),
        )?;
        for index in 0..sun::RAY_COUNT {
            let dir_index = usize::try_from(index).unwrap_or(0) % RAY_DIRECTIONS.len();
            let (dx, dy) = RAY_DIRECTIONS.get(dir_index).copied().unwrap_or((1, 0));
            let (ix, iy) = ray_offset(dx, dy, inner);
            let (ox, oy) = ray_offset(dx, dy, outer);
            gdi(
                "MoveToEx(sun ray)",
                self.dc
                    .MoveToEx(scaled_center_x + ix, scaled_center_y + iy, None),
            )?;
            gdi(
                "LineTo(sun ray)",
                self.dc.LineTo(scaled_center_x + ox, scaled_center_y + oy),
            )?;
        }
        Ok(())
    }

    fn draw_shadow(&self, percent: u8) -> Result<(), RenderError> {
        if self.shadow_pens.is_empty() {
            return Ok(());
        }
        let scale = render_tokens::SHAPE_SCALE;
        let knob = popup_layout::knob_rect(percent);
        let _brush = gdi(
            "SelectObject(null brush)",
            self.dc.SelectObject(&self.null_brush),
        )?;
        for (step, pen) in self.shadow_pens.iter().enumerate() {
            let step_index = i32::try_from(step).unwrap_or(slider::SHADOW_RINGS);
            let expansion = (slider::SHADOW_RINGS - 1 - step_index).max(0);
            let shadow = Rect {
                left: knob.left - expansion,
                top: knob.top - expansion + slider::SHADOW_OFFSET_Y,
                right: knob.right + expansion,
                bottom: knob.bottom + expansion + slider::SHADOW_OFFSET_Y,
            };
            let _pen = gdi("SelectObject(shadow pen)", self.dc.SelectObject(&**pen))?;
            gdi(
                "Ellipse(shadow)",
                self.dc.Ellipse(scaled_rect(shadow, scale)),
            )?;
        }
        Ok(())
    }

    fn downscale_region(&mut self, region: Rect) -> Result<(), RenderError> {
        let scale_i32 = render_tokens::SHAPE_SCALE;
        let scale = usize::try_from(scale_i32).map_err(|_| RenderError::InvalidDimension {
            name: "shape scale",
            value: scale_i32,
        })?;
        let output_width = usize::try_from(self.output_dib.width()).unwrap_or(0);
        let output_height = usize::try_from(self.output_dib.height()).unwrap_or(0);
        let shape_width = usize::try_from(self.shape_dib.width()).unwrap_or(0);
        let left = usize::try_from(region.left.max(0))
            .unwrap_or(0)
            .min(output_width);
        let top = usize::try_from(region.top.max(0))
            .unwrap_or(0)
            .min(output_height);
        let right = usize::try_from(region.right.max(0))
            .unwrap_or(0)
            .clamp(left, output_width);
        let bottom = usize::try_from(region.bottom.max(0))
            .unwrap_or(0)
            .clamp(top, output_height);
        let shape_pixels = self.shape_dib.pixels_mut();
        let output = self.output_dib.pixels_mut();
        let alpha = &self.popup_alpha;
        for y_usize in top..bottom {
            let row_start = y_usize * output_width;
            let start = row_start + left;
            let end = row_start + right;
            let (Some(output_row), Some(alpha_row)) =
                (output.get_mut(start..end), alpha.get(start..end))
            else {
                continue;
            };
            for (offset, (dst, alpha)) in output_row.iter_mut().zip(alpha_row).enumerate() {
                let x_usize = left + offset;
                let rgb = average_block(shape_pixels, shape_width, x_usize, y_usize, scale);
                *dst = premultiplied_pixel(rgb, *alpha);
            }
        }
        Ok(())
    }

    fn composite_shadow(&mut self, percent: u8, region: Rect) {
        let scale_i32 = render_tokens::SHAPE_SCALE;
        let scale = usize::try_from(scale_i32).unwrap_or(1);
        let output_width = usize::try_from(self.output_dib.width()).unwrap_or(0);
        let shape_width = usize::try_from(self.shape_dib.width()).unwrap_or(0);
        let knob = popup_layout::knob_rect(percent);
        let shadow_color = slider::SHADOW_COLOR;
        let shape_pixels = self.shape_dib.pixels_mut();
        let output = self.output_dib.pixels_mut();
        for y in region.top..region.bottom {
            for x in region.left..region.right {
                let x_usize = usize::try_from(x).unwrap_or(0);
                let y_usize = usize::try_from(y).unwrap_or(0);
                let alpha = average_block(shape_pixels, shape_width, x_usize, y_usize, scale).r;
                if alpha == 0 {
                    continue;
                }
                let knob_coverage = ellipse_alpha(x, y, knob, scale_i32);
                let alpha = mul_255(alpha, u8::MAX - knob_coverage);
                if alpha == 0 {
                    continue;
                }
                if let Some(dst) = output.get_mut(y_usize * output_width + x_usize) {
                    *dst = composite_over(*dst, shadow_color, alpha);
                }
            }
        }
    }

    fn render_text(
        &mut self,
        text: &str,
        rect: Rect,
        is_title: bool,
        align: co::DT,
        color: Rgb,
    ) -> Result<(), RenderError> {
        clear_dib_region(&mut self.mask_dib, rect);
        {
            let bitmap = self.mask_dib.bitmap();
            let _bitmap_guard = gdi("SelectObject(mask)", self.dc.SelectObject(&bitmap))?;
            let font = if is_title {
                &*self.title_font
            } else {
                &*self.percent_font
            };
            let _font_guard = gdi("SelectObject(font)", self.dc.SelectObject(font))?;
            gdi("SetBkMode", self.dc.SetBkMode(co::BKMODE::TRANSPARENT))?;
            gdi(
                "SetTextColor",
                self.dc
                    .SetTextColor(w::COLORREF::from_rgb(u8::MAX, u8::MAX, u8::MAX)),
            )?;
            let mut bounds = to_win_rect(rect);
            let format = co::DT::SINGLELINE | co::DT::VCENTER | co::DT::NOPREFIX | align;
            gdi("DrawText", self.dc.DrawText(text, &mut bounds, format))?;
            gdi("GdiFlush(mask)", w::GdiFlush())?;
        }
        let output_width = usize::try_from(self.output_dib.width()).unwrap_or(0);
        let output_height = usize::try_from(self.output_dib.height()).unwrap_or(0);
        let mask = self.mask_dib.pixels_mut();
        let output = self.output_dib.pixels_mut();
        let left = usize::try_from(rect.left.max(0))
            .unwrap_or(0)
            .min(output_width);
        let top = usize::try_from(rect.top.max(0))
            .unwrap_or(0)
            .min(output_height);
        let right = usize::try_from(rect.right.max(0))
            .unwrap_or(0)
            .clamp(left, output_width);
        let bottom = usize::try_from(rect.bottom.max(0))
            .unwrap_or(0)
            .clamp(top, output_height);
        for y in top..bottom {
            let row_start = y * output_width;
            let start = row_start + left;
            let end = row_start + right;
            let (Some(mask_row), Some(output_row)) =
                (mask.get(start..end), output.get_mut(start..end))
            else {
                continue;
            };
            for (dst, mask_pixel) in output_row.iter_mut().zip(mask_row) {
                let coverage = mask_coverage(*mask_pixel);
                if coverage != 0 {
                    *dst = composite_over(*dst, color, coverage);
                }
            }
        }
        Ok(())
    }
}

fn full_region() -> Rect {
    Rect {
        left: 0,
        top: 0,
        right: popup::WIDTH,
        bottom: popup::HEIGHT,
    }
}

fn slider_dynamic_region() -> Rect {
    let top = slider::CENTER_Y - slider::KNOB_SIZE / 2;
    Rect {
        left: slider::TRACK_LEFT,
        top,
        right: slider::TRACK_RIGHT,
        bottom: top + slider::KNOB_SIZE,
    }
}

fn shadow_region(percent: u8) -> Rect {
    let knob = popup_layout::knob_rect(percent);
    let pad = slider::SHADOW_RINGS + 2;
    Rect {
        left: (knob.left - pad).clamp(0, popup::WIDTH),
        top: (knob.top - pad + slider::SHADOW_OFFSET_Y).clamp(0, popup::HEIGHT),
        right: (knob.right + pad).clamp(0, popup::WIDTH),
        bottom: (knob.bottom + pad + slider::SHADOW_OFFSET_Y).clamp(0, popup::HEIGHT),
    }
}

fn track_corner_size() -> w::SIZE {
    let corner = slider::TRACK_RADIUS * render_tokens::SHAPE_SCALE * 2;
    w::SIZE::with(corner, corner)
}

fn scale_popup_rect(rect: Rect, scale: i32) -> Rect {
    Rect {
        left: rect.left * scale,
        top: rect.top * scale,
        right: rect.right * scale,
        bottom: rect.bottom * scale,
    }
}

fn clear_dib_region(dib: &mut DibSection, region: Rect) {
    let width = usize::try_from(dib.width()).unwrap_or(0);
    let height = usize::try_from(dib.height()).unwrap_or(0);
    if width == 0 || height == 0 {
        return;
    }
    let left = usize::try_from(region.left.max(0)).unwrap_or(0).min(width);
    let top = usize::try_from(region.top.max(0)).unwrap_or(0).min(height);
    let right = usize::try_from(region.right.max(0))
        .unwrap_or(0)
        .clamp(left, width);
    let bottom = usize::try_from(region.bottom.max(0))
        .unwrap_or(0)
        .clamp(top, height);
    for row in dib
        .pixels_mut()
        .chunks_exact_mut(width)
        .skip(top)
        .take(bottom - top)
    {
        if let Some(slice) = row.get_mut(left..right) {
            slice.fill(0);
        }
    }
}

fn positive_u32(name: &'static str, value: i32) -> Result<u32, RenderError> {
    u32::try_from(value)
        .ok()
        .filter(|v| *v > 0)
        .ok_or(RenderError::InvalidDimension { name, value })
}

fn new_dib(name: &'static str, width: u32, height: u32) -> Result<DibSection, RenderError> {
    DibSection::new(width, height).map_err(|source| RenderError::DibSection { name, source })
}

fn gdi<T>(operation: &'static str, result: w::SysResult<T>) -> Result<T, RenderError> {
    result.map_err(|source| RenderError::Gdi { operation, source })
}

fn colorref(rgb: Rgb) -> w::COLORREF {
    w::COLORREF::from_rgb(rgb.r, rgb.g, rgb.b)
}

fn solid_brush(rgb: Rgb) -> Result<w::guard::DeleteObjectGuard<w::HBRUSH>, RenderError> {
    gdi(
        "CreateSolidBrush",
        w::HBRUSH::CreateSolidBrush(colorref(rgb)),
    )
}

fn solid_pen(width: i32, rgb: Rgb) -> Result<w::guard::DeleteObjectGuard<w::HPEN>, RenderError> {
    gdi(
        "CreatePen",
        w::HPEN::CreatePen(co::PS::SOLID, width, colorref(rgb)),
    )
}

fn create_shadow_pens() -> Result<Vec<w::guard::DeleteObjectGuard<w::HPEN>>, RenderError> {
    let rings = slider::SHADOW_RINGS;
    let capacity = usize::try_from(rings.max(0)).unwrap_or(0);
    let mut pens = Vec::with_capacity(capacity);
    for step in 0..rings {
        let level = i32::from(slider::SHADOW_ALPHA) * (step + 1) / rings;
        let level = u8::try_from(level.clamp(0, i32::from(u8::MAX))).unwrap_or(0);
        let gray = Rgb {
            r: level,
            g: level,
            b: level,
        };
        pens.push(solid_pen(render_tokens::SHAPE_SCALE, gray)?);
    }
    Ok(pens)
}

fn to_win_rect(rect: Rect) -> w::RECT {
    w::RECT {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    }
}

fn scaled_rect(rect: Rect, scale: i32) -> w::RECT {
    w::RECT {
        left: rect.left * scale,
        top: rect.top * scale,
        right: rect.right * scale,
        bottom: rect.bottom * scale,
    }
}

fn ray_offset(dx: i32, dy: i32, radius: i32) -> (i32, i32) {
    let length = if dx != 0 && dy != 0 {
        (radius * 7_071 + 5_000) / 10_000
    } else {
        radius
    };
    (dx * length, dy * length)
}

fn build_popup_alpha(width: i32, height: i32) -> Vec<u8> {
    let samples = render_tokens::SHAPE_SCALE;
    let capacity =
        usize::try_from(width.max(0)).unwrap_or(0) * usize::try_from(height.max(0)).unwrap_or(0);
    let mut alpha = Vec::with_capacity(capacity);
    for y in 0..height {
        for x in 0..width {
            alpha.push(rounded_rect_alpha(
                x,
                y,
                width,
                height,
                popup::CORNER_RADIUS,
                samples,
            ));
        }
    }
    alpha
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::theme::tokens::{SLIDER_MAX, SLIDER_MIN};

    #[test]
    fn dynamic_region_covers_full_knob_travel() {
        let region = slider_dynamic_region();
        for value in [SLIDER_MIN, SLIDER_MAX] {
            let knob = popup_layout::knob_rect(value);
            assert!(knob.left >= region.left);
            assert!(knob.right <= region.right);
            assert!(knob.top >= region.top);
            assert!(knob.bottom <= region.bottom);
        }
    }

    #[test]
    fn shadow_region_contains_knob_and_offset() {
        for value in [SLIDER_MIN, 50, SLIDER_MAX] {
            let region = shadow_region(value);
            let knob = popup_layout::knob_rect(value);
            assert!(region.left <= knob.left - slider::SHADOW_RINGS);
            assert!(region.right >= knob.right + slider::SHADOW_RINGS);
            assert!(region.top <= knob.top - slider::SHADOW_RINGS + slider::SHADOW_OFFSET_Y);
            assert!(region.bottom >= knob.bottom + slider::SHADOW_RINGS + slider::SHADOW_OFFSET_Y);
        }
    }
}
