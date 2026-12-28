#![expect(
    unsafe_code,
    reason = "narrow Win32 platform boundary for APIs winsafe 0.0.29 does not expose"
)]

use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    marker::PhantomData,
    mem::size_of,
    panic::{AssertUnwindSafe, catch_unwind},
    ptr::{NonNull, null_mut},
    rc::Rc,
    sync::atomic::{AtomicUsize, Ordering},
};

use thiserror::Error;
use winsafe::{self as w, co, prelude::*};

const CONSOLE_DISPLAY_STATE_DATA_LEN: u32 = 4;
const DEVICE_NOTIFY_WINDOW_HANDLE: u32 = 0;
const FONT_REGULAR_RESOURCE_ID: u16 = 200;
const FONT_MEDIUM_RESOURCE_ID: u16 = 201;
const FONT_RESOURCE_IDS: [u16; 2] = [FONT_REGULAR_RESOURCE_ID, FONT_MEDIUM_RESOURCE_ID];

pub const CONSOLE_DISPLAY_STATE_GUID: w::GUID =
    w::GUID::from_str("6fe69556-704a-47a0-8f24-c28d936fda47");

static NEXT_SUBCLASS_ID: AtomicUsize = AtomicUsize::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseHookEvent {
    ButtonDown { x: i32, y: i32 },
    Wheel { delta: i32 },
}

type MouseHookCallback = Rc<dyn Fn(MouseHookEvent) -> bool>;

thread_local! {
    static MOUSE_HOOK_CALLBACK: RefCell<Option<MouseHookCallback>> = const { RefCell::new(None) };
}

#[link(name = "user32")]
unsafe extern "system" {
    #[link_name = "RegisterPowerSettingNotification"]
    fn register_power_setting_notification(
        recipient: *mut c_void,
        power_setting_guid: *const w::GUID,
        flags: u32,
    ) -> *mut c_void;

    #[link_name = "UnregisterPowerSettingNotification"]
    fn unregister_power_setting_notification(handle: *mut c_void) -> i32;

    #[link_name = "SetCursor"]
    fn set_cursor_raw(cursor: *mut c_void) -> *mut c_void;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    #[link_name = "CreateDIBSection"]
    fn create_dib_section(
        hdc: *mut c_void,
        bitmap_info: *const w::BITMAPINFO,
        usage: u32,
        bits: *mut *mut c_void,
        section: *mut c_void,
        offset: u32,
    ) -> *mut c_void;

    #[link_name = "AddFontMemResourceEx"]
    fn add_font_mem_resource_ex(
        file_view: *mut c_void,
        size: u32,
        reserved: *mut c_void,
        num_fonts: *mut u32,
    ) -> *mut c_void;

    #[link_name = "RemoveFontMemResourceEx"]
    fn remove_font_mem_resource_ex(font: *mut c_void) -> i32;
}

#[derive(Debug, Error)]
pub enum Win32Error {
    #[error("failed to register window subclass")]
    WindowSubclass {
        #[source]
        source: co::ERROR,
    },
    #[error("failed to register console display power notification")]
    RegisterPowerNotification {
        #[source]
        source: co::ERROR,
    },
    #[error("invalid DIB dimensions {width}x{height}")]
    InvalidDibSize { width: u32, height: u32 },
    #[error("failed to create DIB section")]
    CreateDibSection {
        #[source]
        source: co::ERROR,
    },
    #[error("failed to get module handle")]
    ModuleHandle {
        #[source]
        source: co::ERROR,
    },
    #[error("failed to load system cursor")]
    LoadCursor {
        #[source]
        source: co::ERROR,
    },
    #[error("failed to query work area")]
    WorkArea {
        #[source]
        source: co::ERROR,
    },
    #[error("failed to register window class")]
    RegisterClass {
        #[source]
        source: co::ERROR,
    },
    #[error("failed to create window")]
    CreateWindow {
        #[source]
        source: co::ERROR,
    },
    #[error("failed to install low-level mouse hook")]
    MouseHook {
        #[source]
        source: co::ERROR,
    },
    #[error("low-level mouse hook already installed on this thread")]
    MouseHookAlreadyInstalled,
    #[error("failed to load embedded font resource {id}")]
    FontResource {
        id: u16,
        #[source]
        source: co::ERROR,
    },
    #[error("embedded font resource {id} has an invalid size")]
    FontResourceSize { id: u16 },
    #[error("failed to add embedded font resource {id}")]
    AddFontMemResource { id: u16 },
}

