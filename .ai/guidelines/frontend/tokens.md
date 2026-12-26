# Layout Tokens — Single Source of Truth

Native controls take colors and styling from Windows, so tokens cover layout and fonts.

## Rules

- Raw values exist only in `src/theme/tokens.rs`
- Name tokens by role (`FIELD_HEIGHT`, not `H23`)
- Values are unscaled; apply `gui::dpi()` where they are used
- Add a custom color only when approved, with a system-color fallback for high contrast

## Tokens

```rust
// src/theme/tokens.rs
pub mod space {
    pub const SM: i32 = 8;
    pub const MD: i32 = 16;
    pub const LG: i32 = 24;
}

pub mod control {
    pub const FIELD_WIDTH: i32 = 260;
    pub const FIELD_HEIGHT: i32 = 23;
    pub const LABEL_HEIGHT: i32 = 17;
    pub const BUTTON_WIDTH: i32 = 120;
    pub const BUTTON_HEIGHT: i32 = 26;
}

pub mod window {
    pub const WIDTH: i32 = 960;
    pub const HEIGHT: i32 = 640;
}
```

Check the docs for the integer types each `Opts` field expects.
