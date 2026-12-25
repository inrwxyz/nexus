//! Native pure-Rust Smart Search (apps, folders, files, safe math & web fallback).
//! Runs lazily in the background when triggered from the edge toolbar with ~0% idle CPU.

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const MAX_INDEX_ENTRIES: usize = 6000;
const REFRESH_TTL: Duration = Duration::from_secs(300);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledBrowser {
    pub id: &'static str,
    pub label: &'static str,
    pub short: &'static str,
    pub path: PathBuf,
}

const BROWSER_CATALOG: &[(&str, &str, &str, &[&str])] = &[
    ("edge", "Edge", "E", &["Microsoft\\Edge\\Application\\msedge.exe"]),
    ("chrome", "Chrome", "C", &["Google\\Chrome\\Application\\chrome.exe"]),
    ("brave", "Brave", "B", &["BraveSoftware\\Brave-Browser\\Application\\brave.exe"]),
    ("firefox", "Firefox", "F", &["Mozilla Firefox\\firefox.exe"]),
    ("opera", "Opera", "O", &["Opera\\opera.exe", "Programs\\Opera\\opera.exe"]),
    ("vivaldi", "Vivaldi", "V", &["Vivaldi\\Application\\vivaldi.exe"]),
];

fn browser_roots() -> Vec<PathBuf> {
    ["PROGRAMFILES", "PROGRAMFILES(X86)", "LOCALAPPDATA"]
        .iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
        .collect()
}

pub fn detect_installed_browsers() -> Vec<InstalledBrowser> {
    let roots = browser_roots();
    BROWSER_CATALOG
        .iter()
        .filter_map(|&(id, label, short, rels)| {
            for r in &roots {
                for rel in rels {
                    let p = r.join(rel);
                    if p.is_file() {
                        return Some(InstalledBrowser { id, label, short, path: p });
                    }
                }
            }
            None
        })
        .collect()
}

pub fn browser_label(id: &str) -> &'static str {
    BROWSER_CATALOG
        .iter()
        .find(|&&(bid, _, _, _)| bid == id)
        .map(|&(_, label, _, _)| label)
        .unwrap_or("Default")
}

pub fn browser_short(id: &str) -> &'static str {
    BROWSER_CATALOG
        .iter()
        .find(|&&(bid, _, _, _)| bid == id)
        .map(|&(_, _, short, _)| short)
        .unwrap_or("◎")
}

pub fn open_url_in_browser(url: &str, browser_id: &str) -> bool {
    if !crate::safety::url_allowed(url) {
        return false;
    }
    if !browser_id.is_empty() {
        if let Some(b) = detect_installed_browsers().into_iter().find(|x| x.id == browser_id) {
            if Command::new(b.path).arg(url).spawn().is_ok() {
                return true;
            }
        }
    }
    Command::new("explorer.exe").arg(url).spawn().is_ok()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SmartKind {
    Math,
    App,
    Folder,
    File,
    Web,
}

#[derive(Clone, Debug)]
pub struct SmartItem {
    pub name: String,
    pub subtitle: String,
    pub target: String,
    pub kind: SmartKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct IndexEntry {
    name: String,
    name_lower: String,
    path: String,
    kind: SmartKind,
}

struct CachedIndex {
    entries: Vec<IndexEntry>,
    built_at: Option<Instant>,
    building: bool,
}

static INDEX: OnceLock<Mutex<CachedIndex>> = OnceLock::new();

fn state() -> &'static Mutex<CachedIndex> {
    INDEX.get_or_init(|| {
        Mutex::new(CachedIndex {
            entries: Vec::new(),
            built_at: None,
            building: false,
        })
    })
}

pub fn is_explicit_web_query(raw: &str) -> bool {
    let q = raw.trim();
    if q.is_empty() || q.contains(' ') {
        return false;
    }
    let low = q.to_ascii_lowercase();
    if low.starts_with("http://") || low.starts_with("https://") {
        return true;
    }
    if let Some((host, _)) = q.split_once('/') {
        return valid_domain_like(host);
    }
    valid_domain_like(q)
}

fn valid_domain_like(host: &str) -> bool {
    let Some((_, tld)) = host.rsplit_once('.') else {
        return false;
    };
    !host.starts_with('.')
        && tld.len() >= 2
        && tld.chars().all(|c| c.is_ascii_alphabetic())
        && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

pub fn resolve_web_url(raw: &str) -> String {
    let q = raw.trim();
    let low = q.to_ascii_lowercase();
    if low.starts_with("http://") || low.starts_with("https://") {
        return q.to_string();
    }
    if is_explicit_web_query(q) {
        return format!("https://{q}");
    }
    let mut enc = String::with_capacity(q.len() * 2);
    for b in q.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                enc.push(b as char);
            }
            b' ' => enc.push('+'),
            _ => enc.push_str(&format!("%{b:02X}")),
        }
    }
    format!("https://www.google.com/search?q={enc}")
}

