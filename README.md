# Inex Link

<div align="center">
  <img src="assets/logo-512-clean.png" width="96" height="96" alt="Inex Link Logo" />
  <p>Windows desktop assistant and Android phone companion built with Rust, Win32 Direct2D/DirectComposition, and Kotlin.</p>
</div>

---

## Overview

Inex Link combines a local PC dashboard, an anodized metal edge toolbar, Smart Search, Phone Link command automation, Circle to Search, and ADB screen mirroring inside a native Direct2D desktop app (no WebView2 runtime required) with opaque anodized metal `Dark`, `Light`, and `System` themes.

## Preview

<div align="center">
  <img src="assets/screenshots/nexus-showcase.gif" width="840" alt="Inex Link v2.2.0 animated showcase" />
</div>

<details>
  <summary>Static overview collage</summary>
  <br />
  <div align="center">
    <img src="assets/screenshots/nexus-overview.png" width="840" alt="Inex Link v2.2.0 overview collage" />
  </div>
</details>

## Features

- **Home Dashboard**:
  - **System Memory & Disk Cleanup**: 50/50 split top card with live `RAM` + `CPU` rings and one-click `Boost` (working-set trim and temp cleanup) alongside a `Junk` ring and `Clean` button (browser, Discord, Explorer thumbnails, `CrashDumps`, `D3DSCache`, and `%TEMP%` — never touches cookies or logins).
  - **Shortcuts (up to 9)**: uniform 4-column grid with true-color Fluent icons (`Circle to Search`, `Bing Translate`, `Calculator`, `Screenshots`, `Notepad`, `Snipping Tool`, `Recorder`, `Calendar`, `Task Manager`).
  - **Quick Links (up to 3)**: left-aligned `+ Add link` and independent browser selector (`home.browser`); empty list auto-hides from the toolbar.
  - **Apps & Folders**: left-aligned `+ Add app` and `−` / `+` **`Rail max` stepper (`4–12`, default `8`)** controlling how many apps appear at once in the `Apps` Slim Rail flyout; supports Start Menu apps, Microsoft Store/UWP/MSIX apps (`shell:AppsFolder\...`), `.exe`/`.lnk` paths, and folders with non-blocking Windows Shell icons and scrollbar-free mouse-wheel scrolling (scripts such as `.bat`, `.cmd`, and `.ps1` are blocked).
- **Edge Toolbar & Smart Search**:
  - Opaque anodized metal edge-docking toolbar (`54px` vertical on Left/Right, `50px` horizontal on Top) with `18px` rounded open corners, live RAM ring, 2-line upload/download network speed, true-color icons, and optional `Auto-hide` rounded edge strip.
  - **`Apps` Slim Rail Flyout**: `54px` secondary rail with `16px` rounded corners and real Shell icons. Short lists (`<= 4`) open beside the `Apps` button; larger lists (`>= 5`) center vertically/horizontally on the toolbar. Auto-dismisses on outside left/right/middle click or `Esc`.
  - **Smart Search Flyout**: single-layer anodized metal popup for local apps, folders, files, safe math, and browser search with native OS icons and an independent browser picker.
- **PC Automation (via Phone Link)**:
  - Multi-command chaining (`"open Chrome and Spotify"`) with verb inheritance (`open`, `close`, `minimize`, `maximize`, `focus`).
  - Media controls for Spotify and YouTube via Windows SMTC, offline Chromium/Firefox browser profile launching, browser-first `search ...` routing, tab shortcuts, foreground-aware scrolling, volume/brightness, screenshots, and timed power actions.
  - Built-in desktop microphone wake-word / Google Chromium v2 speech-to-text has been removed. All PC commands sent from the Android Phone Link companion continue to work directly over local Wi-Fi.
- **Circle to Search (Native Direct2D Overlay)**:
  - Active-monitor freeze overlay with freehand lasso selection, draggable tool rail, offline Windows OCR, in-place or web Google Translate, Google Lens visual search, and WASAPI loopback music recognition.
  - **Known OCR Limitation:** Offline recognition relies on the built-in Windows OCR engine (`Windows.Media.Ocr`), which works best on light/white backgrounds. Text on dark or black backgrounds may be missed or misread due to this built-in Windows OCR limitation; dark-surface fallback passes improve some cases but do not fully resolve it.
