pub mod popup {
    pub const WIDTH: i32 = 320;
    pub const HEIGHT: i32 = 90;
    pub const PADDING_TOP: i32 = 16;
    pub const PADDING_SIDE: i32 = 18;
    pub const CORNER_RADIUS: i32 = 12;
    pub const BORDER_WIDTH: i32 = 1;
    pub const MARGIN: i32 = 16;
}

pub mod render {
    pub const SHAPE_SCALE: i32 = 4;
}

pub mod typography {
    pub const FONT_FAMILY: &str = "Geist";
    pub const FONT_FAMILY_MEDIUM: &str = "Geist Medium";
    pub const FONT_SIZE: i32 = 14;
    pub const LINE_HEIGHT: i32 = 20;
    pub const TITLE_WEIGHT: i32 = 500;
    pub const PERCENT_WEIGHT: i32 = 400;
}

pub mod title {
    pub const TEXT: &str = "Brightness";
    pub const LEFT: i32 = 18;
    pub const TOP: i32 = 16;
    pub const WIDTH: i32 = 160;
}

pub mod percent {
    pub const TOP: i32 = 16;
    pub const RIGHT: i32 = 18;
    pub const WIDTH: i32 = 64;
}

pub mod slider {
    pub const CENTER_Y: i32 = 56;
    pub const HIT_HEIGHT: i32 = 44;
    pub const HIT_PADDING_X: i32 = 10;
    pub const TRACK_LEFT: i32 = 41;
    pub const TRACK_RIGHT: i32 = 275;
    pub const TRACK_HEIGHT: i32 = 6;
    pub const TRACK_RADIUS: i32 = 3;
    pub const KNOB_SIZE: i32 = 22;
    pub const KNOB_BORDER_WIDTH: i32 = 1;
    pub const SHADOW_RINGS: i32 = 6;
    pub const SHADOW_ALPHA: u8 = 48;
    pub const SHADOW_OFFSET_Y: i32 = 1;
    pub const SHADOW_COLOR: super::Rgb = super::Rgb { r: 0, g: 0, b: 0 };
}

pub mod sun {
    pub const LEFT_CENTER_X: i32 = 25;
    pub const RIGHT_CENTER_X: i32 = 293;
    pub const CENTER_Y: i32 = 56;
    pub const SMALL_SIZE: i32 = 12;
    pub const LARGE_SIZE: i32 = 16;
    pub const SMALL_RING_SIZE: i32 = 4;
    pub const LARGE_RING_SIZE: i32 = 6;
    pub const RAY_COUNT: i32 = 8;
    pub const RAY_GAP: i32 = 2;
    pub const STROKE_WIDTH: i32 = 1;
}

pub const SLIDER_MIN: u8 = 5;
pub const SLIDER_MAX: u8 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

pub const fn rgb(hex: u32) -> Rgb {
    let [_, r, g, b] = hex.to_be_bytes();
    Rgb { r, g, b }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub background: Rgb,
    pub border: Rgb,
    pub text: Rgb,
    pub secondary: Rgb,
    pub track: Rgb,
    pub fill: Rgb,
    pub knob: Rgb,
}

impl Palette {
    pub const fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Light => Self {
                background: rgb(0x00F6_F6F6),
                border: rgb(0x00D0_D0D4),
                text: rgb(0x001D_1D1F),
                secondary: rgb(0x005F_5F63),
                track: rgb(0x00D4_D4D9),
                fill: rgb(0x0000_7AFF),
                knob: rgb(0x00FF_FFFF),
            },
            ThemeMode::Dark => Self {
                background: rgb(0x002B_2B2E),
                border: rgb(0x0048_484C),
                text: rgb(0x00F5_F5F7),
                secondary: rgb(0x00B4_B4BA),
                track: rgb(0x0055_555A),
                fill: rgb(0x000A_84FF),
                knob: rgb(0x00FF_FFFF),
            },
        }
    }
}