fn should_skip_dir_name(name_lower: &str) -> bool {
    matches!(
        name_lower,
        "windows"
            | "$recycle.bin"
            | "system volume information"
            | "programdata"
            | "appdata"
            | "node_modules"
            | ".git"
            | "target"
            | ".cache"
            | "__pycache__"
            | "recovery"
            | "perflogs"
            | "$winreagent"
    ) || name_lower.starts_with('.')
}

fn is_skippable_app_name(name_lower: &str) -> bool {
    name_lower.contains("uninstall")
        || name_lower.starts_with("unins")
        || name_lower.contains("readme")
        || name_lower.contains("help")
        || name_lower.contains("manual")
        || name_lower.ends_with("_cli")
        || name_lower.ends_with("-cli")
        || name_lower.ends_with(".cli")
        || name_lower.contains("askpass")
        || name_lower.contains("ssh-proxy")
        || name_lower.contains("crashpad")
        || name_lower.contains("crashreporter")
}

fn push_unique(
    out: &mut Vec<IndexEntry>,
    seen: &mut HashSet<String>,
    name: String,
    path: String,
    kind: SmartKind,
) {
    if name.trim().is_empty() || path.trim().is_empty() || out.len() >= MAX_INDEX_ENTRIES {
        return;
    }
    let tag = match kind {
        SmartKind::App => "a",
        SmartKind::Folder => "d",
        _ => "f",
    };
    let key = format!("{tag}|{}", path.to_ascii_lowercase());
    if seen.insert(key) {
        let name_lower = name.to_ascii_lowercase();
        out.push(IndexEntry {
            name,
            name_lower,
            path,
            kind,
        });
    }
}

fn push_app_unique(
    out: &mut Vec<IndexEntry>,
    seen: &mut HashSet<String>,
    seen_names: &mut HashSet<String>,
    name: String,
    path: String,
) {
    let trimmed = name.trim();
    if trimmed.is_empty() || path.trim().is_empty() || out.len() >= MAX_INDEX_ENTRIES {
        return;
    }
    let nl = trimmed.to_ascii_lowercase();
    if !seen_names.insert(nl) {
        return;
    }
    push_unique(out, seen, trimmed.to_string(), path, SmartKind::App);
}

fn collect_shortcuts(
    dir: &Path,
    max_depth: usize,
    out: &mut Vec<IndexEntry>,
    seen: &mut HashSet<String>,
    seen_names: &mut HashSet<String>,
) {
    if !dir.is_dir() {
        return;
    }
    let mut queue = VecDeque::from([(dir.to_path_buf(), 0usize)]);
    while let Some((cur, depth)) = queue.pop_front() {
        if out.len() >= MAX_INDEX_ENTRIES {
            break;
        }
        let Ok(rd) = std::fs::read_dir(&cur) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                if depth < max_depth {
                    queue.push_back((p, depth + 1));
                }
                continue;
            }
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
            if !ext.eq_ignore_ascii_case("lnk") {
                continue;
            }
            let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("").trim();
            if stem.is_empty() || is_skippable_app_name(&stem.to_ascii_lowercase()) {
                continue;
            }
            push_app_unique(out, seen, seen_names, stem.to_string(), p.to_string_lossy().into_owned());
        }
    }
}