- **Phone Link (`Inex Link` Android App)**:
  - Local Wi-Fi QR pairing (`inexlink://pair?...`) with pixel-snapped crisp QR codes, instant unpair sync, and synced phone wallpaper preview.
  - Wireless UDP trackpad, keyboard relay, background clipboard sync (text, links, images), PC-to-phone audio, and remote power controls.
  - Built-in Android GitHub Releases updater with HTTPS allowlist, redirect validation, SHA-256 verification, and `FileProvider` install prompt.
  - **Opt-In Remote Terminal (Disabled by Default):** Requires explicitly acknowledging the security policy dialog on PC. Grants the paired phone Windows PowerShell access over local Wi-Fi. Provided as-is with no warranty; all commands and consequences are solely the user's responsibility.
- **Screen Mirror**:
  - Wired USB, wireless QR pairing (`_adb-tls-pairing._tcp` matching with `3.2s` mDNS auto-connect wait and duplicate wireless endpoint collapse), **6-digit Wi-Fi pairing code (`adb pair`)**, and persistent `:5555` Wi-Fi ADB streaming decoded with Windows Media Foundation + Direct3D 11 native window and WASAPI audio (`cpal`).
  - Single-window Start/Stop lifecycle (`MIRROR_STARTING` guard + `external_stop` suppression) so restarting or clicking Start never spawns duplicate mirror windows.
- **Inex Island Bridge & Updates**:
  - Named pipe bridge (`\\.\pipe\InexIslandNexus`) for timer HUD and Phone Link status when Inex Island is installed.
  - Login autostart via Windows Registry (`Run` + `StartupApproved\Run`) and GitHub Releases update check (`inrwxyz/inex-link`).

## Project Structure

```text
inex-link/
├── mirror-engine/       # Rust ADB client, wireless pairing, and mirror stream engine
├── src/
│   ├── icons/           # App icons and embedded 48x48 true-color UI PNG icons (ui/)
│   └── src/
│       ├── ui/          # Win32 frameless window, tray icon, 7-tab Direct2D UI (render/, window/) & themes
│       ├── modules/     # Circle to Search, Edge Toolbar, Apps Slim Rail, Smart Search, Screen Mirror & app_icons.rs
│       ├── executor/    # Command parser, chaining, timers, media & window actions
│       ├── text_util.rs # Shared text normalization, fuzzy scoring, phrase scanning & URL encoding
│       ├── trackpad/    # UDP trackpad listener and input injection
│       ├── pill/        # Floating Win32 status pill (music recognition feedback)
│       ├── companion.rs # Pairing, auth, wallpaper cache & HTTP router
│       ├── events.rs    # Native UI event bus
│       ├── runtime.rs   # Shared Tokio runtime
│       └── updater.rs   # GitHub Releases version check
├── scripts/nexus.nsi    # NSIS Modern UI 2 installer script (outputs InexLink-<ver>-Setup.exe)
└── NexusCompanion/      # Kotlin + Jetpack Compose Android companion app (com.inex.inexlink)
```

## Build

### Windows (Rust + NSIS)
```powershell
cargo build --release --manifest-path src/Cargo.toml
makensis scripts/nexus.nsi
```

### Tests & Lint
```powershell
cargo test --manifest-path mirror-engine/Cargo.toml
cargo test --manifest-path src/Cargo.toml
cargo clippy --manifest-path mirror-engine/Cargo.toml --all-targets -- -D warnings
cargo clippy --manifest-path src/Cargo.toml --all-targets -- -D warnings
```

### Android Companion
```powershell
cd NexusCompanion
./gradlew assembleRelease
```

## Recent Changes

