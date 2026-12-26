//! Native Win32 system stats, safe RAM trim, %TEMP% cleanup, C: usage, net speed, and shortcuts.
//! Polls only on demand (Home visible or edge toolbar expanded) for ~0% idle CPU.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::Instant;

use windows_sys::Win32::Foundation::{CloseHandle, FILETIME};
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows_sys::Win32::System::ProcessStatus::{K32EmptyWorkingSet, K32EnumProcesses};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetSystemTimes, OpenProcess,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA,
};

pub const MAX_SHORTCUTS: usize = 9;
pub const MAX_QUICK_LINKS: usize = 3;
pub const RECORDER_LAUNCH_TARGET: &str =
    "shell:AppsFolder\\Microsoft.WindowsSoundRecorder_8wekyb3d8bbwe!App";

pub const BUILTIN_SHORTCUTS: &[(&str, &str)] = &[
    ("cts", "Circle to Search"),
    ("bing", "Bing Translate"),
    ("calc", "Calculator"),
    ("shots", "Screenshots"),
    ("notepad", "Notepad"),
    ("snip", "Snipping Tool"),
    ("recorder", "Recorder"),
    ("calendar", "Calendar"),
    ("taskmgr", "Task Manager"),
];

pub fn shortcut_label(id: &str) -> &'static str {
    BUILTIN_SHORTCUTS
        .iter()
        .find(|(k, _)| *k == id)
        .map(|(_, v)| *v)
        .unwrap_or("Shortcut")
}

pub fn is_valid_shortcut_id(id: &str) -> bool {
    BUILTIN_SHORTCUTS.iter().any(|(k, _)| *k == id)
}

#[derive(Debug, Clone, Default)]
pub struct JunkBreakdown {
    pub temp_bytes: u64,
    pub temp_files: u32,
    pub crash_bytes: u64,
    pub crash_files: u32,
    pub browser_bytes: u64,
    pub browser_files: u32,
    pub discord_bytes: u64,
    pub discord_files: u32,
    pub thumb_bytes: u64,
    pub thumb_files: u32,
    pub cache_bytes: u64,
    pub cache_files: u32,
}

impl JunkBreakdown {
    pub fn total_bytes(&self) -> u64 {
        self.temp_bytes
            .saturating_add(self.crash_bytes)
            .saturating_add(self.browser_bytes)
            .saturating_add(self.discord_bytes)
            .saturating_add(self.thumb_bytes)
            .saturating_add(self.cache_bytes)
    }

