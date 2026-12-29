# Changelog

All notable changes to **FastMeter** are documented in this file.

## [Unreleased] — Direct2D Renderer, FastMeter Studio, Custom Presets, Occlusion Suspend & Cached Posters

### Added & Improved — Renderer, Presets, Memory & Instant Startup
- **Direct2D + DirectWrite Renderer & Real Frosted Glass ([src/d2d.rs](src/d2d.rs), [src/renderer.rs](src/renderer.rs), [src/control_center.rs](src/control_center.rs), [src/grid.rs](src/grid.rs)):** Replaced GDI+ drawing across widgets, Control Center, and the alignment grid with Direct2D 1.0 (`ID2D1DCRenderTarget`) + DirectWrite 5 (`IDWriteInMemoryFontFileLoader` loading all 8 bundled SIL OFL `.ttf` fonts) + `IDWriteTextLayout1` optical letter-spacing/kerning + real 3-pass Gaussian-blurred `GlassBackdrop` refraction. Fixed Large Media cover art to an exact 1:1 square (`108×108`) with aspect-preserving `draw_bitmap_cover` (`256×256` decode in [src/media.rs](src/media.rs)), and synced Studio typography/accent/radius over `/api/font` ([src/studio.rs](src/studio.rs), [assets/studio.html](assets/studio.html)).
- **Custom User Presets & Quick Switching ([src/presets.rs](src/presets.rs), [src/studio.rs](src/studio.rs), [src/app.rs](src/app.rs), [assets/studio.html](assets/studio.html)):** Save, switch, and delete custom desktop setups (active wallpaper + exact widget `.ini` snapshots under `presets/<slug>/`) via a temporary **Save Preset** modal accessible from both **Wallpapers** and **Presets**, topbar Quick Switcher, Tray `My Presets` submenu, and global `Ctrl+Alt+N` hotkey.
- **Occlusion-Triggered Deep Suspend (~3.7–4.0 MB RAM & 0% CPU When Covered) ([src/desktop_host.rs](src/desktop_host.rs), [src/wallpaper.rs](src/wallpaper.rs), [src/app.rs](src/app.rs), [src/audio.rs](src/audio.rs), [src/media.rs](src/media.rs), [src/devices.rs](src/devices.rs), [src/win32.rs](src/win32.rs)):**
  - Upgraded occlusion detection to enumerate visible, non-minimized, non-cloaked (`DWMWA_CLOAKED`) top-level app windows above `Progman` with a zero-allocation `16×16` union grid (catching maximized apps, split-screen tiled windows `>= 80%`, and foreground popups over maximized windows while ignoring FastMeter windows and overlays like NVIDIA GeForce Overlay).
  - After 2 seconds of continuous occlusion (or immediately on covered cold boot), drops the 4K Media Foundation `VideoDecoder` + DXVA surface pool while keeping the last DirectComposition frame frozen on screen, flushes & trims the GPU driver (`ClearState` + `Flush` + `IDXGIDevice3::Trim()`), and trims the OS working set (`144 MB` → **`3.7–4.0 MB` Private WS**, **`0%` CPU**); on uncover, smoothly re-opens and seeks back (`seek_100ns`).
  - Keeps uncovered / `Topmost` / `Ctrl+Alt+W` Peeked widgets live while skipping repaints on covered desktop widgets and parking `AudioWatcher`, `MediaWatcher`, and `DeviceWatcher` with zero wakeups when all widgets are covered.
