# Security Policy & Architecture Controls

## Supported Versions
Only the latest release branch (`v2.x`) receives security updates and fixes.

## Key Security Controls

### 1. Phone Link & Remote Terminal (`src-tauri/src/companion.rs`, `remote_terminal.rs`)
- **Bearer Auth:** HTTP (`0.0.0.0:41780`) companion endpoints require a per-pair cryptographic token (`companion.auth_token`). Unpairing (`revoke`) clears the token, notifies the phone over UDP (`{"type":"unauthorized"}`), and rotates the pairing key.
- **Origin Allowlist (`src-tauri/src/server.rs`):** Browser `Origin` headers are checked against localhost/Tauri origins (`http://127.0.0.1:41780`, `http://localhost:41780`, `tauri://`, `https://tauri.localhost`).
- **Opt-In Remote Terminal:** Disabled by default (`companion.remote_terminal = false`). Enabling requires accepting an explicit desktop confirmation dialog, and command execution enforces `CMD_TIMEOUT` (15s) and output truncation (`MAX_OUTPUT_BYTES = 16 KiB`).

### 2. Voice Privacy
- Wake-word detection (`src-tauri/src/wake_word.rs`) runs locally offline.
- When `voice` is enabled, post-wake audio is sent to Google's unofficial Chromium Speech Recognition v2 endpoint. Disabling the `voice` module or muting prevents audio capture and upload.

## Reporting a Vulnerability
Please report security issues privately through GitHub Security Advisories rather than opening public issues with exploit payloads.
