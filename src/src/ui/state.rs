//! UI state, layout rectangles, and hit-test actions for the native Direct2D Nexus window.

use crate::modules::home_tools::SystemStats;
use crate::settings::AuraSettings;
use crate::ui::theme::Theme;
use nexus_mirror_engine::DeviceInfo;
use std::collections::{HashMap, HashSet};

pub const TOP_BAR_H: f32 = 36.0;
pub const BOT_BAR_H: f32 = 28.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Home,
    Voice,
    Commands,
    Search,
    Companion,
    Scrcpy,
    System,
    About,
}

impl Tab {
    pub const ALL: [Tab; 8] = [
        Tab::Home,
        Tab::Voice,
        Tab::Search,
        Tab::Companion,
        Tab::Scrcpy,
        Tab::System,
        Tab::Commands,
        Tab::About,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Tab::Home => "Home",
            Tab::Voice => "Voice",
            Tab::Commands => "Commands",
            Tab::Search => "Circle to Search",
            Tab::Companion => "Phone Link",
            Tab::Scrcpy => "Screen Mirror",
            Tab::System => "System",
            Tab::About => "About",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextFocus {
    None,
    CmdSearch,
    MirrorIp,
    MirrorPort,
    PairIp,
    PairPort,
    PairCode,
    LinkLabel,
    LinkUrl,
    AppSearch,
    AppPath,
    AppLabel,
}

#[derive(Debug, Clone)]
pub enum HitAction {
    Nav(Tab),
    WinMinimize,
    WinMaximize,
    WinClose,
    FocusInput(TextFocus),
    ClearCmdSearch,

    // Home
    HomeBoost,
    HomeCleanDisk,
    HomeStorageCheckup,
    HomeToggleToolbar,
    HomeToggleAutoHide,
    HomeLaunchShortcut(String),
    HomeRemoveShortcut(String),
    HomeOpenAddShortcut,
    HomeAddShortcut(String),
    HomeToggleApps,
    HomeOpenAddApp,
    HomeStepAppsRail(i8),
    HomeSwitchAppModalTab(u8),
    HomeAddScannedApp(usize),
    HomeSaveAppPath,
    HomeLaunchPinnedApp(usize),
    HomeRemovePinnedApp(usize),
    HomeToggleQuickLinks,
    HomeCycleBrowser,
    HomeOpenAddLink,
    HomeSaveLink,
    HomeOpenLink(String),
    HomeRemoveLink(usize),
    HomeCloseModal,

    // Voice
    ToggleMicMute,
    ClearVoiceLog,
    ToggleModule(&'static str),
    SetWakeWord(&'static str),
    ToggleVoiceAnim,
    ToggleShowOnIsland,

    // Circle to Search
    LaunchCircleSearch,
    StartHotkeyRecord,
    SetCsAction(&'static str),
    CycleCsLang,
    SetCsTranslateMode(&'static str),
    SearchCycleBrowser,

    // Phone Link
    ToggleCompanionQr,
    UnpairCompanion,
    ToggleCompTrackpad,
    ToggleCompKeyboard,
    SensitivitySlider(Rect),
    ToggleCompRemoteTerminal,
    ToggleCompIsland,
    TermModalAck,
    TermModalCancel,
    TermModalGrant,

    // Screen Mirror
    MirrorRefresh,
    MirrorRemoveDevice(String),
    MirrorQrToggle,
    MirrorTogglePairCode,
    MirrorToggleIpConnect,
    MirrorPairCode,
    MirrorConnectIp,
    MirrorMakePermanent(String),
    MirrorStartStop,
    MirrorSetRes(u16),
    MirrorSetBitrate(u32),
    MirrorSetFps(u16),
    MirrorToggleScreenOff,
    MirrorToggleAudio,
    MirrorSetAudioBuf(u16),
    MirrorSetAudioCodec(&'static str),
    MirrorToggleAudioDup,

    // System
    ToggleStartup,
    ToggleAutoUpdater,
    SetThemeMode(&'static str),
    ToggleSysIsland,
    ResetApp,

    // About
    CheckUpdates,
    OpenUrl(&'static str),
}

#[derive(Debug, Clone)]
pub struct ScrcpyPrefs {
    pub max_size: u16,
    pub max_fps: u16,
    pub bitrate_mbps: u32,
    pub turn_screen_off: bool,
    pub audio_enabled: bool,
    pub audio_buffer_ms: u16,
    pub audio_codec: String,
    pub audio_dup: bool,
}

impl Default for ScrcpyPrefs {
    fn default() -> Self {
        Self {
            max_size: 1920,
            max_fps: 60,
            bitrate_mbps: 8,
            turn_screen_off: false,
            audio_enabled: true,
            audio_buffer_ms: 120,
            audio_codec: "auto".to_string(),
            audio_dup: false,
        }
    }
}

impl ScrcpyPrefs {
    pub fn from_json(v: &serde_json::Value) -> Self {
        let mut p = Self::default();
        if let Some(res) = v.get("res").and_then(|x| x.as_str()) {
            p.max_size = match res {
                "720" => 1280,
                "orig" => 0,
                _ => 1920,
            };
        }
        if let Some(br) = v.get("bitrate").and_then(|x| x.as_str()).and_then(|s| s.parse().ok()) {
            p.bitrate_mbps = br;
        }
        if let Some(fps) = v.get("fps").and_then(|x| x.as_str()).and_then(|s| s.parse().ok()) {
            p.max_fps = fps;
        }
        if let Some(b) = v.get("screenOff").and_then(|x| x.as_bool()) {
            p.turn_screen_off = b;
        }
        if let Some(b) = v.get("audioEnabled").and_then(|x| x.as_bool()) {
            p.audio_enabled = b;
        }
        if let Some(ab) = v.get("audioBuf").and_then(|x| x.as_str()).and_then(|s| s.parse().ok()) {
            p.audio_buffer_ms = ab;
        }
        if let Some(ac) = v.get("audioCodec").and_then(|x| x.as_str()) {
            p.audio_codec = ac.to_string();
        }
        if let Some(b) = v.get("audioDup").and_then(|x| x.as_bool()) {
            p.audio_dup = b;
        }
        p
    }

    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "res": match self.max_size { 1280 => "720", 0 => "orig", _ => "1080" },
            "bitrate": self.bitrate_mbps.to_string(),
            "fps": self.max_fps.to_string(),
            "screenOff": self.turn_screen_off,
            "audioEnabled": self.audio_enabled,
            "audioBuf": self.audio_buffer_ms.to_string(),
            "audioCodec": self.audio_codec,
            "audioDup": self.audio_dup,
        })
    }

    pub fn summary(&self) -> String {
        let res = match self.max_size {
            1280 => "720p",
            0 => "Original",
            _ => "1080p",
        };
        format!("{res} · {}M · {} fps", self.bitrate_mbps, self.max_fps)
    }

    pub fn to_opts(&self, serial: Option<String>) -> crate::modules::scrcpy::StartOpts {
        crate::modules::scrcpy::StartOpts {
            serial,
            max_size: self.max_size,
            max_fps: self.max_fps,
            bitrate_mbps: self.bitrate_mbps,
            stay_awake: false,
            turn_screen_off: self.turn_screen_off,
            audio_enabled: Some(self.audio_enabled),
            audio_buffer_ms: Some(self.audio_buffer_ms),
            audio_codec: Some(self.audio_codec.clone()),
            audio_dup: Some(self.audio_dup),
        }
    }
}

pub struct UiState {
    pub settings: AuraSettings,
    pub theme: Theme,
    pub tab: Tab,
    pub scroll_y: f32,
    pub max_scroll: f32,
    pub content_clip: Rect,
    pub mx: f32,
    pub my: f32,
    pub hits: Vec<(Rect, HitAction)>,
    pub drag_regions: Vec<Rect>,
    pub focus: TextFocus,
    pub home_pulse: f32,
    pub is_maximized: bool,

    // Voice
    pub mic_muted: bool,
    pub mic_device: String,
    pub voice_status: String,
    pub voice_log: String,
    pub mic_level_smooth: f32,
    pub meter_bars: [f32; 12],

    // Commands
    pub cmd_search: String,

    // Circle to Search
    pub recording_hotkey: bool,
    pub cs_hotkey_err: Option<String>,
    pub cs_registered: bool,

    // Phone Link
    pub comp_qr: Option<(usize, Vec<bool>)>,
    pub phone_wp_bmp: Option<windows::Win32::Graphics::Direct2D::ID2D1Bitmap>,
    pub phone_wp_dirty: bool,
    pub show_term_modal: bool,
    pub term_modal_ack: bool,
    pub dragging_sens: bool,
    pub sens_slider_rect: Rect,

    // Screen Mirror
    pub mirror_prefs: ScrcpyPrefs,
    pub mirror_devices: Vec<DeviceInfo>,
    pub mirror_checking: bool,
    pub mirror_running: bool,
    pub mirror_starting: bool,
    pub mirror_status: String,
    pub mirror_ip: String,
    pub mirror_port: String,
    pub mirror_pair_ip: String,
    pub mirror_pair_port: String,
    pub mirror_pair_code: String,
    pub mirror_pairing: bool,
    pub mirror_show_pair_code: bool,
    pub mirror_show_ip_connect: bool,
    pub mirror_qr: Option<(usize, Vec<bool>)>,
    pub mirror_qr_state: String,
    pub mirror_qr_msg: String,

    // System
    pub reset_armed: bool,
    pub reset_armed_at: Option<std::time::Instant>,

    // About / Updates
    pub update_checking: bool,
    pub update_downloading: bool,
    pub update_progress: u8,
    pub update_available: Option<String>,
    pub update_info: Option<crate::updater::UpdateCheck>,
    pub update_release_url: Option<String>,
    pub update_status: String,

    // Transient feedback
    pub toast: Option<String>,

    // Home dashboard state
    pub sys_stats: SystemStats,
    pub home_boosting: bool,
    pub home_boost_spin: f32,
    pub home_boost_start: Option<std::time::Instant>,
    pub home_boost_from_ram: u32,
    pub home_boost_to_ram: u32,
    pub home_boost_note: String,
    pub home_disk_note: String,
    pub home_storage_note: String,
    pub home_show_shortcut_modal: bool,
    pub home_show_link_modal: bool,
    pub home_show_app_modal: bool,
    pub home_app_modal_tab: u8,
    pub app_search_in: String,
    pub app_path_in: String,
    pub app_label_in: String,
    pub scanned_apps: Vec<crate::app_launcher::App>,
    pub apps_scanning: bool,
    pub apps_modal_scroll: usize,
    pub apps_grid_rect: Rect,
    pub apps_grid_scroll: f32,
    pub apps_grid_max_scroll: f32,
    pub link_label_in: String,
    pub link_url_in: String,
    pub input_rects: Vec<(Rect, TextFocus)>,
    pub favicon_bmps: HashMap<String, Option<windows::Win32::Graphics::Direct2D::ID2D1Bitmap>>,
    pub favicon_requested: HashMap<String, bool>,
    pub ui_icon_bmps: HashMap<String, Option<windows::Win32::Graphics::Direct2D::ID2D1Bitmap>>,
    pub app_icon_bmps: HashMap<String, Option<windows::Win32::Graphics::Direct2D::ID2D1Bitmap>>,
    pub app_icon_pending: HashSet<String>,
}

impl UiState {
    pub fn new(settings: AuraSettings) -> Self {
        let theme = Theme::from_mode(&settings.theme_mode);
        let prefs = ScrcpyPrefs::from_json(&crate::modules::scrcpy::sc_load_prefs());
        let mic_device = crate::voice::default_input_device_name()
            .unwrap_or_else(|| "Default Windows microphone".to_string());
        let cs = crate::modules::circle_search::get_circle_search_status();
        let wake_phrase = match settings.wake_word.as_str() {
            "jarvis" => "Jarvis",
            "nova" => "Hey Nova",
            _ => "Hey Nexus",
        };
        let mirror_pair_ip = settings
            .companion
            .last_phone_ip
            .clone()
            .unwrap_or_else(|| "192.168.1.10".to_string());
        Self {
            settings,
            theme,
            tab: Tab::Home,
            scroll_y: 0.0,
            max_scroll: 0.0,
            content_clip: Rect::new(0.0, TOP_BAR_H, 800.0, 460.0),
            mx: -1.0,
            my: -1.0,
            hits: Vec::new(),
            drag_regions: Vec::new(),
            focus: TextFocus::None,
            home_pulse: 0.0,
            is_maximized: false,

            mic_muted: false,
            mic_device,
            voice_status: "Listening".to_string(),
            voice_log: format!("Say \"{wake_phrase}\" followed by a command…"),
            mic_level_smooth: 0.0,
            meter_bars: [0.0; 12],

            cmd_search: String::new(),

            recording_hotkey: false,
            cs_hotkey_err: cs.hotkey_error,
            cs_registered: cs.hotkey_registered,

            comp_qr: None,
            phone_wp_bmp: None,
            phone_wp_dirty: true,
            show_term_modal: false,
            term_modal_ack: false,
            dragging_sens: false,
            sens_slider_rect: Rect::new(0.0, 0.0, 0.0, 0.0),

            mirror_prefs: prefs,
            mirror_devices: Vec::new(),
            mirror_checking: false,
            mirror_running: crate::modules::scrcpy::sc_active(),
            mirror_starting: crate::modules::scrcpy::sc_starting(),
            mirror_status: "Not running".to_string(),
            mirror_ip: "192.168.1.10".to_string(),
            mirror_port: "5555".to_string(),
            mirror_pair_ip,
            mirror_pair_port: String::new(),
            mirror_pair_code: String::new(),
            mirror_pairing: false,
            mirror_show_pair_code: false,
            mirror_show_ip_connect: false,
            mirror_qr: None,
            mirror_qr_state: "idle".to_string(),
            mirror_qr_msg: String::new(),

            reset_armed: false,
            reset_armed_at: None,

            update_checking: false,
            update_downloading: false,
            update_progress: 0,
            update_available: None,
            update_info: None,
            update_release_url: None,
            update_status: String::new(),

            toast: None,

            sys_stats: crate::modules::home_tools::collect_system_stats(false),
            home_boosting: false,
            home_boost_spin: 0.0,
            home_boost_start: None,
            home_boost_from_ram: 0,
            home_boost_to_ram: 0,
            home_boost_note: String::new(),
            home_disk_note: String::new(),
            home_storage_note: String::new(),
            home_show_shortcut_modal: false,
            home_show_link_modal: false,
            home_show_app_modal: false,
            home_app_modal_tab: 0,
            app_search_in: String::new(),
            app_path_in: String::new(),
            app_label_in: String::new(),
            scanned_apps: Vec::new(),
            apps_scanning: false,
            apps_modal_scroll: 0,
            apps_grid_rect: Rect::new(0.0, 0.0, 0.0, 0.0),
            apps_grid_scroll: 0.0,
            apps_grid_max_scroll: 0.0,
            link_label_in: String::new(),
            link_url_in: String::new(),
            input_rects: Vec::new(),
            favicon_bmps: HashMap::new(),
            favicon_requested: HashMap::new(),
            ui_icon_bmps: HashMap::new(),
            app_icon_bmps: HashMap::new(),
            app_icon_pending: HashSet::new(),
        }
    }

    pub fn is_hovered(&self, r: Rect) -> bool {
        r.contains(self.mx, self.my)
    }

    pub fn push_hit(&mut self, r: Rect, action: HitAction) {
        self.hits.push((r, action));
    }

    pub fn refresh_theme(&mut self) {
        self.theme = Theme::from_mode(&self.settings.theme_mode);
    }

    pub fn default_wake_phrase(&self) -> &'static str {
        match self.settings.wake_word.as_str() {
            "jarvis" => "Jarvis",
            "nova" => "Hey Nova",
            _ => "Hey Nexus",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Tab;

    #[test]
    fn places_home_first_and_commands_between_system_and_about() {
        assert_eq!(
            Tab::ALL,
            [
                Tab::Home,
                Tab::Voice,
                Tab::Search,
                Tab::Companion,
                Tab::Scrcpy,
                Tab::System,
                Tab::Commands,
                Tab::About,
            ]
        );
    }
}
