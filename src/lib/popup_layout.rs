use crate::theme::tokens::{
    SLIDER_MAX, SLIDER_MIN, percent, popup, slider, sun, title, typography,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub const fn width(self) -> i32 {
        self.right - self.left
    }

    pub const fn height(self) -> i32 {
        self.bottom - self.top
    }
}

const fn square_around(cx: i32, cy: i32, size: i32) -> Rect {
    let half = size / 2;
    Rect {
        left: cx - half,
        top: cy - half,
        right: cx - half + size,
        bottom: cy - half + size,
    }
}

const fn track_top() -> i32 {
    slider::CENTER_Y - slider::TRACK_HEIGHT / 2
}

const fn knob_travel() -> i32 {
    slider::TRACK_RIGHT - slider::TRACK_LEFT - slider::KNOB_SIZE
}

const fn knob_start_x() -> i32 {
    slider::TRACK_LEFT + slider::KNOB_SIZE / 2
}

fn slider_range() -> i32 {
    i32::from(SLIDER_MAX) - i32::from(SLIDER_MIN)
}

pub const fn track_rect() -> Rect {
    Rect {
        left: slider::TRACK_LEFT,
        top: track_top(),
        right: slider::TRACK_RIGHT,
        bottom: track_top() + slider::TRACK_HEIGHT,
    }
}

pub fn knob_x(percent: u8) -> i32 {
    let clamped = percent.clamp(SLIDER_MIN, SLIDER_MAX);
    let offset = i32::from(clamped) - i32::from(SLIDER_MIN);
    let rounded = (offset * knob_travel() + slider_range() / 2) / slider_range();
    knob_start_x() + rounded
}

pub fn knob_rect(percent: u8) -> Rect {
    square_around(knob_x(percent), slider::CENTER_Y, slider::KNOB_SIZE)
}

pub fn fill_rect(percent: u8) -> Rect {
    Rect {
        left: slider::TRACK_LEFT,
        top: track_top(),
        right: knob_x(percent),
        bottom: track_top() + slider::TRACK_HEIGHT,
    }
}

pub fn fill_width(percent: u8) -> i32 {
    fill_rect(percent).width()
}

pub fn percent_from_x(x: i32) -> u8 {
    let progress = x - knob_start_x();
    if progress <= 0 {
        return SLIDER_MIN;
    }
    if progress >= knob_travel() {
        return SLIDER_MAX;
    }
    let rounded = (progress * slider_range() + knob_travel() / 2) / knob_travel();
    let value = i32::from(SLIDER_MIN) + rounded;
    u8::try_from(value).unwrap_or(SLIDER_MAX)
}

pub const fn slider_hit_rect() -> Rect {
    Rect {
        left: slider::TRACK_LEFT - slider::HIT_PADDING_X,
        top: slider::CENTER_Y - slider::HIT_HEIGHT / 2,
        right: slider::TRACK_RIGHT + slider::HIT_PADDING_X,
        bottom: slider::CENTER_Y - slider::HIT_HEIGHT / 2 + slider::HIT_HEIGHT,
    }
}

pub const fn is_in_slider_hit(x: i32, y: i32) -> bool {
    let rect = slider_hit_rect();
    x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom
}

pub fn is_in_knob(x: i32, y: i32, percent: u8) -> bool {
    let rect = knob_rect(percent);
    if x < rect.left || x >= rect.right || y < rect.top || y >= rect.bottom {
        return false;
    }
    let dx = x - (rect.left + rect.width() / 2);
    let dy = y - (rect.top + rect.height() / 2);
    let radius = slider::KNOB_SIZE / 2;
    dx * dx + dy * dy <= radius * radius
}

pub const fn title_rect() -> Rect {
    Rect {
        left: title::LEFT,
        top: title::TOP,
        right: title::LEFT + title::WIDTH,
        bottom: title::TOP + typography::LINE_HEIGHT,
    }
}

pub const fn percent_rect() -> Rect {
    let right = popup::WIDTH - percent::RIGHT;
    Rect {
        left: right - percent::WIDTH,
        top: percent::TOP,
        right,
        bottom: percent::TOP + typography::LINE_HEIGHT,
    }
}

pub const fn left_sun_rect() -> Rect {
    square_around(sun::LEFT_CENTER_X, sun::CENTER_Y, sun::SMALL_SIZE)
}