const POPUP_WINDOW_CLASS: &str = "IntelLumaPopupWindow";

pub fn load_stock_cursor(idc: co::IDC) -> Result<w::HCURSOR, Win32Error> {
    // Shared system cursor: leak the guard so DestroyCursor never runs.
    let mut cursor = w::HINSTANCE::NULL
        .LoadCursor(w::IdIdcStr::Idc(idc))
        .map_err(|source| Win32Error::LoadCursor { source })?;
    Ok(cursor.leak())
}

pub fn set_cursor(cursor: &w::HCURSOR) {
    // SAFETY: cursor is a live stock cursor handle and SetCursor only reads it.
    let _ = unsafe { set_cursor_raw(cursor.ptr()) };
}

pub fn focus_window(raw: usize) {
    if raw == 0 {
        return;
    }
    // SAFETY: raw was stored from a live HWND; IsWindow validates it before use.
    let hwnd = unsafe { w::HWND::from_ptr(raw as *mut c_void) };
    if hwnd.IsWindow() {
        hwnd.ShowWindow(co::SW::RESTORE);
        hwnd.SetForegroundWindow();
    }
}

pub fn work_area() -> Result<w::RECT, Win32Error> {
    let mut rect = w::RECT::default();
    // SAFETY: SPI_GETWORKAREA writes a RECT to the provided pointer.
    unsafe { w::SystemParametersInfo(co::SPI::GETWORKAREA, 0, &mut rect, co::SPIF::NoValue) }
        .map_err(|source| Win32Error::WorkArea { source })?;
    Ok(rect)
}

extern "system" fn popup_window_proc(
    hwnd: w::HWND,
    msg: co::WM,
    wparam: usize,
    lparam: isize,
) -> isize {
    // SAFETY: forwards unhandled messages to the default window procedure.
    unsafe { hwnd.DefWindowProc(w::msg::Wm::new(msg, wparam, lparam)) }
}

#[derive(Clone)]
pub struct OwnedWindow(Rc<OwnedWindowInner>);

struct OwnedWindowInner {
    hwnd: w::HWND,
}

impl OwnedWindow {
    pub fn new(
        ex_style: co::WS_EX,
        style: co::WS,
        title: &str,
        pos: w::POINT,
        size: w::SIZE,
    ) -> Result<Self, Win32Error> {
        let hinst = w::HINSTANCE::GetModuleHandle(None)
            .map_err(|source| Win32Error::ModuleHandle { source })?;
        let mut class_name = w::WString::from_str(POPUP_WINDOW_CLASS);
        let mut wcx = w::WNDCLASSEX::default();
        wcx.style = co::CS::DBLCLKS;
        wcx.lpfnWndProc = Some(popup_window_proc);
        // SAFETY: copies the borrowed module handle into the class descriptor.
        wcx.hInstance = unsafe { hinst.raw_copy() };
        wcx.hCursor = load_stock_cursor(co::IDC::ARROW)?;
        wcx.set_lpszClassName(Some(&mut class_name));
        match unsafe { w::RegisterClassEx(&wcx) } {
            Ok(_) | Err(co::ERROR::CLASS_ALREADY_EXISTS) => {}
            Err(source) => return Err(Win32Error::RegisterClass { source }),
        }
        let hwnd = unsafe {
            w::HWND::CreateWindowEx(
                ex_style,
                w::AtomStr::from_str(POPUP_WINDOW_CLASS),
                Some(title),
                style,
                pos,
                size,
                None,
                w::IdMenu::None,
                &hinst,
                None,
            )
        }
        .map_err(|source| Win32Error::CreateWindow { source })?;
        Ok(Self(Rc::new(OwnedWindowInner { hwnd })))
    }

    pub fn hwnd(&self) -> &w::HWND {
        &self.0.hwnd
    }

    pub fn hwnd_copy(&self) -> w::HWND {
        // SAFETY: returns a non-owning copy of the window handle kept alive by this wrapper.
        unsafe { self.0.hwnd.raw_copy() }
    }
}

