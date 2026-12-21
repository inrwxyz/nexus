//! Browser executable discovery, offline profile resolution (Chromium + Firefox), and tab navigation shortcuts.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

#[cfg(target_os = "windows")]
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE,
    KEY_READ,
};
#[cfg(target_os = "windows")]
use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW};

use crate::safety::url_allowed;
use crate::wake_word::{norm, score};
use crate::window_mgr::{list_windows, Win};

pub use crate::browser_tabs::{classify_tab_action, execute_tab_action, BrowserTabAction};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum BrowserKind {
    Chrome,
    Edge,
    Brave,
    Firefox,
    Opera,
    Vivaldi,
    Arc,
    Thorium,
    Waterfox,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowserProfile {
    pub id: String,
    pub name: String,
    pub shortcut_name: String,
    pub gaia_name: String,
    pub is_first: bool,
}

struct BrowserSpec {
    kind: BrowserKind,
    id: &'static str,
    stem: &'static str,
    aliases: &'static [&'static str],
    incognito_arg: &'static str,
    chromium_user_data_local: Option<&'static str>,
    gecko_ini_roaming: Option<&'static str>,
    install_rel_paths: &'static [(&'static str, &'static str)],
}

const SPECS: &[BrowserSpec] = &[
    BrowserSpec {
        kind: BrowserKind::Chrome,
        id: "chrome",
        stem: "chrome",
        aliases: &["google chrome", "chrome"],
        incognito_arg: "--incognito",
        chromium_user_data_local: Some(r"Google\Chrome\User Data"),
        gecko_ini_roaming: None,
        install_rel_paths: &[
            ("ProgramFiles", r"Google\Chrome\Application\chrome.exe"),
            ("ProgramFiles(x86)", r"Google\Chrome\Application\chrome.exe"),
            ("LOCALAPPDATA", r"Google\Chrome\Application\chrome.exe"),
        ],
    },
    BrowserSpec {
        kind: BrowserKind::Edge,
        id: "msedge",
        stem: "msedge",
        aliases: &["microsoft edge", "msedge", "edge"],
        incognito_arg: "--inprivate",
        chromium_user_data_local: Some(r"Microsoft\Edge\User Data"),
        gecko_ini_roaming: None,
        install_rel_paths: &[
            ("ProgramFiles(x86)", r"Microsoft\Edge\Application\msedge.exe"),
            ("ProgramFiles", r"Microsoft\Edge\Application\msedge.exe"),
            ("LOCALAPPDATA", r"Microsoft\Edge\Application\msedge.exe"),
        ],
    },
    BrowserSpec {
        kind: BrowserKind::Brave,
        id: "brave",
        stem: "brave",
        aliases: &["brave browser", "brave"],
        incognito_arg: "--incognito",
        chromium_user_data_local: Some(r"BraveSoftware\Brave-Browser\User Data"),
        gecko_ini_roaming: None,
        install_rel_paths: &[
            ("ProgramFiles", r"BraveSoftware\Brave-Browser\Application\brave.exe"),
            ("ProgramFiles(x86)", r"BraveSoftware\Brave-Browser\Application\brave.exe"),
            ("LOCALAPPDATA", r"BraveSoftware\Brave-Browser\Application\brave.exe"),
        ],
    },
    BrowserSpec {
        kind: BrowserKind::Firefox,
        id: "firefox",
        stem: "firefox",
        aliases: &["mozilla firefox", "firefox"],
        incognito_arg: "-private-window",
        chromium_user_data_local: None,
        gecko_ini_roaming: Some(r"Mozilla\Firefox\profiles.ini"),
        install_rel_paths: &[
            ("ProgramFiles", r"Mozilla Firefox\firefox.exe"),
            ("ProgramFiles(x86)", r"Mozilla Firefox\firefox.exe"),
            ("LOCALAPPDATA", r"Mozilla Firefox\firefox.exe"),
        ],
    },
    BrowserSpec {
        kind: BrowserKind::Opera,
        id: "opera",
        stem: "opera",
        aliases: &["opera gx", "opera"],
        incognito_arg: "--private",
        chromium_user_data_local: None,
        gecko_ini_roaming: None,
        install_rel_paths: &[
            ("LOCALAPPDATA", r"Programs\Opera\opera.exe"),
            ("LOCALAPPDATA", r"Programs\Opera GX\opera.exe"),
            ("ProgramFiles", r"Opera\opera.exe"),
        ],
    },
    BrowserSpec {
        kind: BrowserKind::Vivaldi,
        id: "vivaldi",
        stem: "vivaldi",
        aliases: &["vivaldi"],
        incognito_arg: "--incognito",
        chromium_user_data_local: Some(r"Vivaldi\User Data"),
        gecko_ini_roaming: None,
        install_rel_paths: &[
            ("LOCALAPPDATA", r"Vivaldi\Application\vivaldi.exe"),
            ("ProgramFiles", r"Vivaldi\Application\vivaldi.exe"),
        ],
    },
    BrowserSpec {
        kind: BrowserKind::Thorium,
        id: "thorium",
        stem: "thorium",
        aliases: &["thorium"],
        incognito_arg: "--incognito",
        chromium_user_data_local: Some(r"Thorium\User Data"),
        gecko_ini_roaming: None,
        install_rel_paths: &[("LOCALAPPDATA", r"Thorium\Application\thorium.exe")],
    },
    BrowserSpec {
        kind: BrowserKind::Arc,
        id: "arc",
        stem: "arc",
        aliases: &["arc browser"],
        incognito_arg: "--incognito",
        chromium_user_data_local: None,
        gecko_ini_roaming: None,
        install_rel_paths: &[],
    },
    BrowserSpec {
        kind: BrowserKind::Waterfox,
        id: "waterfox",
        stem: "waterfox",
        aliases: &["waterfox"],
        incognito_arg: "-private-window",
        chromium_user_data_local: None,
        gecko_ini_roaming: Some(r"Waterfox\profiles.ini"),
        install_rel_paths: &[("ProgramFiles", r"Waterfox\waterfox.exe")],
    },
];

