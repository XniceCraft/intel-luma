#![windows_subsystem = "windows"]

#[cfg(not(all(target_arch = "x86", target_pointer_width = "32")))]
compile_error!("intel-luma requires the 32-bit x86 target (i686-pc-windows-gnullvm)");

use winsafe::{self as w, co, prelude::*};

const ERROR_TITLE: &str = "Intel Luma Error";
const ERROR_MESSAGE: &str = "Failed to initialize Intel GPU brightness controller.\nMake sure TVicPort is installed, you're running as administrator, and you have an Intel GPU.";

fn main() -> anyhow::Result<()> {
    init_tracing();
    if let Err(error) = app::run() {
        tracing::error!(error = ?error, "application run failed");
        show_error_dialog();
        return Err(error.into());
    }
    Ok(())
}

fn init_tracing() {
    if let Err(error) = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .try_init()
    {
        eprintln!("failed to initialize tracing subscriber: {error}");
    }
}

fn show_error_dialog() {
    if let Err(error) =
        w::HWND::NULL.MessageBox(ERROR_MESSAGE, ERROR_TITLE, co::MB::OK | co::MB::ICONERROR)
    {
        tracing::error!(%error, "failed to show error dialog");
    }
}

pub mod app;

pub mod lib {
    pub mod app_events;
    pub mod font;
    pub mod lvx;
    pub mod popup_layout;
    pub mod raster;
    pub mod rect;
    pub mod settings_layout;
}

pub mod pages;
pub mod services;
pub mod theme;
