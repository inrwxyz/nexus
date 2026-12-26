//! Screen Mirror module: phone screen mirroring over USB, QR pairing, or IP + port.
//! Engine = Pure-Rust `nexus-mirror-engine` + Win32 Direct3D 11 / Media Foundation renderer.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use nexus_mirror_engine::{
    AdbClient, DeviceInfo, MirrorEngine, ServerParams, WirelessConfig, WirelessManager,
};
use serde::Deserialize;

static MIRROR: Mutex<Option<Arc<super::mirror::MirrorHandle>>> = Mutex::new(None);
static MIRROR_META: Mutex<Option<ActiveMirrorMeta>> = Mutex::new(None);
static MIRROR_GEN: AtomicU64 = AtomicU64::new(0);
static MIRROR_STARTING: AtomicBool = AtomicBool::new(false);
static ADB: Mutex<Option<AdbClient>> = Mutex::new(None);
static SCRCPY_ENABLED: AtomicBool = AtomicBool::new(false);
static LAST_AUTO_SAVED: Mutex<Option<(String, u16)>> = Mutex::new(None);
static FORGOTTEN: AtomicBool = AtomicBool::new(false);
static QR_GEN: AtomicU64 = AtomicU64::new(0);
static QR_STATE: Mutex<(u64, String, String)> = Mutex::new((0, String::new(), String::new()));

#[derive(Clone, PartialEq, Eq)]
struct ActiveMirrorMeta {
    serial: Option<String>,
    max_size: u16,
    max_fps: u8,
    bitrate_mbps: u32,
    audio_enabled: bool,
    audio_buffer_ms: u16,
    audio_codec: String,
    audio_dup: bool,
    turn_screen_off: bool,
}

pub fn is_enabled() -> bool {
    SCRCPY_ENABLED.load(Ordering::SeqCst)
}

fn ensure_enabled() -> Result<(), String> {
    if is_enabled() {
        Ok(())
    } else {
        Err("Screen Mirror is turned off".into())
    }
}

/// Sync backend Scrcpy runtime state with `AuraSettings`.
/// When disabled, kills any active mirror, cancels QR pairing, and resets cached auto-save state
/// so no ADB discovery or background work runs until re-enabled.
pub fn sync_with_settings(settings: &crate::settings::AuraSettings) {
    let want = settings.module_should_run_now("scrcpy");
    SCRCPY_ENABLED.store(want, Ordering::SeqCst);
    if !want {
        sc_stop();
        sc_qr_cancel();
        if let Ok(mut last) = LAST_AUTO_SAVED.lock() {
            *last = None;
        }
    }
}

fn exe_dir() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.to_path_buf())).unwrap_or_else(|| PathBuf::from("."))
}

fn prefs_path() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let dir = PathBuf::from(local).join("InexLink");
        let _ = std::fs::create_dir_all(&dir);
        return dir.join("scrcpy-prefs.json");
    }
    PathBuf::from("scrcpy-prefs.json")
}

fn save_wireless_config(cfg: &WirelessConfig) {
    FORGOTTEN.store(false, Ordering::SeqCst);
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let _ = std::fs::write("wireless_device.json", &json);
        let _ = std::fs::write(exe_dir().join("wireless_device.json"), &json);
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let p = PathBuf::from(local).join("InexLink");
            let _ = std::fs::create_dir_all(&p);
            let _ = std::fs::write(p.join("wireless_device.json"), &json);
        }
    }
}

/// Cached AdbClient: finding adb (spawning `adb version`, scanning folders) happens once,
/// not on every refresh / connect. A failed lookup is not cached, so it is retried next time.
fn adb_client() -> Result<AdbClient, String> {
    let mut g = ADB.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(a) = g.as_ref() { return Ok(a.clone()); }
    let a = AdbClient::new().map_err(|e| e.to_string())?;
    *g = Some(a.clone());
    Ok(a)
}

