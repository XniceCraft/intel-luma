pub mod lib {
    #[path = "../../src/lib/lvx.rs"]
    pub mod lvx;
}

pub mod services {
    #[path = "../../src/services/brightness.rs"]
    pub mod brightness;
    #[path = "../../src/services/cfgmgr.rs"]
    pub mod cfgmgr;
    #[path = "../../src/services/tvic.rs"]
    pub mod tvic;
}
