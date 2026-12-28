# Intel Luma — Technical Details

This document covers the implementation, hardware interface, and development checks. For installation and usage, see [README.md](README.md).

## Design constraints

- Windows-only, 32-bit x86 (`i686-pc-windows-gnullvm`). TVicPort ships as a 32-bit DLL.
- The crate enforces the target at compile time; non-32-bit or non-x86 builds fail intentionally.
- Direct hardware access goes through TVicPort only.
- Business logic stays outside UI event handlers where possible, with pure helpers covered by tests.
- Unsafe code is denied crate-wide except narrow approved platform modules: `services/tvic.rs`, `services/cfgmgr.rs`, and `services/win32.rs`.

## GPU discovery

Intel Luma enumerates PCI devices with `cfgmgr32`:

- Reads `CM_DRP_BUSNUMBER` and `CM_DRP_ADDRESS` as DWORD properties.
- Filters PCI device instance IDs by the `PCI\` prefix.
- Reads PCI config space through TVicPort port I/O (`0xCF8` / `0xCFC`).
- Accepts only Intel vendor `0x8086` display-class devices (`0x03`) with a valid memory BAR at config offset `0x10`.
- Rejects I/O BARs and 64-bit BARs with a nonzero upper dword in the 32-bit process.
- Falls back to the default `0:2:0` location when enumeration finds no usable candidate.

## Backlight register

- The MMIO BAR is mapped once and held for the controller lifetime.
- LVX register offset: `0xC8254`.
- High 16 bits: PWM period / maximum value.
- Low 16 bits: current duty value.
- Percent is computed as `duty * 100 / period`.
- Target duty is `period * percent / 100`, clamped to at least `1`.
- The period is re-read before every write because the Intel driver can reprogram PWM after sleep or display changes.
- Writes are skipped when the register reads `0xFFFFFFFF` (powered-down GPU state).

## Runtime and UI

- A worker thread owns the mapped controller and applies the latest queued brightness request.
- Power events and display-on notifications requeue the current popup percentage.
- The popup is a topmost layered `WS_POPUP` window with per-pixel alpha.
- Shapes render at 4x into a DIB section and downscale; text renders at 1x through a mask for crisp alpha.
- The title uses embedded Geist Medium; the percentage uses embedded Geist Regular. Both are loaded privately with `AddFontMemResourceEx`.
- Theme mode is read from `AppsUseLightTheme` in the current user registry.
- Drag rendering is throttled to approximately 60fps; the final percentage is always rendered on release.
- The popup is positioned flush against the bottom-right corner of the work area, directly above the taskbar.
- The popup window class uses the system arrow cursor, switching to the hand cursor over the slider knob; outside-click hiding uses a low-level mouse hook plus `WM_ACTIVATE` inactive handling.
- While the popup is visible, mouse-wheel input controls the slider in 5% steps and is consumed instead of scrolling the window below.
- The settings window runs as a native `gui::WindowMain` on its own UI thread, opened from the tray menu. It follows the system light/dark theme and drives the `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` entry for Start at login.

## TVicPort loader

TVicPort is loaded dynamically with undecorated stdcall export names. Search order:

1. `TVicPort.dll` through standard DLL search.
2. `%SystemRoot%\system\TVicPort.dll`.
3. `%SystemRoot%\SysWOW64\TVicPort.dll`.
4. `%SystemRoot%\System32\TVicPort.dll`.

The 32-bit TVicPort packaging places the DLL under `%SystemRoot%\system`, which is not in the default DLL search path, so explicit fallback paths are required.

## Project layout

```text
assets/
  fonts/                 # Geist Regular/Medium/SemiBold/Bold
  icons/app.ico          # Tray and executable icon
  app.manifest           # requireAdministrator manifest
  app.rc                 # Icon, manifest, and font RCDATA resources
reference/               # Popup light/dark reference images
src/
  main.rs                # Entry, tracing, startup error dialog
  app.rs                 # Tray icon, context menu, power events, message loop
  pages/popup.rs         # Layered popup window, drag, theme, outside-click hide
  pages/popup/render.rs  # 4x GDI shape renderer + text mask compositor
  pages/settings.rs      # Native WindowMain settings window, input, theme refresh
  pages/settings/render.rs # Supersampled settings shapes + GDI text
  lib/settings_layout.rs # Pure settings geometry and hit testing
  services/startup.rs    # Start-at-login Run registry entry
  services/brightness.rs # Controller, validation, latest-value worker
  services/cfgmgr.rs     # cfgmgr32 PCI enumeration
  services/tvic.rs       # Dynamic TVicPort loader and FFI wrapper
  services/win32.rs      # Narrow Win32 platform boundary
  theme/tokens.rs        # Single source for layout, colors, fonts
  lib/lvx.rs             # Pure LVX register math
  lib/popup_layout.rs    # Pure popup geometry and slider math
  lib/app_events.rs      # Pure tray/power event classification
tests/                   # Behavior test suites
brightness-control-cpp/  # Original C++ implementation retained for reference
```

## Development checks

```sh
cargo fmt --all -- --check
cargo check --target i686-pc-windows-gnullvm
cargo clippy --target i686-pc-windows-gnullvm --all-targets -- -D warnings
cargo test --target i686-pc-windows-gnullvm
```

Tests cover LVX conversion, PCI address decoding, TVicPort address composition, popup geometry, renderer compositing, tray/power event classification, and worker coalescing.