unsafe fn take_pwstr(pwstr: windows::core::PWSTR) -> Option<String> {
    if pwstr.is_null() {
        return None;
    }
    let text = pwstr.to_string().ok();
    windows::Win32::System::Com::CoTaskMemFree(Some(pwstr.0.cast()));
    text
}

fn collect_apps_folder(
    out: &mut Vec<IndexEntry>,
    seen: &mut HashSet<String>,
    seen_names: &mut HashSet<String>,
) {
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{
        BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, SHGetKnownFolderItem,
        KF_FLAG_DEFAULT, SIGDN_DESKTOPABSOLUTEPARSING, SIGDN_NORMALDISPLAY,
    };

    let com_ok = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() };
    let res: windows::core::Result<()> = (|| unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let enum_items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        loop {
            if out.len() >= MAX_INDEX_ENTRIES {
                break;
            }
            let mut batch: [Option<IShellItem>; 1] = [None];
            let mut fetched = 0u32;
            if enum_items.Next(&mut batch, Some(&mut fetched)).is_err() || fetched == 0 {
                break;
            }
            let Some(item) = batch[0].take() else {
                continue;
            };
            let Some(display) = item
                .GetDisplayName(SIGDN_NORMALDISPLAY)
                .ok()
                .and_then(|p| take_pwstr(p))
            else {
                continue;
            };
            let name = display.trim();
            if name.is_empty() || is_skippable_app_name(&name.to_ascii_lowercase()) {
                continue;
            }
            let Some(parsing) = item
                .GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING)
                .ok()
                .and_then(|p| take_pwstr(p))
            else {
                continue;
            };
            let raw = parsing.trim();
            if raw.is_empty() {
                continue;
            }
            let target = if raw.len() >= 6 && raw[..6].eq_ignore_ascii_case("shell:") {
                raw.to_string()
            } else {
                format!("shell:AppsFolder\\{raw}")
            };
            push_app_unique(out, seen, seen_names, name.to_string(), target);
        }
        Ok(())
    })();
    let _ = res;
    if com_ok {
        unsafe { CoUninitialize() };
    }
}

fn default_roots() -> (Vec<PathBuf>, Vec<(PathBuf, usize)>) {
    let mut shortcut_roots = Vec::new();
    let mut user_roots = Vec::new();

    if let Some(pd) = std::env::var_os("PROGRAMDATA") {
        shortcut_roots.push(PathBuf::from(pd).join("Microsoft\\Windows\\Start Menu\\Programs"));
    }
    if let Some(ad) = std::env::var_os("APPDATA") {
        shortcut_roots.push(PathBuf::from(ad).join("Microsoft\\Windows\\Start Menu\\Programs"));
    }
    if let Some(up) = std::env::var_os("USERPROFILE") {
        let base = PathBuf::from(up);
        shortcut_roots.push(base.join("Desktop"));
        for sub in ["Desktop", "Downloads", "Documents", "Pictures", "Videos", "Music"] {
            let p = base.join(sub);
            if p.is_dir() {
                user_roots.push((p, 3));
            }
        }
    }

    for letter in b'C'..=b'Z' {
        let root = PathBuf::from(format!("{}:\\", letter as char));
        if !root.is_dir() {
            continue;
        }
        let Ok(rd) = std::fs::read_dir(&root) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if !p.is_dir() {
                continue;
            }
            let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
            if name.is_empty()
                || should_skip_dir_name(&name)
                || matches!(name.as_str(), "users" | "program files" | "program files (x86)")
            {
                continue;
            }
            user_roots.push((p, 2));
        }
    }

    (shortcut_roots, user_roots)
}