- **Instant Cached Wallpaper Poster Frames ([src/wallpaper.rs](src/wallpaper.rs), [src/win32.rs](src/win32.rs), [src/app.rs](src/app.rs)):** Immediately paints a cached JPEG poster (`wallpapers/.posters/<name>.jpg`, falling back to Windows Shell preview on first use) onto the DirectComposition swapchain before loading any 4K decoder or shader, then auto-upgrades the cache via one-shot native screen-res backbuffer capture (`capture_backbuffer_bgra`) for zero-flash boots and switches with 0 extra idle RAM.
- **Studio & Idle Memory Cleanup ([src/studio.rs](src/studio.rs), [src/d2d.rs](src/d2d.rs), [src/app.rs](src/app.rs)):** Switched Studio widget previews to lazy on-demand `0.72×` generation (32-item FIFO cap), added a 12 s idle auto-cleanup watchdog (`TIMER_STUDIO_IDLE_CHECK`), skipped `GlassBackdrop` when no translucent widgets are active, and trimmed Direct2D/OS working-set caches when idle.

### Added — 1-Click Desktop Styles ("Looks"), Widget Gallery, Bundled Fonts & Wallpaper Thumbnails
- **Stackable Modular Bento Grid (`S/M/L/XL`) + Global Display Scale ([src/styles.rs](src/styles.rs), [src/grid.rs](src/grid.rs), [src/studio.rs](src/studio.rs), [assets/studio.html](assets/studio.html)):** Standardized all 4 widget categories (`Clock`, `Media`, `System`, `Devices`) across all 7 styles (`28 × 4 = 112` layouts) onto an exact A4→A3→A2 stackable Bento grid (`12px` gutter): **Small `1×1` (`280×52`)**, **Medium `1×2` (`280×116` = 2×Small)**, **Large `1×4` (`280×244` = 2×Medium)**, and **XL `2×3` (`572×180` = 2 cols wide, Medium+Small tall)**. Added a single **Global Display Scale** selector (`85%`–`150%`) in Studio so all widgets scale proportionally together for any laptop/monitor, and freed preview caches automatically on Studio close.
- **FastMeter Studio (On-Demand Edge App Mode UI + Per-Element Multi-Color Inspector):** Added [src/studio.rs](src/studio.rs) and [assets/studio.html](assets/studio.html) — a zero-dependency, loopback-only (`127.0.0.1:0` + per-session token) modern Studio UI that opens on demand in chromeless Edge App Mode (0 MB browser RAM when closed, with native GDI+ fallback). Features **5 independent color slots per widget** (`Time/Title`, `Date & Year/Sub`, `Accent`, `Background`, `Border`) with an interactive **HSV Color Wheel**, **Brightness & Opacity sliders**, **native Chromium Eyedropper loupe**, **Corner Radius & Font pickers**, **direct click-to-select on desktop widgets** (dragging locked by default until `Move Widgets: On`), top-right **`+ Add` / `Delete`** on Wallpapers, and 1-click **Presets**.
- **Wallpapers Add & Delete + Soft Dot Grid ([src/control_center.rs](src/control_center.rs), [src/grid.rs](src/grid.rs), [src/app.rs](src/app.rs)):** Added top-right **`+ Add`** and **`Delete`** buttons to the Wallpapers header, replaced full-screen engineering grid lines with a soft dot-matrix alignment grid, added a `10px` drag deadzone, removed raw pixel numbers from the drag pill, and locked desktop widget dragging while Control Center is open.
- **1-Click Desktop Looks (`Looks & Fonts` tab in Control Center):** Added 7 full desktop transformations in [src/styles.rs](src/styles.rs), [src/control_center.rs](src/control_center.rs), and [src/app.rs](src/app.rs) — **Zen Minimal**, **Frosted Glass**, **Stealth Noir**, **Cozy Lo-Fi**, **Ambient Space**, **Cyberpunk HUD**, and **Clean Workspace** — each swapping in **bespoke widget skin variants** (editorial centered clock, micro media pill, tall vertical album-art cassette player, uniform iOS glass stack, live CPU graph HUD, left-edge workspace rail), 5 new matching `.hlsl` shaders (`ZenSand`, `SilkMesh`, `NoirGeo`, `CozyRain`, `StudioSlate`), and bundled SIL OFL fonts.
- **Auto Shader FPS Cap ([src/wallpaper.rs](src/wallpaper.rs)):** Capped default Auto shader rate to `~36 FPS` on AC (`24 FPS` on battery) instead of uncapped `165 Hz` VSync, cutting iGPU 3D load by ~4× on high-refresh laptop panels.
- **Streamlined Tray & Widget Context Menus:** Shortened the tray and widget context menus in [src/app.rs](src/app.rs) down to core quick actions (Control Center, Peek/Hide, Pause Wallpaper, Auto-Align, Lock Positions, Exit) since full settings now live in Control Center.
- **Bundled SIL OFL Fonts (Zero Install / Zero Admin):** Bundled **Plus Jakarta Sans**, **Outfit**, **Figtree**, and **JetBrains Mono** (Regular + Bold static `.ttf` files in [assets/fonts/](assets/fonts/)) loaded privately via GDI+ `GdipNewPrivateFontCollection` / `GdipPrivateAddMemoryFont` in [src/renderer.rs](src/renderer.rs), plus a 1-click font switcher across all widgets (`[Widget] FontFace=...` override in [src/skin.rs](src/skin.rs) & [src/ini.rs](src/ini.rs)).
- **Real Wallpaper Thumbnails:** Added background `ThumbCache` in [src/styles.rs](src/styles.rs) using Windows Shell `IShellItemImageFactory::GetImage` for real video/image frame previews and procedural previews for `.hlsl` shaders, rendered with rounded clipping inside Control Center's Wallpapers tab without blocking the UI thread (`WM_THUMB_READY`).
- **Native `+ Add Wallpaper...` File Picker:** Added `comdlg32::GetOpenFileNameW` picker so users can add `.mp4`/`.webm`/`.mkv`/`.mov`/`.hlsl` wallpapers directly inside Control Center without manually opening folders.