    pub fn summary_line(&self) -> String {
        let mut parts = Vec::new();
        if self.browser_bytes > 0 {
            parts.push(format!("Browser {}", format_bytes_short(self.browser_bytes)));
        }
        if self.discord_bytes > 0 {
            parts.push(format!("Discord {}", format_bytes_short(self.discord_bytes)));
        }
        if self.thumb_bytes > 0 {
            parts.push(format!("Thumb {}", format_bytes_short(self.thumb_bytes)));
        }
        if self.temp_bytes > 0 {
            parts.push(format!("Temp {}", format_bytes_short(self.temp_bytes)));
        }
        if self.crash_bytes > 0 {
            parts.push(format!("Crash {}", format_bytes_short(self.crash_bytes)));
        }
        if self.cache_bytes > 0 {
            parts.push(format!("Cache {}", format_bytes_short(self.cache_bytes)));
        }
        if parts.is_empty() {
            "All safe caches clean".to_string()
        } else {
            parts.into_iter().take(3).collect::<Vec<_>>().join(" · ")
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct SystemStats {
    pub ram_pct: u32,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub cpu_pct: u32,
    pub temp_bytes: u64,
    pub junk: JunkBreakdown,
    pub disk_used_gb: f32,
    pub disk_total_gb: f32,
    pub disk_pct: u32,
}

#[derive(Debug, Clone)]
pub struct BoostReport {
    pub freed_bytes: u64,
    pub removed_files: u32,
    pub trimmed_procs: u32,
    pub new_ram_pct: u32,
}

fn ft_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

pub fn read_ram_snapshot() -> (u32, f32, f32) {
    unsafe {
        let mut ms: MEMORYSTATUSEX = std::mem::zeroed();
        ms.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut ms) == 0 || ms.ullTotalPhys == 0 {
            return (0, 0.0, 0.0);
        }
        let total = ms.ullTotalPhys as f64;
        let avail = ms.ullAvailPhys as f64;
        let used = (total - avail).max(0.0);
        let pct = ms.dwMemoryLoad.min(100);
        let gb = 1024.0 * 1024.0 * 1024.0;
        (pct, (used / gb) as f32, (total / gb) as f32)
    }
}

static PREV_CPU: Mutex<Option<(u64, u64, u64)>> = Mutex::new(None);

pub fn read_cpu_pct() -> u32 {
    unsafe {
        let mut idle = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let mut kernel = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let mut user = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        if GetSystemTimes(&mut idle, &mut kernel, &mut user) == 0 {
            return 0;
        }
        let cur = (ft_u64(idle), ft_u64(kernel), ft_u64(user));
        let mut guard = PREV_CPU.lock().unwrap_or_else(|e| e.into_inner());
        let pct = if let Some(prev) = *guard {
            let d_idle = cur.0.saturating_sub(prev.0);
            let d_tot = cur.1.saturating_sub(prev.1).saturating_add(cur.2.saturating_sub(prev.2));
            if d_tot == 0 {
                0
            } else {
                let busy = d_tot.saturating_sub(d_idle);
                ((busy as f64 * 100.0 / d_tot as f64).round() as u32).min(100)
            }
        } else {
            0
        };
        *guard = Some(cur);
        pct
    }
}

pub fn read_disk_c() -> (f32, f32, u32) {
    let path: Vec<u16> = "C:\\\0".encode_utf16().collect();
    unsafe {
        let mut free_caller: u64 = 0;
        let mut total: u64 = 0;
        let mut total_free: u64 = 0;
        if GetDiskFreeSpaceExW(path.as_ptr(), &mut free_caller, &mut total, &mut total_free) == 0
            || total == 0
        {
            return (0.0, 0.0, 0);
        }
        let used = total.saturating_sub(total_free);
        let pct = ((used as f64 * 100.0 / total as f64).round() as u32).min(100);
        let gb = 1024.0 * 1024.0 * 1024.0;
        ((used as f64 / gb) as f32, (total as f64 / gb) as f32, pct)
    }
}

pub fn collect_system_stats(include_temp: bool) -> SystemStats {
    let (ram_pct, ram_used_gb, ram_total_gb) = read_ram_snapshot();
    let cpu_pct = read_cpu_pct();
    let (disk_used_gb, disk_total_gb, disk_pct) = read_disk_c();
    let junk = if include_temp { scan_junk_breakdown() } else { JunkBreakdown::default() };
    let temp_bytes = junk.total_bytes();
    SystemStats {
        ram_pct,
        ram_used_gb,
        ram_total_gb,
        cpu_pct,
        temp_bytes,
        junk,
        disk_used_gb,
        disk_total_gb,
        disk_pct,
    }
}

fn dir_stats_limited(dir: &Path, depth: u8, budget: &mut usize) -> (u64, u32) {
    if depth > 4 || *budget == 0 {
        return (0, 0);
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return (0, 0);
    };
    let mut sum = 0u64;
    let mut files = 0u32;
    for entry in rd.flatten() {
        if *budget == 0 {
            break;
        }
        *budget -= 1;
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_file() {
            sum = sum.saturating_add(meta.len());
            files = files.saturating_add(1);
        } else if meta.is_dir() {
            let (b, f) = dir_stats_limited(&entry.path(), depth + 1, budget);
            sum = sum.saturating_add(b);
            files = files.saturating_add(f);
        }
    }
    (sum, files)
}

fn push_chromium_cache_dirs(out: &mut Vec<(&'static str, PathBuf)>, user_data: &Path) {
    let Ok(rd) = fs::read_dir(user_data) else {
        return;
    };
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name != "Default" && !name.starts_with("Profile ") {
            continue;
        }
        let prof = entry.path();
        for rel in ["Cache\\Cache_Data", "Code Cache"] {
            let p = prof.join(rel);
            if p.is_dir() {
                out.push(("browser", p));
            }
        }
    }
}

fn categorized_junk_dirs() -> Vec<(&'static str, PathBuf)> {
    let mut dirs = vec![("temp", std::env::temp_dir())];
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let local_p = PathBuf::from(&local);
        let crashes = local_p.join("CrashDumps");
        if crashes.is_dir() {
            dirs.push(("crash", crashes));
        }
        let shader = local_p.join("D3DSCache");
        if shader.is_dir() {
            dirs.push(("cache", shader));
        }
        let inet = local_p.join("Microsoft\\Windows\\INetCache");
        if inet.is_dir() {
            dirs.push(("temp", inet));
        }
        for rel in [
            "Google\\Chrome\\User Data",
            "Microsoft\\Edge\\User Data",
            "BraveSoftware\\Brave-Browser\\User Data",
            "Vivaldi\\User Data",
        ] {
            push_chromium_cache_dirs(&mut dirs, &local_p.join(rel));
        }
    }
    if let Ok(roaming) = std::env::var("APPDATA") {
        let disc = PathBuf::from(roaming).join("discord");
        for rel in ["Cache", "Code Cache"] {
            let p = disc.join(rel);
            if p.is_dir() {
                dirs.push(("discord", p));
            }
        }
    }
    dirs
}

fn thumbcache_files() -> Vec<PathBuf> {
    let mut files = Vec::new();
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let exp = PathBuf::from(local).join("Microsoft\\Windows\\Explorer");
        if let Ok(rd) = fs::read_dir(exp) {
            for entry in rd.flatten() {
                let p = entry.path();
                let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                if name.starts_with("thumbcache_") && name.ends_with(".db") && p.is_file() {
                    files.push(p);
                }
            }
        }
    }
    files
}