/// Persist a wireless phone as the permanent device, but only for the fixed :5555 port and
/// only when it changed. Ephemeral Wireless-debugging ports (e.g. :35659) are session-only.
fn auto_save_permanent(devs: &[DeviceInfo]) {
    for d in devs {
        if !(d.is_wireless && d.state == "device") { continue; }
        let Some((ip, port)) = d.serial.split_once(':') else { continue };
        let Ok(p) = port.parse::<u16>() else { continue };
        if p != 5555 { continue; }
        let key = (ip.to_string(), p);
        {
            let mut last = LAST_AUTO_SAVED.lock().unwrap_or_else(|e| e.into_inner());
            if last.as_ref() == Some(&key) { continue; }
            *last = Some(key);
        }
        save_wireless_config(&WirelessConfig {
            ip: ip.to_string(),
            port: p,
            model: d.model.clone(),
            auto_reconnect: true,
            last_connected_at: format!("{:?}", std::time::SystemTime::now()),
        });
    }
}

pub async fn sc_devices() -> Result<Vec<DeviceInfo>, String> {
    if !is_enabled() {
        return Ok(Vec::new());
    }
    let adb = adb_client()?;
    let mut devs = adb.list_devices().await.unwrap_or_default();

    // Auto-reconnect: If no device is currently attached, check if there is a saved
    // wireless device and try connecting quickly.
    if devs.is_empty() {
        if let Ok(Some(saved)) = sc_saved().await {
            if saved.auto_reconnect && !saved.ip.is_empty() {
                if let Ok(res) = WirelessManager::new(adb.clone()).connect(&saved.ip, saved.port).await {
                    if res.contains("connected to") || res.contains("already connected") {
                        if let Ok(d2) = adb.list_devices().await {
                            devs = d2;
                        }
                    }
                }
            }
        }
    }

    auto_save_permanent(&devs);
    Ok(dedupe_devices(devs))
}

fn wireless_rank(serial: &str) -> u8 {
    if serial.ends_with(":5555") {
        0
    } else if serial.starts_with("adb-") || serial.contains("_adb-tls-connect") {
        1
    } else {
        2
    }
}

/// Collapse duplicate entries for the same wireless phone (e.g., mDNS `adb-..._adb-tls-connect._tcp`
/// alongside explicit `ip:ephemeral_port`), keeping USB devices distinct and preferring `:5555` > mDNS > ephemeral.
pub fn dedupe_devices(devs: Vec<DeviceInfo>) -> Vec<DeviceInfo> {
    let mut out: Vec<DeviceInfo> = Vec::with_capacity(devs.len());
    for d in devs {
        if !d.is_wireless || d.state != "device" || d.model.is_empty() || d.model == "Unknown" {
            out.push(d);
            continue;
        }
        if let Some(pos) = out.iter().position(|existing| {
            existing.is_wireless
                && existing.state == "device"
                && existing.model.eq_ignore_ascii_case(&d.model)
                && (existing.serial.starts_with("adb-") != d.serial.starts_with("adb-")
                    || existing.serial == d.serial)
        }) {
            if wireless_rank(&d.serial) < wireless_rank(&out[pos].serial) {
                out[pos] = d;
            }
        } else {
            out.push(d);
        }
    }
    out
}

pub fn sc_kill_adb() {
    // Intentionally a no-op: System ADB belongs to the host environment / user CLI.
    // Nexus never terminates adb.exe to avoid killing user terminal sessions or causing IPC lags.
}

pub async fn sc_connect(ip: String, port: u16) -> Result<String, String> {
    ensure_enabled()?;
    let r = WirelessManager::new(adb_client()?).connect(ip.trim(), port).await.map_err(|e| e.to_string())?;
    if r.contains("connected to") || r.contains("already connected") {
        let cfg = WirelessConfig {
            ip: ip.trim().to_string(),
            port,
            model: "Android Device".to_string(),
            auto_reconnect: true,
            last_connected_at: format!("{:?}", std::time::SystemTime::now()),
        };
        save_wireless_config(&cfg);
        Ok(format!("{}:{}", ip.trim(), port))
    } else {
        Err(r)
    }
}

