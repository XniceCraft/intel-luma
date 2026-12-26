use std::{
    cell::RefCell,
    rc::{Rc, Weak},
    time::{Duration, Instant},
};

use thiserror::Error;
use winsafe::{self as w, co, prelude::*};

use self::render::{PopupRenderer, RenderError};
use crate::{
    lib::popup_layout,
    services::win32::{self, MouseHook, OwnedWindow, WindowSubclass},
    theme::tokens::{SLIDER_MAX, SLIDER_MIN, ThemeMode, popup as popup_tokens},
};

#[path = "popup/render.rs"]
pub mod render;

const THEME_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
const THEME_VALUE: &str = "AppsUseLightTheme";
const DRAG_RENDER_INTERVAL: Duration = Duration::from_millis(16);

#[derive(Debug, Error)]
pub enum PopupError {
    #[error("popup rendering failed")]
    Render {
        #[from]
        source: RenderError,
    },
    #[error("popup window creation failed")]
    Window {
        #[source]
        source: win32::Win32Error,
    },
    #[error("popup position query failed")]
    WorkArea {
        #[source]
        source: win32::Win32Error,
    },
    #[error("popup window event hook failed")]
    Subclass {
        #[source]
        source: win32::Win32Error,
    },
    #[error("popup mouse hook failed")]
    MouseHook {
        #[source]
        source: win32::Win32Error,
    },
    #[error("GDI operation {operation} failed")]
    Gdi {
        operation: &'static str,
        #[source]
        source: co::ERROR,
    },
    #[error("layered window update failed")]
    UpdateLayeredWindow {
        #[source]
        source: co::ERROR,
    },
}

struct PendingUpdate {
    bitmap: w::HBITMAP,
    width: i32,
    height: i32,
    source_dc: Rc<w::guard::DeleteDCGuard>,
}

struct PopupState {
    renderer: PopupRenderer,
    source_dc: Rc<w::guard::DeleteDCGuard>,
    percent: u8,
    dragging: bool,
    hiding: bool,
    last_drag_render: Option<Instant>,
    capture: Option<w::guard::ReleaseCaptureGuard>,
    on_change: Rc<dyn Fn(u8)>,
}

impl PopupState {
    fn render_current(&mut self) -> Result<PendingUpdate, RenderError> {
        self.renderer.render(self.percent)?;
        Ok(PendingUpdate {
            bitmap: self.renderer.bitmap(),
            width: popup_tokens::WIDTH,
            height: popup_tokens::HEIGHT,
            source_dc: Rc::clone(&self.source_dc),
        })
    }
}

pub struct Popup {
    _mouse_hook: MouseHook,
    _subclass: WindowSubclass,
    state: Rc<RefCell<PopupState>>,
    window: OwnedWindow,
}

impl Popup {
    pub fn new(initial_percent: u8, on_change: impl Fn(u8) + 'static) -> Result<Self, PopupError> {
        let percent = clamp_percent(initial_percent);
        let mode = detect_theme_mode();
        let position = window_position()?;
        let window = OwnedWindow::new(
            co::WS_EX::TOPMOST | co::WS_EX::LAYERED | co::WS_EX::TOOLWINDOW,
            co::WS::POPUP,
            "",
            position,
            w::SIZE::with(popup_tokens::WIDTH, popup_tokens::HEIGHT),
        )
        .map_err(|source| PopupError::Window { source })?;
        let renderer = PopupRenderer::new(mode)?;
        let source_dc = w::HDC::NULL
            .CreateCompatibleDC()
            .map_err(|source| PopupError::Gdi {
                operation: "CreateCompatibleDC",
                source,
            })?;
        let on_change: Rc<dyn Fn(u8)> = Rc::new(on_change);
        let state = Rc::new(RefCell::new(PopupState {
            renderer,
            source_dc: Rc::new(source_dc),
            percent,
            dragging: false,
            hiding: false,
            last_drag_render: None,
            capture: None,
            on_change,
        }));

        let pending = {
            let mut state = state.borrow_mut();
            state.render_current()?
        };
        present_pending(&window, &pending)?;

        let subclass_state = Rc::downgrade(&state);
        let subclass_window = window.clone();
        let subclass = WindowSubclass::new(window.hwnd(), move |msg, wparam, lparam| {
            handle_window_message(msg, wparam, lparam, &subclass_state, &subclass_window)
        })
        .map_err(|source| PopupError::Subclass { source })?;

        let hook_state = Rc::downgrade(&state);
        let hook_window = window.clone();
        let mouse_hook = MouseHook::new(move |x, y| {
            handle_outside_click(&hook_state, &hook_window, x, y);
        })
        .map_err(|source| PopupError::MouseHook { source })?;

        Ok(Self {
            _mouse_hook: mouse_hook,
            _subclass: subclass,
            state,
            window,
        })
    }