impl Drop for OwnedWindowInner {
    fn drop(&mut self) {
        if self.hwnd.IsWindow()
            && let Err(error) = self.hwnd.DestroyWindow()
        {
            tracing::error!(%error, "failed to destroy window");
        }
    }
}

pub struct ConsoleDisplayNotification {
    handle: *mut c_void,
}

impl ConsoleDisplayNotification {
    pub fn new(hwnd: &w::HWND) -> Result<Self, Win32Error> {
        let guid = CONSOLE_DISPLAY_STATE_GUID;
        // SAFETY: hwnd is a live window handle, guid is a valid GUID pointer, and flags select window notifications.
        let handle = unsafe {
            register_power_setting_notification(
                hwnd.ptr(),
                &raw const guid,
                DEVICE_NOTIFY_WINDOW_HANDLE,
            )
        };
        if handle.is_null() {
            return Err(Win32Error::RegisterPowerNotification {
                source: w::GetLastError(),
            });
        }
        Ok(Self { handle })
    }
}

impl Drop for ConsoleDisplayNotification {
    fn drop(&mut self) {
        // SAFETY: handle came from a successful registration and is unregistered once here.
        if unsafe { unregister_power_setting_notification(self.handle) } == 0 {
            let error = w::GetLastError();
            tracing::error!(%error, "failed to unregister console display power notification");
        }
    }
}

pub fn is_console_display_on(setting: &w::POWERBROADCAST_SETTING) -> bool {
    if setting.PowerSetting != co::POWER_SETTING::CONSOLE_DISPLAY_STATE
        || setting.DataLength < CONSOLE_DISPLAY_STATE_DATA_LEN
    {
        return false;
    }
    // SAFETY: setting was verified as console display state with a complete DWORD payload.
    match unsafe { setting.data() } {
        w::PowerSetting::ConsoleDisplayState(state) => state == co::MONITOR_DISPLAY_STATE::On,
        _ => false,
    }
}

pub fn is_console_display_on_lparam(lparam: isize) -> bool {
    if lparam == 0 {
        return false;
    }
    // SAFETY: PBT_POWERSETTINGCHANGE messages carry a valid POWERBROADCAST_SETTING pointer in lparam.
    let setting = unsafe { &*(lparam as *const w::POWERBROADCAST_SETTING) };
    is_console_display_on(setting)
}

pub fn dispatch_message(msg: &w::MSG) -> isize {
    // SAFETY: msg came from GetMessage on this thread and targets a window owned by this thread.
    unsafe { w::DispatchMessage(msg) }
}

pub fn post_null_message(hwnd: &w::HWND) -> Result<(), co::ERROR> {
    // SAFETY: WM_NULL carries no pointer payload; winsafe requires unsafe for all PostMessage calls.
    unsafe { hwnd.PostMessage(w::msg::WmNull {}) }
}

struct SubclassContext {
    handler: Box<dyn Fn(co::WM, usize, isize) -> Option<isize>>,
    removed: Cell<bool>,
}

pub struct WindowSubclass {
    hwnd: w::HWND,
    subclass_id: usize,
    context: *const SubclassContext,
}