fn build_index() -> Vec<IndexEntry> {
    let (shortcuts, users) = default_roots();
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut seen_names = HashSet::new();

    for sr in &shortcuts {
        collect_shortcuts(sr, 4, &mut out, &mut seen, &mut seen_names);
    }
    collect_apps_folder(&mut out, &mut seen, &mut seen_names);

    let mut queue: VecDeque<(PathBuf, usize, usize)> = VecDeque::new();
    for (root, max_depth) in &users {
        if root.is_dir() {
            if let Some(name) = root.file_name().and_then(|s| s.to_str()) {
                push_unique(&mut out, &mut seen, name.to_string(), root.to_string_lossy().into_owned(), SmartKind::Folder);
            }
            queue.push_back((root.clone(), 0, *max_depth));
        }
    }

    while let Some((dir, depth, max_depth)) = queue.pop_front() {
        if out.len() >= MAX_INDEX_ENTRIES {
            break;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            if out.len() >= MAX_INDEX_ENTRIES {
                break;
            }
            let p = entry.path();
            let Some(name) = p.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            let nl = name.to_ascii_lowercase();
            if p.is_dir() {
                if should_skip_dir_name(&nl) {
                    continue;
                }
                push_unique(&mut out, &mut seen, name.to_string(), p.to_string_lossy().into_owned(), SmartKind::Folder);
                if depth < max_depth {
                    queue.push_back((p, depth + 1, max_depth));
                }
            } else if p.is_file()
                && !(nl.ends_with(".tmp")
                    || nl.ends_with(".lnk")
                    || nl.ends_with(".dll")
                    || nl.ends_with(".sys")
                    || nl.ends_with(".drv")
                    || nl == "desktop.ini"
                    || nl == "thumbs.db")
            {
                push_unique(&mut out, &mut seen, name.to_string(), p.to_string_lossy().into_owned(), SmartKind::File);
            }
        }
    }
    out
}

pub fn warmup_async() {
    let should_spawn = match state().lock() {
        Ok(mut g) => {
            let stale = g.built_at.map(|t| t.elapsed() >= REFRESH_TTL).unwrap_or(true);
            if stale && !g.building {
                g.building = true;
                true
            } else {
                false
            }
        }
        Err(_) => false,
    };
    if should_spawn {
        std::thread::spawn(|| {
            let built = build_index();
            if let Ok(mut g) = state().lock() {
                g.entries = built;
                g.built_at = Some(Instant::now());
                g.building = false;
            }
        });
    }
}

fn rank_entries(entries: &[IndexEntry], query: &str, limit: usize) -> Vec<(IndexEntry, i32)> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let tokens: Vec<&str> = q.split_whitespace().collect();
    let mut scored = Vec::new();
    for e in entries {
        let stem = Path::new(&e.name_lower).file_stem().and_then(|s| s.to_str()).unwrap_or(&e.name_lower);
        let base = if e.name_lower == q || stem == q {
            1000
        } else if e.name_lower.starts_with(&q) || stem.starts_with(&q) {
            700
        } else if e.name_lower.split([' ', '-', '_', '.']).any(|w| w.starts_with(&q)) {
            500
        } else if tokens.len() > 1 && tokens.iter().all(|t| e.name_lower.contains(t)) {
            420
        } else if e.name_lower.contains(&q) {
            280
        } else {
            continue;
        };
        let bonus = match e.kind {
            SmartKind::App => 150,
            SmartKind::Folder => 50,
            _ => 0,
        };
        let penalty = (e.name.len().min(60) as i32) / 2;
        scored.push((e.clone(), base + bonus - penalty));
    }
    scored.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| a.0.name.len().cmp(&b.0.name.len()))
            .then_with(|| a.0.name_lower.cmp(&b.0.name_lower))
    });
    scored.truncate(limit);
    scored
}

