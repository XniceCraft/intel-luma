use std::{
    cell::RefCell,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
};

use winsafe::{self as w, co, gui, msg, prelude::*};

use self::render::SettingsRenderer;
use crate::{
    lib::settings_layout::{self, SettingsHit},
    services::{startup, win32},
    theme::{
        mode,
        tokens::{ThemeMode, settings as settings_tokens},
    },
};

#[path = "settings/render.rs"]
pub mod render;

const APP_NAME: &str = "Intel Luma";
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Default)]
pub struct SettingsLauncher {
    running: Arc<AtomicBool>,
    hwnd: Arc<AtomicUsize>,
}

impl SettingsLauncher {
    pub fn open(&self) {
        if self.running.swap(true, Ordering::SeqCst) {
            win32::focus_window(self.hwnd.load(Ordering::SeqCst));
            return;
        }
        let running = Arc::clone(&self.running);
        let hwnd = Arc::clone(&self.hwnd);
        let spawn_result = thread::Builder::new()
            .name("settings-ui".to_owned())
            .spawn(move || {
                if let Err(error) = run_settings_window(&hwnd) {
                    tracing::error!(%error, "settings window failed");
                }
                hwnd.store(0, Ordering::SeqCst);
                running.store(false, Ordering::SeqCst);
            });
        if let Err(error) = spawn_result {
            self.running.store(false, Ordering::SeqCst);
            tracing::error!(%error, "failed to spawn settings window thread");
        }
    }
}

fn run_settings_window(hwnd_slot: &Arc<AtomicUsize>) -> w::AnyResult<()> {
    let start_at_login = match startup::is_enabled() {
        Ok(enabled) => enabled,
        Err(error) => {
            tracing::error!(%error, "failed to read start at login setting");
            false
        }
    };
    let view = Rc::new(RefCell::new(render::SettingsView {
        theme: mode::detect_theme_mode(),
        start_at_login,
    }));
    let renderer = Rc::new(RefCell::new(SettingsRenderer::new()?));
    let hand_cursor = win32::load_stock_cursor(co::IDC::HAND)?;
    let arrow_cursor = win32::load_stock_cursor(co::IDC::ARROW)?;

    let wnd = gui::WindowMain::new(gui::WindowMainOpts {
        title: "Settings",
        size: gui::dpi(settings_tokens::WIDTH, settings_tokens::HEIGHT),
        style: co::WS::POPUP | co::WS::CLIPCHILDREN,
        ex_style: co::WS_EX::APPWINDOW,
        class_style: co::CS::DBLCLKS | co::CS::DROPSHADOW,
        class_bg_brush: gui::Brush::Color(co::COLOR::WINDOW),
        process_dlg_msgs: false,
        ..Default::default()
    });

    register_paint_events(&wnd, &view, &renderer, hwnd_slot);
    register_pointer_events(&wnd, &view, hand_cursor, arrow_cursor);
    register_system_events(&wnd, &view);

    wnd.run_main(None)?;
    Ok(())
}

fn register_paint_events(
    wnd: &gui::WindowMain,
    view: &Rc<RefCell<render::SettingsView>>,
    renderer: &Rc<RefCell<SettingsRenderer>>,
    hwnd_slot: &Arc<AtomicUsize>,
) {
    let create_wnd = wnd.clone();
    let create_view = Rc::clone(view);
    let create_slot = Arc::clone(hwnd_slot);
    wnd.on().wm_create(move |_| {
        create_slot.store(create_wnd.hwnd().ptr() as usize, Ordering::SeqCst);
        apply_dwm_theme(&create_wnd, create_view.borrow().theme);
        Ok(0)
    });

    let paint_wnd = wnd.clone();
    let paint_view = Rc::clone(view);
    let paint_renderer = Rc::clone(renderer);
    wnd.on().wm_paint(move || {
        let guard = paint_wnd.hwnd().BeginPaint()?;
        let client = paint_wnd.hwnd().GetClientRect()?;
        let size = w::SIZE::with(client.right - client.left, client.bottom - client.top);
        paint_renderer.borrow_mut().paint(
            &guard,
            size,
            *paint_view.borrow(),
            APP_NAME,
            APP_VERSION,
        )?;
        Ok(())
    });
    wnd.on().wm_erase_bkgnd(|_| Ok(1));
}