- **Removed PC Voice System & Speech-to-Text v2:** Completely removed the `Voice` tab, microphone listener, `Hey Nexus` / `Jarvis` / `Hey Nova` wake-word detection, Google Chromium Speech Recognition v2 client, and dead voice-only helpers (`voice.rs`, `engine.rs`, `wake_word.rs`, `TIMER_VOICE_RESET`, mic tray toggle, and Voice frames from the showcase GIF).
- **Phone Link Commands Preserved:** Extracted shared normalization/fuzzy-matching helpers into `text_util.rs` and kept `executor/*` plus `/api/companion/command` and `/api/companion/voice` intact so all Phone Link commands continue to work unchanged.

## Changes in v2.2.0

- Rebranded **Nexus → Inex Link** across PC (`inex-link`, `%LOCALAPPDATA%\InexLink`, `inexlink://pair`), Android (`com.inex.inexlink`), installer (`InexLink-2.2.0-Setup.exe`), updater (`inrwxyz/inex-link`), and Titanium Link Capsules icon set. *(Named pipe `\\.\pipe\InexIslandNexus` remains compatible.)*
- Switched `Dark` and `Light` themes to opaque anodized metal shells with separated clean cards, removed the nested Smart Search inner box (single clean shell), and modularized `ui/render/`, `ui/window/`, and `modules/cs/trigger_pill_*.rs`.
- Added the `Home` dashboard (`RAM`/`CPU` rings + `Boost`, `Junk` ring + `Disk Cleanup`, 4-column `Shortcuts`, `Quick Links` with independent browser selection after `+ Add link`, and scrollable `Apps & Folders` with Start Menu + Store/UWP support, async non-blocking Shell icons, and a `4–12` `Apps` Slim Rail stepper).
- Updated the Edge Toolbar with 16 embedded true-color PNG icons, `18px` rounded open corners, rounded `Auto-hide` pill strip, compact `Auto-hide` micro-switch, and the `54px` `Apps` Slim Rail flyout (`16px` corners, centered on the toolbar for 5+ apps, auto-dismiss on outside left/right/middle click or `Esc`).
- Fixed Screen Mirror single-window Start/Stop lifecycle, collapsed duplicate wireless ADB entries, enlarged pairing QR codes to crisp pixel-snapped `222x222 px` modules (`6x6 px`, `24px` quiet zone), added 6-digit Wi-Fi pairing code UI (`adb pair`), and added the Android `AppUpdater` with SHA-256 verification.

## Changes in v2.1.1

- Migrated the desktop UI renderer from `ID2D1HwndRenderTarget` to D3D11 + DXGI composition swap chain + DirectComposition (`ID2D1DeviceContext`) with WARP fallback.
- Enabled acrylic backdrop blur (`SetWindowCompositionAttribute`) with sharp 90-degree corners (`DWMWCP_DONOTROUND`) and monochrome frosted `Dark` and `Light` themes.
- Increased window size to `940x760` default (`900x720` minimum), set top bar height to `36px`, replaced top bar icons with vector strokes and hover tooltips, moved `Commands` between `System` and `About`, removed redundant row subtitles, and simplified the bottom status bar.
- Added unit tests for theme palettes and tab order in `src/src/ui/theme.rs` and `src/src/ui/state.rs`.

## Changes in v2.1.0

- Replaced Tauri v2 and WebView2 with a native Win32 + Direct2D/DirectWrite desktop UI across 7 tabs (`Voice`, `Commands`, `Circle to Search`, `Phone Link`, `Screen Mirror`, `System`, `About`) with `Dark`, `Light`, and `System` theme modes.
- Ported the Circle to Search fullscreen overlay to Direct2D (`overlay_ui.rs`), fixing `rgb()`/`rgba()` background color parsing for in-place translation.
- Added synced phone wallpaper preview inside Phone Link, live `cpal` mic input meter in Voice, and native Screen Mirror/QR controls.
- Removed obsolete frontend assets (`ui/`, `styles-parts/`, `package.json`, Vite/Vitest configs, `tauri.conf.json`) and switched packaging to NSIS Modern UI 2 (`scripts/nexus.nsi`).
- Replaced `tauri-plugin-updater` and `tauri-plugin-single-instance` with a Win32 single-instance mutex, `Shell_NotifyIconW` tray menu, and a GitHub Releases update check (`updater.rs`).

## License

[GPL-3.0](LICENSE)