    pub fn percent(&self) -> u8 {
        self.state.borrow().percent
    }

    pub fn show(&self) {
        position_window(&self.window);
        render_and_present(&self.state, &self.window);
        self.window.hwnd().ShowWindow(co::SW::SHOW);
    }

    pub fn hide(&self) {
        hide_popup(&self.state, &self.window);
    }

    pub fn toggle(&self) {
        if self.is_visible() {
            self.hide();
        } else {
            self.show();
        }
    }

    pub fn is_visible(&self) -> bool {
        self.window.hwnd().IsWindowVisible()
    }
}

fn clamp_percent(percent: u8) -> u8 {
    percent.clamp(SLIDER_MIN, SLIDER_MAX)
}

fn theme_mode_from_dword(value: u32) -> ThemeMode {
    if value == 0 {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    }
}

fn detect_theme_mode() -> ThemeMode {
    match w::HKEY::CURRENT_USER.RegGetValue(
        Some(THEME_KEY),
        Some(THEME_VALUE),
        co::RRF::RT_REG_DWORD,
    ) {
        Ok(w::RegistryValue::Dword(value)) => theme_mode_from_dword(value),
        Ok(other) => {
            tracing::debug!(?other, "unexpected theme registry value type");
            ThemeMode::Light
        }
        Err(error) => {
            tracing::debug!(%error, "failed to read theme registry value");
            ThemeMode::Light
        }
    }
}

fn window_position() -> Result<w::POINT, PopupError> {
    let area = win32::work_area().map_err(|source| PopupError::WorkArea { source })?;
    Ok(bottom_right_position(area))
}

fn bottom_right_position(area: w::RECT) -> w::POINT {
    w::POINT::with(
        area.right - popup_tokens::WIDTH - popup_tokens::MARGIN,
        area.bottom - popup_tokens::HEIGHT - popup_tokens::MARGIN,
    )
}

fn position_window(window: &OwnedWindow) {
    match window_position() {
        Ok(position) => {
            if let Err(error) = window.hwnd().SetWindowPos(
                w::HwndPlace::Place(co::HWND_PLACE::TOPMOST),
                position,
                w::SIZE::with(popup_tokens::WIDTH, popup_tokens::HEIGHT),
                co::SWP::NOACTIVATE,
            ) {
                tracing::error!(%error, "failed to position popup window");
            }
        }
        Err(error) => tracing::error!(%error, "failed to query popup position"),
    }
}

fn present_pending(window: &OwnedWindow, pending: &PendingUpdate) -> Result<(), PopupError> {
    let dc: &w::HDC = &pending.source_dc;
    let _selected = dc
        .SelectObject(&pending.bitmap)
        .map_err(|source| PopupError::Gdi {
            operation: "SelectObject",
            source,
        })?;
    w::GdiFlush().map_err(|source| PopupError::Gdi {
        operation: "GdiFlush",
        source,
    })?;
    let size = w::SIZE::with(pending.width, pending.height);
    let source_point = w::POINT::new();
    let mut blend = w::BLENDFUNCTION::default();
    blend.SourceConstantAlpha = 255;
    window
        .hwnd()
        .UpdateLayeredWindow(
            None,
            None,
            Some(&size),
            Some(dc),
            Some(&source_point),
            w::COLORREF::from_rgb(0, 0, 0),
            &blend,
            co::ULW::ALPHA,
        )
        .map_err(|source| PopupError::UpdateLayeredWindow { source })
}