impl BrowserKind {
    fn spec(self) -> &'static BrowserSpec {
        SPECS
            .iter()
            .find(|s| s.kind == self)
            .expect("every BrowserKind has a BrowserSpec")
    }

    pub fn id(self) -> &'static str {
        self.spec().id
    }

    pub fn exe_stem(self) -> &'static str {
        self.spec().stem
    }

    pub fn is_gecko(self) -> bool {
        matches!(self, BrowserKind::Firefox | BrowserKind::Waterfox)
    }

    pub fn from_service(s: &str) -> Option<Self> {
        match s {
            "chrome" => Some(Self::Chrome),
            "msedge" | "edge" => Some(Self::Edge),
            "brave" => Some(Self::Brave),
            "firefox" => Some(Self::Firefox),
            "opera" => Some(Self::Opera),
            "vivaldi" => Some(Self::Vivaldi),
            "thorium" => Some(Self::Thorium),
            "arc" => Some(Self::Arc),
            "waterfox" => Some(Self::Waterfox),
            _ => None,
        }
    }

    pub fn from_prog_id(prog_id: &str) -> Option<Self> {
        let low = prog_id.to_ascii_lowercase();
        if low.contains("chrome") {
            Some(Self::Chrome)
        } else if low.contains("msedge") || low.contains("edge") {
            Some(Self::Edge)
        } else if low.contains("firefox") {
            Some(Self::Firefox)
        } else if low.contains("brave") {
            Some(Self::Brave)
        } else if low.contains("opera") {
            Some(Self::Opera)
        } else if low.contains("vivaldi") {
            Some(Self::Vivaldi)
        } else if low.contains("thorium") {
            Some(Self::Thorium)
        } else if low.contains("waterfox") {
            Some(Self::Waterfox)
        } else if low.contains("arc") {
            Some(Self::Arc)
        } else {
            None
        }
    }
}

pub fn is_browser_stem(stem: &str) -> bool {
    let s = norm(stem);
    SPECS.iter().any(|sp| sp.stem == s)
}

/// Returns true if a browser HWND title is only a startup profile chooser rather than a content tab.
pub fn is_picker_window_title(title: &str) -> bool {
    let t = norm(title);
    matches!(
        t.as_str(),
        "" | "chrome"
            | "google chrome"
            | "who s using chrome"
            | "choose your chrome profile"
            | "microsoft edge"
            | "edge"
            | "firefox"
            | "mozilla firefox"
            | "firefox choose user profile"
            | "choose user profile"
            | "brave"
            | "vivaldi"
    ) || t.contains("choose user profile")
        || t.contains("who s using")
}

fn strip_trailing_digits_key(key: &str) -> (&str, u32) {
    let mut split = key.len();
    for (idx, c) in key.char_indices().rev() {
        if c.is_ascii_digit() {
            split = idx;
        } else {
            break;
        }
    }
    let prefix = key[..split].trim();
    let num = key[split..].parse::<u32>().unwrap_or(u32::MAX);
    (prefix, num)
}

