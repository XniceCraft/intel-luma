use std::rc::Rc;

use thiserror::Error;
use winsafe::{self as w, co, gui};

use crate::{
    lib::app_events::{self, TrayAction},
    pages::{
        popup::{Popup, PopupError},
        settings::SettingsLauncher,
    },
    services::{
        brightness::{BrightnessController, BrightnessError, BrightnessWorker},
        win32::{self, ConsoleDisplayNotification, OwnedWindow, PrivateFonts, WindowSubclass},
    },
};

const APP_TITLE: &str = "Intel GPU Brightness Control";
const APP_ICON_ID: u16 = 100;
const TRAY_ICON_ID: u32 = 1;
const SETTINGS_MENU_TEXT: &str = "Settings";
const EXIT_MENU_TEXT: &str = "Exit";

#[derive(Debug, Error)]
pub enum AppError {
    #[error(transparent)]
    Brightness(#[from] BrightnessError),
    #[error(transparent)]
    Popup(#[from] PopupError),
    #[error("failed to create host window")]
    HostWindow {
        #[source]
        source: win32::Win32Error,
    },
    #[error("failed to load embedded fonts")]
    Fonts {
        #[source]
        source: win32::Win32Error,
    },
    #[error("failed to register power notification")]
    PowerNotification {
        #[source]
        source: win32::Win32Error,
    },
    #[error("failed to install host window subclass")]
    Subclass {
        #[source]
        source: win32::Win32Error,
    },
    #[error("failed to get module handle")]
    ModuleHandle {
        #[source]
        source: co::ERROR,
    },
    #[error("failed to load application icon")]
    Icon {
        #[source]
        source: co::ERROR,
    },
    #[error("failed to add tray icon")]
    Tray {
        #[source]
        source: co::HRESULT,
    },
    #[error("message loop failed")]
    MessageLoop {
        #[source]
        source: co::ERROR,
    },
}

// Fields drop in this order: tray, subclass, power, popup, fonts, worker, host.
#[expect(dead_code, reason = "fields are held for their drop order and cleanup")]
struct App {
    tray: TrayIcon,
    subclass: WindowSubclass,
    power: ConsoleDisplayNotification,
    popup: Rc<Popup>,
    settings: SettingsLauncher,
    fonts: PrivateFonts,
    worker: Rc<BrightnessWorker>,
    host: OwnedWindow,
}

impl App {
    fn new() -> Result<Self, AppError> {
        let controller = BrightnessController::new()?;
        let initial_percent = controller.read_percent()?;
        let host = OwnedWindow::new(
            co::WS_EX::NoValue,
            co::WS::NoValue,
            APP_TITLE,
            w::POINT::new(),
            w::SIZE::with(0, 0),
        )
        .map_err(|source| AppError::HostWindow { source })?;
        let worker = Rc::new(BrightnessWorker::spawn(controller)?);
        let fonts = PrivateFonts::load().map_err(|source| AppError::Fonts { source })?;
        let callback_worker = Rc::clone(&worker);
        let popup = Rc::new(Popup::new(initial_percent, move |percent| {
            queue_brightness(&callback_worker, percent);
        })?);
        let power = ConsoleDisplayNotification::new(host.hwnd())
            .map_err(|source| AppError::PowerNotification { source })?;
        let hinstance = w::HINSTANCE::GetModuleHandle(None)
            .map_err(|source| AppError::ModuleHandle { source })?;
        let mut icon = hinstance
            .LoadIcon(w::IdIdiStr::Id(APP_ICON_ID))
            .map_err(|source| AppError::Icon { source })?;
        // LoadIcon returns a shared icon, so keep the handle instead of running DestroyIcon.
        let tray = TrayIcon::new(host.hwnd_copy(), icon.leak())
            .map_err(|source| AppError::Tray { source })?;
        let subclass_worker = Rc::clone(&worker);
        let subclass_popup = Rc::clone(&popup);
        let subclass_host = host.clone();
        let settings = SettingsLauncher::default();
        let subclass_settings = settings.clone();
        let subclass = WindowSubclass::new(host.hwnd(), move |msg, wparam, lparam| {
            handle_host_message(
                msg,
                wparam,
                lparam,
                &subclass_host,
                &subclass_popup,
                &subclass_worker,
                &subclass_settings,
            )
        })
        .map_err(|source| AppError::Subclass { source })?;

        Ok(Self {
            tray,
            subclass,
            power,
            popup,
            settings,
            fonts,
            worker,
            host,
        })
    }
}

struct TrayIcon {
    data: w::NOTIFYICONDATA,
}

impl TrayIcon {
    fn new(hwnd: w::HWND, icon: w::HICON) -> Result<Self, co::HRESULT> {
        let mut data = w::NOTIFYICONDATA::default();
        data.hWnd = hwnd;
        data.uID = TRAY_ICON_ID;
        data.uFlags = co::NIF::ICON | co::NIF::MESSAGE | co::NIF::TIP;
        data.uCallbackMessage = co::WM::USER;
        data.hIcon = icon;
        data.set_szTip(APP_TITLE);
        w::Shell_NotifyIcon(co::NIM::ADD, &data)?;
        Ok(Self { data })
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        if let Err(error) = w::Shell_NotifyIcon(co::NIM::DELETE, &self.data) {
            tracing::error!(%error, "failed to remove tray icon");
        }
    }
}

pub fn run() -> Result<(), AppError> {
    let _ = gui::dpi(0, 0);
    let _app = App::new()?;
    run_message_loop()
}

fn run_message_loop() -> Result<(), AppError> {
    let mut msg = w::MSG::default();
    loop {
        match w::GetMessage(&mut msg, None, 0, 0) {
            Ok(true) => {
                let _ = w::TranslateMessage(&msg);
                win32::dispatch_message(&msg);
            }
            Ok(false) => return Ok(()),
            Err(source) => return Err(AppError::MessageLoop { source }),
        }
    }
}

fn handle_host_message(
    msg: co::WM,
    wparam: usize,
    lparam: isize,
    host: &OwnedWindow,
    popup: &Popup,
    worker: &BrightnessWorker,
    settings: &SettingsLauncher,
) -> Option<isize> {
    match msg {
        co::WM::USER => {
            match app_events::classify_tray_event(lparam) {
                Some(TrayAction::TogglePopup) => popup.toggle(),
                Some(TrayAction::ShowContextMenu) => show_context_menu(host),
                None => {}
            }
            Some(0)
        }
        co::WM::COMMAND => {
            if app_events::is_settings_command(wparam) {
                settings.open();
                return Some(0);
            }
            if !app_events::is_exit_command(wparam) {
                return None;
            }
            w::PostQuitMessage(0);
            Some(0)
        }
        co::WM::POWERBROADCAST => {
            let console_display_on = app_events::is_power_setting_change(wparam)
                && win32::is_console_display_on_lparam(lparam);
            if app_events::power_event_requires_reapply(wparam, console_display_on) {
                queue_brightness(worker, popup.percent());
            }
            None
        }
        _ => None,
    }
}

fn queue_brightness(worker: &BrightnessWorker, percent: u8) {
    if let Err(error) = worker.set_percent(percent) {
        tracing::error!(percent, %error, "failed to queue brightness change");
    }
}

fn show_context_menu(host: &OwnedWindow) {
    let mut menu = match w::HMENU::CreatePopupMenu() {
        Ok(menu) => menu,
        Err(error) => {
            tracing::error!(%error, "failed to create tray context menu");
            return;
        }
    };
    if let Err(error) = display_context_menu(&menu, host) {
        tracing::error!(%error, "failed to display tray context menu");
    }
    if let Err(error) = menu.DestroyMenu() {
        tracing::error!(%error, "failed to destroy tray context menu");
    }
}

fn display_context_menu(menu: &w::HMENU, host: &OwnedWindow) -> Result<(), co::ERROR> {
    menu.append_item(&[
        w::MenuItem::Entry {
            cmd_id: app_events::SETTINGS_MENU_ID,
            text: SETTINGS_MENU_TEXT,
        },
        w::MenuItem::Entry {
            cmd_id: app_events::EXIT_MENU_ID,
            text: EXIT_MENU_TEXT,
        },
    ])?;
    let position = w::GetCursorPos()?;
    host.hwnd().SetForegroundWindow();
    let _ = menu.TrackPopupMenu(
        co::TPM::BOTTOMALIGN | co::TPM::LEFTALIGN,
        position,
        host.hwnd(),
    )?;
    win32::post_null_message(host.hwnd())?;
    Ok(())
}