fn finish_render(result: Result<PendingUpdate, RenderError>, window: &OwnedWindow) {
    match result {
        Ok(pending) => {
            if let Err(error) = present_pending(window, &pending) {
                tracing::error!(%error, "failed to update layered popup window");
            }
        }
        Err(error) => tracing::error!(%error, "failed to render popup"),
    }
}

fn render_and_present(state: &Rc<RefCell<PopupState>>, window: &OwnedWindow) {
    let result = {
        let mut state = state.borrow_mut();
        state.render_current()
    };
    finish_render(result, window);
}

fn cancel_drag(state: &Rc<RefCell<PopupState>>) {
    let capture = {
        let mut state = state.borrow_mut();
        state.dragging = false;
        state.last_drag_render = None;
        state.capture.take()
    };
    drop(capture);
}

fn hide_popup(state: &Rc<RefCell<PopupState>>, window: &OwnedWindow) {
    let (should_hide, capture) = {
        let mut inner = state.borrow_mut();
        inner.dragging = false;
        inner.last_drag_render = None;
        let capture = inner.capture.take();
        let should_hide = !inner.hiding;
        inner.hiding = should_hide;
        (should_hide, capture)
    };
    drop(capture);
    if should_hide {
        if window.hwnd().IsWindowVisible() {
            window.hwnd().ShowWindow(co::SW::HIDE);
        }
        state.borrow_mut().hiding = false;
    }
}

fn point_in_rect(rect: w::RECT, x: i32, y: i32) -> bool {
    x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom
}