impl WindowSubclass {
    pub fn new(
        hwnd: &w::HWND,
        handler: impl Fn(co::WM, usize, isize) -> Option<isize> + 'static,
    ) -> Result<Self, Win32Error> {
        let subclass_id = NEXT_SUBCLASS_ID.fetch_add(1, Ordering::Relaxed);
        let context = Rc::into_raw(Rc::new(SubclassContext {
            handler: Box::new(handler),
            removed: Cell::new(false),
        }));
        // SAFETY: ref_data points to a live Rc allocation kept alive until Drop frees it after removal.
        let result =
            unsafe { hwnd.SetWindowSubclass(Self::subclass_proc, subclass_id, context as usize) };
        if let Err(source) = result {
            // SAFETY: registration failed, so release the sole strong reference to the context.
            let context = unsafe { Rc::from_raw(context) };
            drop(context);
            return Err(Win32Error::WindowSubclass { source });
        }
        // SAFETY: copies the non-owning window handle value for removal in Drop.
        let hwnd = unsafe { hwnd.raw_copy() };
        Ok(Self {
            hwnd,
            subclass_id,
            context,
        })
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "SUBCLASSPROC callback requires HWND by value"
    )]
    extern "system" fn subclass_proc(
        hwnd: w::HWND,
        msg: co::WM,
        wparam: usize,
        lparam: isize,
        subclass_id: usize,
        ref_data: usize,
    ) -> isize {
        let response = if ref_data == 0 {
            None
        } else {
            let context_ptr = ref_data as *const SubclassContext;
            // SAFETY: ref_data came from Rc::into_raw and the allocation lives while the subclass is installed.
            unsafe { Rc::increment_strong_count(context_ptr) };
            // SAFETY: the temporary strong reference was just incremented for this callback.
            let context = unsafe { Rc::from_raw(context_ptr) };
            if msg == co::WM::NCDESTROY
                && !context.removed.replace(true)
                && let Err(error) = hwnd.RemoveWindowSubclass(Self::subclass_proc, subclass_id)
            {
                tracing::error!(%error, "failed to remove window subclass on destroy");
            }
            if let Ok(response) =
                catch_unwind(AssertUnwindSafe(|| (context.handler)(msg, wparam, lparam)))
            {
                response
            } else {
                tracing::error!("window subclass handler panicked");
                None
            }
        };
        match response {
            Some(value) => value,
            None => {
                // SAFETY: forwards the original message parameters to the next handler in the subclass chain.
                unsafe { hwnd.DefSubclassProc(w::msg::Wm::new(msg, wparam, lparam)) }
            }
        }
    }
}

impl Drop for WindowSubclass {
    fn drop(&mut self) {
        // SAFETY: context is the live Rc allocation owned by this WindowSubclass until released below.
        let removed = unsafe { (*self.context).removed.replace(true) };
        if !removed
            && let Err(error) = self
                .hwnd
                .RemoveWindowSubclass(Self::subclass_proc, self.subclass_id)
        {
            tracing::error!(%error, "failed to remove window subclass");
        }
        // SAFETY: releases the original strong reference created by Rc::into_raw.
        let context = unsafe { Rc::from_raw(self.context) };
        drop(context);
    }
}

#[repr(C)]
struct MsllHookStruct {
    point: w::POINT,
    mouse_data: u32,
    _flags: u32,
    _time: u32,
    _extra_info: usize,
}

pub struct MouseHook {
    hook: w::HHOOK,
    _thread_bound: PhantomData<Rc<()>>,
}

impl MouseHook {
    pub fn new(callback: impl Fn(MouseHookEvent) -> bool + 'static) -> Result<Self, Win32Error> {
        let callback: MouseHookCallback = Rc::new(callback);
        let already_installed = MOUSE_HOOK_CALLBACK.with(|slot| {
            let mut slot = slot.borrow_mut();
            if slot.is_some() {
                true
            } else {
                *slot = Some(callback);
                false
            }
        });
        if already_installed {
            return Err(Win32Error::MouseHookAlreadyInstalled);
        }
        let module = match w::HINSTANCE::GetModuleHandle(None) {
            Ok(module) => module,
            Err(source) => {
                clear_mouse_hook_callback();
                return Err(Win32Error::ModuleHandle { source });
            }
        };
        match w::HHOOK::SetWindowsHookEx(co::WH::MOUSE_LL, Self::hook_proc, Some(&module), None) {
            Ok(hook) => Ok(Self {
                hook,
                _thread_bound: PhantomData,
            }),
            Err(source) => {
                clear_mouse_hook_callback();
                Err(Win32Error::MouseHook { source })
            }
        }
    }

    extern "system" fn hook_proc(code: i32, wparam: usize, lparam: isize) -> isize {
        if code >= 0 && lparam != 0 {
            let callback = MOUSE_HOOK_CALLBACK.with(|slot| slot.borrow().clone());
            if let Some(callback) = callback {
                // SAFETY: for a low-level mouse hook message, lparam points to a valid MSLLHOOKSTRUCT.
                let data = unsafe { &*(lparam as *const MsllHookStruct) };
                if let Some(event) = mouse_hook_event(wparam, data) {
                    let result = catch_unwind(AssertUnwindSafe(|| callback(event)));
                    match result {
                        Ok(true) => return 1,
                        Ok(false) => {}
                        Err(_) => tracing::error!("mouse hook callback panicked"),
                    }
                }
            }
        }
        w::CallNextHookEx(code, wparam, lparam)
    }
}

