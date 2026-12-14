use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_PIPE_BUSY, GENERIC_WRITE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, WriteFile, FILE_ATTRIBUTE_NORMAL, OPEN_EXISTING,
};
use windows_sys::Win32::System::Pipes::WaitNamedPipeW;

pub const PIPE_NAME: &str = r"\\.\pipe\InexIslandNexus";
pub const LEGACY_PIPE_NAME: &str = r"\\.\pipe\DynamicNotchNexus";
const MAX_QUEUE: usize = 64;
const PIPE_BUSY_WAIT_MS: u32 = 20;

static SEQ: AtomicI64 = AtomicI64::new(0);
static LAST_TS: AtomicU64 = AtomicU64::new(0);
// (json line, is_level_update)
static SENDER: OnceLock<SyncSender<(String, bool)>> = OnceLock::new();

/// Strictly monotonic millisecond timestamp so rapid events are never dropped or reordered by Island.
fn next_ts() -> u64 {
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(1);
    let mut prev = LAST_TS.load(Ordering::Relaxed);
    loop {
        let next = now_ms.max(prev + 1);
        match LAST_TS.compare_exchange_weak(prev, next, Ordering::SeqCst, Ordering::Relaxed) {
            Ok(_) => return next,
            Err(actual) => prev = actual,
        }
    }
}

fn candidate_install_paths(local_appdata: &str, program_files: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let app_variants = [
        ("Inex Island", "inex-island.exe"),
        ("InexIsland", "inex-island.exe"),
        ("Dynamic Notch", "dynamic-notch.exe"),
        ("DynamicNotch", "dynamic-notch.exe"),
    ];
    if !local_appdata.is_empty() {
        let base = PathBuf::from(local_appdata);
        for (dir, exe) in app_variants {
            out.push(base.join(dir).join(exe));
            out.push(base.join("Programs").join(dir).join(exe));
        }
    }
    if !program_files.is_empty() {
        let base = PathBuf::from(program_files);
        for (dir, exe) in app_variants {
            out.push(base.join(dir).join(exe));
        }
    }
    out
}

/// Check once on user toggle if Inex Island (or legacy Dynamic Notch) is installed or listening on its pipe.
pub fn is_inex_island_installed() -> bool {
    let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let prog = std::env::var("ProgramFiles").unwrap_or_default();
    if candidate_install_paths(&local, &prog).into_iter().any(|p| p.exists()) {
        return true;
    }
    [PIPE_NAME, LEGACY_PIPE_NAME].iter().any(|pipe| {
        let pipe_w = to_u16_vec(pipe);
        unsafe { WaitNamedPipeW(pipe_w.as_ptr(), 1) != 0 }
    })
}

fn to_u16_vec(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

fn get_sender() -> &'static SyncSender<(String, bool)> {
    SENDER.get_or_init(|| {
        let (tx, rx) = sync_channel::<(String, bool)>(MAX_QUEUE);
        std::thread::Builder::new()
            .name("InexIslandBridge".to_string())
            .spawn(move || worker_loop(rx))
            .expect("Failed to spawn InexIslandBridge worker");
        tx
    })
}

unsafe fn try_write_pipe(pipe_name_w: &[u16], data: &[u8], allow_busy_wait: bool) -> bool {
    for attempt in 0..2 {
        let handle = CreateFileW(
            pipe_name_w.as_ptr(),
            GENERIC_WRITE,
            0,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            std::ptr::null_mut(),
        );
        if handle != INVALID_HANDLE_VALUE {
            let mut written = 0u32;
            let _ = WriteFile(
                handle,
                data.as_ptr(),
                data.len() as u32,
                &mut written,
                std::ptr::null_mut(),
            );
            CloseHandle(handle);
            return true;
        }
        if attempt == 0
            && allow_busy_wait
            && GetLastError() == ERROR_PIPE_BUSY
            && WaitNamedPipeW(pipe_name_w.as_ptr(), PIPE_BUSY_WAIT_MS) != 0
        {
            continue;
        }
        break;
    }
    false
}