pub fn search_sync(raw_query: &str, limit: usize) -> Vec<SmartItem> {
    let q = raw_query.trim();
    if q.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    if let Some(ans) = eval_math(q) {
        out.push(SmartItem {
            name: format!("= {ans}"),
            subtitle: format!("{q} · Press Enter to copy"),
            target: ans,
            kind: SmartKind::Math,
        });
    }

    let entries = {
        let cached = state()
            .lock()
            .ok()
            .map(|x| x.entries.clone())
            .unwrap_or_default();
        if cached.is_empty() {
            let built = build_index();
            if let Ok(mut g) = state().lock() {
                g.entries = built.clone();
                g.built_at = Some(Instant::now());
                g.building = false;
            }
            built
        } else {
            warmup_async();
            cached
        }
    };
    for (entry, _) in rank_entries(&entries, q, limit.saturating_sub(1).max(1)) {
        let subtitle = match entry.kind {
            SmartKind::App => "App".to_string(),
            SmartKind::Folder => format!("Folder · {}", shorten_path(&entry.path)),
            _ => shorten_path(&entry.path),
        };
        out.push(SmartItem {
            name: entry.name,
            subtitle,
            target: entry.path,
            kind: entry.kind,
        });
    }

    let web_url = resolve_web_url(q);
    let is_url = is_explicit_web_query(q);
    let web_item = SmartItem {
        name: if is_url { format!("Open {q}") } else { format!("Search \"{q}\"") },
        subtitle: if is_url { "Open URL in browser".to_string() } else { "Search web".to_string() },
        target: web_url,
        kind: SmartKind::Web,
    };
    if is_url {
        out.insert(0, web_item);
    } else {
        out.push(web_item);
    }
    out.truncate(limit);
    out
}

fn shorten_path(path: &str) -> String {
    if path.len() <= 38 {
        return path.to_string();
    }
    let tail: String = path.chars().rev().take(34).collect::<Vec<_>>().into_iter().rev().collect();
    format!("…{tail}")
}

pub fn is_valid_apps_folder_target(clean: &str) -> bool {
    if clean.len() <= 17 || !clean[..17].eq_ignore_ascii_case("shell:AppsFolder\\") {
        return false;
    }
    let suffix = &clean[17..];
    !suffix.is_empty()
        && !suffix.contains("..")
        && !suffix
            .chars()
            .any(|c| matches!(c, '\0' | '\r' | '\n' | '"' | '&' | '|' | ';' | '<' | '>'))
}

fn icon_cache_key(path: &str, kind: &SmartKind) -> String {
    match kind {
        SmartKind::App => format!("app:{}", path.to_ascii_lowercase()),
        SmartKind::Folder => "folder:default".to_string(),
        SmartKind::File => {
            let ext = Path::new(path)
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            if matches!(ext.as_str(), "exe" | "lnk" | "ico" | "url") {
                format!("path:{}", path.to_ascii_lowercase())
            } else if !ext.is_empty() {
                format!("ext:.{ext}")
            } else {
                "file:default".to_string()
            }
        }
        _ => String::new(),
    }
}

fn icon_cache() -> &'static Mutex<std::collections::HashMap<String, Option<(u32, u32, Vec<u8>)>>> {
    static C: OnceLock<Mutex<std::collections::HashMap<String, Option<(u32, u32, Vec<u8>)>>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}

/// Extracts a high-res 48x48 premultiplied BGRA icon via Windows Shell (`IShellItemImageFactory`).
/// Preserves true alpha transparency cleanly for browsers, AppsFolder apps, folders, and files.
pub fn resolve_shell_icon_pbgra(path: &str, kind: &SmartKind) -> Option<(u32, u32, Vec<u8>)> {
    let key = icon_cache_key(path, kind);
    if key.is_empty() || path.trim().is_empty() {
        return None;
    }
    if let Ok(g) = icon_cache().lock() {
        if let Some(hit) = g.get(&key) {
            return hit.clone();
        }
    }
    let extracted = extract_shell_item_pbgra(path, 48);
    if let Ok(mut g) = icon_cache().lock() {
        if g.len() > 300 {
            g.clear();
        }
        g.insert(key, extracted.clone());
    }
    extracted
}