impl Drop for MouseHook {
    fn drop(&mut self) {
        if let Err(error) = self.hook.UnhookWindowsHookEx() {
            tracing::error!(%error, "failed to unhook low-level mouse hook");
        }
        clear_mouse_hook_callback();
    }
}

fn mouse_hook_event(wparam: usize, data: &MsllHookStruct) -> Option<MouseHookEvent> {
    let message = u32::try_from(wparam).ok()?;
    if message == co::WM::LBUTTONDOWN.raw() || message == co::WM::RBUTTONDOWN.raw() {
        return Some(MouseHookEvent::ButtonDown {
            x: data.point.x,
            y: data.point.y,
        });
    }
    if message == co::WM::MOUSEWHEEL.raw() {
        let bytes = data.mouse_data.to_le_bytes();
        let delta = i32::from(i16::from_le_bytes([bytes[2], bytes[3]]));
        return Some(MouseHookEvent::Wheel { delta });
    }
    None
}

fn clear_mouse_hook_callback() {
    MOUSE_HOOK_CALLBACK.with(|slot| {
        *slot.borrow_mut() = None;
    });
}

pub struct PrivateFonts {
    handles: Vec<*mut c_void>,
}

impl PrivateFonts {
    pub fn load() -> Result<Self, Win32Error> {
        let module = w::HINSTANCE::GetModuleHandle(None)
            .map_err(|source| Win32Error::ModuleHandle { source })?;
        let mut fonts = Self {
            handles: Vec::with_capacity(FONT_RESOURCE_IDS.len()),
        };
        for id in FONT_RESOURCE_IDS {
            let handle = add_embedded_font(&module, id)?;
            fonts.handles.push(handle);
        }
        Ok(fonts)
    }
}

impl Drop for PrivateFonts {
    fn drop(&mut self) {
        for &handle in &self.handles {
            // SAFETY: handle came from a successful AddFontMemResourceEx call and is removed once here.
            if unsafe { remove_font_mem_resource_ex(handle) } == 0 {
                tracing::error!("failed to remove embedded font resource");
            }
        }
    }
}

fn add_embedded_font(module: &w::HINSTANCE, id: u16) -> Result<*mut c_void, Win32Error> {
    let resource = module
        .FindResource(w::IdStr::Id(id), w::RtStr::Rt(co::RT::RCDATA))
        .map_err(|source| Win32Error::FontResource { id, source })?;
    let loaded = module
        .LoadResource(&resource)
        .map_err(|source| Win32Error::FontResource { id, source })?;
    let data = module
        .LockResource(&resource, &loaded)
        .map_err(|source| Win32Error::FontResource { id, source })?;
    let size = u32::try_from(data.len()).map_err(|_| Win32Error::FontResourceSize { id })?;
    let mut font_count = 0u32;
    // SAFETY: data points to size readable bytes owned by the module resource for this call,
    // reserved is null, and font_count is a valid output pointer.
    let handle = unsafe {
        add_font_mem_resource_ex(
            data.as_ptr().cast_mut().cast::<c_void>(),
            size,
            null_mut(),
            &raw mut font_count,
        )
    };
    if handle.is_null() {
        return Err(Win32Error::AddFontMemResource { id });
    }
    Ok(handle)
}

pub struct DibSection {
    bitmap: w::guard::DeleteObjectGuard<w::HBITMAP>,
    bits: NonNull<u32>,
    width: u32,
    height: u32,
    pixel_count: usize,
}

