//! Browser executable discovery, launching, and tab navigation shortcuts.
//! Offline Chromium/Firefox profile parsing and fuzzy matching live in `browser_profiles.rs`.

#[path = "browser_profiles.rs"]
mod profiles;

use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(target_os = "windows")]
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE,
    KEY_READ,
};
#[cfg(target_os = "windows")]
use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW};

use crate::safety::url_allowed;
use crate::text_util::norm;
use crate::window_mgr::{list_windows, Win};

pub use crate::browser_tabs::{classify_tab_action, execute_tab_action, BrowserTabAction};
pub use profiles::{load_profiles, parse_chromium_local_state, parse_firefox_profiles_ini, resolve_profile};
use profiles::clean_profile_query;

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

    if has_profile_hint {
        return Some(launch_browser_with_profile(kind, Some(&tail), None, false));
    }

    None
}