fn extract_shell_item_pbgra(parsing_path: &str, size: i32) -> Option<(u32, u32, Vec<u8>)> {
    use windows::core::{Interface, PCWSTR};
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    };
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{
        IShellItem, IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK,
        SIIGBF_ICONONLY,
    };

    let wide: Vec<u16> = parsing_path.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let com_ok = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let res = (|| -> Option<(u32, u32, Vec<u8>)> {
            let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None).ok()?;
            let factory: IShellItemImageFactory = item.cast().ok()?;
            let sz = SIZE { cx: size, cy: size };
            let hbmp = factory
                .GetImage(sz, SIIGBF_ICONONLY)
                .or_else(|_| factory.GetImage(sz, SIIGBF_BIGGERSIZEOK))
                .ok()?;

            let mut bm = BITMAP::default();
            let got = GetObjectW(hbmp.into(), std::mem::size_of::<BITMAP>() as i32, Some((&mut bm as *mut BITMAP).cast()));
            let out = if got != 0 && bm.bmWidth > 0 && bm.bmHeight > 0 && bm.bmWidth <= 256 && bm.bmHeight <= 256 {
                let w = bm.bmWidth as u32;
                let h = bm.bmHeight as u32;
                let dc = CreateCompatibleDC(None);
                if dc.is_invalid() {
                    None
                } else {
                    let mut bi = BITMAPINFO {
                        bmiHeader: BITMAPINFOHEADER {
                            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                            biWidth: w as i32,
                            biHeight: -(h as i32),
                            biPlanes: 1,
                            biBitCount: 32,
                            biCompression: BI_RGB.0,
                            ..Default::default()
                        },
                        ..Default::default()
                    };
                    let mut px = vec![0u8; (w * h * 4) as usize];
                    let lines = GetDIBits(dc, hbmp, 0, h, Some(px.as_mut_ptr().cast()), &mut bi, DIB_RGB_COLORS);
                    let _ = DeleteDC(dc);
                    if lines > 0 {
                        if px.as_chunks::<4>().0.iter().all(|c| c[3] == 0) {
                            for c in px.as_chunks_mut::<4>().0 {
                                c[3] = 255;
                            }
                        } else {
                            // IShellItemImageFactory returns straight BGRA; premultiply once for D2D.
                            for c in px.as_chunks_mut::<4>().0 {
                                let a = c[3] as u16;
                                c[0] = ((c[0] as u16 * a) / 255) as u8;
                                c[1] = ((c[1] as u16 * a) / 255) as u8;
                                c[2] = ((c[2] as u16 * a) / 255) as u8;
                            }
                        }
                        Some((w, h, px))
                    } else {
                        None
                    }
                }
            } else {
                None
            };
            let _ = DeleteObject(hbmp.into());
            out
        })();
        if com_ok {
            CoUninitialize();
        }
        res
    }
}

pub fn launch_item(item: &SmartItem) -> bool {
    launch_item_in(item, "")
}

pub fn launch_item_in(item: &SmartItem, browser_id: &str) -> bool {
    match item.kind {
        SmartKind::Math => {
            crate::modules::circle_search::copy_circle_text(item.target.clone());
            true
        }
        SmartKind::Web => open_url_in_browser(&item.target, browser_id),
        SmartKind::App => {
            let clean = item.target.trim();
            if is_valid_apps_folder_target(clean) || Path::new(clean).exists() {
                Command::new("explorer.exe").arg(clean).spawn().is_ok()
            } else {
                false
            }
        }
        SmartKind::Folder | SmartKind::File => {
            let clean = item.target.trim();
            if Path::new(clean).exists() {
                Command::new("explorer.exe").arg(clean).spawn().is_ok()
            } else {
                false
            }
        }
    }
}

// Pure-Rust safe arithmetic evaluator (no scripting/shell).
#[derive(Clone, Copy, PartialEq)]
enum Tok {
    Num(f64),
    Plus,
    Minus,
    Mul,
    Div,
    LParen,
    RParen,
}

