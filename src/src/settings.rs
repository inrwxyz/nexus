use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

static AUTOSTART_BOOT: AtomicBool = AtomicBool::new(false);
static BOOT_UNLOCKED: AtomicBool = AtomicBool::new(false);

pub fn set_autostart_boot(is_autostart: bool) {
    AUTOSTART_BOOT.store(is_autostart, Ordering::SeqCst);
}

pub fn is_autostart_boot() -> bool {
    AUTOSTART_BOOT.load(Ordering::SeqCst)
}

pub fn unlock_boot() {
    BOOT_UNLOCKED.store(true, Ordering::SeqCst);
}

pub fn is_boot_unlocked() -> bool {
    BOOT_UNLOCKED.load(Ordering::SeqCst)
}

fn default_true() -> bool {
    true
}

/// Per-module switches. Each module (voice, search) is independent.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleState {
    #[serde(default = "default_true")]
    pub enabled: bool,
}

impl Default for ModuleState {
    fn default() -> Self {
        Self { enabled: true }
    }
}

pub const MODULE_KEYS: [&str; 4] = ["voice", "search", "companion", "scrcpy"];

fn default_modules() -> HashMap<String, ModuleState> {
    let mut map = HashMap::new();
    map.insert("voice".to_string(), ModuleState { enabled: false });
    map.insert("search".to_string(), ModuleState { enabled: true });
    map.insert("companion".to_string(), ModuleState { enabled: true });
    map.insert("scrcpy".to_string(), ModuleState { enabled: false });
    map
}

fn default_cs_hotkey() -> String {
    "Ctrl+Shift+S".to_string()
}

fn default_cs_action() -> String {
    "ask".to_string()
}

fn default_cs_lang() -> String {
    "bn".to_string()
}