fn forget_saved_wireless() {
    FORGOTTEN.store(true, Ordering::SeqCst);
    *LAST_AUTO_SAVED.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let mut paths = vec![exe_dir().join("wireless_device.json"), PathBuf::from("wireless_device.json")];
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        paths.push(PathBuf::from(local).join("InexLink").join("wireless_device.json"));
    }
    for p in paths { let _ = std::fs::remove_file(p); }
}

/// Removes a phone from Nexus: wireless -> `adb disconnect` + forget the saved IP so it
/// is not auto-reconnected. USB phones cannot be disconnected from software, so the UI just
/// hides them until they are re-plugged. Stops the mirror if it is running.
pub async fn sc_remove_device(serial: String) -> Result<(), String> {
    sc_stop();
    let is_wireless = serial.contains(':') || serial.contains("_adb-tls-connect");
    if is_wireless {
        let adb = adb_client()?;
        let _ = adb_out(&adb, &["disconnect", &serial]).await;
        forget_saved_wireless();
    }
    Ok(())
}

pub async fn sc_make_permanent(serial: String) -> Result<WirelessConfig, String> {
    ensure_enabled()?;
    let c = WirelessManager::new(adb_client()?).setup_permanent_wireless(&serial).await.map_err(|e| e.to_string())?;
    save_wireless_config(&c);
    Ok(c)
}

pub async fn sc_saved() -> Result<Option<WirelessConfig>, String> {
    if !is_enabled() {
        return Ok(None);
    }
    let mut candidate_paths = vec![
        exe_dir().join("wireless_device.json"),
        PathBuf::from("wireless_device.json"),
    ];
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        candidate_paths.push(PathBuf::from(local).join("InexLink").join("wireless_device.json"));
    }
    for p in candidate_paths {
        if p.exists() {
            if let Ok(t) = std::fs::read_to_string(&p) {
                if let Ok(c) = serde_json::from_str::<WirelessConfig>(&t) {
                    if !c.ip.is_empty() {
                        return Ok(Some(c));
                    }
                }
            }
        }
    }
    // Fallback: check if Phone Link (Companion) recorded the phone's IP
    if FORGOTTEN.load(Ordering::SeqCst) { return Ok(None); }
    if let Some(ip) = crate::companion::get_last_phone_ip() {
        return Ok(Some(WirelessConfig {
            ip,
            port: 5555,
            model: "Phone".into(),
            auto_reconnect: true,
            last_connected_at: "".into(),
        }));
    }
    Ok(None)
}

