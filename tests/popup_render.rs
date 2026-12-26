pub mod theme {
    #[path = "../../src/theme/tokens.rs"]
    pub mod tokens;
}

pub mod lib {
    #[path = "../../src/lib/popup_layout.rs"]
    pub mod popup_layout;
}

pub mod services {
    #[path = "../../src/services/win32.rs"]
    pub mod win32;
}

#[path = "../src/pages/popup/render.rs"]
pub mod render;