pub fn scan_junk_breakdown() -> JunkBreakdown {
    let mut out = JunkBreakdown::default();
    let mut budget = 32_000usize;
    for (kind, dir) in categorized_junk_dirs() {
        let (b, f) = dir_stats_limited(&dir, 0, &mut budget);
        match kind {
            "temp" => {
                out.temp_bytes = out.temp_bytes.saturating_add(b);
                out.temp_files = out.temp_files.saturating_add(f);
            }
            "crash" => {
                out.crash_bytes = out.crash_bytes.saturating_add(b);
                out.crash_files = out.crash_files.saturating_add(f);
            }
            "browser" => {
                out.browser_bytes = out.browser_bytes.saturating_add(b);
                out.browser_files = out.browser_files.saturating_add(f);
            }
            "discord" => {
                out.discord_bytes = out.discord_bytes.saturating_add(b);
                out.discord_files = out.discord_files.saturating_add(f);
            }
            _ => {
                out.cache_bytes = out.cache_bytes.saturating_add(b);
                out.cache_files = out.cache_files.saturating_add(f);
            }
        }
    }
    for p in thumbcache_files() {
        if let Ok(m) = p.metadata() {
            out.thumb_bytes = out.thumb_bytes.saturating_add(m.len());
            out.thumb_files = out.thumb_files.saturating_add(1);
        }
    }
    out
}

pub fn scan_temp_bytes() -> u64 {
    scan_junk_breakdown().total_bytes()
}