pub fn sc_load_prefs() -> serde_json::Value {
    std::fs::read_to_string(prefs_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(serde_json::Value::Null)
}

pub fn sc_save_prefs(prefs: serde_json::Value) {
    if let Ok(t) = serde_json::to_string_pretty(&prefs) { let _ = std::fs::write(prefs_path(), t); }
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartOpts {
    pub serial: Option<String>,
    pub max_size: u16,
    pub max_fps: u16,
    pub bitrate_mbps: u32,
    #[serde(default)]
    pub stay_awake: bool,
    pub turn_screen_off: bool,
    pub audio_enabled: Option<bool>,
    pub audio_buffer_ms: Option<u16>,
    pub audio_codec: Option<String>,
    pub audio_dup: Option<bool>,
}

fn sanitize_opts(opts: &StartOpts) -> (u16, u8, u32, u16, String, bool, bool) {
    let max_size = match opts.max_size {
        1280 => 1280,
        1920 => 1920,
        _ => 0,
    };
    let max_fps: u8 = if opts.max_fps >= 100 { 120 } else { 60 };
    let bitrate_mbps = match opts.bitrate_mbps {
        4 => 4,
        16 => 16,
        _ => 8,
    };
    let audio_buf = match opts.audio_buffer_ms.unwrap_or(120) {
        40 => 40,
        250 => 250,
        _ => 120,
    };
    // "auto" selects Opus -> AAC -> raw PCM via Windows Media Foundation.
    let audio_codec = match opts.audio_codec.as_deref() {
        Some("opus") => "opus",
        Some("aac") => "aac",
        Some("raw") | Some("flac") => "raw",
        _ => {
            if super::mirror_decoder::AudioMfDecoder::is_available(
                super::mirror_decoder::AudioCodecKind::Opus,
            ) {
                "opus"
            } else if super::mirror_decoder::AudioMfDecoder::is_available(
                super::mirror_decoder::AudioCodecKind::Aac,
            ) {
                "aac"
            } else {
                "raw"
            }
        }
    }
    .to_string();
    let audio_enabled = opts.audio_enabled.unwrap_or(true);
    let audio_dup = opts.audio_dup.unwrap_or(false);
    (max_size, max_fps, bitrate_mbps, audio_buf, audio_codec, audio_enabled, audio_dup)
}

fn take_and_stop_active_mirror() {
    if let Some(handle) = MIRROR.lock().unwrap_or_else(|e| e.into_inner()).take() {
        handle.stop();
    }
    if let Ok(mut m) = MIRROR_META.lock() {
        *m = None;
    }
}

fn is_current_mirror_gen(gen: u64) -> bool {
    MIRROR_GEN.load(Ordering::SeqCst) == gen
}

pub fn sc_starting() -> bool {
    MIRROR_STARTING.load(Ordering::SeqCst)
}

struct StartingGuard(u64);
impl Drop for StartingGuard {
    fn drop(&mut self) {
        if is_current_mirror_gen(self.0) {
            MIRROR_STARTING.store(false, Ordering::SeqCst);
        }
    }
}

pub async fn sc_start(opts: StartOpts) -> Result<String, String> {
    ensure_enabled()?;
    // Claim a unique launch generation and stop any existing window immediately so concurrent
    // Start/Restart/live-update calls can never open two mirror windows.
    let my_gen = MIRROR_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    MIRROR_STARTING.store(true, Ordering::SeqCst);
    let _starting_guard = StartingGuard(my_gen);
    take_and_stop_active_mirror();

    let mut target_serial = opts.serial.clone();
    if target_serial.as_deref().unwrap_or("").is_empty() {
        if let Ok(devs) = sc_devices().await {
            if !is_current_mirror_gen(my_gen) {
                return Ok("cancelled".into());
            }
            let mut connected: Vec<_> = devs.into_iter().filter(|d| d.state == "device").collect();
            // Prioritize USB first, then standard :5555 Wi-Fi, then TLS
            connected.sort_by(|a, b| {
                let a_usb = !a.is_wireless;
                let b_usb = !b.is_wireless;
                if a_usb != b_usb { return b_usb.cmp(&a_usb); }
                let a_5555 = a.serial.ends_with(":5555");
                let b_5555 = b.serial.ends_with(":5555");
                b_5555.cmp(&a_5555)
            });
            if let Some(d) = connected.first() {
                target_serial = Some(d.serial.clone());
            }
        }
    }

    if !is_current_mirror_gen(my_gen) {
        return Ok("cancelled".into());
    }

    let (max_size, max_fps, bitrate_mbps, audio_buf, audio_codec, audio_enabled, audio_dup) =
        sanitize_opts(&opts);

    let params = ServerParams {
        max_size,
        bit_rate: bitrate_mbps * 1_000_000,
        max_fps,
        audio: audio_enabled,
        audio_codec: audio_codec.clone(),
        audio_bit_rate: 192_000,
        audio_dup,
        control: true,
        stay_awake: opts.stay_awake,
        power_off_on_close: false,
    };

    let engine = MirrorEngine::new().map_err(|e| format!("Screen Mirror init failed: {e}"))?;
    let session = engine
        .start_mirroring(target_serial.as_deref().filter(|s| !s.is_empty()), Some(params))
        .await
        .map_err(|e| format!("Screen Mirror failed: {e}"))?;

    if !is_current_mirror_gen(my_gen) {
        let mut stale = session;
        crate::runtime::spawn(async move {
            stale.shutdown().await;
        });
        return Ok("cancelled".into());
    }

    let handle = super::mirror::launch_mirror(
        session,
        opts.turn_screen_off,
        audio_buf,
        u16::from(max_fps),
    )
    .await?;

    let prev = {
        let mut slot = MIRROR.lock().unwrap_or_else(|e| e.into_inner());
        if !is_current_mirror_gen(my_gen) {
            drop(slot);
            handle.stop();
            return Ok("cancelled".into());
        }
        slot.replace(handle)
    };
    if let Some(old) = prev {
        old.stop();
    }

    *MIRROR_META.lock().unwrap_or_else(|e| e.into_inner()) = Some(ActiveMirrorMeta {
        serial: target_serial,
        max_size,
        max_fps,
        bitrate_mbps,
        audio_enabled,
        audio_buffer_ms: audio_buf,
        audio_codec,
        audio_dup,
        turn_screen_off: opts.turn_screen_off,
    });
    Ok("started".into())
}

/// Apply mirror setting changes in real time while mirroring is active:
/// - `turn_screen_off`: toggles phone display power immediately (`SetDisplayPower`) without restarting.
/// - `audio_enabled`: instant 0ms mute/unmute when audio stream is open (restarts only if audio was initially disabled).
/// - `audio_dup` / stream codec / bitrate / res / fps: hot-restarts active mirror cleanly.
pub async fn sc_live_update(mut opts: StartOpts) -> Result<(), String> {
    if !sc_active() {
        return Ok(());
    }

    let handle = { MIRROR.lock().unwrap_or_else(|e| e.into_inner()).clone() };
    let prev = { MIRROR_META.lock().unwrap_or_else(|e| e.into_inner()).clone() };
    let (Some(handle), Some(prev)) = (handle, prev) else {
        return Ok(());
    };

    let (max_size, max_fps, bitrate_mbps, audio_buf, audio_codec, audio_enabled, audio_dup) =
        sanitize_opts(&opts);

    if opts.turn_screen_off != prev.turn_screen_off {
        handle.set_screen_power(!opts.turn_screen_off);
        if let Ok(mut meta_guard) = MIRROR_META.lock() {
            if let Some(m) = meta_guard.as_mut() {
                m.turn_screen_off = opts.turn_screen_off;
            }
        }
    }

    let needs_restart = max_size != prev.max_size
        || max_fps != prev.max_fps
        || bitrate_mbps != prev.bitrate_mbps
        || audio_buf != prev.audio_buffer_ms
        || audio_codec != prev.audio_codec
        || audio_dup != prev.audio_dup
        || (audio_enabled && !prev.audio_enabled);

    if needs_restart {
        if opts.serial.as_deref().unwrap_or("").is_empty() {
            opts.serial = prev.serial.clone();
        }
        sc_start(opts).await.map(|_| ())
    } else {
        if audio_enabled != prev.audio_enabled {
            handle.set_audio_muted(!audio_enabled);
            if let Ok(mut meta_guard) = MIRROR_META.lock() {
                if let Some(m) = meta_guard.as_mut() {
                    m.audio_enabled = audio_enabled;
                }
            }
        }
        Ok(())
    }
}

pub fn sc_stop() {
    MIRROR_GEN.fetch_add(1, Ordering::SeqCst);
    MIRROR_STARTING.store(false, Ordering::SeqCst);
    take_and_stop_active_mirror();
}

pub fn sc_active() -> bool {
    if !is_enabled() {
        sc_stop();
        return false;
    }
    let mut lock = MIRROR.lock().unwrap_or_else(|e| e.into_inner());
    match lock.as_ref().map(|h| h.is_running()) {
        Some(true) => true,
        Some(false) => {
            *lock = None;
            false
        }
        None => false,
    }
}

// ── QR pairing (Wireless debugging → Pair device with QR code) ───────────────────────────────
fn qr_set(id: u64, state: &str, msg: &str) {
    let mut g = QR_STATE.lock().unwrap();
    if QR_GEN.load(Ordering::SeqCst) == id { *g = (id, state.to_string(), msg.to_string()); }
}
fn qr_live(id: u64) -> bool { is_enabled() && QR_GEN.load(Ordering::SeqCst) == id }

async fn adb_out(adb: &AdbClient, args: &[&str]) -> String {
    match adb.new_command().args(args).output().await {
        Ok(o) => format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)),
        Err(e) => e.to_string(),
    }
}

