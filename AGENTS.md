# AGENTS.md — FastMeter AI Project Context & Engineering State

Read this file before modifying any code in this repository. It summarizes everything built, refactored, and enforced through the current feature branch (`feat/styles-fonts-thumbnails`, targeting `main`).

---

## 1. Project Overview & Founder Vision

**FastMeter** is an ultra-lightweight, zero-dependency Windows desktop widget and live wallpaper engine written in pure Rust (`edition = "2024"`, `windows_subsystem = "windows"`, **zero third-party Cargo crates**).

- **Target Vision:** Customizing Windows must feel **practical, cohesive, and reliable**—not a slow, flashy gimmick.
- **Core Stack:** Rust `std` + direct Win32/Direct2D/DirectWrite/GDI+/D3D11/DXGI/DirectComposition/Media Foundation/WinRT/WASAPI/WinHTTP FFI (`src/win32.rs`, `src/d2d.rs`).
- **Build Target:** `x86_64-pc-windows-msvc` (Rust 1.85+ / tested on Rust 1.100.1).

---

## 2. Hard Invariants (Do Not Violate)

1. **Zero dependencies in `Cargo.toml`**: Never add crates to `Cargo.toml` without explicit founder/lead sign-off.
2. **Never block the Win32 message thread (`src/app.rs`)**:
   - Network HTTP runs in `updater.rs` background threads.
   - PnP/Bluetooth battery scans run in `devices::DeviceWatcher` (never synchronous in `tick_shared`).
   - WinRT GSMTC session/cover reading runs in `media::MediaWatcher`.
   - WASAPI loopback FFT runs in `audio::AudioWatcher`.
   - D3D11/DirectComposition/Video decoding runs on the `WallpaperManager` worker thread.
   - Control Center startup-status toggles cache `schtasks` / Registry results in `AppState` (`refresh_startup_cache`), refreshed only on CC/menu open or toggle—never on hover repaints.
3. **Safe `HWND` / pointer discipline in `src/app.rs`**:
   - Widget windows store `*mut AppState` in `GWLP_USERDATA` (never `*mut WidgetInstance`).
   - All `widget_wnd_proc` events resolve `widget_index_by_hwnd(hwnd)` and borrow `self` disjointly (`let Self { widgets, sampler, .. } = self;`).
   - Destructive skin reloads (`ButtonAction::Reload`, menu hide/toggle/scale) defer via `PostMessageW(self.tray_hwnd, WM_RELOAD_SKINS, 0, 0)` instead of destroying `hwnd` mid-`wnd_proc`.
