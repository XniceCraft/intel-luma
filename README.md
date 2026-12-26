<p align="center">
  <img src="assets/icons/app.ico" alt="Intel Luma icon" width="72" />
</p>

<h1 align="center">Intel Luma</h1>

<p align="center">
  <strong>Direct backlight control for Intel laptops on Windows.</strong><br/>
  A lightweight Rust tray app with a polished floating brightness popup.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/platform-Windows%20x86-blue" alt="Platform" />
  <img src="https://img.shields.io/badge/rust-1.95%2B-orange" alt="Rust" />
  <img src="https://img.shields.io/badge/driver-TViCPort%204.x-lightgrey" alt="TVicPort" />
  <img src="https://img.shields.io/badge/UI-WinSafe-6f42c1" alt="WinSafe" />
</p>

<p align="center">
  <img src="reference/light.png" alt="Intel Luma light popup" width="420" />
  &nbsp;
  <img src="reference/dark.png" alt="Intel Luma dark popup" width="420" />
</p>

> [!WARNING]
> Intel Luma writes directly to the Intel GPU backlight PWM register through TVicPort. It is intended for Intel laptops where Windows brightness control is missing or limited. Use at your own risk. Tested on ThinkPad X240 (Haswell), but results vary by model, BIOS, and panel.

## Requirements

- Windows with an Intel integrated GPU.
- TVicPort installed

> [!NOTE]
> Intel Luma is intentionally 32-bit x86 because TVicPort ships with a 32-bit DLL. 64-bit targets are rejected at compile time.

## Installation

### Download release (recommended)

Do not build from source unless you need to. Download the latest prebuilt `intel-luma.exe` from the [Releases page](../../releases/latest).

1. Install TVicPort.
2. Download `intel-luma.exe` from the latest release.
3. Run `intel-luma.exe` as administrator.

### Build from source

Only use this path if you want to modify or compile the project yourself.

```sh
rustup target add i686-pc-windows-gnullvm
cargo build --release --target i686-pc-windows-gnullvm
```

The release executable is written to:

```text
target\i686-pc-windows-gnullvm\release\intel-luma.exe
```

## Usage

1. Install TVicPort and confirm the `TVicPort64` driver service is running.
2. Run `intel-luma.exe` as administrator.
3. Left-click the tray icon to show or hide the brightness popup.
4. Drag the slider. The popup updates immediately and applies brightness when released.
5. Right-click the tray icon and choose `Exit` to quit.

The app starts hidden in the tray. If initialization fails, it shows a short error dialog instead of dumping internal error text.

## Troubleshooting

| Symptom | Check |
| --- | --- |
| Startup error dialog | Confirm TVicPort is installed, the app is elevated, and an Intel GPU is present. |
| Driver not recognized | Confirm `TVicPort64` service is running and `TVicPort.dll` exists as a 32-bit DLL. |
| Build fails on wrong target | Build with `--target i686-pc-windows-gnullvm`; 64-bit targets are rejected on purpose. |
| Popup stays visible after clicking outside | Restart the tray app; outside-click hiding uses a low-level mouse hook and activate-inactive handling. |

## Technical details

Architecture, hardware register math, GPU discovery, layered popup rendering, font embedding, and development checks are documented in [TECHNICAL.md](TECHNICAL.md).
