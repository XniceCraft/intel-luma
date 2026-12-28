pub mod theme {
    #[path = "../../src/theme/tokens.rs"]
    pub mod tokens;
}

pub mod lib {
    #[path = "../../src/lib/rect.rs"]
    pub mod rect;
}

#[path = "../src/lib/popup_layout.rs"]
pub mod popup_layout;
#[path = "../src/services/win32.rs"]
pub mod win32;