/// Parses Chromium `Local State` JSON (`profile.info_cache` + `profile.profiles_order`) into
/// ordered profiles, placing the user's first startup profile at index 0.
pub fn parse_chromium_local_state(json_str: &str) -> Vec<BrowserProfile> {
    let Ok(root) = serde_json::from_str::<Value>(json_str) else {
        return Vec::new();
    };
    let Some(profile_obj) = root.get("profile").and_then(Value::as_object) else {
        return Vec::new();
    };
    let Some(cache) = profile_obj.get("info_cache").and_then(Value::as_object) else {
        return Vec::new();
    };

    let mut ordered_keys: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let push_key = |k: &str, out: &mut Vec<String>, s: &mut HashSet<String>| {
        if !matches!(k, "Guest Profile" | "System Profile")
            && cache.contains_key(k)
            && s.insert(k.to_string())
        {
            out.push(k.to_string());
        }
    };

    if let Some(arr) = profile_obj.get("profiles_order").and_then(Value::as_array) {
        for item in arr {
            if let Some(k) = item.as_str() {
                push_key(k, &mut ordered_keys, &mut seen);
            }
        }
    }

    if ordered_keys.is_empty() && cache.contains_key("Default") {
        push_key("Default", &mut ordered_keys, &mut seen);
    }

    if let Some(arr) = profile_obj.get("last_active_profiles").and_then(Value::as_array) {
        for item in arr {
            if let Some(k) = item.as_str() {
                push_key(k, &mut ordered_keys, &mut seen);
            }
        }
    }

    if let Some(last_used) = profile_obj.get("last_used").and_then(Value::as_str) {
        push_key(last_used, &mut ordered_keys, &mut seen);
    }

    let mut rest: Vec<String> = cache
        .keys()
        .filter(|k| !matches!(k.as_str(), "Guest Profile" | "System Profile") && !seen.contains(*k))
        .cloned()
        .collect();
    rest.sort_by(|a, b| {
        let a_default = a == "Default";
        let b_default = b == "Default";
        b_default.cmp(&a_default).then_with(|| {
            let (ap, an) = strip_trailing_digits_key(a);
            let (bp, bn) = strip_trailing_digits_key(b);
            ap.cmp(bp).then(an.cmp(&bn)).then(a.cmp(b))
        })
    });
    for k in rest {
        ordered_keys.push(k);
    }

    ordered_keys
        .into_iter()
        .enumerate()
        .filter_map(|(idx, id)| {
            let entry = cache.get(&id)?.as_object()?;
            let s = |field: &str| {
                entry
                    .get(field)
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string()
            };
            Some(BrowserProfile {
                name: s("name"),
                shortcut_name: s("shortcut_name"),
                gaia_name: s("gaia_name"),
                id,
                is_first: idx == 0,
            })
        })
        .collect()
}

/// Parses Mozilla `profiles.ini` (Firefox / Waterfox), keeping all user profiles and moving the
/// install-default or `[Profile0]` entry to index 0 (`is_first = true`).
pub fn parse_firefox_profiles_ini(ini_str: &str) -> Vec<BrowserProfile> {
    let mut section = String::new();
    let mut sections: Vec<(String, HashMap<String, String>)> = Vec::new();
    let mut cur_map: HashMap<String, String> = HashMap::new();

    for raw_line in ini_str.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') && line.len() >= 2 {
            if !section.is_empty() {
                sections.push((std::mem::take(&mut section), std::mem::take(&mut cur_map)));
            }
            section = line[1..line.len() - 1].trim().to_string();
        } else if let Some((k, v)) = line.split_once('=') {
            cur_map.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    if !section.is_empty() {
        sections.push((section, cur_map));
    }

    let mut install_defaults: Vec<String> = Vec::new();
    let mut raw_profiles: Vec<(BrowserProfile, String, bool)> = Vec::new();

    for (sec_name, map) in sections {
        if sec_name.starts_with("Install") {
            if let Some(def_path) = map.get("Default") {
                let npath = def_path.replace('\\', "/").to_ascii_lowercase();
                if !npath.is_empty() {
                    install_defaults.push(npath);
                }
            }
            continue;
        }
        if sec_name.starts_with("Profile") {
            let name = map.get("Name").map(|s| s.trim()).unwrap_or("");
            if name.is_empty() {
                continue;
            }
            let path_val = map
                .get("Path")
                .map(|s| s.replace('\\', "/").to_ascii_lowercase())
                .unwrap_or_default();
            let marked_default = map.get("Default").map(|v| v == "1").unwrap_or(false);
            raw_profiles.push((
                BrowserProfile {
                    id: name.to_string(),
                    name: name.to_string(),
                    shortcut_name: path_val.clone(),
                    gaia_name: String::new(),
                    is_first: false,
                },
                path_val,
                marked_default,
            ));
        }
    }

    if raw_profiles.is_empty() {
        return Vec::new();
    }

    let first_idx = raw_profiles
        .iter()
        .position(|(_, path, _)| !path.is_empty() && install_defaults.iter().any(|d| d == path))
        .or_else(|| raw_profiles.iter().position(|(_, _, def)| *def))
        .unwrap_or(0);

    let mut profiles: Vec<BrowserProfile> = raw_profiles.into_iter().map(|(p, _, _)| p).collect();
    if first_idx != 0 {
        let first = profiles.remove(first_idx);
        profiles.insert(0, first);
    }
    profiles[0].is_first = true;
    profiles
}

