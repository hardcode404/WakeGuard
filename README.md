<p align="center">
  <img src="assets/wakeguard.png" width="88" height="88" alt="WakeGuard Icon" />
</p>

<h1 align="center">WakeGuard</h1>

<p align="center">
  <strong>Stop your Windows PC from waking up on its own.</strong><br/>
  See which mouse, keyboard, or USB device is firing in real time — and turn off its wake permission in one click.
</p>

<p align="center">
  <a href="../../releases/latest"><strong>Download Latest Release (.exe)</strong></a>
</p>

<p align="center">
  <img src="assets/screenshot.png" alt="WakeGuard Screenshot" width="900" />
</p>

---

## Why WakeGuard?

Have you ever put your PC to sleep only for it to wake right back up because your desk shook, a pet walked near your mouse, or a random USB dongle sent a stray signal?

Windows lets you manage wake permissions through Device Manager or `powercfg`, but they usually show a wall of identical names like `HID-compliant mouse (001)`, `HID-compliant mouse (002)`, and `HID Keyboard Device (012)` — leaving you guessing which one is actually on your desk.

**WakeGuard fixes that.** Wiggle your mouse or tap a key, watch the **Live Input Radar** highlight the matching device on the left with its real USB product name, and flip the switch off.

## What It Can Do

* **Find out what woke your PC** — Automatically checks Windows' last wake event when you open the app and explains it in plain English, with a one-click **Disable Culprit** button if that device is still armed.
* **Spot phantom inputs live** — The **Live Input Radar** listens to mice, keyboards, controllers, and HID devices as you use them. Matching wake entries pulse blue on the left so you know exactly which switch belongs to which hardware.
* **Filter down to what matters** — Click **Focus** on any single input card, or hit **Focus All** to narrow the list down to only the hardware the radar has detected.
* **One-click presets & batch actions** — Flip individual toggles on or off, check multiple devices to use **Enable Selected** or **Disable Selected**, or apply a preset in one click:
  * **Disable Mice** — Stop accidental mouse bumps from waking your PC.
  * **Keyboard Only** — Only allow keyboards to wake Windows.
  * **Enable All** — Turn on hardware wake for every wake-capable device.
  * **Disable All** — Turn off hardware wake for everything.
* **No surprise UAC prompts** — Opens right away as a standard app so you can inspect devices and watch live inputs. When you change a wake setting, WakeGuard offers a quick **Restart as Admin** prompt.
* **Feels right at home on Windows 11** — Automatically follows your Windows light or dark theme (with a remembered **Auto / Light / Dark** switcher in the header) in a tiny standalone `.exe` (~765 KB) with nothing to install.

## Download & Run

1. Open the [Releases](../../releases/latest) page and download **`wakeguard.exe`**.
2. Double-click to run — no installer or extra runtime required (uses the WebView2 already built into Windows 11 and modern Windows 10).
3. Move a mouse or press a key to identify it in the **Live Input Radar**, then toggle wake permissions on the left.

## Building from Source

If you'd rather compile it yourself:

* **Requirements:** Windows 10/11 (64-bit), [Rust](https://rustup.rs/), and Visual Studio C++ Build Tools.

```powershell
# Run in dev mode
cargo run

# Build the standalone release executable
cargo build --release
.\target\release\wakeguard.exe
```

## Under the Hood

WakeGuard is built with Rust (`wry` + `tao` + native Win32 APIs):
* Uses `powercfg.exe` to read and update Windows wake permissions and `/lastwake` history.
* Runs Win32 Raw Input (`WM_INPUT`) on a background thread for low-overhead global device detection.
* Reads the Windows Registry and `cfgmgr32` to surface real USB product names and `VID/PID` info.

## License

MIT — see [LICENSE](LICENSE).