### Improved — GPU DXVA Video Performance, Responsiveness & Network Accuracy (`#2`, `#7`)
- **Zero-Copy GPU DXVA NV12 Decoding ([src/wallpaper.rs](src/wallpaper.rs), [src/win32.rs](src/win32.rs)):** Switched Media Foundation video decoding from CPU `RGB32` (`~11.9%` CPU / `~833 MB` commit on 4K MP4s) to hardware DXVA `NV12` via `IMFDXGIDeviceManager` + `CopySubresourceRegion` + `VIDEO_NV12_PS` BT.709 GPU shader (`~0.5%` CPU, `~544 MB` lower commit), with clean fallback when NV12 surface creation fails.
- **Zero-Hiccup Wallpaper & UI Responsiveness:** Replaced blocking sleeps on the wallpaper thread with `MsgWaitForMultipleObjectsEx` message pumping (`< 0.5 ms` HWND latency vs `33.7 ms`), limited DXGI queue latency (`IDXGIDevice1::SetMaximumFrameLatency(1)`, `BufferCount: 2`), fixed video PTS drift/pause recovery & `15 fps` battery throttling, and cached WLAN SSID lookups for `3 s` in [src/metrics.rs](src/metrics.rs).
- **Live Wallpaper Controls (Role 2):** Released `shared_cfg` lock before media reloads, kept media/PTS alive across pause/resume, and applied non-media settings (`PauseOnFullscreen`, `ThrottleOnBattery`, `PauseOnBattery`) live without reloading video.
- **Accurate Network Speeds (`#2`):** Integrated primary-interface deltas over `>= 0.85 s` windows and displayed speeds in `Mbps` / `Kbps`.

---

## [0.1.0-rc] — Review Remediation & Hardening (since `b108aeb`)

This update addresses the code review findings across memory safety, self-update security, UI responsiveness, multi-monitor DPI handling, audio/telemetry correctness, installer behavior, and CI automation.