fn clean_profile_query(raw: &str) -> String {
    let n = norm(raw);
    let words: Vec<&str> = n.split_whitespace().collect();
    let mut start = 0usize;
    let mut end = words.len();
    while start < end
        && matches!(
            words[start],
            "profile" | "profiles" | "account" | "user" | "browser" | "open" | "switch"
                | "focus" | "show" | "launch" | "start" | "run" | "to" | "on" | "in" | "at"
                | "using" | "with" | "the" | "a" | "an" | "my" | "use" | "e" | "te"
        )
    {
        start += 1;
    }
    while end > start
        && matches!(
            words[end - 1],
            "profile" | "profiles" | "account" | "user" | "browser" | "please" | "kholo"
                | "karo" | "koro" | "dao" | "er" | "ka" | "wala" | "e" | "te"
        )
    {
        end -= 1;
    }
    words[start..end].join(" ")
}

fn phonetic_skeleton(word: &str) -> String {
    let replaced = word
        .replace("ph", "f")
        .replace("heart", "hart")
        .replace("ee", "i")
        .replace("ea", "a")
        .replace("oo", "u");
    let mut out = String::with_capacity(replaced.len());
    let chars: Vec<char> = replaced.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        // Drop silent 'h' before/after consonants (e.g. "jaht" -> "jat", "hart" keeps leading 'h')
        if c == 'h' && i > 0 {
            continue;
        }
        if out.ends_with(c) {
            continue;
        }
        out.push(c);
    }
    out
}

fn profile_match_score(query: &str, cand: &str) -> f64 {
    let q = norm(query);
    let c = norm(cand);
    if q.is_empty() || c.is_empty() {
        return 0.0;
    }
    if q == c {
        return 1.0;
    }

    let q_ns: String = q.chars().filter(|ch| !ch.is_whitespace()).collect();
    let c_ns: String = c.chars().filter(|ch| !ch.is_whitespace()).collect();
    if !q_ns.is_empty() && q_ns == c_ns {
        return 0.99;
    }

    let mut best = score(&q, &c).min(0.97);
    if q.len() >= 2 && c.split_whitespace().any(|w| w == q) {
        best = best.max(0.96);
    }

    let qw: Vec<&str> = q.split_whitespace().collect();
    let cw: Vec<&str> = c.split_whitespace().collect();
    if qw.len() >= 2 && qw.len() == cw.len() {
        let word_sum: f64 = qw
            .iter()
            .zip(cw.iter())
            .map(|(a, b)| {
                if a == b {
                    1.0
                } else {
                    let s1 = strsim::jaro_winkler(a, b);
                    let pa = phonetic_skeleton(a);
                    let pb = phonetic_skeleton(b);
                    let s2 = if pa == pb && !pa.is_empty() {
                        0.93
                    } else {
                        strsim::jaro_winkler(&pa, &pb) * 0.92
                    };
                    s1.max(s2)
                }
            })
            .sum();
        let mean = word_sum / qw.len() as f64;
        if qw[0] == cw[0] && mean >= 0.78 {
            best = best.max(mean);
        }
    }

    best
}

fn candidate_strings(p: &BrowserProfile) -> Vec<String> {
    let mut cands = Vec::with_capacity(6);
    for raw in [&p.name, &p.shortcut_name, &p.gaia_name, &p.id] {
        if !raw.is_empty() {
            cands.push(raw.clone());
        }
    }
    if let Some(open) = p.shortcut_name.find('(') {
        if let Some(close) = p.shortcut_name[open + 1..].find(')') {
            let inner = p.shortcut_name[open + 1..open + 1 + close].trim();
            if !inner.is_empty() {
                cands.push(inner.to_string());
            }
        }
    }
    cands
}