impl DibSection {
    pub fn new(width: u32, height: u32) -> Result<Self, Win32Error> {
        if width == 0 || height == 0 {
            return Err(Win32Error::InvalidDibSize { width, height });
        }
        let width_i32 =
            i32::try_from(width).map_err(|_| Win32Error::InvalidDibSize { width, height })?;
        let height_i32 =
            i32::try_from(height).map_err(|_| Win32Error::InvalidDibSize { width, height })?;
        let width_usize =
            usize::try_from(width).map_err(|_| Win32Error::InvalidDibSize { width, height })?;
        let height_usize =
            usize::try_from(height).map_err(|_| Win32Error::InvalidDibSize { width, height })?;
        let pixel_count = width_usize
            .checked_mul(height_usize)
            .ok_or(Win32Error::InvalidDibSize { width, height })?;
        let byte_len = pixel_count
            .checked_mul(size_of::<u32>())
            .ok_or(Win32Error::InvalidDibSize { width, height })?;
        if byte_len > isize::MAX.unsigned_abs() {
            return Err(Win32Error::InvalidDibSize { width, height });
        }
        let bi_height = height_i32
            .checked_neg()
            .ok_or(Win32Error::InvalidDibSize { width, height })?;

        let mut info = w::BITMAPINFO::default();
        info.bmiHeader.biWidth = width_i32;
        info.bmiHeader.biHeight = bi_height;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = co::BI::RGB;

        let mut bits = null_mut::<c_void>();
        // SAFETY: info is a valid 32bpp top-down BI_RGB BITMAPINFO and HDC is unused for RGB colors.
        let handle = unsafe {
            create_dib_section(
                w::HDC::NULL.ptr(),
                &raw const info,
                co::DIB::RGB_COLORS.raw(),
                &raw mut bits,
                null_mut(),
                0,
            )
        };
        if handle.is_null() {
            return Err(Win32Error::CreateDibSection {
                source: w::GetLastError(),
            });
        }
        // SAFETY: CreateDIBSection returned an owned HBITMAP that the guard deletes on drop.
        let bitmap = unsafe { w::guard::DeleteObjectGuard::new(w::HBITMAP::from_ptr(handle)) };
        let Some(bits) = NonNull::new(bits.cast::<u32>()) else {
            return Err(Win32Error::CreateDibSection {
                source: w::GetLastError(),
            });
        };
        Ok(Self {
            bitmap,
            bits,
            width,
            height,
            pixel_count,
        })
    }

    pub fn bitmap(&self) -> w::HBITMAP {
        let bitmap: &w::HBITMAP = &self.bitmap;
        // SAFETY: returns a non-owning copy of the handle while self keeps the bitmap alive.
        unsafe { bitmap.raw_copy() }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn pixels_mut(&mut self) -> &mut [u32] {
        // SAFETY: bits points to width*height top-down 32bpp pixels owned by bitmap, and &mut self prevents aliases.
        unsafe { std::slice::from_raw_parts_mut(self.bits.as_ptr(), self.pixel_count) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn console_display_state_guid_matches_winsafe_value() {
        assert_eq!(
            CONSOLE_DISPLAY_STATE_GUID,
            *co::POWER_SETTING::CONSOLE_DISPLAY_STATE.as_ref()
        );
    }

    #[test]
    fn identifies_button_down_and_wheel_events() {
        let left = usize::try_from(co::WM::LBUTTONDOWN.raw()).unwrap();
        let right = usize::try_from(co::WM::RBUTTONDOWN.raw()).unwrap();
        let wheel = usize::try_from(co::WM::MOUSEWHEEL.raw()).unwrap();
        let move_msg = usize::try_from(co::WM::MOUSEMOVE.raw()).unwrap();
        let mut data = MsllHookStruct {
            point: w::POINT::with(12, 34),
            mouse_data: u32::from_le_bytes([0, 0, 0x78, 0]),
            _flags: 0,
            _time: 0,
            _extra_info: 0,
        };

        assert_eq!(
            mouse_hook_event(left, &data),
            Some(MouseHookEvent::ButtonDown { x: 12, y: 34 })
        );
        assert_eq!(
            mouse_hook_event(right, &data),
            Some(MouseHookEvent::ButtonDown { x: 12, y: 34 })
        );
        assert_eq!(
            mouse_hook_event(wheel, &data),
            Some(MouseHookEvent::Wheel { delta: 120 })
        );
        assert_eq!(mouse_hook_event(move_msg, &data), None);
        data.mouse_data = u32::from_le_bytes([0, 0, 0x88, 0xFF]);
        assert_eq!(
            mouse_hook_event(wheel, &data),
            Some(MouseHookEvent::Wheel { delta: -120 })
        );
    }

    #[test]
    fn null_power_setting_lparam_is_not_console_display_on() {
        assert!(!is_console_display_on_lparam(0));
    }
}