4. **Never wipe Windows wallpaper**: `restore_desktop_wallpaper()` uses `RedrawWindow` on the desktop owner—never re-introduce `SPI_SETDESKWALLPAPER` with `NULL`.
5. **Updater strictness (`src/updater.rs`)**: Only `https://` URLs (`WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP`), mandatory 64-hex `sha256`, `create_new` staging inside `%LOCALAPPDATA%\FastMeter\updates\`, strict top-level JSON parsing & SemVer 2.0 comparison, and env-var-isolated update helper relaunch. Do not commit `assets/update.ini` to git.
6. **Per-Monitor V2 DPI & `Win + D` correctness**: Manifest is embedded via `build.rs` + `assets/fastmeter.manifest`; windows handle `WM_DPICHANGED`, `MonitorFromPoint`/`MonitorFromWindow`, and desktop shell ownership (`desktop_host::find_desktop_owner()`).

---

## 3. Repository & Module Map

| Path | Responsibility | Notes / Recent Fixes |
|---|---|---|
| `src/main.rs` | Entry point, single-instance mutex (`Local\FastMeterSingleInstance`), dynamic `SetProcessDpiAwarenessContext`, `RegisterApplicationRestart`, CLI modes (`--bench`, `--probe`, `--probe-desktop`, `--wallpaper`, `--no-wallpaper`, `--settings`) | Runtime-only wallpaper CLI flags; non-mutating `--probe-desktop`; 5×25ms tray-window retry on duplicate launch |
| `src/win32.rs` | Raw Win32/COM/DX/GDI+/MF/WinHTTP FFI types & RAII `LayeredSurface` / `GdiplusGuard` | `#![allow(non_snake_case, non_camel_case_types, dead_code, clippy::upper_case_acronyms)]`; packed `WAVEFORMATEX`/`WAVEFORMATEXTENSIBLE` |
| `src/app.rs` | `AppState`, `WidgetInstance`, `widget_wnd_proc`, `cc_wnd_proc`, `tray_wnd_proc`, global hotkeys, drag persistence | `HWND`-indexed lookups, deferred `WM_RELOAD_SKINS`, `SWP_FRAMECHANGED`, `WM_NULL` menu dismiss, `finish_widget_drag`, per-monitor `auto_align_widgets`, `WM_DPICHANGED` |
| `src/desktop_host.rs` | Win11 24H2+ `RaisedDesktop` (`Progman`) / classic `WorkerW` hosting, `Win + D` shell owner, full-desktop & per-widget occlusion (`DWMWA_CLOAKED` + `16×16` union grid) | `probe_desktop_host_readonly()` for CLI; `RedrawWindow` restore; `query_occlusion_state()` & `is_desktop_covered()` ignore FastMeter windows and transparent/tool overlays |
| `src/wallpaper.rs` | D3D11 + DirectComposition renderer, HLSL compiler, zero-copy DXVA NV12 `VideoDecoder`, occlusion deep-suspend + `IDXGIDevice3::Trim()`, instant `.posters/*.jpg` backdrop cache | Uses `include_str!("../assets/wallpapers/*.hlsl")`, atomic INI config saves, `MsgWaitForMultipleObjectsEx` loop, live pause/settings without reload, 2 s deep-suspend + PTS seek resume, 1-shot native backbuffer poster capture |
| `src/d2d.rs` | Zero-dependency Direct2D 1.0 + DirectWrite 5 engine (`IDWriteInMemoryFontFileLoader` for 8 bundled SIL OFL fonts), optical letter-spacing, 3-pass Gaussian `GlassBackdrop` blur | Shared across widgets, Control Center, alignment grid, and Studio previews; `trim_caches()` releases idle bitmap/text caches |
| `src/renderer.rs` | Direct2D/DirectWrite card renderer: strings, bars, sparkline graphs, device battery rings, 1:1 square `object-fit: cover` album art, `BASS\|VOICE\|OTHERS` waveform, cover-colored buttons | Uses `D2dEngine` via `RenderCache` + conditional `GlassBackdrop` refraction |
| `src/styles.rs` | 7 built-in 1-click Desktop Looks, 112 stackable S/M/L/XL Bento widget variants (`280×52` / `280×116` / `280×244` / `572×180`), bundled OFL fonts, background Shell `ThumbCache`, native file picker | Per-element 5-slot color editing, HSV color wheel math, wallpaper palette extraction |
| `src/studio.rs` & `assets/studio.html` | On-demand loopback (`127.0.0.1:0` + per-session token) FastMeter Studio UI launched in chromeless Edge App Mode | 0 MB browser RAM when closed, lazy 32-item FIFO preview cache, 12 s idle auto-cleanup, serves bundled `.ttf` fonts over `/api/font`, Global Display Scale, Save Preset modal |
| `src/presets.rs` | Custom user preset persistence (`presets/<slug>/` wallpaper + widget `.ini` snapshots) | Atomic saves, quick switcher, tray `My Presets` submenu, `Ctrl+Alt+N` cycle hotkey |
| `src/control_center.rs` | Native Direct2D fallback dashboard (`Looks & Fonts`, `Wallpapers`, `Widgets`, `System & Keys`) | Viewport clipping, scrollbar rendering, multi-line error wrapping, hotkey-conflict display |
| `src/skin.rs` & `src/ini.rs` | Rainmeter-like skin structs (`MeasureKind`, `MeterKind`, `PositionMode`), `.ini` parser & in-place key updater | Single-source `include_str!("../assets/skins/...")`, UTF-8/UTF-16 BOM decoding, atomic temp-file writes |
| `src/grid.rs` | Snap-to-grid math, magnetic guide lines, Auto-Align, soft dot-matrix drag overlay | Monitor-specific `rcWork`/`rcMonitor` helpers; overlay recreates cleanly when dragging across monitors |
| `src/metrics.rs` | CPU, RAM, disk, uptime, primary-interface net speeds (QPC `dt`), WLAN SSID lookup | Fixed `wlan_interface_matches` (`&&`); baseline resets cleanly on active adapter switches; synchronous devices scan split to `--probe` only |
| `src/devices.rs` | PC + PnP (`BTHENUM`/`BTHLE`/`HID`) + classic Bluetooth connected battery enumeration + `DeviceWatcher` | Guards `BluetoothFindFirstDevice` against `0` and `-1`; validates `DEVPROP_TYPE` tags; `DeviceWatcher` parks/unparks & joins on `Drop` |
| `src/media.rs` | WinRT GSMTC current session + cover art decoding + HSV vibrant/dark palette extraction (`MediaWatcher`) | `park_timeout` + `unpark` nudge + thread join on `Drop` |
| `src/audio.rs` | WASAPI shared loopback capture + 1024-pt radix-2 FFT into 12 bars (`BASS`, `VOICE`, `OTHERS`) | Runs independently of GSMTC `is_playing` when `AudioBands` widget is enabled; periodic endpoint-change detection (~750 ms); thread joins on `Drop` |
| `src/updater.rs` | WinHTTP `version.json` client, pure-Rust streaming `Sha256`, SemVer 2.0, silent update helper | Strict `https://`, mandatory 64-hex SHA-256, unique `.part` staging under `%LOCALAPPDATA%\FastMeter\updates\`, env-var PowerShell relaunch helper |
| `build.rs` & `assets/fastmeter.manifest` | Embeds Per-Monitor V2 + `longPathAware` + Windows 10/11 compatibility manifest on MSVC | Rebuilt cleanly when manifest changes |
| `installer/fastmeter.iss`, `scripts/release.ps1`, `.github/workflows/` | Inno Setup 6 per-user installer, offline share packager, CI (`ci.yml`), and tag Release workflow (`release.yml`) | `ci.yml` gates PRs via `check-windows`; `release.yml` validates SemVer tags and publishes setup, exe, zip, `version.json`, `SHA256SUMS.txt` |

---

## 4. What Was Recently Completed (Review Remediation Summary)

All Critical (`C1`–`C2`), High (`H1`–`H10`), and Medium (`M1`–`M26`) issues from the initial architecture code review were fixed and pushed to `main` in commit `df90970`:
- Eliminated widget reload UAF & `&mut` aliasing UB (`app.rs`).
- Hardened updater (`https://`, mandatory SHA-256, streaming disk staging, SemVer 2.0, strict JSON parsing, silent exit-wait/relaunch helper, removed committed `assets/update.ini`).
- Fixed `restore_desktop_wallpaper()` (`SPI_SETDESKWALLPAPER(NULL)` replaced with `RedrawWindow`).
- Added Control Center viewport clipping, scrollbar, error wrapping, startup-check caching, background `DeviceWatcher`, un-gated WASAPI `AudioWatcher`, proper watcher teardown on skin reload, embedded Per-Monitor V2 manifest + `WM_DPICHANGED` + multi-monitor placement/snap/Auto-Align.
- Added [.github/workflows/ci.yml](.github/workflows/ci.yml) (`check-windows` passed on `df90970`) and [CHANGELOG.md](CHANGELOG.md).