/// Resolves a spoken profile phrase (name, shortcut suffix, `"first"`, `"second"`, etc.) against `profiles`.
pub fn resolve_profile<'a>(
    profiles: &'a [BrowserProfile],
    raw_query: &str,
) -> Option<&'a BrowserProfile> {
    if profiles.is_empty() {
        return None;
    }
    let clean = clean_profile_query(raw_query);
    if clean.is_empty() {
        return None;
    }

    match clean.as_str() {
        "first" | "1st" | "1" | "primary" | "main" => return profiles.first(),
        "second" | "2nd" | "2" => return profiles.get(1),
        "third" | "3rd" | "3" => return profiles.get(2),
        "fourth" | "4th" | "4" => return profiles.get(3),
        _ => {}
    }

    let mut best_idx = None;
    let mut best_sc = 0.0f64;
    for (i, p) in profiles.iter().enumerate() {
        for cand in candidate_strings(p) {
            let sc = profile_match_score(&clean, &cand);
            if sc > best_sc {
                best_sc = sc;
                best_idx = Some(i);
            }
        }
    }

    if best_sc >= 0.78 {
        best_idx.and_then(|i| profiles.get(i))
    } else if clean == "default" {
        profiles.first()
    } else {
        None
    }
}

pub fn load_profiles(kind: BrowserKind) -> Vec<BrowserProfile> {
    let spec = kind.spec();
    if let Some(rel) = spec.chromium_user_data_local {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let path = PathBuf::from(local).join(rel).join("Local State");
            if let Ok(raw) = std::fs::read_to_string(path) {
                return parse_chromium_local_state(&raw);
            }
        }
    }
    if let Some(rel) = spec.gecko_ini_roaming {
        if let Ok(appdata) = std::env::var("APPDATA") {
            let path = PathBuf::from(appdata).join(rel);
            if let Ok(raw) = std::fs::read_to_string(path) {
                return parse_firefox_profiles_ini(&raw);
            }
        }
    }
    if kind == BrowserKind::Arc {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let pkgs = PathBuf::from(local).join("Packages");
            if let Ok(entries) = std::fs::read_dir(pkgs) {
                for entry in entries.flatten() {
                    let fname = entry.file_name().to_string_lossy().to_string();
                    if fname.starts_with("TheBrowserCompany.Arc_") {
                        let path = entry.path().join(r"LocalCache\Local\Arc\User Data\Local State");
                        if let Ok(raw) = std::fs::read_to_string(path) {
                            return parse_chromium_local_state(&raw);
                        }
                    }
                }
            }
        }
    }
    Vec::new()
}

#[cfg(target_os = "windows")]
fn reg_read_sz(root: HKEY, subkey: &str, value_name: Option<&str>) -> Option<String> {
    let sub_w: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let val_w: Option<Vec<u16>> =
        value_name.map(|v| v.encode_utf16().chain(std::iter::once(0)).collect());

    unsafe {
        let mut hkey: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(root, sub_w.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return None;
        }
        let val_ptr = val_w.as_ref().map(|v| v.as_ptr()).unwrap_or(std::ptr::null());
        let mut bytes: u32 = 0;
        let rc = RegQueryValueExW(
            hkey,
            val_ptr,
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut bytes,
        );
        if rc != 0 || bytes < 2 {
            RegCloseKey(hkey);
            return None;
        }
        let mut buf = vec![0u16; (bytes as usize).div_ceil(2)];
        let rc2 = RegQueryValueExW(
            hkey,
            val_ptr,
            std::ptr::null(),
            std::ptr::null_mut(),
            buf.as_mut_ptr() as *mut u8,
            &mut bytes,
        );
        RegCloseKey(hkey);
        if rc2 != 0 {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..len]))
    }
}

#[cfg(not(target_os = "windows"))]
fn reg_read_sz(_root: isize, _subkey: &str, _value_name: Option<&str>) -> Option<String> {
    None
}