fn clean_dir_contents(dir: &Path, root: &Path, depth: u8, freed: &mut u64, count: &mut u32) {
    if depth > 4 || !dir.starts_with(root) {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        if !path.starts_with(root) {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_file() {
            let len = meta.len();
            if fs::remove_file(&path).is_ok() {
                *freed = freed.saturating_add(len);
                *count = count.saturating_add(1);
            }
        } else if meta.is_dir() {
            clean_dir_contents(&path, root, depth + 1, freed, count);
            let _ = fs::remove_dir(&path);
        }
    }
}

/// Safely removes unlocked junk/cache files inside user temp, browser cache, Discord cache,
/// CrashDumps, D3DSCache, and Explorer thumbcache_*.db only. Never touches logins or cookies.
pub fn clean_temp_files() -> (u64, u32) {
    let mut freed = 0u64;
    let mut count = 0u32;
    for (_, root) in categorized_junk_dirs() {
        if let Ok(canon) = fs::canonicalize(&root) {
            clean_dir_contents(&canon, &canon, 0, &mut freed, &mut count);
        }
    }
    for p in thumbcache_files() {
        if let Ok(meta) = p.metadata() {
            let len = meta.len();
            if fs::remove_file(&p).is_ok() {
                freed = freed.saturating_add(len);
                count = count.saturating_add(1);
            }
        }
    }
    (freed, count)
}

/// Gently trims working sets of accessible user processes (skipping critical failures cleanly).
pub fn trim_working_sets() -> u32 {
    let mut pids = vec![0u32; 2048];
    let mut bytes_ret: u32 = 0;
    let ok = unsafe {
        K32EnumProcesses(
            pids.as_mut_ptr(),
            (pids.len() * std::mem::size_of::<u32>()) as u32,
            &mut bytes_ret,
        )
    };
    if ok == 0 {
        return 0;
    }
    let count = (bytes_ret as usize / std::mem::size_of::<u32>()).min(pids.len());
    let me = unsafe { GetCurrentProcessId() };
    let mut trimmed = 0u32;
    for &pid in &pids[..count] {
        if pid == 0 || pid == 4 || pid == me {
            continue;
        }
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA, 0, pid);
            if !h.is_null() {
                if K32EmptyWorkingSet(h) != 0 {
                    trimmed += 1;
                }
                CloseHandle(h);
            }
        }
    }
    unsafe {
        let _ = K32EmptyWorkingSet(GetCurrentProcess());
    }
    trimmed
}

pub fn boost_system() -> BoostReport {
    let trimmed_procs = trim_working_sets();
    let (freed_bytes, removed_files) = clean_temp_files();
    let (new_ram_pct, _, _) = read_ram_snapshot();
    BoostReport {
        freed_bytes,
        removed_files,
        trimmed_procs,
        new_ram_pct,
    }
}

pub fn format_bytes_short(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.0} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        "0 MB".to_string()
    }
}

/// Tracks 64-bit interface byte deltas via `GetIfTable2` (excludes loopback & tunnel interfaces).
pub struct NetSpeedTracker {
    prev: Option<(u64, u64, Instant)>,
}

impl Default for NetSpeedTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl NetSpeedTracker {
    pub fn new() -> Self {
        Self { prev: None }
    }

    pub fn reset(&mut self) {
        self.prev = None;
    }

    pub fn sample_bytes_per_sec(&mut self) -> (f64, f64) {
        let (rx, tx) = read_active_net_bytes();
        let now = Instant::now();
        let out = if let Some((prx, ptx, pat)) = self.prev {
            let dt = now.duration_since(pat).as_secs_f64();
            if dt >= 0.25 && rx >= prx && tx >= ptx {
                let dn = ((rx - prx) as f64 / dt).clamp(0.0, 10_000_000_000.0);
                let up = ((tx - ptx) as f64 / dt).clamp(0.0, 10_000_000_000.0);
                (up, dn)
            } else {
                (0.0, 0.0)
            }
        } else {
            (0.0, 0.0)
        };
        self.prev = Some((rx, tx, now));
        out
    }
}