/// Finds `<service> <type> <ip:port>` rows in `adb mdns services` output.
fn mdns_rows(text: &str, kind: &str) -> Vec<(String, String)> {
    let clean_kind = kind.trim_end_matches('.');
    text.lines().filter_map(|l| {
        let p: Vec<&str> = l.split_whitespace().collect();
        if p.len() >= 3 && p[1].trim_end_matches('.') == clean_kind {
            Some((p[0].to_string(), p[2].to_string()))
        } else {
            None
        }
    }).collect()
}

/// Picks the pairing service advertised for this QR: prefers exact/substring name match,
/// or falls back to a newly-appeared `_adb-tls-pairing._tcp` entry (some OEM ROMs ignore QR `S:`).
/// Prefers IPv4 endpoints over IPv6 literals when multiple rows appear.
fn pick_pairing_addr(
    rows: &[(String, String)],
    name: &str,
    baseline: &std::collections::HashSet<String>,
) -> Option<String> {
    let matches: Vec<&(String, String)> = rows
        .iter()
        .filter(|(n, _)| n == name || n.contains(name) || name.contains(n.as_str()))
        .collect();
    if let Some((_, addr)) = matches.iter().find(|(_, a)| !a.starts_with('[')) {
        return Some(addr.clone());
    }
    if let Some((_, addr)) = matches.first() {
        return Some(addr.clone());
    }
    let fresh: Vec<&(String, String)> = rows
        .iter()
        .filter(|(n, a)| !baseline.contains(&format!("{n}|{a}")))
        .collect();
    if let Some((_, addr)) = fresh.iter().find(|(_, a)| !a.starts_with('[')) {
        if fresh.iter().filter(|(_, a)| !a.starts_with('[')).count() == 1 {
            return Some(addr.clone());
        }
    } else if fresh.len() == 1 {
        return Some(fresh[0].1.clone());
    }
    None
}

