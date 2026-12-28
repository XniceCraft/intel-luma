pub mod lib {
    #[path = "../../src/lib/rect.rs"]
    pub mod rect;
    #[path = "../../src/lib/settings_layout.rs"]
    pub mod settings_layout;
}

pub mod services {
    #[path = "../../src/services/startup.rs"]
    pub mod startup;
}

pub mod theme {
    #[path = "../../src/theme/tokens.rs"]
    pub mod tokens;
}