fn register_pointer_events(
    wnd: &gui::WindowMain,
    view: &Rc<RefCell<render::SettingsView>>,
    hand_cursor: w::HCURSOR,
    arrow_cursor: w::HCURSOR,
) {
    let hit_wnd = wnd.clone();
    wnd.on().wm_nc_hit_test(move |p: msg::WmNcHitTest| {
        let client = hit_wnd.hwnd().ScreenToClient(p.cursor_pos)?;
        let (x, y) = logical_coords(client.x, client.y);
        Ok(if settings_layout::is_in_titlebar_drag(x, y) {
            co::HT::CAPTION
        } else {
            co::HT::CLIENT
        })
    });

    let click_wnd = wnd.clone();
    let click_view = Rc::clone(view);
    wnd.on().wm_l_button_down(move |p: msg::WmLButtonDown| {
        let (x, y) = logical_coords(p.coords.x, p.coords.y);
        match settings_layout::hit_test(x, y) {
            Some(SettingsHit::Close) => click_wnd.close(),
            Some(SettingsHit::Minimize) => {
                click_wnd.hwnd().ShowWindow(co::SW::MINIMIZE);
            }
            Some(SettingsHit::Toggle) => toggle_startup(&click_wnd, &click_view),
            None => {}
        }
        Ok(())
    });

    let cursor_wnd = wnd.clone();
    wnd.on().wm_set_cursor(move |p: msg::WmSetCursor| {
        let over_control = if p.hit_test == co::HT::CLIENT {
            let pos = w::GetCursorPos()?;
            let client = cursor_wnd.hwnd().ScreenToClient(pos)?;
            let (x, y) = logical_coords(client.x, client.y);
            settings_layout::hit_test(x, y).is_some()
        } else {
            false
        };
        let cursor = if over_control {
            &hand_cursor
        } else {
            &arrow_cursor
        };
        win32::set_cursor(cursor);
        Ok(true)
    });

    let key_wnd = wnd.clone();
    let key_view = Rc::clone(view);
    wnd.on().wm_key_down(move |p: msg::WmKeyDown| {
        match p.vkey_code {
            co::VK::ESCAPE => key_wnd.close(),
            co::VK::SPACE => toggle_startup(&key_wnd, &key_view),
            _ => {}
        }
        Ok(())
    });
}

fn register_system_events(wnd: &gui::WindowMain, view: &Rc<RefCell<render::SettingsView>>) {
    let theme_wnd = wnd.clone();
    let theme_view = Rc::clone(view);
    wnd.on().wm_theme_changed(move || {
        refresh_theme(&theme_wnd, &theme_view);
        Ok(())
    });
    let setting_wnd = wnd.clone();
    let setting_view = Rc::clone(view);
    wnd.on().wm(co::WM::WININICHANGE, move |_| {
        refresh_theme(&setting_wnd, &setting_view);
        Ok(0)
    });
}

fn toggle_startup(wnd: &gui::WindowMain, view: &Rc<RefCell<render::SettingsView>>) {
    let next = !view.borrow().start_at_login;
    if let Err(error) = startup::set_enabled(next) {
        tracing::error!(%error, "failed to update start at login setting");
        return;
    }
    view.borrow_mut().start_at_login = next;
    invalidate(wnd);
}

fn refresh_theme(wnd: &gui::WindowMain, view: &Rc<RefCell<render::SettingsView>>) {
    let theme = mode::detect_theme_mode();
    let changed = {
        let mut view = view.borrow_mut();
        if view.theme == theme {
            false
        } else {
            view.theme = theme;
            true
        }
    };
    if changed {
        apply_dwm_theme(wnd, theme);
        invalidate(wnd);
    }
}

fn apply_dwm_theme(wnd: &gui::WindowMain, theme: ThemeMode) {
    let _ = wnd
        .hwnd()
        .DwmSetWindowAttribute(w::DwmAttr::WindowCornerPreference(co::DWMWCP::ROUND));
    let _ = wnd
        .hwnd()
        .DwmSetWindowAttribute(w::DwmAttr::UseImmersiveDarkMode(matches!(
            theme,
            ThemeMode::Dark
        )));
}

fn invalidate(wnd: &gui::WindowMain) {
    if let Err(error) = wnd.hwnd().InvalidateRect(None, false) {
        tracing::error!(%error, "failed to invalidate settings window");
    }
}

fn logical_coords(x: i32, y: i32) -> (i32, i32) {
    let dpi_x = gui::dpi_x(100).max(1);
    let dpi_y = gui::dpi_y(100).max(1);
    (x * 100 / dpi_x, y * 100 / dpi_y)
}