async fn qr_task(id: u64, name: String, pw: String) {
    let adb = match adb_client() { Ok(a) => a, Err(e) => return qr_set(id, "error", &e) };
    let _ = adb_out(&adb, &["start-server"]).await;
    let initial = adb_out(&adb, &["mdns", "services"]).await;
    let baseline: std::collections::HashSet<String> = mdns_rows(&initial, "_adb-tls-pairing._tcp")
        .into_iter()
        .map(|(n, a)| format!("{n}|{a}"))
        .collect();
    qr_set(id, "waiting", "Scan in Wireless debugging → Pair with QR");
    let deadline = Instant::now() + Duration::from_secs(120);
    let pair_addr = loop {
        if !qr_live(id) { return; }
        if Instant::now() > deadline { return qr_set(id, "error", "QR timed out. Try again."); }
        let t = adb_out(&adb, &["mdns", "services"]).await;
        let rows = mdns_rows(&t, "_adb-tls-pairing._tcp");
        if let Some(addr) = pick_pairing_addr(&rows, &name, &baseline) {
            break addr;
        }
        tokio::time::sleep(Duration::from_millis(800)).await;
    };
    qr_set(id, "pairing", "Phone detected. Pairing…");
    let out = adb_out(&adb, &["pair", &pair_addr, &pw]).await;
    if !out.contains("Successfully paired") && !out.to_ascii_lowercase().contains("already paired") {
        return qr_set(id, "error", out.trim());
    }
    let ip = pair_addr.split(':').next().unwrap_or("").to_string();
    qr_set(id, "pairing", "Paired! Connecting to phone…");

    // Let modern ADB auto-connect over `_adb-tls-connect._tcp` first (avoids duplicate device rows).
    let auto_wait = Instant::now() + Duration::from_millis(3200);
    while Instant::now() < auto_wait {
        if !qr_live(id) { return; }
        if let Ok(devs) = adb.list_devices().await {
            if let Some(d) = devs.into_iter().find(|d| d.state == "device" && d.is_wireless) {
                return qr_set(id, "done", &d.serial);
            }
        }
        tokio::time::sleep(Duration::from_millis(400)).await;
    }

    // Fallback: connect explicitly over mDNS connect port or :5555 without persisting ephemeral ports.
    let until = Instant::now() + Duration::from_secs(26);
    while Instant::now() < until {
        if !qr_live(id) { return; }
        if let Ok(devs) = adb.list_devices().await {
            if let Some(d) = devs.into_iter().find(|d| d.state == "device" && d.is_wireless) {
                return qr_set(id, "done", &d.serial);
            }
        }
        let t = adb_out(&adb, &["mdns", "services"]).await;
        for (_, addr) in mdns_rows(&t, "_adb-tls-connect._tcp") {
            if addr.starts_with(&format!("{ip}:")) || ip.is_empty() {
                let r = adb_out(&adb, &["connect", &addr]).await;
                if r.contains("connected to") || r.contains("already connected") {
                    if let Some((conn_ip, port)) = addr.split_once(':') {
                        if let Ok(p) = port.parse::<u16>() {
                            if p == 5555 {
                                save_wireless_config(&WirelessConfig {
                                    ip: conn_ip.to_string(),
                                    port: p,
                                    model: "Paired Phone".to_string(),
                                    auto_reconnect: true,
                                    last_connected_at: format!("{:?}", std::time::SystemTime::now()),
                                });
                            }
                        }
                    }
                    return qr_set(id, "done", &addr);
                }
            }
        }
        if !ip.is_empty() {
            let r = adb_out(&adb, &["connect", &format!("{ip}:5555")]).await;
            if r.contains("connected to") || r.contains("already connected") {
                save_wireless_config(&WirelessConfig {
                    ip: ip.clone(),
                    port: 5555,
                    model: "Paired Phone".to_string(),
                    auto_reconnect: true,
                    last_connected_at: format!("{:?}", std::time::SystemTime::now()),
                });
                return qr_set(id, "done", &format!("{ip}:5555"));
            }
        }
        tokio::time::sleep(Duration::from_millis(800)).await;
    }
    qr_set(id, "error", "Paired, but the phone did not appear. Keep Wireless debugging on and try Connect.");
}