pub const fn right_sun_rect() -> Rect {
    square_around(sun::RIGHT_CENTER_X, sun::CENTER_Y, sun::LARGE_SIZE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::tokens::{Palette, ThemeMode, rgb};

    #[test]
    fn knob_positions_span_track_min_mid_max() {
        assert_eq!(knob_x(SLIDER_MIN), 52);
        assert_eq!(knob_x(53), 159);
        assert_eq!(knob_x(SLIDER_MAX), 264);
    }

    #[test]
    fn knob_clamps_to_slider_range() {
        assert_eq!(knob_x(0), knob_x(SLIDER_MIN));
        assert_eq!(knob_x(254), knob_x(SLIDER_MAX));
    }

    #[test]
    fn percent_from_x_clamps_outside_track() {
        assert_eq!(percent_from_x(-100), SLIDER_MIN);
        assert_eq!(percent_from_x(0), SLIDER_MIN);
        assert_eq!(percent_from_x(10_000), SLIDER_MAX);
    }

    #[test]
    fn percent_from_x_rounds_to_nearest_percent() {
        assert_eq!(percent_from_x(52), 5);
        assert_eq!(percent_from_x(53), 5);
        assert_eq!(percent_from_x(54), 6);
        assert_eq!(percent_from_x(158), 53);
    }

    #[test]
    fn percent_round_trips_through_knob_position() {
        for value in SLIDER_MIN..=SLIDER_MAX {
            assert_eq!(percent_from_x(knob_x(value)), value);
        }
    }

    #[test]
    fn fill_ends_at_knob_center() {
        for value in [SLIDER_MIN, 50, SLIDER_MAX] {
            let fill = fill_rect(value);
            assert_eq!(fill.left, slider::TRACK_LEFT);
            assert_eq!(fill.right, knob_x(value));
            assert_eq!(fill.top, track_rect().top);
            assert_eq!(fill.bottom, track_rect().bottom);
            assert_eq!(fill_width(value), fill.width());
        }
    }

    #[test]
    fn fill_width_at_min_and_max_flush_with_track() {
        assert_eq!(fill_width(SLIDER_MIN), 11);
        assert_eq!(fill_width(SLIDER_MAX), 223);
    }

    #[test]
    fn slider_hit_area_covers_track_with_padding() {
        let hit = slider_hit_rect();

        assert!(is_in_slider_hit(hit.left, hit.top));
        assert!(is_in_slider_hit(hit.right - 1, hit.bottom - 1));
        assert!(is_in_slider_hit(slider::TRACK_LEFT, slider::CENTER_Y));
        assert!(!is_in_slider_hit(hit.left - 1, slider::CENTER_Y));
        assert!(!is_in_slider_hit(hit.right, slider::CENTER_Y));
        assert!(!is_in_slider_hit(slider::TRACK_LEFT, hit.top - 1));
        assert!(!is_in_slider_hit(slider::TRACK_LEFT, hit.bottom));
    }

    #[test]
    fn knob_hit_area_follows_knob_circle() {
        for value in [SLIDER_MIN, 50, SLIDER_MAX] {
            let knob = knob_rect(value);
            let center_x = knob.left + knob.width() / 2;
            let center_y = knob.top + knob.height() / 2;

            assert!(is_in_knob(center_x, center_y, value));
            assert!(is_in_knob(knob.left, center_y, value));
            assert!(!is_in_knob(knob.left - 1, center_y, value));
            assert!(!is_in_knob(knob.left, knob.top, value));
        }
        assert!(!is_in_knob(
            slider::TRACK_LEFT,
            slider::CENTER_Y,
            SLIDER_MAX
        ));
    }

    #[test]
    fn rect_dimensions_follow_tokens() {
        let track = track_rect();
        let knob = knob_rect(50);
        let left_sun = left_sun_rect();
        let right_sun = right_sun_rect();
        let title = title_rect();
        let percent = percent_rect();

        assert_eq!(track.width(), slider::TRACK_RIGHT - slider::TRACK_LEFT);
        assert_eq!(track.height(), slider::TRACK_HEIGHT);
        assert_eq!(knob.width(), slider::KNOB_SIZE);
        assert_eq!(knob.height(), slider::KNOB_SIZE);
        assert_eq!(left_sun.width(), sun::SMALL_SIZE);
        assert_eq!(left_sun.height(), sun::SMALL_SIZE);
        assert_eq!(right_sun.width(), sun::LARGE_SIZE);
        assert_eq!(right_sun.height(), sun::LARGE_SIZE);
        assert_eq!(title.width(), title::WIDTH);
        assert_eq!(title.height(), typography::LINE_HEIGHT);
        assert_eq!(percent.width(), percent::WIDTH);
        assert_eq!(percent.right, popup::WIDTH - percent::RIGHT);
    }

    #[test]
    fn knob_rect_is_centered_on_slider_row() {
        for value in [SLIDER_MIN, 50, SLIDER_MAX] {
            let knob = knob_rect(value);

            assert_eq!(knob.left + slider::KNOB_SIZE / 2, knob_x(value));
            assert_eq!(knob.top + slider::KNOB_SIZE / 2, slider::CENTER_Y);
        }
    }

    #[test]
    fn sun_icons_are_centered_around_slider_row() {
        let left_sun = left_sun_rect();
        let right_sun = right_sun_rect();

        assert_eq!(left_sun.left + sun::SMALL_SIZE / 2, sun::LEFT_CENTER_X);
        assert_eq!(right_sun.left + sun::LARGE_SIZE / 2, sun::RIGHT_CENTER_X);
        assert_eq!(left_sun.top + sun::SMALL_SIZE / 2, sun::CENTER_Y);
        assert_eq!(right_sun.top + sun::LARGE_SIZE / 2, sun::CENTER_Y);
    }

    #[test]
    fn palette_matches_design_colors() {
        let light = Palette::for_mode(ThemeMode::Light);
        let dark = Palette::for_mode(ThemeMode::Dark);

        assert_eq!(light.background, rgb(0x00F6_F6F6));
        assert_eq!(light.border, rgb(0x00D0_D0D4));
        assert_eq!(light.text, rgb(0x001D_1D1F));
        assert_eq!(light.secondary, rgb(0x005F_5F63));
        assert_eq!(light.track, rgb(0x00D4_D4D9));
        assert_eq!(light.fill, rgb(0x0000_7AFF));
        assert_eq!(light.knob, rgb(0x00FF_FFFF));
        assert_eq!(dark.background, rgb(0x002B_2B2E));
        assert_eq!(dark.border, rgb(0x0048_484C));
        assert_eq!(dark.text, rgb(0x00F5_F5F7));
        assert_eq!(dark.secondary, rgb(0x00B4_B4BA));
        assert_eq!(dark.track, rgb(0x0055_555A));
        assert_eq!(dark.fill, rgb(0x000A_84FF));
        assert_eq!(dark.knob, rgb(0x00FF_FFFF));
    }
}