fn default_cs_translate_mode() -> String {
    "in_place".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CircleSearchConfig {
    #[serde(default)]
    pub on_screen_trigger: bool,
    #[serde(default = "default_cs_hotkey")]
    pub hotkey: String,
    #[serde(default = "default_cs_action")]
    pub default_action: String,
    #[serde(default = "default_cs_lang")]
    pub target_lang: String,
    #[serde(default = "default_cs_translate_mode")]
    pub translate_mode: String,
}

impl Default for CircleSearchConfig {
    fn default() -> Self {
        Self {
            on_screen_trigger: false,
            hotkey: default_cs_hotkey(),
            default_action: default_cs_action(),
            target_lang: default_cs_lang(),
            translate_mode: default_cs_translate_mode(),
        }
    }
}

fn default_sensitivity() -> f32 {
    1.2
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompanionConfig {
    #[serde(default = "default_true")]
    pub voice_relay: bool,
    #[serde(default = "default_true")]
    pub touchpad: bool,
    #[serde(default = "default_true")]
    pub keyboard_relay: bool,
    #[serde(default = "default_sensitivity")]
    pub sensitivity: f32,
    #[serde(default)]
    pub remote_terminal: bool,
    #[serde(default = "default_true")]
    pub island_animation: bool,
    #[serde(default)]
    pub paired_device: Option<String>,
    #[serde(default)]
    pub auth_token: Option<String>,
    #[serde(default)]
    pub pairing_code: Option<String>,
    #[serde(default)]
    pub last_phone_ip: Option<String>,
}

impl Default for CompanionConfig {
    fn default() -> Self {
        Self {
            voice_relay: true,
            touchpad: true,
            keyboard_relay: true,
            sensitivity: 1.2,
            remote_terminal: false,
            island_animation: true,
            paired_device: None,
            auth_token: None,
            pairing_code: None,
            last_phone_ip: None,
        }
    }
}

fn default_theme_mode() -> String {
    "dark".to_string()
}

fn default_shortcuts() -> Vec<String> {
    vec![
        "cts".to_string(),
        "bing".to_string(),
        "calc".to_string(),
        "shots".to_string(),
        "notepad".to_string(),
    ]
}

fn default_toolbar_edge() -> String {
    "right".to_string()
}

fn default_toolbar_offset() -> f32 {
    0.5
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickLink {
    pub label: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinnedApp {
    pub label: String,
    pub path: String,
    #[serde(default)]
    pub is_folder: bool,
}

fn default_apps_rail_visible() -> u8 {
    8
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HomeConfig {
    #[serde(default = "default_shortcuts")]
    pub shortcuts: Vec<String>,
    #[serde(default)]
    pub apps_enabled: bool,
    #[serde(default)]
    pub pinned_apps: Vec<PinnedApp>,
    #[serde(default = "default_apps_rail_visible")]
    pub apps_rail_visible: u8,
    #[serde(default)]
    pub quick_links_enabled: bool,
    #[serde(default)]
    pub quick_links: Vec<QuickLink>,
    #[serde(default = "default_toolbar_edge")]
    pub toolbar_edge: String,
    #[serde(default = "default_toolbar_offset")]
    pub toolbar_offset: f32,
    #[serde(default)]
    pub toolbar_auto_hide: bool,
    #[serde(default)]
    pub browser: String,
    #[serde(default)]
    pub search_browser: String,
}

impl Default for HomeConfig {
    fn default() -> Self {
        Self {
            shortcuts: default_shortcuts(),
            apps_enabled: false,
            pinned_apps: Vec::new(),
            apps_rail_visible: default_apps_rail_visible(),
            quick_links_enabled: false,
            quick_links: Vec::new(),
            toolbar_edge: default_toolbar_edge(),
            toolbar_offset: default_toolbar_offset(),
            toolbar_auto_hide: true,
            browser: String::new(),
            search_browser: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AuraSettings {
    pub wake_word: String,
    #[serde(default = "default_theme_mode")]
    pub theme_mode: String,
    #[serde(default = "default_true")]
    pub voice_animations: bool,
    #[serde(default = "default_true")]
    pub island_animations: bool,
    #[serde(default)]
    pub show_on_island: bool,
    pub launch_at_login: bool,
    pub auto_updater: bool,
    #[serde(default = "default_modules")]
    pub modules: HashMap<String, ModuleState>,
    #[serde(default)]
    pub circle_search: CircleSearchConfig,
    #[serde(default)]
    pub companion: CompanionConfig,
    #[serde(default)]
    pub home: HomeConfig,
}

impl AuraSettings {
    pub fn module_enabled(&self, key: &str) -> bool {
        self.modules.get(key).map(|m| m.enabled).unwrap_or(true)
    }

    pub fn module_should_run_now_with(&self, key: &str, autostart_boot: bool, unlocked: bool) -> bool {
        if !self.module_enabled(key) {
            return false;
        }
        if autostart_boot && !unlocked {
            return self.launch_at_login;
        }
        true
    }

    /// Unified runtime gate shared across all modules (`voice`, `search`).
    /// On Windows `--silent` boot before manual user interaction, enabled modules run when
    /// master `launch_at_login` is enabled.
    pub fn module_should_run_now(&self, key: &str) -> bool {
        self.module_should_run_now_with(key, is_autostart_boot(), is_boot_unlocked())
    }

    pub fn normalize(&mut self) {
        self.modules.retain(|k, _| MODULE_KEYS.contains(&k.as_str()));
        for k in MODULE_KEYS {
            let enabled = matches!(k, "search" | "companion");
            self.modules.entry(k.to_string()).or_insert_with(|| ModuleState { enabled });
        }
        if self.circle_search.hotkey.trim().is_empty() {
            self.circle_search.hotkey = default_cs_hotkey();
        }
        if !matches!(
            self.circle_search.default_action.as_str(),
            "ask" | "ocr" | "lens" | "translate"
        ) {
            self.circle_search.default_action = default_cs_action();
        }
        if self.circle_search.target_lang.trim().is_empty() {
            self.circle_search.target_lang = default_cs_lang();
        }
        if !matches!(
            self.circle_search.translate_mode.as_str(),
            "in_place" | "google_web"
        ) {
            self.circle_search.translate_mode = default_cs_translate_mode();
        }
        if self.companion.sensitivity <= 0.1 || self.companion.sensitivity > 5.0 {
            self.companion.sensitivity = default_sensitivity();
        }
        self.wake_word = crate::wake_word::canonical_wake_word(&self.wake_word).to_string();
        if !matches!(self.theme_mode.as_str(), "dark" | "light" | "system") {
            self.theme_mode = default_theme_mode();
        }
        if !self.island_animations {
            self.show_on_island = false;
        }
        // Normalize Home shortcuts (unique valid built-in IDs, max 5)
        let mut clean_sc = Vec::new();
        for id in self.home.shortcuts.drain(..) {
            if crate::modules::home_tools::is_valid_shortcut_id(&id) && !clean_sc.contains(&id) {
                clean_sc.push(id);
                if clean_sc.len() >= crate::modules::home_tools::MAX_SHORTCUTS {
                    break;
                }
            }
        }
        self.home.shortcuts = clean_sc;
        // Normalize Quick Links (safe HTTP/HTTPS URLs only, hard cap 3)
        let mut clean_links = Vec::new();
        for lk in self.home.quick_links.drain(..) {
            if let Some(url) = crate::modules::home_tools::normalize_quick_url(&lk.url) {
                let dom = crate::modules::home_tools::extract_domain(&url);
                let label = if lk.label.trim().is_empty() {
                    dom.clone()
                } else {
                    lk.label.trim().chars().take(24).collect()
                };
                clean_links.push(QuickLink { label, url });
                if clean_links.len() >= crate::modules::home_tools::MAX_QUICK_LINKS {
                    break;
                }
            }
        }
        self.home.quick_links = clean_links;
        // Normalize Pinned Apps & Folders (unique by path case-insensitively, generous safety ceiling)
        let mut clean_apps: Vec<PinnedApp> = Vec::new();
        for app in self.home.pinned_apps.drain(..) {
            let p = app.path.trim().trim_matches('"').trim().to_string();
            if p.is_empty() || clean_apps.iter().any(|x| x.path.eq_ignore_ascii_case(&p)) {
                continue;
            }
            let lbl = if app.label.trim().is_empty() {
                std::path::Path::new(&p)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("App")
                    .chars()
                    .take(24)
                    .collect()
            } else {
                app.label.trim().chars().take(24).collect()
            };
            clean_apps.push(PinnedApp {
                label: lbl,
                path: p,
                is_folder: app.is_folder,
            });
            if clean_apps.len() >= crate::modules::app_icons::MAX_PINNED_APPS {
                break;
            }
        }
        self.home.pinned_apps = clean_apps;
        self.home.apps_rail_visible = self.home.apps_rail_visible.clamp(4, 12);
        if !matches!(self.home.toolbar_edge.as_str(), "right" | "left" | "top") {
            self.home.toolbar_edge = default_toolbar_edge();
        }
        if !self.home.toolbar_offset.is_finite() {
            self.home.toolbar_offset = default_toolbar_offset();
        } else {
            self.home.toolbar_offset = self.home.toolbar_offset.clamp(0.08, 0.92);
        }
    }

    /// Preserves backend-owned companion pairing state when settings are saved from the UI or HTTP API.
    pub fn preserve_companion_secrets(&mut self, existing: &AuraSettings) {
        self.companion.auth_token = existing.companion.auth_token.clone();
        self.companion.paired_device = existing.companion.paired_device.clone();
        self.companion.pairing_code = existing.companion.pairing_code.clone();
        self.companion.last_phone_ip = existing.companion.last_phone_ip.clone();
    }
}

impl Default for AuraSettings {
    fn default() -> Self {
        Self {
            wake_word: "nexus".to_string(),
            theme_mode: default_theme_mode(),
            voice_animations: true,
            island_animations: true,
            show_on_island: false,
            launch_at_login: false,
            auto_updater: true,
            modules: default_modules(),
            circle_search: CircleSearchConfig::default(),
            companion: CompanionConfig::default(),
            home: HomeConfig::default(),
        }
    }
}

pub fn get_settings_path() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let dir = PathBuf::from(local).join("InexLink");
        let _ = fs::create_dir_all(&dir);
        return dir.join("inex-link-settings.json");
    }
    PathBuf::from("inex-link-settings.json")
}

pub fn load_settings() -> AuraSettings {
    let p = get_settings_path();
    if p.exists() {
        if let Ok(content) = fs::read_to_string(&p) {
            if let Ok(mut s) = serde_json::from_str::<AuraSettings>(&content) {
                s.normalize();
                return s;
            }
        }
    }
    let mut default_settings = AuraSettings::default();
    save_settings(&mut default_settings);
    default_settings
}

pub fn save_settings(s: &mut AuraSettings) {
    s.normalize();
    let p = get_settings_path();
    if let Ok(content) = serde_json::to_string_pretty(s) {
        let _ = fs::write(p, content);
    }
    apply_launch_at_login(s.launch_at_login);
}

const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0";
const APPROVED_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run\0";
const AUTOSTART_NAME: &str = "Inex Link\0";

fn autostart_exe() -> Option<String> {
    let cur = std::env::current_exe().ok()?;
    let raw = cur.to_string_lossy().to_string();
    let clean = raw.strip_prefix(r"\\?\").unwrap_or(&raw).to_string();
    if clean.to_lowercase().contains("\\target\\debug\\") {
        // Never register a dev debug binary as login autostart; prefer installed or release exe.
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let installed = PathBuf::from(&local).join("InexLink").join("inex-link.exe");
            if installed.exists() {
                return Some(installed.to_string_lossy().to_string());
            }
        }
        let rel = cur
            .parent()
            .and_then(|d| d.parent())
            .map(|t| t.join("release").join("inex-link.exe"))?;
        if rel.exists() {
            let s = rel.to_string_lossy().to_string();
            return Some(s.strip_prefix(r"\\?\").unwrap_or(&s).to_string());
        }
        return None;
    }
    Some(clean)
}

fn reg_write_value(subkey: &str, name: &str, kind: u32, data: &[u8]) {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY_CURRENT_USER, KEY_SET_VALUE,
        REG_OPTION_NON_VOLATILE,
    };

    let subkey_w: Vec<u16> = subkey.encode_utf16().collect();
    let name_w: Vec<u16> = name.encode_utf16().collect();
    unsafe {
        let mut hkey = std::mem::zeroed();
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey_w.as_ptr(),
            0,
            std::ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            std::ptr::null(),
            &mut hkey,
            std::ptr::null_mut(),
        ) == 0
        {
            let _ = RegSetValueExW(
                hkey,
                name_w.as_ptr(),
                0,
                kind,
                data.as_ptr(),
                data.len() as u32,
            );
            RegCloseKey(hkey);
        }
    }
}

fn reg_delete_value(subkey: &str, name: &str) {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, HKEY_CURRENT_USER, KEY_SET_VALUE,
    };

    let subkey_w: Vec<u16> = subkey.encode_utf16().collect();
    let name_w: Vec<u16> = name.encode_utf16().collect();
    unsafe {
        let mut hkey = std::mem::zeroed();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey_w.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        ) == 0
        {
            let _ = RegDeleteValueW(hkey, name_w.as_ptr());
            RegCloseKey(hkey);
        }
    }
}

pub fn apply_launch_at_login(enabled: bool) {
    use windows_sys::Win32::System::Registry::{REG_BINARY, REG_SZ};

    if enabled {
        let Some(exe) = autostart_exe() else {
            return;
        };
        let exe_cmd = format!("\"{}\" --silent\0", exe);
        let val_u16: Vec<u16> = exe_cmd.encode_utf16().collect();
        let bytes = unsafe {
            std::slice::from_raw_parts(
                val_u16.as_ptr() as *const u8,
                val_u16.len() * std::mem::size_of::<u16>(),
            )
        };
        reg_write_value(RUN_SUBKEY, AUTOSTART_NAME, REG_SZ, bytes);
        // Ensure Windows Startup Apps does not keep Inex Link disabled in StartupApproved\Run.
        reg_write_value(
            APPROVED_SUBKEY,
            AUTOSTART_NAME,
            REG_BINARY,
            &[0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        );
    } else {
        reg_delete_value(RUN_SUBKEY, AUTOSTART_NAME);
        reg_delete_value(APPROVED_SUBKEY, AUTOSTART_NAME);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn master_launch_at_login_and_module_enabled_gate_startup() {
        let mut s = AuraSettings {
            launch_at_login: false,
            ..Default::default()
        };
        s.normalize();

        for k in MODULE_KEYS {
            assert!(!s.module_should_run_now_with(k, true, false));
            let expected = matches!(k, "search" | "companion");
            assert_eq!(s.module_should_run_now_with(k, false, false), expected);
        }

        s.launch_at_login = true;
        s.normalize();

        // At PC boot with master launch_at_login enabled: default-enabled sections run, voice/scrcpy stay off
        assert!(s.module_should_run_now_with("search", true, false));
        assert!(s.module_should_run_now_with("companion", true, false));
        assert!(!s.module_should_run_now_with("voice", true, false));
        assert!(!s.module_should_run_now_with("scrcpy", true, false));

        // Disabling a section blocks its startup both at boot and after unlock
        s.modules.get_mut("search").unwrap().enabled = false;
        assert!(!s.module_should_run_now_with("search", true, false));
        assert!(!s.module_should_run_now_with("search", false, false));
        assert!(!s.module_should_run_now_with("search", true, true));

        // Enabling voice manually allows it to run
        s.modules.get_mut("voice").unwrap().enabled = true;
        assert!(s.module_should_run_now_with("voice", true, true));

        assert_eq!(s.circle_search.translate_mode, "in_place");
        s.circle_search.translate_mode = "invalid_mode".to_string();
        s.normalize();
        assert_eq!(s.circle_search.translate_mode, "in_place");
        s.circle_search.translate_mode = "google_web".to_string();
        s.normalize();
        assert_eq!(s.circle_search.translate_mode, "google_web");
    }

    #[test]
    fn save_settings_preserves_companion_pairing_secrets() {
        let mut existing = AuraSettings::default();
        existing.companion.auth_token = Some("secret-token".to_string());
        existing.companion.paired_device = Some("Demo Phone".to_string());
        existing.companion.pairing_code = Some("123456".to_string());

        let mut incoming = AuraSettings {
            voice_animations: false,
            ..Default::default()
        };
        incoming.preserve_companion_secrets(&existing);
        incoming.normalize();

        assert_eq!(incoming.companion.auth_token.as_deref(), Some("secret-token"));
        assert_eq!(incoming.companion.paired_device.as_deref(), Some("Demo Phone"));
        assert_eq!(incoming.companion.pairing_code.as_deref(), Some("123456"));
        assert!(!incoming.voice_animations);
    }

    #[test]
    fn legacy_settings_with_removed_ai_and_gamepad_fields_deserialize_and_normalize() {
        let legacy_json = r#"{
            "setup_completed": true,
            "wake_word": "legacy_unknown",
            "corner_pill": true,
            "show_on_island": false,
            "launch_at_login": false,
            "auto_updater": true,
            "modules": {
                "voice": { "enabled": true },
                "search": { "enabled": true },
                "companion": { "enabled": true },
                "scrcpy": { "enabled": false },
                "gamepad": { "enabled": true }
            },
            "ai": {
                "enabled": true,
                "voice_reply": true,
                "voice_style": "google_natural",
                "dictation_enabled": true,
                "screen_context": true,
                "local_llm_enabled": true,
                "local_model": "llama3.2:3b",
                "routing_mode": "hybrid",
                "allow_ai_terminal": false
            },
            "gamepad": {
                "default_mode": "racing",
                "aim_sensitivity": 1.8,
                "gyro_sensitivity": 1.5,
                "gyro_deadzone": 0.1,
                "auto_sprint": false,
                "haptics": true,
                "auto_detect": true
            }
        }"#;
        let mut parsed: AuraSettings =
            serde_json::from_str(legacy_json).expect("legacy settings JSON must deserialize");
        parsed.normalize();
        assert!(!parsed.modules.contains_key("gamepad"));
        assert!(!parsed.modules.contains_key("ai"));
        assert_eq!(parsed.wake_word, "nexus");
        assert_eq!(parsed.modules.len(), 4);
        assert!(parsed.module_enabled("companion"));
        assert!(parsed.island_animations);
        assert!(parsed.companion.keyboard_relay);
        assert!(parsed.companion.island_animation);

        // Master island_animations=false must clear voice show_on_island so pill runs cleanly.
        parsed.island_animations = false;
        parsed.show_on_island = true;
        parsed.normalize();
        assert!(!parsed.show_on_island);
    }

    #[test]
    fn normalizes_home_quick_links_cap_and_toolbar_edge() {
        let mut s = AuraSettings::default();
        assert!(!s.home.quick_links_enabled);
        s.home.toolbar_edge = "bottom".to_string();
        s.home.toolbar_offset = 2.5;
        s.home.quick_links = vec![
            QuickLink { label: "One".into(), url: "github.com".into() },
            QuickLink { label: "Bad".into(), url: "javascript:alert(1)".into() },
            QuickLink { label: "Two".into(), url: "https://youtube.com".into() },
            QuickLink { label: "Three".into(), url: "https://google.com".into() },
            QuickLink { label: "Overflow".into(), url: "https://example.com".into() },
        ];
        s.normalize();
        assert_eq!(s.home.toolbar_edge, "right");
        assert!((s.home.toolbar_offset - 0.92).abs() < 0.001);
        assert_eq!(s.home.quick_links.len(), 3);
        assert_eq!(s.home.quick_links[0].url, "https://github.com");
    }

    #[test]
    fn keeps_quick_links_browser_and_search_browser_independent() {
        let legacy = r#"{ "home": { "browser": "edge" } }"#;
        let mut parsed: AuraSettings = serde_json::from_str(legacy).unwrap();
        parsed.normalize();
        assert_eq!(parsed.home.browser, "edge");
        assert_eq!(parsed.home.search_browser, "");

        parsed.home.search_browser = "brave".to_string();
        let json = serde_json::to_string(&parsed).unwrap();
        let roundtrip: AuraSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(roundtrip.home.browser, "edge");
        assert_eq!(roundtrip.home.search_browser, "brave");
    }

    #[test]
    fn normalizes_pinned_apps_dedup_and_allows_many() {
        let mut s = AuraSettings::default();
        assert!(s.home.toolbar_auto_hide);
        for i in 0..25 {
            s.home.pinned_apps.push(PinnedApp {
                label: format!("App {i}"),
                path: format!("C:\\Apps\\app{i}.exe"),
                is_folder: false,
            });
        }
        s.home.pinned_apps.push(PinnedApp {
            label: "Dup".into(),
            path: "c:\\apps\\app0.exe".into(),
            is_folder: false,
        });
        s.normalize();
        assert_eq!(s.home.pinned_apps.len(), 25);
        assert_eq!(s.home.pinned_apps[0].path, "C:\\Apps\\app0.exe");
    }
}