pub fn sc_qr_start_matrix() -> Result<(usize, Vec<bool>), String> {
    ensure_enabled()?;
    let id = QR_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let u = uuid::Uuid::new_v4();
    let name = format!("nexus-{}", &u.simple().to_string()[..6]);
    let pw = format!("{:06}", u.as_u128() % 1_000_000);
    let data = format!("WIFI:T:ADB;S:{name};P:{pw};;");
    let code = qrcode::QrCode::new(data.as_bytes()).map_err(|e| e.to_string())?;
    let w = code.width();
    let bits = code
        .to_colors()
        .into_iter()
        .map(|c| c == qrcode::Color::Dark)
        .collect();
    *QR_STATE.lock().unwrap() = (id, "waiting".into(), "Scan in Wireless debugging → Pair with QR".into());
    crate::runtime::spawn(qr_task(id, name, pw));
    Ok((w, bits))
}

/// Returns [state, message]. state: waiting | pairing | done (message = ip:port) | error | idle
pub fn sc_qr_status() -> (String, String) {
    if !is_enabled() {
        return ("idle".into(), String::new());
    }
    let g = QR_STATE.lock().unwrap();
    if g.1.is_empty() { ("idle".into(), String::new()) } else { (g.1.clone(), g.2.clone()) }
}