pub fn default_system_browser() -> Option<BrowserKind> {
    #[cfg(target_os = "windows")]
    {
        let prog_id = reg_read_sz(
            HKEY_CURRENT_USER,
            r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice",
            Some("ProgId"),
        )?;
        BrowserKind::from_prog_id(&prog_id)
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

pub fn resolve_browser_exe(kind: BrowserKind) -> Option<PathBuf> {
    if let Some((_, full)) = crate::app_launcher::find_running_browser_exe(Some(kind.exe_stem())) {
        let p = PathBuf::from(full);
        if p.exists() {
            return Some(p);
        }
    }

    #[cfg(target_os = "windows")]
    {
        let subkey = format!(
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{}.exe",
            kind.exe_stem()
        );
        for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
            if let Some(raw) = reg_read_sz(root, &subkey, None) {
                let cleaned = raw.trim().trim_matches('"');
                let p = PathBuf::from(cleaned);
                if p.exists() {
                    return Some(p);
                }
            }
        }
    }

    for &(env_var, rel) in kind.spec().install_rel_paths {
        if let Ok(base) = std::env::var(env_var) {
            let p = PathBuf::from(base).join(rel);
            if p.exists() {
                return Some(p);
            }
        }
    }

    None
}

/// Finds a foreground browser window only if it is an actual browsing window (not a startup profile picker).
fn active_foreground_content_browser() -> Option<(BrowserKind, String)> {
    let (run_stem, full) = crate::app_launcher::foreground_browser_exe()?;
    let kind = BrowserKind::from_service(&run_stem)?;
    let wins = list_windows();
    if let Some(w) = wins.first() {
        if norm(&w.exe) == run_stem && is_picker_window_title(&w.title) {
            return None;
        }
    }
    Some((kind, full))
}

fn focus_running_browser(target: Option<BrowserKind>) -> bool {
    let wins = list_windows();
    let found: Option<&Win> = wins.iter().find(|w| {
        if is_picker_window_title(&w.title) {
            return false;
        }
        let stem = norm(&w.exe);
        match target {
            Some(k) => stem == k.exe_stem(),
            None => is_browser_stem(&stem),
        }
    });
    if let Some(w) = found {
        #[cfg(target_os = "windows")]
        unsafe {
            ShowWindow(w.hwnd, if IsIconic(w.hwnd) != 0 { SW_RESTORE } else { SW_SHOW });
            SetForegroundWindow(w.hwnd);
        }
        return true;
    }
    false
}

fn spawn_browser_urls(
    kind: BrowserKind,
    exe: &Path,
    profile_arg: Option<&str>,
    urls: &[String],
    incognito: bool,
) -> bool {
    let mut cmd = Command::new(exe);
    if let Some(prof) = profile_arg {
        if kind.is_gecko() {
            cmd.arg("-P").arg(prof);
        } else {
            cmd.arg(format!("--profile-directory={prof}"));
        }
    }
    if incognito {
        cmd.arg(kind.spec().incognito_arg);
    }
    for target_url in urls {
        if !url_allowed(target_url) {
            return false;
        }
        if kind.is_gecko() {
            cmd.arg("-new-tab").arg(target_url);
        } else {
            cmd.arg(target_url);
        }
    }
    cmd.spawn().is_ok()
}

/// Launches a browser with the requested profile, or automatically selects its first profile so
/// Chromium/Firefox startup profile pickers never block execution.
pub fn launch_browser_with_profile(
    kind: BrowserKind,
    profile_query: Option<&str>,
    url: Option<&str>,
    incognito: bool,
) -> bool {
    let owned: Vec<String> = url.map(|u| vec![u.to_string()]).unwrap_or_default();
    launch_browser_with_urls(kind, profile_query, &owned, incognito)
}

fn launch_browser_with_urls(
    kind: BrowserKind,
    profile_query: Option<&str>,
    urls: &[String],
    incognito: bool,
) -> bool {
    let Some(exe) = resolve_browser_exe(kind) else {
        if !urls.is_empty() {
            let mut ok = false;
            for u in urls {
                if url_allowed(u) && Command::new("explorer.exe").arg(u).spawn().is_ok() {
                    ok = true;
                }
            }
            return ok;
        }
        return false;
    };

    let profiles = load_profiles(kind);
    let chosen_profile = if let Some(pq) = profile_query {
        resolve_profile(&profiles, pq)
            .or_else(|| profiles.first())
            .map(|p| p.id.clone())
    } else {
        profiles.first().map(|p| p.id.clone())
    };

    let summary = if urls.is_empty() {
        "(open window)".to_string()
    } else {
        urls.join(", ")
    };
    if let Some(ref p) = chosen_profile {
        println!("🌐 Browser: {} | profile: {} | urls: {}", kind.id(), p, summary);
    } else {
        println!("🌐 Browser: {} | urls: {}", kind.id(), summary);
    }

    spawn_browser_urls(kind, &exe, chosen_profile.as_deref(), urls, incognito)
}

/// Opens one or more URLs as tabs inside ONE browser window (zero race-spawned duplicate windows).
pub fn open_urls_with_profile(service: &str, profile: Option<&str>, urls: &[String]) -> bool {
    if urls.is_empty() || urls.iter().any(|u| !url_allowed(u)) {
        return false;
    }

    if let Some(prof_q) = profile {
        let kind = BrowserKind::from_service(service)
            .or_else(|| active_foreground_content_browser().map(|(k, _)| k))
            .or_else(default_system_browser)
            .unwrap_or(BrowserKind::Chrome);
        return launch_browser_with_urls(kind, Some(prof_q), urls, false);
    }

    if service == "active_browser" {
        if let Some((fg_kind, full_path)) = active_foreground_content_browser() {
            return spawn_browser_urls(fg_kind, Path::new(&full_path), None, urls, false);
        }
        if let Some((stem, full_path)) = crate::app_launcher::find_running_browser_exe(None) {
            if let Some(k) = BrowserKind::from_service(&stem) {
                return spawn_browser_urls(k, Path::new(&full_path), None, urls, false);
            }
        }
    }

    if service == "google" {
        if let Some((fg_kind, full_path)) = active_foreground_content_browser() {
            return spawn_browser_urls(fg_kind, Path::new(&full_path), None, urls, false);
        }
        if let Some(def_kind) = default_system_browser() {
            return launch_browser_with_urls(def_kind, None, urls, false);
        }
        return urls
            .iter()
            .all(|u| Command::new("explorer.exe").arg(u).spawn().is_ok());
    }

    if let Some(kind) = BrowserKind::from_service(service) {
        if let Some((fg_kind, full_path)) = active_foreground_content_browser() {
            if fg_kind == kind {
                return spawn_browser_urls(kind, Path::new(&full_path), None, urls, false);
            }
        }
        return launch_browser_with_urls(kind, None, urls, false);
    }

    urls.iter()
        .all(|u| Command::new("explorer.exe").arg(u).spawn().is_ok())
}

/// Opens a URL in the requested browser (`service`), active browser, or default system browser
/// (skipping startup profile pickers by selecting the first profile when no profile is specified).
pub fn open_url_with_profile(service: &str, profile: Option<&str>, url: &str) -> bool {
    open_urls_with_profile(service, profile, &[url.to_string()])
}

pub fn parse_browser_mention(norm_text: &str) -> Option<(BrowserKind, usize, usize)> {
    let words: Vec<&str> = norm_text.split_whitespace().collect();
    for spec in SPECS {
        for &alias in spec.aliases {
            let aw: Vec<&str> = alias.split_whitespace().collect();
            if aw.is_empty() || words.len() < aw.len() {
                continue;
            }
            for i in 0..=(words.len() - aw.len()) {
                if words[i..i + aw.len()] == aw[..] {
                    return Some((spec.kind, i, i + aw.len()));
                }
            }
        }
    }
    None
}

/// Checks if `lnorm` is an explicit browser/profile launch (`"open chrome"`, `"open chrome gg"`,
/// `"switch to firefox default"`, `"open chrome incognito"`), or a safe browser tab/nav action.
pub fn try_handle_browser_command(lnorm: &str) -> Option<bool> {
    if let Some(act) = classify_tab_action(lnorm) {
        return Some(execute_tab_action(act));
    }

    if matches!(
        lnorm,
        "incognito" | "open incognito" | "private window" | "open private window" | "private browser"
    ) {
        let kind = active_foreground_content_browser()
            .map(|(k, _)| k)
            .or_else(default_system_browser)
            .unwrap_or(BrowserKind::Chrome);
        return Some(launch_browser_with_profile(kind, None, None, true));
    }

    // Open or focus/switch to a browser (optionally targeting a named profile).
    let words: Vec<&str> = lnorm.split_whitespace().collect();
    if words.is_empty() {
        return None;
    }

    let is_open_or_switch = matches!(
        words[0],
        "open" | "launch" | "start" | "run" | "focus" | "show" | "switch"
    ) || words.last().copied() == Some("kholo");

    if !is_open_or_switch && words.len() > 1 {
        return None;
    }

    let (kind, start_i, end_i) = parse_browser_mention(lnorm)?;

    // Keep "close chrome", "minimize chrome", and search/play commands on their dedicated paths.
    if lnorm.contains("search")
        || lnorm.contains("dhundo")
        || lnorm.contains("khojo")
        || lnorm.contains("play")
        || lnorm.contains("close")
        || lnorm.contains("minimize")
        || lnorm.contains("minimise")
    {
        return None;
    }

    let prefix_filtered: Vec<&str> = words
        .iter()
        .enumerate()
        .filter_map(|(idx, &w)| if idx < start_i || idx >= end_i { Some(w) } else { None })
        .collect();
    let tail = clean_profile_query(&prefix_filtered.join(" "));

    if tail == "incognito" || tail == "private" || tail == "private window" || tail == "inprivate"
    {
        return Some(launch_browser_with_profile(kind, None, None, true));
    }

    if tail.is_empty() {
        if matches!(words[0], "focus" | "show") && focus_running_browser(Some(kind)) {
            return Some(true);
        }
        return Some(launch_browser_with_profile(kind, None, None, false));
    }

    let has_profile_hint = words.contains(&"profile") || words.contains(&"account");
    let profiles = load_profiles(kind);
    if resolve_profile(&profiles, &tail).is_some() {
        return Some(launch_browser_with_profile(kind, Some(&tail), None, false));
    }

    // If "profile" was explicitly spoken (e.g. "open chrome profile first"), launch first profile;
    // otherwise fall back so installed apps like "Chrome Remote Desktop" can still resolve normally.
    if has_profile_hint {
        return Some(launch_browser_with_profile(kind, Some(&tail), None, false));
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_CHROME_LOCAL_STATE: &str = r#"{
        "profile": {
            "info_cache": {
                "Profile 4": { "name": "GG", "shortcut_name": "inex (GG)", "gaia_name": "inex" },
                "Profile 5": { "name": "don,t open it", "shortcut_name": "don,t open it", "gaia_name": "" },
                "Profile 7": { "name": "ai jaht", "shortcut_name": "Hexlocal (ai jaht)", "gaia_name": "Hexlocal" },
                "Guest Profile": { "name": "Guest", "shortcut_name": "", "gaia_name": "" }
            },
            "last_used": "Profile 4",
            "profiles_order": ["Profile 4", "Profile 5", "Profile 7"]
        }
    }"#;

    const SAMPLE_FIREFOX_INI: &str = r#"
[General]
StartWithLastProfile=1
Version=2

[Profile0]
Name=default-release
IsRelative=1
Path=Profiles/gitwswh3.default-release
ShowSelector=1

[Install308046B0AF4A39CB]
Default=Profiles/gitwswh3.default-release
Locked=1

[Profile1]
Name=default
IsRelative=1
Path=Profiles/9e1pzxi3.default
Default=1
"#;

    #[test]
    fn parses_chromium_profiles_respecting_order_and_skipping_guest() {
        let profiles = parse_chromium_local_state(SAMPLE_CHROME_LOCAL_STATE);
        assert_eq!(profiles.len(), 3);
        assert_eq!(profiles[0].id, "Profile 4");
        assert!(profiles[0].is_first);
        assert_eq!(profiles[1].id, "Profile 5");
        assert!(!profiles[1].is_first);
        assert_eq!(profiles[2].id, "Profile 7");
    }

    #[test]
    fn resolves_chrome_profiles_across_punctuation_and_stt_variants() {
        let profiles = parse_chromium_local_state(SAMPLE_CHROME_LOCAL_STATE);
        assert_eq!(resolve_profile(&profiles, "gg").map(|p| p.id.as_str()), Some("Profile 4"));
        assert_eq!(
            resolve_profile(&profiles, "don't open it").map(|p| p.id.as_str()),
            Some("Profile 5")
        );
        assert_eq!(
            resolve_profile(&profiles, "profile ai heart").map(|p| p.id.as_str()),
            Some("Profile 7")
        );
        assert_eq!(
            resolve_profile(&profiles, "first profile").map(|p| p.id.as_str()),
            Some("Profile 4")
        );
        assert_eq!(
            resolve_profile(&profiles, "second profile").map(|p| p.id.as_str()),
            Some("Profile 5")
        );
        assert_eq!(resolve_profile(&profiles, "chrome remote desktop"), None);
    }

    #[test]
    fn parses_firefox_profiles_with_install_default_first() {
        let profiles = parse_firefox_profiles_ini(SAMPLE_FIREFOX_INI);
        assert_eq!(profiles.len(), 2);
        assert_eq!(profiles[0].name, "default-release");
        assert!(profiles[0].is_first);
        assert_eq!(profiles[1].name, "default");
        assert_eq!(
            resolve_profile(&profiles, "default").map(|p| p.name.as_str()),
            Some("default")
        );
    }
}