pub fn format_speed_pair(bytes_per_sec: f64, arrow: &str) -> (String, String) {
    let b = bytes_per_sec.max(0.0);
    if b >= 1024.0 * 1024.0 {
        let mb = b / (1024.0 * 1024.0);
        let val = if mb >= 10.0 { format!("{mb:.0}") } else { format!("{mb:.1}") };
        (val, format!("{arrow} MB/s"))
    } else {
        let kb = b / 1024.0;
        let val = if kb >= 100.0 { format!("{kb:.0}") } else { format!("{kb:.1}") };
        (val, format!("{arrow} KB/s"))
    }
}

pub fn format_speed_short(bytes_per_sec: f64) -> String {
    let (v, u) = format_speed_pair(bytes_per_sec, "");
    let short_u = if u.contains("MB") { "M" } else { "K" };
    format!("{v}{short_u}")
}

fn read_active_net_bytes() -> (u64, u64) {
    use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
    use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;

    unsafe {
        let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        if GetIfTable2(&mut table).is_err() || table.is_null() {
            return (0, 0);
        }
        let count = (*table).NumEntries as usize;
        let rows = std::slice::from_raw_parts((*table).Table.as_ptr(), count);
        let mut rx = 0u64;
        let mut tx = 0u64;
        let mut best_rx = 0u64;
        let mut best_tx = 0u64;
        let mut best_total = 0u64;
        for row in rows {
            // Skip software loopback (24), tunnel (131), and inactive adapters only.
            if row.Type == 24 || row.Type == 131 || row.OperStatus != IfOperStatusUp {
                continue;
            }
            // Prefer the busiest real physical interface (avoids filter/WFP double-counting).
            let desc = String::from_utf16_lossy(
                &row.Description[..row.Description.iter().position(|&c| c == 0).unwrap_or(row.Description.len())],
            )
            .to_lowercase();
            if desc.contains("filter")
                || desc.contains("qos")
                || desc.contains("wfp")
                || desc.contains("scheduler")
                || desc.contains("npcap")
                || desc.contains("virtual")
                || desc.contains("wan miniport")
                || desc.contains("hyper-v")
            {
                continue;
            }
            let tot = row.InOctets.saturating_add(row.OutOctets);
            if tot > best_total {
                best_total = tot;
                best_rx = row.InOctets;
                best_tx = row.OutOctets;
            }
            rx = rx.max(row.InOctets);
            tx = tx.max(row.OutOctets);
        }
        FreeMibTable(table as *const _);
        if best_total > 0 { (best_rx, best_tx) } else { (rx, tx) }
    }
}

pub fn normalize_quick_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let low = trimmed.to_lowercase();
    if low.starts_with("javascript:")
        || low.starts_with("data:")
        || low.starts_with("file:")
        || low.starts_with("vbscript:")
    {
        return None;
    }
    let url = if low.starts_with("http://") || low.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };
    if extract_domain(&url).contains('.') && crate::safety::url_allowed(&url) {
        Some(url)
    } else {
        None
    }
}

pub fn extract_domain(url: &str) -> String {
    let s = url
        .trim()
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_start_matches("www.");
    s.split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .to_lowercase()
}

pub fn open_quick_link(url: &str) {
    open_quick_link_in(url, "");
}

pub fn open_quick_link_in(url: &str, browser_id: &str) {
    let _ = crate::modules::smart_search::open_url_in_browser(url, browser_id);
}

pub fn launch_shortcut(id: &str) {
    match id {
        "cts" => {
            let _ = crate::modules::circle_search::trigger_circle_search();
        }
        "bing" => open_quick_link("https://www.bing.com/translator"),
        "calc" => {
            let _ = Command::new("calc.exe").spawn();
        }
        "notepad" => {
            let _ = Command::new("notepad.exe").spawn();
        }
        "taskmgr" => {
            let _ = Command::new("taskmgr.exe").spawn();
        }
        "snip" => {
            let _ = Command::new("explorer.exe").arg("ms-screenclip:").spawn();
        }
        "recorder" => {
            let _ = Command::new("explorer.exe")
                .arg(RECORDER_LAUNCH_TARGET)
                .spawn();
        }
        "calendar" => {
            let _ = Command::new("explorer.exe").arg("outlookcal:").spawn();
        }
        "shots" => {
            let pics = std::env::var("USERPROFILE")
                .map(|p| PathBuf::from(p).join("Pictures"))
                .unwrap_or_else(|_| PathBuf::from("."));
            let shots = pics.join("Screenshots");
            let target = if shots.is_dir() {
                shots
            } else {
                let _ = fs::create_dir_all(&shots);
                if shots.is_dir() { shots } else { pics }
            };
            let _ = Command::new("explorer.exe").arg(target).spawn();
        }
        _ => {}
    }
}