pub fn sc_qr_cancel() {
    QR_GEN.fetch_add(1, Ordering::SeqCst);
    *QR_STATE.lock().unwrap() = (0, String::new(), String::new());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{AuraSettings, ModuleState};

    #[test]
    fn disabled_scrcpy_gates_backend_and_resets_state() {
        let mut s = AuraSettings::default();
        s.modules.insert("scrcpy".to_string(), ModuleState { enabled: false });
        sync_with_settings(&s);

        assert!(!is_enabled());
        assert!(!sc_active());
        assert_eq!(sc_qr_status(), ("idle".to_string(), String::new()));
        assert!(sc_qr_start_matrix().is_err());

        crate::runtime::block_on(async {
            assert!(sc_devices().await.unwrap().is_empty());
            assert!(sc_saved().await.unwrap().is_none());
            assert!(sc_connect("127.0.0.1".into(), 5555).await.is_err());
            assert!(sc_make_permanent("USB123".into()).await.is_err());
        });

        s.modules.insert("scrcpy".to_string(), ModuleState { enabled: true });
        sync_with_settings(&s);
        assert!(is_enabled());

        s.modules.insert("scrcpy".to_string(), ModuleState { enabled: false });
        sync_with_settings(&s);
        assert!(!is_enabled());
    }

    #[test]
    fn sc_stop_advances_generation_to_cancel_stale_starts() {
        let g1 = MIRROR_GEN.fetch_add(1, Ordering::SeqCst) + 1;
        MIRROR_STARTING.store(true, Ordering::SeqCst);
        assert!(is_current_mirror_gen(g1));
        assert!(sc_starting());
        sc_stop();
        assert!(!is_current_mirror_gen(g1));
        assert!(!sc_starting());
    }

    #[test]
    fn dedupe_devices_collapses_same_wireless_phone_and_keeps_usb() {
        let devs = vec![
            DeviceInfo { serial: "adb-b0f33732-XRdQL6._adb-tls-connect._tcp".into(), state: "device".into(), model: "RMX5070".into(), is_wireless: true },
            DeviceInfo { serial: "192.168.0.155:38729".into(), state: "device".into(), model: "RMX5070".into(), is_wireless: true },
            DeviceInfo { serial: "RE608EL1".into(), state: "device".into(), model: "RMX5070".into(), is_wireless: false },
        ];
        let out = dedupe_devices(devs);
        assert_eq!(out.len(), 2);
        assert!(out.iter().any(|d| d.serial == "adb-b0f33732-XRdQL6._adb-tls-connect._tcp"));
        assert!(out.iter().any(|d| d.serial == "RE608EL1"));

        let with_5555 = vec![
            DeviceInfo { serial: "adb-b0f33732-XRdQL6._adb-tls-connect._tcp".into(), state: "device".into(), model: "RMX5070".into(), is_wireless: true },
            DeviceInfo { serial: "192.168.0.155:5555".into(), state: "device".into(), model: "RMX5070".into(), is_wireless: true },
        ];
        let out2 = dedupe_devices(with_5555);
        assert_eq!(out2.len(), 1);
        assert_eq!(out2[0].serial, "192.168.0.155:5555");
    }

    #[test]
    fn pick_pairing_addr_matches_name_or_new_service_only() {
        let mut base = std::collections::HashSet::new();
        base.insert("old-phone|192.168.0.99:40000".to_string());
        let rows = vec![
            ("old-phone".into(), "192.168.0.99:40000".into()),
            ("adb-b0f33732-XRdQL6".into(), "192.168.0.155:37825".into()),
        ];
        assert_eq!(
            pick_pairing_addr(&rows, "nexus-abc123", &base).as_deref(),
            Some("192.168.0.155:37825")
        );
        assert_eq!(
            pick_pairing_addr(&rows, "old-phone", &base).as_deref(),
            Some("192.168.0.99:40000")
        );
    }
}