fn tokenize(s: &str) -> Option<(Vec<Tok>, bool)> {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut has_op = false;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        match b {
            b'+' => { out.push(Tok::Plus); has_op = true; i += 1; }
            b'-' => {
                out.push(Tok::Minus);
                let unary = out.len() == 1
                    || matches!(out.get(out.len().wrapping_sub(2)), Some(Tok::Plus | Tok::Minus | Tok::Mul | Tok::Div | Tok::LParen));
                if !unary { has_op = true; }
                i += 1;
            }
            b'*' | b'x' | b'X' => { out.push(Tok::Mul); has_op = true; i += 1; }
            b'/' => { out.push(Tok::Div); has_op = true; i += 1; }
            b'(' => { out.push(Tok::LParen); i += 1; }
            b')' => { out.push(Tok::RParen); i += 1; }
            b'0'..=b'9' | b'.' => {
                let start = i;
                let mut dots = 0;
                while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                    if bytes[i] == b'.' { dots += 1; }
                    i += 1;
                }
                if dots > 1 { return None; }
                let mut num: f64 = s[start..i].parse().ok()?;
                if i < bytes.len() && bytes[i] == b'%' {
                    num /= 100.0;
                    has_op = true;
                    i += 1;
                }
                out.push(Tok::Num(num));
            }
            _ => return None,
        }
    }
    Some((out, has_op))
}

struct Parser<'a> {
    toks: &'a [Tok],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<Tok> { self.toks.get(self.pos).copied() }
    fn parse_expr(&mut self) -> Option<f64> {
        let mut lhs = self.parse_term()?;
        while let Some(tok) = self.peek() {
            match tok {
                Tok::Plus => { self.pos += 1; lhs += self.parse_term()?; }
                Tok::Minus => { self.pos += 1; lhs -= self.parse_term()?; }
                _ => break,
            }
        }
        Some(lhs)
    }
    fn parse_term(&mut self) -> Option<f64> {
        let mut lhs = self.parse_factor()?;
        while let Some(tok) = self.peek() {
            match tok {
                Tok::Mul => { self.pos += 1; lhs *= self.parse_factor()?; }
                Tok::Div => {
                    self.pos += 1;
                    let rhs = self.parse_factor()?;
                    if rhs == 0.0 { return None; }
                    lhs /= rhs;
                }
                _ => break,
            }
        }
        Some(lhs)
    }
    fn parse_factor(&mut self) -> Option<f64> {
        match self.peek()? {
            Tok::Num(n) => { self.pos += 1; Some(n) }
            Tok::Minus => { self.pos += 1; Some(-self.parse_factor()?) }
            Tok::Plus => { self.pos += 1; self.parse_factor() }
            Tok::LParen => {
                self.pos += 1;
                let v = self.parse_expr()?;
                if self.peek() != Some(Tok::RParen) { return None; }
                self.pos += 1;
                Some(v)
            }
            _ => None,
        }
    }
}

pub fn eval_math(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 80 { return None; }
    let (toks, has_op) = tokenize(trimmed)?;
    if !has_op || toks.is_empty() { return None; }
    let mut p = Parser { toks: &toks, pos: 0 };
    let val = p.parse_expr()?;
    if p.pos != toks.len() || !val.is_finite() { return None; }
    let rounded = (val * 1_000_000.0).round() / 1_000_000.0;
    let clean = if rounded.abs() < 1e-9 { 0.0 } else { rounded };
    if clean.fract().abs() < 1e-9 && clean.abs() < 1e15 {
        Some(format!("{}", clean.round() as i64))
    } else {
        Some(format!("{clean:.6}").trim_end_matches('0').trim_end_matches('.').to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_math_and_resolves_urls() {
        assert_eq!(eval_math("250 * 12 + 40").as_deref(), Some("3040"));
        assert_eq!(eval_math("20% * 150").as_deref(), Some("30"));
        assert_eq!(eval_math("10 / 0"), None);
        assert_eq!(resolve_web_url("github.com"), "https://github.com");
        assert!(resolve_web_url("hello world").starts_with("https://www.google.com/search?q="));
    }

    #[test]
    fn rejects_unsafe_apps_folder_targets() {
        assert!(is_valid_apps_folder_target(r"shell:AppsFolder\SpotifyAB.SpotifyMusic!Spotify"));
        assert!(!is_valid_apps_folder_target(r"shell:AppsFolder\..\bad.exe"));
        assert!(!is_valid_apps_folder_target(r"shell:AppsFolder\foo&calc"));
    }
}