fn lparam_u32(lparam: isize) -> u32 {
    let bytes = lparam.to_ne_bytes();
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

fn client_point(raw: u32) -> (i32, i32) {
    let bytes = raw.to_le_bytes();
    let x = i32::from(i16::from_le_bytes([bytes[0], bytes[1]]));
    let y = i32::from(i16::from_le_bytes([bytes[2], bytes[3]]));
    (x, y)
}

fn handle_outside_click(state: &Weak<RefCell<PopupState>>, window: &OwnedWindow, x: i32, y: i32) {
    if !window.hwnd().IsWindowVisible() {
        return;
    }
    let Some(state) = state.upgrade() else {
        return;
    };
    let rect = match window.hwnd().GetWindowRect() {
        Ok(rect) => rect,
        Err(error) => {
            tracing::error!(%error, "failed to query popup window rect");
            return;
        }
    };
    if !point_in_rect(rect, x, y) {
        hide_popup(&state, window);
    }
}

fn handle_window_message(
    msg: co::WM,
    wparam: usize,
    lparam: isize,
    state: &Weak<RefCell<PopupState>>,
    window: &OwnedWindow,
) -> Option<isize> {
    match msg {
        co::WM::ACTIVATE => {
            let is_inactive = wparam & 0xFFFF == usize::from(co::WA::INACTIVE.raw());
            if is_inactive && let Some(state) = state.upgrade() {
                hide_popup(&state, window);
            }
            Some(0)
        }
        co::WM::CLOSE => {
            if let Some(state) = state.upgrade() {
                hide_popup(&state, window);
            }
            Some(0)
        }
        co::WM::DESTROY | co::WM::CAPTURECHANGED => {
            if let Some(state) = state.upgrade() {
                cancel_drag(&state);
            }
            Some(0)
        }
        co::WM::LBUTTONDOWN => {
            let (x, y) = client_point(lparam_u32(lparam));
            if let Some(state) = state.upgrade() {
                handle_lbutton_down(&state, window, x, y);
            }
            Some(0)
        }
        co::WM::MOUSEMOVE => {
            let (x, y) = client_point(lparam_u32(lparam));
            if let Some(state) = state.upgrade() {
                handle_mouse_move(&state, window, x, y);
            }
            Some(0)
        }
        co::WM::LBUTTONUP => {
            let (x, y) = client_point(lparam_u32(lparam));
            if let Some(state) = state.upgrade() {
                handle_lbutton_up(&state, window, x, y);
            }
            Some(0)
        }
        _ => None,
    }
}

fn is_drag_render_due(last_render: Option<Instant>, now: Instant) -> bool {
    last_render.is_none_or(|last| now.saturating_duration_since(last) >= DRAG_RENDER_INTERVAL)
}

fn handle_lbutton_down(state: &Rc<RefCell<PopupState>>, window: &OwnedWindow, x: i32, y: i32) {
    if !popup_layout::is_in_slider_hit(x, y) {
        return;
    }
    let result = {
        let mut inner = state.borrow_mut();
        inner.dragging = true;
        inner.percent = popup_layout::percent_from_x(x);
        inner.last_drag_render = Some(Instant::now());
        inner.render_current()
    };
    finish_render(result, window);
    let capture = window.hwnd().SetCapture();
    let previous = {
        let mut inner = state.borrow_mut();
        inner.capture.replace(capture)
    };
    drop(previous);
}

fn handle_mouse_move(state: &Rc<RefCell<PopupState>>, window: &OwnedWindow, x: i32, _y: i32) {
    let result = {
        let mut inner = state.borrow_mut();
        if !inner.dragging {
            return;
        }
        let percent = popup_layout::percent_from_x(x);
        if inner.percent == percent {
            return;
        }
        inner.percent = percent;
        let now = Instant::now();
        if !is_drag_render_due(inner.last_drag_render, now) {
            return;
        }
        inner.last_drag_render = Some(now);
        inner.render_current()
    };
    finish_render(result, window);
}

fn handle_lbutton_up(state: &Rc<RefCell<PopupState>>, window: &OwnedWindow, x: i32, _y: i32) {
    let (result, capture, callback, percent) = {
        let mut inner = state.borrow_mut();
        if !inner.dragging {
            return;
        }
        inner.dragging = false;
        inner.last_drag_render = None;
        let percent = popup_layout::percent_from_x(x);
        inner.percent = percent;
        let result = inner.render_current();
        let capture = inner.capture.take();
        let callback = Rc::clone(&inner.on_change);
        (result, capture, callback, percent)
    };
    drop(capture);
    finish_render(result, window);
    callback(percent);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_point_decodes_signed_coordinates() {
        let raw = u32::from_le_bytes([0xFE, 0xFF, 0xFD, 0xFF]);
        assert_eq!(client_point(raw), (-2, -3));
    }

    #[test]
    fn client_point_decodes_positive_coordinates() {
        let raw = u32::from_le_bytes([0x34, 0x12, 0x78, 0x56]);
        assert_eq!(client_point(raw), (0x1234, 0x5678));
    }

    #[test]
    fn clamps_percent_to_slider_range() {
        assert_eq!(clamp_percent(0), SLIDER_MIN);
        assert_eq!(clamp_percent(50), 50);
        assert_eq!(clamp_percent(255), SLIDER_MAX);
    }

    #[test]
    fn theme_mode_maps_registry_dword() {
        assert_eq!(theme_mode_from_dword(1), ThemeMode::Light);
        assert_eq!(theme_mode_from_dword(0), ThemeMode::Dark);
    }

    #[test]
    fn point_in_rect_excludes_right_and_bottom_edges() {
        let rect = w::RECT {
            left: 10,
            top: 20,
            right: 30,
            bottom: 40,
        };
        assert!(point_in_rect(rect, 10, 20));
        assert!(point_in_rect(rect, 29, 39));
        assert!(!point_in_rect(rect, 9, 20));
        assert!(!point_in_rect(rect, 30, 20));
        assert!(!point_in_rect(rect, 10, 40));
    }

    #[test]
    fn bottom_right_position_uses_margin_tokens() {
        let area = w::RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        let position = bottom_right_position(area);
        assert_eq!(
            position.x,
            1920 - popup_tokens::WIDTH - popup_tokens::MARGIN
        );
        assert_eq!(
            position.y,
            1040 - popup_tokens::HEIGHT - popup_tokens::MARGIN
        );
    }

    #[test]
    fn drag_render_throttles_to_frame_interval() {
        let now = Instant::now();
        assert!(is_drag_render_due(None, now));
        assert!(!is_drag_render_due(Some(now), now));
        assert!(is_drag_render_due(Some(now), now + DRAG_RENDER_INTERVAL));
    }
}