---

## 5. Standard Commands & Verification Status

Verified on `feat/styles-fonts-thumbnails`:
- **Clippy gate (`0` warnings, with `RUSTFLAGS="-D warnings"`):**
  ```powershell
  cargo clippy --all-targets --locked -- -A clippy::collapsible_if -A clippy::too_many_arguments -A clippy::vec_box -A clippy::manual_range_contains -A clippy::type_complexity -A clippy::needless_range_loop -A clippy::field_reassign_with_default -A clippy::manual_unwrap_or_default -D warnings
  ```
- **Pure unit tests (`46 passed, 3 ignored`):**
  ```powershell
  cargo test --locked
  ```
- **Hardware / GPU / Explorer integration tests (`3 passed` locally):**
  ```powershell
  cargo test --locked -- --ignored
  ```
- **Release packaging (when `fastmeter.exe` may already be running):**
  ```powershell
  .\scripts\release.ps1 -Notes "Your notes"
  ```

---

## 6. Known Limitations & High-Value Next Improvements

1. **Authenticode Code Signing:**  
   Releases are currently unsigned (users click Windows SmartScreen *More info → Run anyway*). Keep `update.json` SHA-256 verification mandatory and do not gate self-updates on `WinVerifyTrust` unless an Authenticode signing pipeline is configured.
2. **Licensing Integration:**  
   A separate experimental licensing crate exists outside this repo; do not couple network telemetry or paid gates here unless explicitly planned by the Lead.