pub fn favicon_cache_dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    let d = base.join("InexLink").join("favicons");
    let _ = fs::create_dir_all(&d);
    d
}

pub fn favicon_path(domain: &str) -> PathBuf {
    let safe: String = domain
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' })
        .collect();
    favicon_cache_dir().join(format!("{safe}.png"))
}

pub fn load_cached_favicon(domain: &str) -> Option<Vec<u8>> {
    let p = favicon_path(domain);
    fs::read(p).ok().filter(|b| b.len() > 64)
}

/// Downloads and caches a small 32px site favicon once on a background thread.
pub fn fetch_and_cache_favicon(domain: &str) -> Option<Vec<u8>> {
    if domain.is_empty() || !domain.contains('.') {
        return None;
    }
    if let Some(bytes) = load_cached_favicon(domain) {
        return Some(bytes);
    }
    let url = format!("https://www.google.com/s2/favicons?domain={domain}&sz=32");
    let resp = ureq::get(&url).set("User-Agent", "InexLink/2.2").call().ok()?;
    let mut reader = resp.into_reader();
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut reader, &mut bytes).ok()?;
    if bytes.len() > 64 && bytes.len() < 128 * 1024 {
        let _ = fs::write(favicon_path(domain), &bytes);
        Some(bytes)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_urls_and_extracts_domains_safely() {
        assert_eq!(
            normalize_quick_url("github.com/inrwxyz").as_deref(),
            Some("https://github.com/inrwxyz")
        );
        assert_eq!(
            normalize_quick_url("https://www.youtube.com/watch?v=1").as_deref(),
            Some("https://www.youtube.com/watch?v=1")
        );
        assert_eq!(normalize_quick_url("javascript:alert(1)"), None);
        assert_eq!(normalize_quick_url("file:///c:/windows"), None);
        assert_eq!(normalize_quick_url("   "), None);
        assert_eq!(extract_domain("https://www.github.com/a/b"), "github.com");
    }

    #[test]
    fn formats_temp_bytes_concisely() {
        assert_eq!(format_bytes_short(0), "0 MB");
        assert_eq!(format_bytes_short(25 * 1024), "25 KB");
        assert_eq!(format_bytes_short(342 * 1024 * 1024), "342 MB");
        assert_eq!(format_bytes_short(2 * 1024 * 1024 * 1024), "2.0 GB");
    }

    #[test]
    fn formats_net_speeds_compactly() {
        assert_eq!(format_speed_pair(0.0, "↑"), ("0.0".to_string(), "↑ KB/s".to_string()));
        assert_eq!(format_speed_pair(43.3 * 1024.0, "↑"), ("43.3".to_string(), "↑ KB/s".to_string()));
        assert_eq!(format_speed_pair(1.4 * 1024.0 * 1024.0, "↓"), ("1.4".to_string(), "↓ MB/s".to_string()));
        assert_eq!(format_speed_short(28.0 * 1024.0 * 1024.0), "28M");
    }

    #[test]
    fn recorder_uses_windows_sound_recorder_aumid() {
        assert_eq!(
            RECORDER_LAUNCH_TARGET,
            "shell:AppsFolder\\Microsoft.WindowsSoundRecorder_8wekyb3d8bbwe!App"
        );
        assert!(!RECORDER_LAUNCH_TARGET.contains("ms-soundrecorder"));
    }
}