### Fixed — Memory Safety & Window Lifecycle
- Eliminated raw `*mut WidgetInstance` / `WidgetLink` window-pointer aliasing in [src/app.rs](src/app.rs); widget windows now resolve indices by `HWND` (`widget_index_by_hwnd`) with disjoint field borrows on `AppState`.
- Deferred `Reload` button/menu actions via `WM_RELOAD_SKINS` so `reload_skins` cannot destroy an active widget window mid-message inside `widget_wnd_proc`.
- Unified drag completion (`finish_widget_drag`) across `WM_LBUTTONUP` and `WM_CAPTURECHANGED`, clearing active capture and drag overlays cleanly on reload.
- Added `SWP_FRAMECHANGED` after toggling `WS_EX_TRANSPARENT` click-through, `WM_NULL` posting after `TrackPopupMenu` for reliable menu dismissal, and `PositionMode` Z-order preservation when un-hiding or un-peeking widgets.
- Recorded failed `RegisterHotKey` registrations in `AppState` and surfaced conflicts in Control Center.

### Changed & Hardened — Updater, Installer & Desktop Host
- Enforced `https://`-only update feed and installer URLs (`WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP`) in [src/updater.rs](src/updater.rs), required valid 64-character hex `sha256` digests, added `WinHttpCrackUrl` buffer-growth retry and `Content-Length` bounds checks, streamed verified downloads to `%LOCALAPPDATA%\FastMeter\updates\` via `create_new` `.part` files, replaced ad-hoc manifest parsing/versioning with strict JSON top-level string parsing (`\uXXXX` & surrogates) and SemVer 2.0 comparison, and serialized concurrent checks/installs with an atomic in-flight guard.
- Added `spawn_silent_update_helper` (passing PID/paths strictly through environment variables) to wait for process exit before silent Inno Setup installation and relaunch, paired with `RegisterApplicationRestart` in [src/main.rs](src/main.rs).
- Removed tracked `assets/update.ini` with hardcoded upstream URL, added [assets/update.ini.example](assets/update.ini.example), and switched [scripts/release.ps1](scripts/release.ps1) and [.github/workflows/release.yml](.github/workflows/release.yml) to generate `update.ini` only in staging artifacts.
- Updated [installer/fastmeter.iss](installer/fastmeter.iss) (`RestartApplications=yes`, `AppMutex`, `onlyifdoesntexist` for optional `update.ini`, and targeted `{app}\fastmeter.exe` close on uninstall).
- Updated [.github/workflows/release.yml](.github/workflows/release.yml) to pass workflow inputs via environment variables, validate SemVer tags, and publish `SHA256SUMS.txt`.
- Replaced `SPI_SETDESKWALLPAPER(NULL)` inside `restore_desktop_wallpaper()` ([src/desktop_host.rs](src/desktop_host.rs)) with `RedrawWindow` on the desktop owner window, and added read-only `probe_desktop_host_readonly()` for `--probe-desktop`.

### Improved — Control Center, Caching, DPI/Multi-Monitor & Threading
- [src/control_center.rs](src/control_center.rs): Clipped scrollable content (`GdipSetClipRect`) and `HitBox` vertical bounds (`push_hit_box`) below sticky headers, added scrollbars, wrapped long update/error text, surfaced wallpaper errors and hotkey conflicts, and updated hover hit-testing on mouse-wheel scroll.
- [src/app.rs](src/app.rs) & [src/devices.rs](src/devices.rs): Cached startup task/registry checks instead of spawning `schtasks.exe` on Control Center hover, moved PnP/Bluetooth battery scanning off the UI thread onto background `DeviceWatcher`, stopped unused `media_watcher`/`device_watcher`/`audio_watcher` threads on skin reload, and ran `sampler.tick_shared` inside `refresh_all_widgets_now`.
- [src/audio.rs](src/audio.rs): Decoupled WASAPI loopback capture from GSMTC `is_playing` so any active system audio drives the equalizer bars, checked default audio endpoint switches periodically during playback, and joined the worker thread cleanly on `Drop`.
- [assets/fastmeter.manifest](assets/fastmeter.manifest), [build.rs](build.rs), [src/grid.rs](src/grid.rs), [src/app.rs](src/app.rs): Embedded a Per-Monitor V2 + `longPathAware` application manifest, added `WM_DPICHANGED` live rescaling for widget and Control Center windows, per-monitor placement/clamping, monitor-following drag overlays, per-monitor `auto_align_widgets`, and cursor-monitor Control Center centering.

### Fixed — Renderer, Telemetry, Video & Config/CLI
- [src/renderer.rs](src/renderer.rs): Switched `RenderCache` brush and font eviction from `clear()` to single-entry FIFO eviction so concurrent brush handles inside a draw call remain valid.
- [src/devices.rs](src/devices.rs): Guarded `BluetoothFindFirstDevice` against `INVALID_HANDLE_VALUE` (`-1`) and validated `DEVPROP_TYPE` tags in `CM_Get_DevNode_PropertyW` readers.
- [src/metrics.rs](src/metrics.rs): Fixed `wlan_interface_matches` (`&&` instead of `||`), tracked primary-interface byte deltas with QPC elapsed time, and reset baselines when active interfaces switch.
- [src/media.rs](src/media.rs) & [src/wallpaper.rs](src/wallpaper.rs): Replaced polling sleeps / busy `spin_loop` with `park_timeout` / `sleep` + thread join on drop, paired `RoInitialize`/`MFStartup` teardown checks, used aligned row stride on Media Foundation video frame uploads, and surfaced shader/video load errors to Control Center.
- [src/ini.rs](src/ini.rs) & [src/skin.rs](src/skin.rs): Added UTF-8/UTF-16 BOM decoding, atomic temp-file `.ini` writes, and single-source `include_str!` embedding from `assets/`.
- [src/main.rs](src/main.rs): Dynamically resolved `SetProcessDpiAwarenessContext`, validated CLI flag arguments strictly, treated `--wallpaper` and `--no-wallpaper` as non-mutating runtime overrides, and added a short tray-window lookup retry for single-instance handoff.

### Added — CI, Tests & Docs
- Added [.github/workflows/ci.yml](.github/workflows/ci.yml) running Clippy (`-D warnings` with Win32 FFI naming allowlist), pure unit tests, and release builds on `windows-latest`.
- Separated GPU/WASAPI/Explorer integration tests under `#[ignore]` and added regression tests for JSON escapes, SemVer 2.0, BOM `.ini` files, scrolled Control Center hit-boxes, WLAN matching, and secondary-monitor snapping/auto-align (`27 passed` pure unit tests, `3 passed` `-- --ignored` local integration tests).
- Updated [README.md](README.md) with accurate CLI override behavior, toolchain notes, `--bench` guidance, and removed the dead external video link.

---

## Earlier Milestones (`v0.1.0` History)

- `b108aeb` — Keep desktop widgets visible across `Win + D` Show Desktop via desktop shell owner attachment (`Progman` / `SHELLDLL_DefView` `WorkerW`).
- `aa57ebd` — Added widget snap-to-grid (`12px` / `20px` / `Off`), magnetic alignment guides (`Alt` bypass), and 1-click Auto-Align.
- `eda2ecf` — Added background update checks and GitHub Actions release workflow.
- `2b832df` — Linked walkthrough video notes in README.
- `6be048a` — Added on-demand Control Center (`Ctrl + Alt + O`), album cover-art palette extraction, minimalist `BASS | VOICE | OTHERS` WASAPI visualizer, WinHTTP self-updater, and release packaging script.
- `31ebb52` — Added per-user Inno Setup installer ([installer/fastmeter.iss](installer/fastmeter.iss)).
- `1959ca8` — Switched default wallpaper config to bundled HLSL shader wallpaper.
- `345285c` — Added default skins (`Clock`, `System`, `Devices`, `Media`) and built-in HLSL shaders (`Aurora`, `Nebula`, `Starfield`, `CyberGrid`).
- `ceea61e` — Initial FastMeter early test build.
