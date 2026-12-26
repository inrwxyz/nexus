# Security Policy & Architecture Controls

## Supported Versions
Only the latest release branch (`v2.x`) receives security updates and fixes.

## Key Security Controls

### 1. Phone Link & Remote Terminal (`src/src/companion.rs`, `remote_terminal.rs`)
- **Bearer Auth:** HTTP (`0.0.0.0:41780`) companion endpoints require a per-pair cryptographic token (`companion.auth_token`). Unpairing (`revoke`) clears the token, notifies the phone over UDP (`{"type":"unauthorized"}`), and rotates the pairing key.
- **Origin Allowlist (`src/src/server.rs`):** Browser `Origin` headers are checked against localhost/Tauri origins (`http://127.0.0.1:41780`, `http://localhost:41780`, `tauri://`, `https://tauri.localhost`).
- **Opt-In Remote Terminal:** Disabled by default (`companion.remote_terminal = false`). Enabling requires accepting an explicit desktop confirmation dialog, and command execution enforces `CMD_TIMEOUT` (15s) and output truncation (`MAX_OUTPUT_BYTES = 16 KiB`).

### 2. Audio & Microphone Privacy
- The desktop microphone listener, wake-word engine, and Google Chromium Speech Recognition v2 endpoint have been removed from the PC app.
- Phone Link commands are executed locally over the authenticated LAN companion endpoint (`/api/companion/command` and `/api/companion/voice`) without sending desktop microphone audio externally.

## Reporting a Vulnerability
Please report security issues privately through GitHub Security Advisories rather than opening public issues with exploit payloads.
