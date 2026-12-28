pub mod theme {
    #[path = "../../src/theme/tokens.rs"]
    pub mod tokens;
}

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

pub mod services {
    #[path = "../../src/services/win32.rs"]
    pub mod win32;
}

#[path = "../src/pages/popup/render.rs"]
pub mod render;