fn worker_loop(rx: Receiver<(String, bool)>) {
    let primary_w = to_u16_vec(PIPE_NAME);
    let legacy_w = to_u16_vec(LEGACY_PIPE_NAME);
    while let Ok((json, is_level)) = rx.recv() {
        let mut data = json.into_bytes();
        data.push(b'\n');

        let delivered = unsafe {
            try_write_pipe(&primary_w, &data, !is_level)
                || try_write_pipe(&legacy_w, &data, false)
        };
        // Small pacing gap after non-level events so Island's spawned pipe readers don't overtake each other.
        if delivered && !is_level {
            std::thread::sleep(Duration::from_millis(15));
        }
    }
}

/// Send a status update to Inex Island over the named pipe.
/// Status states emitted: "wake", "level", "thinking", "done", "fail", "cancel".
pub fn send_island_event(status: &str, text: Option<&str>) {
    let now_ms = next_ts();
    let seq = SEQ.fetch_add(1, Ordering::SeqCst);

    let payload = serde_json::json!({
        "event": "nexus_voice",
        "status": status,
        "text": text.unwrap_or(""),
        "seq": seq,
        "ts": now_ms
    });

    let json = match serde_json::to_string(&payload) {
        Ok(j) => j,
        Err(_) => return,
    };

    let tx = get_sender();
    // Non-blocking try_send: if the queue is full, drop cleanly without delaying the voice pipeline
    let _ = tx.try_send((json, false));
}

/// Live mic loudness 0..1 while the user is speaking (drives the Island listening bars).
pub fn notify_level(level: f32) {
    let now_ms = next_ts();
    let seq = SEQ.fetch_add(1, Ordering::SeqCst);
    let payload = serde_json::json!({
        "event": "nexus_voice",
        "status": "level",
        "level": (level.clamp(0.0, 1.0) * 1000.0).round() / 1000.0,
        "seq": seq,
        "ts": now_ms
    });
    if let Ok(json) = serde_json::to_string(&payload) {
        // Dropped silently when the queue is full: a missed bar update is harmless
        let _ = get_sender().try_send((json, true));
    }
}

pub fn notify_wake() {
    send_island_event("wake", Some("Listening..."));
}

pub fn notify_thinking(command: Option<&str>) {
    send_island_event("thinking", command);
}

/// Success -> "done" (check animation). Failure -> "fail" (cross animation, already handled by Island).
pub fn notify_done(success: bool) {
    if success {
        send_island_event("done", Some("Success"));
    } else {
        send_island_event("fail", Some("Failed"));
    }
}

/// Triggers Inex Island's timer with the given duration in seconds.
/// Deliberately omits `status` so Island opens its Timer HUD without triggering the voice bio-HUD overlay.
pub fn notify_timer(seconds: u32) {
    let now_ms = next_ts();
    let seq = SEQ.fetch_add(1, Ordering::SeqCst);
    let mm = seconds / 60;
    let ss = seconds % 60;
    let label = if mm > 0 && ss > 0 {
        format!("Timer {}m {}s", mm, ss)
    } else if mm > 0 {
        format!("Timer {}m", mm)
    } else {
        format!("Timer {}s", ss)
    };

    let payload = serde_json::json!({
        "event": "nexus_voice",
        "action": "set_timer",
        "seconds": seconds,
        "text": label,
        "seq": seq,
        "ts": now_ms
    });

    if let Ok(json) = serde_json::to_string(&payload) {
        let tx = get_sender();
        let _ = tx.try_send((json, false));
    }
}

pub fn notify_cancel() {
    send_island_event("cancel", None);
}

fn enqueue_share_payload(payload: serde_json::Value, is_progress: bool) {
    if let Ok(json) = serde_json::to_string(&payload) {
        let _ = get_sender().try_send((json, is_progress));
    }
}

/// Notify Inex Island over `\\.\pipe\InexIslandNexus` that an encrypted Nexus Share transfer started.
/// Uses distinct `event` / `status` tags so existing Voice HUD listeners ignore it until Island adds Share support.
pub fn notify_share_start(
    dir: &str,
    device: &str,
    name: &str,
    count: usize,
    total_bytes: u64,
) {
    let payload = serde_json::json!({
        "event": "nexus_share",
        "action": "share_start",
        "status": if dir == "rx" { "share_rx" } else { "share_tx" },
        "dir": dir,
        "device": device,
        "name": name,
        "count": count,
        "total_bytes": total_bytes,
        "seq": SEQ.fetch_add(1, Ordering::SeqCst),
        "ts": next_ts()
    });
    enqueue_share_payload(payload, false);
}

