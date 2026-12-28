pub mod lib {
    #[path = "../../src/lib/font.rs"]
    pub mod font;
    #[path = "../../src/lib/popup_layout.rs"]
    pub mod popup_layout;
    #[path = "../../src/lib/raster.rs"]
    pub mod raster;
    #[path = "../../src/lib/rect.rs"]
    pub mod rect;
}
pub mod pages {
    #[path = "../../src/pages/popup.rs"]
    pub mod popup;
}
pub mod services {
    #[path = "../../src/services/win32.rs"]
    pub mod win32;
}
pub mod theme {
    #[path = "../../src/theme/mode.rs"]
    pub mod mode;
    #[path = "../../src/theme/tokens.rs"]
    pub mod tokens;
}
