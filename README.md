# Nexus

<div align="center">
  <img src="assets/logo-512-clean.png" width="96" height="96" alt="Nexus Logo" />
  <p>Windows desktop assistant and Android phone companion built with Rust, Win32 Direct2D/DirectWrite, and Kotlin.</p>
</div>

---

## Overview

Nexus combines local Windows controls, voice automation, Circle to Search, Phone Link, and ADB screen mirroring inside a native Direct2D desktop app (no WebView2 runtime required) with `Dark`, `Light`, and `System` themes.

## Preview

<div align="center">
  <img src="assets/screenshots/nexus-showcase.gif" width="840" alt="Nexus v2.2.0 animated showcase" />
</div>

<details>
  <summary>Static overview collage</summary>
  <br />
  <div align="center">
    <img src="assets/screenshots/nexus-overview.png" width="840" alt="Nexus v2.2.0 overview collage" />
  </div>
</details>

## Features

- **Voice Automation**:
  - Wake-word triggers: `Hey Nexus` (default), `Jarvis`, and `Hey Nova`.
  - Voice-band speech filtering (`300–3400 Hz`) and Core Audio speaker-bleed checks to reduce accidental triggers.
  - Multi-command chaining (`"Hey Nexus, open Chrome and Spotify"`) with verb inheritance (`open`, `close`, `minimize`, `maximize`, `focus`).
  - Media controls for Spotify and YouTube via Windows SMTC, offline Chromium/Firefox browser profile launching, browser-first `search ...` routing, tab shortcuts, foreground-aware scrolling, volume/brightness, screenshots, and timed power actions.
  - **Speech Recognition & Privacy Notice:** Speech-to-text uses Google's **unofficial Chromium v2 speech endpoint** (with no official SLA or guarantee). When Voice Command is enabled, captured speech after gating checks is sent for transcription. Leave Voice disabled or mute the microphone at any time if you do not want audio sent externally.
- **Circle to Search (Native Direct2D Overlay)**:
  - Active-monitor freeze overlay with freehand lasso selection, draggable tool rail, offline Windows OCR, in-place or web Google Translate, Google Lens visual search, and WASAPI loopback music recognition.
  - **Known OCR Limitation:** Offline recognition relies on the built-in Windows OCR engine (`Windows.Media.Ocr`), which works best on light/white backgrounds. Text on dark or black backgrounds may be missed or misread due to this built-in Windows OCR limitation; dark-surface fallback passes improve some cases but do not fully resolve it.
- **Phone Link (`NexusCompanion` Android App)**:
  - Local Wi-Fi QR pairing with instant unpair sync and synced phone wallpaper preview.
  - Wireless UDP trackpad, keyboard relay, background clipboard sync (text, links, images), PC-to-phone audio, and remote power controls.
  - **Opt-In Remote Terminal (Disabled by Default):** Requires explicitly acknowledging the security policy dialog on PC. Grants the paired phone Windows PowerShell access over local Wi-Fi. Provided as-is with no warranty; all commands and consequences are solely the user's responsibility.
- **Screen Mirror**:
  - Wired USB, wireless QR pairing, and persistent `:5555` Wi-Fi ADB streaming decoded with Windows Media Foundation + Direct3D 11 native window and WASAPI audio (`cpal`).
- **Inex Island Bridge & Updates**:
  - Named pipe bridge (`\\.\pipe\InexIslandNexus`) for Voice and Phone Link status when Inex Island is installed.
  - Login autostart via Windows Registry (`Run` + `StartupApproved\Run`) and GitHub Releases update check.

## Project Structure

```text
nexus/
├── mirror-engine/       # Rust ADB client, wireless pairing, and mirror stream engine
├── src-tauri/src/       # Native Rust backend and Direct2D desktop app
│   ├── ui/              # Win32 frameless window, tray icon, 7-tab Direct2D UI & 3 themes
│   ├── modules/         # Circle to Search (cs/ + native overlay_ui.rs) & D3D11/MF Screen Mirror
│   ├── executor/        # Command parser, chaining, timers, media & window actions
│   ├── trackpad/        # UDP trackpad listener and input injection
│   ├── pill/            # Floating Win32 status pill
│   ├── companion.rs     # Pairing, auth, wallpaper cache & HTTP router
│   ├── events.rs        # Native UI event bus and live mic level meter state
│   ├── runtime.rs       # Shared Tokio runtime
│   └── updater.rs       # GitHub Releases version check
├── scripts/nexus.nsi    # NSIS Modern UI 2 installer script
└── NexusCompanion/      # Kotlin + Jetpack Compose Android companion app
```

## Build

### Windows (Rust + NSIS)
```powershell
cargo build --release --manifest-path src-tauri/Cargo.toml
makensis scripts/nexus.nsi
```

### Tests & Lint
```powershell
cargo test --manifest-path mirror-engine/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path mirror-engine/Cargo.toml --all-targets -- -D warnings
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
```

### Android Companion
```powershell
cd NexusCompanion
./gradlew assembleRelease
```

## Changes in v2.1.1

- Migrated the desktop UI renderer from `ID2D1HwndRenderTarget` to D3D11 + DXGI composition swap chain + DirectComposition (`ID2D1DeviceContext`) with WARP fallback.
- Enabled acrylic backdrop blur (`SetWindowCompositionAttribute`) with sharp 90-degree corners (`DWMWCP_DONOTROUND`) and monochrome frosted `Dark` and `Light` themes.
- Increased window size to `940x760` default (`900x720` minimum), set top bar height to `36px`, replaced top bar icons with vector strokes and hover tooltips, moved `Commands` between `System` and `About`, removed redundant row subtitles, and simplified the bottom status bar.
- Added unit tests for theme palettes and tab order in `src-tauri/src/ui/theme.rs` and `src-tauri/src/ui/state.rs`.

## Changes in v2.1.0

- Replaced Tauri v2 and WebView2 with a native Win32 + Direct2D/DirectWrite desktop UI across all 7 tabs (`Voice`, `Commands`, `Circle to Search`, `Phone Link`, `Screen Mirror`, `System`, `About`) with `Dark`, `Light`, and `System` theme modes.
- Ported the Circle to Search fullscreen overlay to Direct2D (`overlay_ui.rs`), fixing `rgb()`/`rgba()` background color parsing for in-place translation.
- Added synced phone wallpaper preview inside Phone Link, live `cpal` mic input meter in Voice, and native Screen Mirror/QR controls.
- Removed obsolete frontend assets (`ui/`, `styles-parts/`, `package.json`, Vite/Vitest configs, `tauri.conf.json`) and switched packaging to NSIS Modern UI 2 (`scripts/nexus.nsi`).
- Replaced `tauri-plugin-updater` and `tauri-plugin-single-instance` with a Win32 single-instance mutex, `Shell_NotifyIconW` tray menu, and a GitHub Releases update check (`updater.rs`).

## License

[GPL-3.0](LICENSE)
