# Inex Link

<div align="center">
  <img src="assets/logo-512-clean.png" width="96" height="96" alt="Inex Link Logo" />
  <p>Windows desktop assistant and Android phone companion built with Rust, Win32 Direct2D/DirectComposition, and Kotlin.</p>
</div>

---

## Overview

Inex Link combines a local PC dashboard, an anodized metal edge toolbar, Smart Search, Phone Link command automation, Circle to Search, and ADB screen mirroring inside a native Direct2D desktop app (no WebView2 runtime required) with opaque anodized metal `Dark`, `Light`, and `System` themes.

## Features

- **Home Dashboard**:
  - **System Memory & Disk Cleanup**: Split top cards with `RAM` + `CPU` rings and one-click `Boost` (working-set trim and temp cleanup) alongside a `Junk` ring and `Clean` button (browser, Discord, Explorer thumbnails, `CrashDumps`, `D3DSCache`, and `%TEMP%` — never touches cookies or logins).
  - **Edge Toolbar**: Dedicated card with uniform `Auto-hide` and `Enabled` switches.
  - **Toolbar Items**: Unified switcher across **`Shortcuts`** (up to 9 built-in tools), **`Quick Links`** (up to 3 links with an independent browser picker), and **`Apps & Folders`** (Start Menu + Microsoft Store/UWP/MSIX apps and folders with async Windows Shell icons and a `4–12` `Apps` Slim Rail stepper).
- **Edge Toolbar & Smart Search**:
  - Opaque anodized metal edge-docking toolbar (`54px` vertical on Left/Right, `50px` horizontal on Top) with `18px` rounded open corners, live RAM ring, upload/download network speed, true-color icons, and `Auto-hide` pill mode.
  - **`Apps` Slim Rail Flyout**: `54px` secondary rail with `16px` rounded corners and real Shell icons; dismisses on outside click or `Esc`.
  - **Smart Search Flyout**: Local apps, folders, files, safe math, and browser search with native OS icons and an independent browser picker.
- **PC Automation (via Phone Link)**:
  - Multi-command chaining (`"open Chrome and Spotify"`) with verb inheritance (`open`, `close`, `minimize`, `maximize`, `focus`).
  - Media controls for Spotify and YouTube via Windows SMTC, offline Chromium/Firefox browser profile launching, browser-first `search ...` routing, tab shortcuts, foreground-aware scrolling, volume/brightness, screenshots, and timed power actions.
  - Desktop microphone listening, wake-word detection, and Google Chromium v2 speech-to-text have been removed. Commands sent from the Android Phone Link companion continue to work directly over local Wi-Fi.
- **Circle to Search (Native Direct2D Overlay)**:
  - Settings focused on `Enable Circle to Search`, `Global Hotkey`, and `Search Browser`.
  - Active-monitor freeze overlay with freehand lasso selection, draggable tool rail, offline Windows OCR, a 12-language dropdown popup, in-place or web Google Translate (`G-Translate ↗`), Google Lens visual search, and WASAPI loopback music recognition.
  - **Known OCR Limitation:** Offline recognition relies on the built-in Windows OCR engine (`Windows.Media.Ocr`), which works best on light backgrounds and supports only installed Windows OCR language packs (Bengali OCR is not provided by `Windows.Media.Ocr`). Use `G-Translate ↗` inside the overlay for Bengali or complex dark-background image translation.
- **Phone Link (`Inex Link` Android App)**:
  - Local Wi-Fi QR pairing (`inexlink://pair?...`) with pixel-snapped crisp QR codes, instant unpair sync, and synced phone wallpaper preview.
  - Wireless UDP trackpad, keyboard relay, background clipboard sync (text, links, images), PC-to-phone audio, and remote power controls.
  - Built-in Android GitHub Releases updater with HTTPS allowlist, redirect validation, SHA-256 verification, and `FileProvider` install prompt.
  - **Opt-In Remote Terminal (Disabled by Default):** Requires explicitly acknowledging the security policy dialog on PC. Grants the paired phone Windows PowerShell access over local Wi-Fi. Provided as-is with no warranty; all commands and consequences are solely the user's responsibility.
- **Screen Mirror**:
  - Wired USB, wireless QR pairing (`_adb-tls-pairing._tcp`), 6-digit Wi-Fi pairing code (`adb pair`), and persistent `:5555` Wi-Fi ADB streaming decoded with Windows Media Foundation + Direct3D 11 native window and WASAPI audio (`cpal`).
  - Uniformly aligned `Video & Audio` controls (`Resolution`, `Bitrate`, `Frame rate` with **`Default` native refresh rate / `60` / `120`**, `Audio buffer`, `Audio codec`) and grouped `Options` switches.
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

## Changes in v2.3.0

- Removed the desktop Voice section, microphone wake-word engine, Google Chromium v2 speech-to-text endpoint, and voice-only dead code (`voice.rs`, `engine.rs`, `wake_word.rs`, `TIMER_VOICE_RESET`, mic tray toggle). Extracted shared helpers into `text_util.rs` and kept `executor/*`, `/api/companion/command`, and `/api/companion/voice` intact so all Phone Link commands continue to work unchanged.
- Redesigned `Home` with a dedicated `Edge Toolbar` card (uniform `Auto-hide` and `Enabled` switches) and a unified `Toolbar Items` switcher (`Shortcuts` | `Quick Links` | `Apps & Folders`).
- Simplified `Circle to Search` settings to `Enable`, `Global Hotkey`, and `Search Browser`, and restored a 12-language dropdown popup in the overlay.
- Reorganized `Screen Mirror` into `Video & Audio` (uniform `234px` controls) and `Options`, added **`Default`** native phone refresh rate (`max_fps = 0`) alongside `60` and `120`, equalized `Show QR` / `Pair code` / `IP & port` buttons, and removed the duplicate `Cancel` button inside the QR panel.
- Moved `Appearance` (`Theme`) to the top of `System`, shortened `About` labels, removed overlapping top-bar hover tooltips, fixed disabled button alpha in Light mode, and fixed the `Edge Toolbar` hover timer cancellation bug so auto-hide collapses reliably when the pointer leaves.
- Removed old screenshot and GIF files from `assets/screenshots/`.

## Changes in v2.2.0

- Rebranded **Nexus → Inex Link** across PC (`inex-link`, `%LOCALAPPDATA%\InexLink`, `inexlink://pair`), Android (`com.inex.inexlink`), updater (`inrwxyz/inex-link`), and Titanium Link Capsules icon set.
- Switched `Dark` and `Light` themes to opaque anodized metal shells and modularized `ui/render/`, `ui/window/`, and `modules/cs/trigger_pill_*.rs`.
- Added the `Home` dashboard, Edge Toolbar with 16 embedded true-color PNG icons, `Apps` Slim Rail flyout, 6-digit Wi-Fi pairing code UI, and Android `AppUpdater` with SHA-256 verification.

## Changes in v2.1.1

- Migrated desktop UI rendering to D3D11 + DXGI composition swap chain + DirectComposition (`ID2D1DeviceContext`) with WARP fallback.
- Added unit tests for theme palettes and tab order.

## Changes in v2.1.0

- Replaced Tauri v2 and WebView2 with a native Win32 + Direct2D/DirectWrite desktop UI.
- Switched packaging to NSIS Modern UI 2 (`scripts/nexus.nsi`).

## License

[GPL-3.0](LICENSE)