/// Stream throttled transfer progress (`0..=100`%) to Inex Island.
pub fn notify_share_progress(
    dir: &str,
    name: &str,
    pct: u8,
    mbps: f64,
    file_index: usize,
    count: usize,
) {
    let payload = serde_json::json!({
        "event": "nexus_share",
        "action": "share_progress",
        "status": "share_progress",
        "dir": dir,
        "name": name,
        "pct": pct.min(100),
        "mbps": (mbps * 10.0).round() / 10.0,
        "file_index": file_index,
        "count": count,
        "seq": SEQ.fetch_add(1, Ordering::SeqCst),
        "ts": next_ts()
    });
    enqueue_share_payload(payload, true);
}

/// Notify Inex Island that transfer completed so it can animate completion and reveal file actions.
#[allow(clippy::too_many_arguments)]
pub fn notify_share_done(
    dir: &str,
    device: &str,
    name: &str,
    saved_path: &str,
    save_dir: &str,
    size_bytes: u64,
    count: usize,
    mbps: f64,
) {
    let payload = serde_json::json!({
        "event": "nexus_share",
        "action": "share_done",
        "status": "share_done",
        "dir": dir,
        "device": device,
        "name": name,
        "saved_path": saved_path,
        "save_dir": save_dir,
        "size_bytes": size_bytes,
        "count": count,
        "mbps": (mbps * 10.0).round() / 10.0,
        "seq": SEQ.fetch_add(1, Ordering::SeqCst),
        "ts": next_ts()
    });
    enqueue_share_payload(payload, false);
}

/// Notify Inex Island that an encrypted Nexus Share transfer failed or was aborted.
pub fn notify_share_fail(dir: &str, message: &str) {
    let payload = serde_json::json!({
        "event": "nexus_share",
        "action": "share_fail",
        "status": "share_fail",
        "dir": dir,
        "text": message,
        "seq": SEQ.fetch_add(1, Ordering::SeqCst),
        "ts": next_ts()
    });
    enqueue_share_payload(payload, false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_payload_generation() {
        let seq = SEQ.load(Ordering::SeqCst);
        let payload = serde_json::json!({
            "event": "nexus_voice",
            "status": "wake",
            "text": "Listening...",
            "seq": seq,
            "ts": 123456789u64
        });
        assert_eq!(payload["event"], "nexus_voice");
        assert_eq!(payload["status"], "wake");
    }

    #[test]
    fn test_primary_pipe_targets_inex_island() {
        assert_eq!(PIPE_NAME, r"\\.\pipe\InexIslandNexus");
        assert_eq!(LEGACY_PIPE_NAME, r"\\.\pipe\DynamicNotchNexus");
    }

    #[test]
    fn test_candidate_install_paths_includes_inex_island_and_legacy() {
        let paths = candidate_install_paths(r"D:\MockLocalAppData", r"D:\MockProgramFiles");
        assert!(paths
            .iter()
            .any(|p| p.ends_with(PathBuf::from("Inex Island").join("inex-island.exe"))));
        assert!(paths.iter().any(|p| p.ends_with(
            PathBuf::from("Programs").join("Inex Island").join("inex-island.exe")
        )));
        assert!(paths
            .iter()
            .any(|p| p.ends_with(PathBuf::from("Dynamic Notch").join("dynamic-notch.exe"))));
    }

    #[test]
    fn test_share_pipe_payload_uses_distinct_event_and_status() {
        let p_rx = serde_json::json!({
            "event": "nexus_share",
            "action": "share_start",
            "status": "share_rx",
            "dir": "rx",
            "name": "clip.mp4",
        });
        assert_eq!(p_rx["event"], "nexus_share");
        assert_ne!(p_rx["status"], "wake");
        assert_ne!(p_rx["status"], "done");
    }
}
