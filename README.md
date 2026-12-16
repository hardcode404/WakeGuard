<p align="center">
  <img src="assets/wakeguard.png" width="96" height="96" alt="WakeGuard Icon" />
</p>

<h1 align="center">WakeGuard</h1>

<p align="center">
  <strong>Lightweight Windows Wake Device Manager &amp; Live Hardware Input Radar</strong><br/>
  Built in Rust with <code>wry</code> + <code>tao</code> + native Win32 APIs (~750 KB standalone executable).
</p>

---

## Overview

Windows PCs often wake from sleep unexpectedly due to ultra-sensitive mice, stray USB dongles, game controllers, or network adapters. `powercfg` lists dozens of identical `HID-compliant mouse (001)` entries without telling you which physical device is which.

**WakeGuard** pairs Windows `powercfg` wake permissions with a live Win32 Raw Input radar so you can immediately see which hardware is firing, identify its real USB product name and `VID/PID`, and toggle wake permissions in a single click.

## Features

* **Automatic Last-Wake Diagnostics** — Queries `powercfg /lastwake` on launch, summarizes the wake culprit in plain text, highlights matching devices, and provides a one-click **Disable Culprit** action plus an expandable raw output viewer.
* **Live Hardware Input Radar** — Listens globally via Win32 `WM_INPUT` (`RIDEV_INPUTSINK`) for mice, keyboards, joysticks, gamepads, and consumer control devices. Resolves Registry friendly names, `cfgmgr32` parent nodes, `VID/PID`, and USB `DEVPKEY_Device_BusReportedDeviceDesc` product names.
* **Single & Multi-Device Focus** — Pulse matching wake entries live as you move a mouse or press a key, click **Focus** on any single input card, or click **Focus All** to filter the wake list to every device currently detected by the radar.
* **Instant Per-Device Toggles & Presets** — Flip any device's sleep-wake permission directly with a switch, or apply one-click presets: **Disable Mice**, **Keyboard Only**, or **Disarm All**.
* **On-Demand UAC Elevation** — Launches cleanly without admin prompts for inspection and live radar tracking; offers a one-click **Restart as Administrator** flow when modifying wake permissions.
* **Windows 11 Mica-Inspired Light & Dark Themes** — Automatically follows Windows `AppsUseLightTheme` and live OS theme changes, syncs native DWM titlebar/Mica attributes, and includes an **Auto / Light / Dark** header toggle.
* **Tiny Standalone Footprint** — Single ~750 KB `.exe` using the built-in Windows WebView2 runtime, with cache files isolated under `%LOCALAPPDATA%\WakeGuard\WebView2`.

## Tech Stack

| Layer | Technology |
| :--- | :--- |
| **Core & Win32 Backend** | Rust (Edition 2024), `windows-sys` (`user32` Raw Input, `cfgmgr32`, Registry, `dwmapi`, `TokenElevation`, `ShellExecuteW`) |
| **Window & WebView** | `tao` + `wry` (Windows WebView2) |
| **UI** | Embedded vanilla HTML / CSS / JS (zero Node/bundler overhead) |
| **Executable Resources** | `winresource` (`assets/wakeguard.ico` + version metadata) |

## Project Structure

```text
WakeGuard/
├── assets/               # Multi-resolution .ico, 256px PNG, and 64px RGBA icon
├── src/
│   ├── main.rs           # Window creation, DWM theme sync, WebView2 IPC loop
│   ├── app.rs            # Application state, background powercfg worker, input batching
│   ├── powercfg.rs       # Admin check/elevation, hidden powercfg runner, /lastwake parser
│   ├── raw_input.rs      # Dedicated HWND_MESSAGE thread for global WM_INPUT capture
│   ├── device_resolver.rs# Registry Enum + cfgmgr32 parent & USB bus-reported name resolver
│   ├── models.rs         # WakeDevice, InputDeviceActivity, category & name matching
│   └── theme.rs          # System light/dark detection, DWM backdrop, app icon loader
├── ui/
│   ├── index.html        # Semantic layout & inline SVG brand mark
│   ├── styles.css        # Mica-inspired Fluent 2 light/dark stylesheets
│   └── app.js            # State bridge, DOM-preserving radar & filter logic
├── build.rs              # Embeds Windows icon & file metadata into wakeguard.exe
└── Cargo.toml
```

## Building from Source

### Prerequisites
* Windows 10 / 11 (x64) with WebView2 Runtime (pre-installed on Windows 11)
* [Rust toolchain](https://rustup.rs/) (`stable-x86_64-pc-windows-msvc`) + Visual Studio C++ Build Tools

### Build & Run

```powershell
# Debug build
cargo run

# Optimized standalone release binary (~750 KB)
cargo build --release
.\target\release\wakeguard.exe
```

## License

MIT
