# Nexus

<div align="center">
  <img src="assets/logo-512-clean.png" width="96" height="96" alt="Nexus Logo" />
  <p>Lightweight Windows desktop assistant and phone companion built with Rust, Tauri v2, and Kotlin.</p>
</div>

---

## Overview

Nexus is a lightweight Windows desktop companion offering ambient voice automation, Circle to Search, screen mirroring, phone clipboard sync, and a wireless trackpad with a modular 4-pillar setup (`Voice`, `Circle to Search`, `Phone Link`, `Screen Mirror`).

## Features

- **Voice Automation**:
  - Speech-to-text via Google's **unofficial Chromium Speech Recognition v2** endpoint + offline wake-word detection (`Hey Nexus` [default], `Jarvis`, `Hey Nova`).
  - Voice-band speech gate (`300–3400 Hz`) and Core Audio screen-speaker bleed suppression so desk noise and screen audio do not trigger false detections.
  - Multi-command chaining (`"Hey Nexus, open Claude and Spotify and Antigravity"`, `"open Discord and next"`) with continuous capture while speaking and verb inheritance across targets.
  - Media controls for Spotify (including Top Result green Play button UIA trigger) and YouTube via Windows SMTC (play, pause, next, previous).
  - Offline Chromium/Firefox browser profile switching, browser-first `search ...` routing, positional/count tab commands, foreground-aware scrolling, system volume, per-app mixer, screen brightness, screenshot capture, window controls, and app launching.
  - Timed power actions (`Shutdown in 10 minutes`, `Restart in 5 minutes`, `Cancel Shutdown`; default 5s grace timer).
  - **Speech Recognition & Privacy Notice:** Speech-to-text uses Google's **unofficial/experimental Chromium v2 speech endpoint** (with **no official guarantee or SLA**). When the Voice module is enabled, audio after speech-gate checks is sent for transcription. If you prefer not to transmit voice audio externally, leave Voice disabled or mute the microphone at any time.
- **Phone Link (Nexus Companion)**:
  - 120Hz UDP trackpad (starts **Off** by default on launch; lock/unlock mode included) and PC-to-phone audio streaming.
  - Background Phone Clipboard Sync (text, links, and screenshots).
  - Remote power controls (Wake-on-LAN, Sleep, Lock, Restart, and confirmation-gated Shut Down) + on-demand QR pairing with instant unpair sync.
- **Opt-In Remote Terminal (Security Policy)**:
  - **Disabled by default.** Enabling **Remote Terminal Access** on PC requires reading and explicitly checking the security policy dialog.
  - Grants the paired phone Windows PowerShell execution in the Command tab (only shown when enabled on PC; pressing Back or Exit closes the session).
  - **User Responsibility Policy:** This tool is provided strictly as-is with **no warranty or guarantee**. Enabling or running commands via Remote Terminal can modify or delete files or system state; all usage and consequences are solely the user's responsibility.
- **Circle to Search**:
  - Offline screen region OCR via Windows OCR (for installed Windows OCR languages), in-place or web Google Translate, Visual Lens search, and WASAPI music recognition.
- **Inex Island Integration & Screen Mirror**:
  - Named pipe IPC (`\\.\pipe\InexIslandNexus`) for status & timers, plus native **Nexus Screen Mirror** (wired USB, QR pairing, and persistent `:5555` wireless ADB streaming decoded via Windows Media Foundation + Direct3D 11 native window with `cpal` WASAPI audio and live screen-off/audio controls).

## Project Structure

```
nexus/
├── mirror-engine/           # Native Rust ADB client, wireless manager & device mirror stream
├── src-tauri/src/           # Rust backend & Tauri v2 modules
│   ├── executor/            # Command parser, timers, window & media actions
│   ├── browser.rs           # Offline Chromium/Firefox profile discovery, launch & tab shortcuts
│   ├── trackpad/            # UDP trackpad & mouse/keyboard injection
│   ├── pill/                # Ambient floating status pill & Win32 renderer
│   ├── modules/             # Circle to Search (cs/) & native D3D11/MF Screen Mirror (mirror*)
│   ├── clipboard_sync.rs    # Phone-to-PC text/link/image clipboard sync
│   ├── remote_terminal.rs   # Opt-in gated PowerShell companion endpoint
│   └── companion.rs         # Pairing, auth, audio & companion HTTP router
├── NexusCompanion/app/      # Kotlin + Compose Android companion app
├── styles-parts/            # Base theme & layout CSS modules
└── ui/                      # Vite 8 + Strict TypeScript desktop settings & overlay UI (ui/js/)
```

## Highlights (v2.0.8)

- **Streamlined Voice Command & Multi-Command Chains:** Replaced legacy wake words with `Hey Nexus` (default), `Jarvis`, and `Hey Nova`; added voice-band filtering + screen-speaker bleed gating, and continuous multi-command execution with verb inheritance.
- **Removed Nexus Share:** Removed PC <-> Phone file-transfer components cleanly across the desktop and Android companion apps.
- **Offline Browser Profile Switching & Focused Automation:** Added Chromium (`Local State`) / Firefox (`profiles.ini`) profile discovery with startup-picker bypass, browser-first default `search ...` routing, positional/count tab shortcuts, foreground-aware scrolling, `%20` URI query encoding, and Spotify Top Result Play UIA targeting.
- **Refreshed Nexus Branding & Companion Icons:** Applied the updated monochrome Nexus logo across desktop UI, window/tray/installer icons, and Android `NexusCompanion` Material You UI.

## Build

### PC (Windows)
```bash
npm run build
```

### Android Companion
```bash
cd NexusCompanion
./gradlew assembleRelease
```

## License

[GPL-3.0](LICENSE)
